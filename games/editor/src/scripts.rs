//! The Scripts tab: the editor's Luau code editor, after Roblox Studio's script editor and
//! Godot's script workspace. The scripts folder with each file's state (running, failed, a
//! module), the code with syntax colors and line numbers, the file's functions to jump to,
//! find and go to line, and completion from the engine itself: every engine function with its
//! summary and example arguments, `vec3`, entities, `task`, `self`, script hooks and
//! component names (`engine_script::editing::vocabulary`, read from the same type definitions
//! luau-lsp checks against).
//!
//! Mistakes show where they are: a compile check marks a syntax error on its line as you type,
//! before you save; a call to an engine function that doesn't exist is underlined with the
//! nearest name; and while playing, the runtime's errors are marked on their line with how
//! often they repeated. Save (Ctrl+S) hot reloads the running game, which keeps every script's
//! state. While playing, Shift+click in the gutter shows a line's values live (a logpoint,
//! without stopping the game) and Profile shows each line's share of the script time beside it.
//! Under the code, the Output (prints, warnings, errors; click one to open its line) and a
//! command bar that runs Luau in the game, as Roblox's.
//!
//! Debugging, as in Roblox Studio and Visual Studio: a click in the gutter sets a breakpoint
//! (right-click for one with a condition). A script that reaches it waits there, and so do the
//! other scripts and the world's time, while the editor keeps running ([`engine_script::debug`]):
//! the stopped line gets an arrow, each local's value shows beside the line that declares it,
//! hovering a name shows its value, and a panel holds the call stack, the variables and the
//! watches. F5 goes on, F10 steps over, F11 in, Shift+F11 out; F9 sets a breakpoint on the
//! caret's line; Stop on errors stops where an error is raised, with its locals.
//!
//! Types, as in Roblox Studio and Godot: Luau's own type checker ([`engine_script::analysis`])
//! reads every script on a thread of its own and knows what a script's `self` is (its class,
//! its props as declared, its entity), so a misspelt prop or entity field is underlined as you
//! type. Hovering a name shows its type and docs; after `.` and `:` completion lists the
//! members that value really has; inside a call the parameters show over the line with the
//! one being typed lit; F12 or Ctrl+click goes to where a name is declared. The Problems list
//! under the code has every script's type errors and warnings.
//!
//! Tests, as Unity's Test Runner: the Tests panel beside the Output runs the script tests
//! (`*.test.luau`) in the game, pressing Play for the run and Stop after, and lists each test
//! with its result; in a test file the gutter mark beside each test runs it and then shows how
//! it did, and a failed test's message sits on the line it stopped at.
//!
//! Scripts run only while playing ([`ScriptsHeld`] in edit mode) and Stop drops their VMs, so
//! every Play starts them afresh, as it does the scene.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Align2, Color32, FontId, Key, Modifiers, Pos2, Rect, RichText, Stroke, Vec2};
use egui_dock::{DockState, NodeIndex};
use engine::core::registry::{call_api, unknown_name_error};
use engine::core::time::TimeSource;
use engine::prelude::*;
use engine_script::analysis::{
    Ask, Checker, Hover, Job, Problem, Reply, Report, Signature, SuggestKind, Suggestion,
};
use engine_script::debug::{self, FileStop, Go, StopView};
use engine_script::editing::{self, FileMarks, OutputCursor, Word, WordKind};
use engine_script::props::{Prop, PropKind};
use engine_script::states::{Hit, Live, Machine, Problem as MachineProblem, StateBreakpoints};
use engine_script::{Script, ScriptGizmos, ScriptRuntime, ScriptSettings, ScriptsHeld};
use serde_json::{Value, json};

use crate::editor::{self, Editor, Mode, Tab};
use crate::scene_ops::SceneOrder;
use crate::shots::{ShotScript, Step};
use crate::states::Pick;
use crate::theme;
use crate::ui::EditorDock;
use crate::undo::Command;

mod rounds_46_55;
pub use rounds_46_55::*;
mod rounds_64_73;
pub use rounds_64_73::*;
mod rounds_74_83;
pub use rounds_74_83::*;

/// Scripting in the editor: scripts held still outside Play.
pub struct ScriptsTabPlugin;

impl Plugin for ScriptsTabPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ScriptsHeld)
            .init_resource::<ScriptsTab>()
            // On by default, as in Unity's and Unreal's scene views.
            .insert_resource(ScriptGizmos {
                show: true,
                ..Default::default()
            })
            .add_systems(Update, hold_scripts.before(UpdateSet::Logic))
            .add_systems(Update, follow_selection.before(UpdateSet::Logic))
            .add_systems(Update, follow_debugger.after(UpdateSet::Logic))
            .add_systems(Update, pause_on_state_breaks.after(UpdateSet::Logic))
            .add_systems(Update, keep_play_values.after(UpdateSet::Logic));
    }
}

/// Scripts run while playing (and stay paused with the game); Stop drops their VMs, so the
/// next Play starts every script from `start()`, as the scene starts from its snapshot.
fn hold_scripts(world: &mut World) {
    let Some(mode) = world.get_resource::<Editor>().map(|e| e.mode) else {
        return;
    };
    match (mode == Mode::Edit, world.contains_resource::<ScriptsHeld>()) {
        (true, false) => {
            world.insert_resource(ScriptsHeld);
            world.remove_resource::<ScriptRuntime>();
            // Their conversations went with the VMs.
            crate::story::reset(world);
            // Stopped at a breakpoint: the world's time was held for it.
            debug::release_time(world);
        }
        (false, true) => {
            world.remove_resource::<ScriptsHeld>();
        }
        _ => {}
    }
}

/// Script gizmos follow the editor: the selection draws `draw_gizmos_selected`, and Game view
/// hides them all.
fn follow_selection(world: &mut World) {
    let Some((selected, mut hide)) = world
        .get_resource::<Editor>()
        .map(|e| (e.selection.clone(), e.game_view))
    else {
        return;
    };
    // A moment shown in the Rewind tab draws the gizmos as they were then instead.
    hide |= world
        .get_resource::<engine_script::ScriptRewind>()
        .is_some_and(|r| r.shown.is_some());
    if let Some(mut g) = world.get_resource_mut::<ScriptGizmos>()
        && (g.selected != selected || g.hide != hide)
    {
        g.selected = selected;
        g.hide = hide;
    }
}

// ----------------------------------------------------------------------------- state

/// Width of the gutter left of the code: heat bar, markers, line numbers.
const GUTTER: f32 = 64.0;
/// Seconds between looks at the runtime (marks, output) and at the files on disk.
const POLL_SECS: f64 = 0.2;
const FILES_SECS: f64 = 1.0;
/// Output lines kept.
const KEEP_OUTPUT: usize = 400;

const CODE_BG: Color32 = Color32::from_rgb(0x17, 0x18, 0x1b);
const GUTTER_BG: Color32 = Color32::from_rgb(0x13, 0x14, 0x16);
const CURRENT_LINE: Color32 = Color32::from_rgb(0x20, 0x22, 0x27);
const LINE_NO: Color32 = Color32::from_rgb(0x52, 0x57, 0x60);
const KEYWORD: Color32 = Color32::from_rgb(0xc6, 0x8f, 0xf0);
const STRING: Color32 = Color32::from_rgb(0x9c, 0xd0, 0x6c);
const NUMBER: Color32 = Color32::from_rgb(0xf2, 0xa6, 0x5e);
const COMMENT: Color32 = Color32::from_rgb(0x6a, 0x72, 0x80);
const SELF: Color32 = Color32::from_rgb(0xf0, 0x7a, 0x82);
const CALL: Color32 = Color32::from_rgb(0x6c, 0xb6, 0xff);
const ENGINE: Color32 = Color32::from_rgb(0x5a, 0xd6, 0xd2);
const ERROR: Color32 = Color32::from_rgb(0xff, 0x62, 0x5c);
const ERROR_BG: Color32 = Color32::from_rgba_premultiplied(0x30, 0x0c, 0x0c, 0x30);
const LINT: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x3c);
const VALUE: Color32 = Color32::from_rgb(0xff, 0xc9, 0x5c);
const SIGNAL: Color32 = Color32::from_rgb(0xc8, 0x8c, 0xff);
const VALUE_BG: Color32 = Color32::from_rgba_premultiplied(0x2c, 0x20, 0x08, 0x2c);
const FIND_BG: Color32 = Color32::from_rgb(0x5a, 0x4a, 0x14);
/// Breakpoints (Visual Studio's red), the stopped line (its yellow arrow and line), a caller's
/// line picked in the call stack, and the values of the stop's locals.
const BREAKPOINT: Color32 = Color32::from_rgb(0xe5, 0x3e, 0x3e);
const STOP: Color32 = Color32::from_rgb(0xff, 0xd8, 0x4c);
const STOP_BG: Color32 = Color32::from_rgba_premultiplied(0x3c, 0x34, 0x0c, 0x3c);
const CALLER_BG: Color32 = Color32::from_rgba_premultiplied(0x10, 0x34, 0x22, 0x34);
const STOP_VALUE: Color32 = Color32::from_rgb(0x9c, 0xdc, 0xfe);
const STOP_STRIP: Color32 = Color32::from_rgb(0x3a, 0x31, 0x0e);
const HEAT: [Color32; 3] = [
    Color32::from_rgb(0x6e, 0x1c, 0x10),
    Color32::from_rgb(0xff, 0x6a, 0x1a),
    Color32::from_rgb(0xff, 0xdc, 0x6c),
];

/// The tab's state (a resource of its own, beside the editor's).
#[derive(Resource, Default)]
pub struct ScriptsTab {
    /// Open files, in tab order, and the one shown.
    pub docs: Vec<Doc>,
    pub current: usize,
    /// The file list's filter, the function list's.
    pub filter: String,
    pub fn_filter: String,
    files: Vec<FileRow>,
    files_next: f64,
    poll_next: f64,
    output: Vec<OutLine>,
    cursor: OutputCursor,
    /// The command bar's text, its history and where Up/Down are in it.
    pub command: String,
    commands: Vec<String>,
    command_at: Option<usize>,
    /// Run the command bar's text (as Enter does).
    pub run_command: bool,
    vocab: Option<Vocab>,
    completion: Option<Completion>,
    /// Open the completion list at the caret next frame (Ctrl+Space).
    pub complete_now: bool,
    /// The find bar's text while it is open, the go-to-line bar's.
    pub find: Option<String>,
    pub goto: Option<String>,
    /// A message over the code for a few seconds (text, until, an error).
    toast: Option<(String, f64, bool)>,
    /// Recording a profile (restarted on each Play).
    pub profiling: bool,
    /// The VS Code strip under the tool bar is open, and what it last reported.
    pub vscode: bool,
    vscode_status: String,
    /// The scripts were running last frame.
    playing: bool,
    /// The new-script name being typed (the New button's field).
    new_name: Option<String>,
    pub debug: DebugState,
    /// The Details panel's script part.
    pub props: PropsPanel,
    /// Luau's type checker and what it found.
    pub types: Types,
    /// The script tests' runs.
    pub tests: TestsPanel,
    /// The state machine beside the code.
    pub machine: MachinePanel,
    /// Screenshot runs: put the pointer over this (0-based line, char column) of the code.
    pub point_at: Option<(u32, u32)>,
    /// Where the pointer was last put for `point_at` (moved once: egui waits for a still
    /// pointer before it shows a tooltip).
    point_sent: Option<Pos2>,
    /// Where some widgets were last drawn, for screenshot runs to point at or click
    /// ("signal method 0", "heard 12").
    pub drawn_at: HashMap<String, Rect>,
    /// The prop handle being dragged in the scene view ([`handles`]).
    pub handle: Option<HandleDrag>,
    /// The Tools menu's tool files, and one picked there to run this frame.
    pub tools: ToolList,
    pub pending_tool: Option<ToolEntry>,
}

/// An open file.
pub struct Doc {
    /// Relative to the scripts folder: `examples/lamp.luau`.
    pub path: String,
    pub text: String,
    /// The text as last read from or written to disk.
    saved: String,
    /// The file's modification time when read.
    stamp: Option<SystemTime>,
    /// Changed on disk while this had unsaved edits.
    conflict: bool,
    marks: FileMarks,
    /// The compile check of `text`, and the text it checked.
    syntax: Option<(u32, String)>,
    checked: String,
    /// Logpoints by the line they show on (1-based).
    logpoints: BTreeMap<u32, Logpoint>,
    /// Breakpoints by line (1-based), each with the condition it stops on, if any.
    pub breakpoints: BTreeMap<u32, Option<String>>,
    /// Put the caret here (a char index) and scroll to it, next frame.
    pub jump: Option<usize>,
    /// The caret last frame (char index).
    caret: usize,
}

impl Doc {
    fn dirty(&self) -> bool {
        self.text != self.saved
    }

    fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// A logpoint: shown beside `shown`, registered on `at` (the line after an assignment, since
/// a logpoint runs before its line does) with a message of `{expressions}`.
#[derive(Clone)]
struct Logpoint {
    at: u32,
    message: String,
}

struct FileRow {
    path: String,
    marks: FileMarks,
}

#[derive(Clone, Copy, PartialEq)]
enum OutKind {
    Print,
    Warn,
    Error,
    Command,
    Result,
    Note,
}

struct OutLine {
    text: String,
    kind: OutKind,
    at: Option<(String, u32)>,
    /// The same line again and again (an error every frame) shows once, counted.
    count: u32,
}

/// What completion knows, built once from the running engine.
pub(crate) struct Vocab {
    words: Vec<Word>,
    /// Engine globals and API namespaces, colored apart.
    engine: HashSet<String>,
    /// API namespaces whose calls are checked against the registry.
    api_tops: HashSet<String>,
    /// Every (scope, name) there is.
    known: HashSet<(String, String)>,
    /// Every engine function's full name.
    api_names: Vec<String>,
}

impl Vocab {
    pub(crate) fn new(world: &World) -> Self {
        let words = editing::vocabulary(world);
        let mut engine: HashSet<String> = [
            "vec3", "quat", "world", "task", "ease", "input", "api", "require", "print", "warn",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let builtin: HashSet<&str> = words
            .iter()
            .filter(|w| w.scope.is_empty() && w.detail != "engine functions")
            .map(|w| w.name.as_str())
            .collect();
        let mut api_tops = HashSet::new();
        let mut api_names = Vec::new();
        for w in &words {
            if w.scope.is_empty() && w.kind == WordKind::Namespace && w.detail == "engine functions"
            {
                engine.insert(w.name.clone());
                if !builtin.contains(w.name.as_str()) {
                    api_tops.insert(w.name.clone());
                }
            }
        }
        for w in &words {
            let top = w.scope.split('.').next().unwrap_or("");
            if w.kind == WordKind::Function && engine.contains(top) && !w.scope.is_empty() {
                api_names.push(format!("{}.{}", w.scope, w.name));
            }
        }
        let known = words
            .iter()
            .map(|w| (w.scope.clone(), w.name.clone()))
            .collect();
        Self {
            words,
            engine,
            api_tops,
            known,
            api_names,
        }
    }
}

/// The open completion list.
struct Completion {
    /// Where the typed prefix starts (char index) and what it is.
    start: usize,
    prefix: String,
    items: Vec<Item>,
    selected: usize,
}

#[derive(Clone)]
struct Item {
    label: String,
    insert: String,
    kind: WordKind,
    /// "task.wait", "Entity:set".
    full: String,
    detail: String,
    doc: String,
}

// ----------------------------------------------------------------------------- the tab

/// Draws the Scripts tab.
pub fn panel(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let mut tab = world.remove_resource::<ScriptsTab>().unwrap_or_default();
    let now = editor::now(world);
    if tab.vocab.is_none() {
        tab.vocab = Some(Vocab::new(world));
    }
    poll(world, editor, &mut tab, now);
    tests_poll(world, editor, &mut tab, now);
    types_poll(world, &mut tab, now);
    if let Some((path, line, col)) = tab.types.goto.take() {
        open(world, &mut tab, &path, Some(line + 1));
        let doc = &mut tab.docs[tab.current];
        doc.jump = Some(char_at(&doc.text, line, col));
    }
    let stop = debug::stopped(world);
    if let Some(stop) = &stop {
        debug_keys(ui, world, stop);
    }

    egui::Panel::left("script files")
        .resizable(true)
        .default_size(220.0)
        .size_range(160.0..=380.0)
        .show(ui, |ui| sidebar(ui, world, editor, &mut tab, now));
    egui::Panel::bottom("script output")
        .resizable(true)
        .default_size(230.0)
        .size_range(80.0..=480.0)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(6, 4)),
        )
        .show(ui, |ui| {
            // Fill the panel, or it shrinks to its lines and keeps that height.
            ui.set_min_height(ui.available_height());
            output(ui, world, &mut tab)
        });
    let machine = tab
        .docs
        .get(tab.current)
        .filter(|d| d.path.ends_with(".luau"))
        .map(|d| d.path.clone())
        .and_then(|path| machine_of(world, &path));
    tab.machine.has = machine.is_some();
    if let Some(machine) = machine.filter(|_| stop.is_none() && !tab.machine.hidden) {
        let selection = editor.selection.clone();
        let paused = editor.mode == Mode::Paused;
        // Leaves the code at least 520 points (its tool bar's width) where it can.
        let wide = (ui.available_width() - 520.0).clamp(300.0, 560.0);
        egui::Panel::right("script states")
            .resizable(true)
            .default_size(wide)
            .size_range(300.0..=1000.0)
            .frame(
                egui::Frame::new()
                    .fill(CODE_BG)
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                states_panel(ui, world, &mut tab, machine, &selection, paused)
            });
    }
    if let Some(stop) = &stop {
        egui::Panel::right("script debugger")
            .resizable(true)
            .default_size(310.0)
            .size_range(220.0..=560.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| debug_panel(ui, world, &mut tab, stop));
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            tool_bar(ui, world, &mut tab, now);
            if let Some(stop) = &stop {
                stop_strip(ui, world, stop);
            }
            if tab.docs.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(theme::dim(
                        "Open a script from the list, or make one with New. Scripts run on an \
                         entity through its Script component, and start when you press Play.",
                    ));
                });
                return;
            }
            tab.current = tab.current.min(tab.docs.len() - 1);
            find_bars(ui, &mut tab);
            let problem = first_problem(&tab.docs[tab.current], tab.vocab.as_ref());
            let status_h = if problem.is_some() { 46.0 } else { 22.0 };
            let code_h = (ui.available_height() - status_h).max(60.0);
            ui.allocate_ui(Vec2::new(ui.available_width(), code_h), |ui| {
                code_view(ui, world, &mut tab, now);
            });
            if let Some((line, text)) = problem {
                error_bar(ui, &mut tab, line, &text);
            }
            status_line(ui, editor, &mut tab);
        });
    if let Some((text, until, error)) = &tab.toast {
        if now < *until {
            toast(ui, text, *error);
        } else {
            tab.toast = None;
        }
    }
    let tool = tab.pending_tool.take();
    world.insert_resource(tab);
    if let Some(t) = tool {
        run_tool(world, editor, ToolCall::File { path: t.file }, &t.title);
    }
}

/// Opens `path` (or shows it if open) and puts the caret on `line` (1-based) if given.
pub fn open(world: &World, tab: &mut ScriptsTab, path: &str, line: Option<u32>) {
    let path = engine_script::normalize(path);
    let i = match tab.docs.iter().position(|d| d.path == path) {
        Some(i) => i,
        None => {
            let full = engine_script::scripts_root(world).join(&path);
            let text = std::fs::read_to_string(&full).unwrap_or_default();
            tab.docs.push(Doc {
                path: path.clone(),
                saved: text.clone(),
                text,
                stamp: modified(&full),
                conflict: false,
                marks: editing::file_marks(world, &path),
                syntax: None,
                checked: String::new(),
                logpoints: BTreeMap::new(),
                breakpoints: BTreeMap::new(),
                jump: None,
                caret: 0,
            });
            tab.docs.len() - 1
        }
    };
    tab.current = i;
    tab.completion = None;
    if let Some(line) = line {
        let doc = &mut tab.docs[i];
        doc.jump = Some(line_start_char(&doc.text, line.saturating_sub(1) as usize));
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Looks at the runtime and the disk a few times a second: marks, output, hot reloads.
fn poll(world: &mut World, editor: &Editor, tab: &mut ScriptsTab, now: f64) {
    let playing = editor.mode != Mode::Edit;
    if playing != tab.playing {
        tab.playing = playing;
        if playing {
            // A fresh runtime: put the logpoints and the recording back.
            for i in 0..tab.docs.len() {
                apply_logpoints(world, &tab.docs[i]);
            }
            if tab.profiling {
                let _ = call_api(world, "script.profile", json!({"seconds": 0}));
            }
            push(tab, OutKind::Note, "Play: scripts start.".into(), None);
        } else {
            tab.cursor = OutputCursor::default();
            push(
                tab,
                OutKind::Note,
                "Stop: scripts stopped; the next Play starts them afresh.".into(),
                None,
            );
        }
    }
    if now < tab.poll_next {
        return;
    }
    tab.poll_next = now + POLL_SECS;
    if let Some(rt) = world.get_resource::<ScriptRuntime>() {
        let mut cursor = std::mem::take(&mut tab.cursor);
        let lines = rt.output_since(&mut cursor);
        tab.cursor = cursor;
        for l in lines {
            let kind = if l.error {
                OutKind::Error
            } else if l.text.contains("warning: ") {
                OutKind::Warn
            } else {
                OutKind::Print
            };
            push(tab, kind, l.text, l.at);
        }
    }
    let root = engine_script::scripts_root(world);
    let mut toasts = Vec::new();
    for doc in &mut tab.docs {
        let marks = editing::file_marks(world, &doc.path);
        if marks.version > doc.marks.version && doc.marks.version > 0 && marks.error.is_none() {
            toasts.push((
                format!(
                    "Hot reloaded {} (version {}): {} running script{} kept {} state",
                    doc.name(),
                    marks.version,
                    marks.instances,
                    if marks.instances == 1 { "" } else { "s" },
                    if marks.instances == 1 { "its" } else { "their" },
                ),
                false,
            ));
        }
        if let Some(e) = &marks.error
            && doc.marks.error.as_ref() != Some(e)
        {
            toasts.push((
                format!(
                    "{} didn't load{}: {} (the version before keeps running)",
                    doc.name(),
                    e.line.map(|l| format!(" (line {l})")).unwrap_or_default(),
                    e.message
                ),
                true,
            ));
        }
        doc.marks = marks;
        // Changed on disk (another editor, the AI bridge): take it unless edited here.
        let stamp = modified(&root.join(&doc.path));
        if stamp != doc.stamp {
            doc.stamp = stamp;
            if let Ok(text) = std::fs::read_to_string(root.join(&doc.path))
                && text != doc.saved
            {
                if doc.dirty() {
                    doc.conflict = true;
                } else {
                    doc.text = text.clone();
                    doc.saved = text;
                }
            }
        }
    }
    for (text, error) in toasts {
        tab.toast = Some((text, now + 4.0, error));
    }
    if now >= tab.files_next {
        tab.files_next = now + FILES_SECS;
        let mut paths = Vec::new();
        list_files(&root, &root, &mut paths);
        paths.sort();
        tab.files = paths
            .into_iter()
            .map(|path| FileRow {
                marks: editing::file_marks(world, &path),
                path,
            })
            .collect();
    }
}

/// Every `.luau`/`.lua` file under `dir`, and every conversation (`.yarn`) and quest
/// (`.quest`), relative to `root` (the generated type definitions left out).
fn list_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            list_files(root, &path, out);
        } else if path
            .extension()
            .is_some_and(|e| e == "luau" || e == "lua" || e == "yarn" || e == "quest")
            && !path.to_string_lossy().ends_with(".d.luau")
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn push(tab: &mut ScriptsTab, kind: OutKind, text: String, at: Option<(String, u32)>) {
    if let Some(last) = tab.output.last_mut()
        && last.text == text
        && last.kind == kind
        && kind != OutKind::Command
    {
        last.count += 1;
        return;
    }
    tab.output.push(OutLine {
        text,
        kind,
        at,
        count: 1,
    });
    if tab.output.len() > KEEP_OUTPUT {
        let extra = tab.output.len() - KEEP_OUTPUT;
        tab.output.drain(..extra);
    }
}

fn apply_logpoints(world: &mut World, doc: &Doc) {
    let _ = call_api(
        world,
        "script.logpoint",
        json!({"path": doc.path, "clear": true}),
    );
    for lp in doc.logpoints.values() {
        let _ = call_api(
            world,
            "script.logpoint",
            json!({"path": doc.path, "line": lp.at, "message": lp.message}),
        );
    }
}

fn save(world: &mut World, tab: &mut ScriptsTab, now: f64) {
    let Some(doc) = tab.docs.get_mut(tab.current) else {
        return;
    };
    match call_api(
        world,
        "script.write",
        json!({"path": doc.path, "source": doc.text}),
    ) {
        Ok(_) => {
            doc.saved = doc.text.clone();
            doc.conflict = false;
            doc.stamp = modified(&engine_script::scripts_root(world).join(&doc.path));
            let what = if tab.playing && doc.marks.loaded {
                "saved; the running game reloads it"
            } else {
                "saved"
            };
            tab.toast = Some((format!("{} {what}", doc.name()), now + 2.5, false));
        }
        Err(e) => tab.toast = Some((format!("Can't save: {e}"), now + 5.0, true)),
    }
}

// ----------------------------------------------------------------------------- sidebar

fn sidebar(
    ui: &mut egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    tab: &mut ScriptsTab,
    now: f64,
) {
    // The selection's script, or attaching the open file to it.
    if let Some(&e) = editor.selection.last() {
        let name = world
            .get::<Name>(e)
            .map(|n| n.as_str().to_string())
            .unwrap_or_else(|| format!("{e}"));
        match world.get::<Script>(e).map(|s| s.path.clone()) {
            Some(path) => {
                if ui
                    .button(format!("📜 {name}'s script"))
                    .on_hover_text(format!("Open {path}"))
                    .clicked()
                {
                    open(world, tab, &path, None);
                }
            }
            None => {
                if let Some(doc) = tab.docs.get(tab.current)
                    && ui
                        .button(format!("➕ Run {} on {name}", doc.name()))
                        .on_hover_text("Add a Script component with this file to the selection")
                        .clicked()
                {
                    let script = Script::new(doc.path.clone());
                    editor::apply(
                        world,
                        editor,
                        crate::undo::Command::Component {
                            entity: e,
                            name: "Script".into(),
                            before: None,
                            after: serde_json::to_value(script).ok(),
                        },
                    );
                    editor.history.interaction += 1;
                }
            }
        }
        ui.add_space(2.0);
    }
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("SCRIPTS")
                .small()
                .strong()
                .color(theme::TEXT_DIM),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("New").clicked() {
                tab.new_name = Some("examples/new_script.luau".into());
            }
        });
    });
    if let Some(name) = &mut tab.new_name {
        let mut create = false;
        ui.horizontal(|ui| {
            let r =
                ui.add(egui::TextEdit::singleline(name).desired_width(ui.available_width() - 52.0));
            create = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            create |= ui.small_button("Create").clicked();
        });
        if create {
            let path = name.clone();
            let class = class_name(&path);
            let source = format!(
                "--!strict\nlocal {class} = {{}}\n{class}.props = {{}} -- defaults; the Script component's props override them\n\n\
                 function {class}:start()\n\tprint(`{{self.entity.name}} starts`)\nend\n\n\
                 function {class}:update(dt: number)\nend\n\nreturn {class}\n"
            );
            match call_api(
                world,
                "script.write",
                json!({"path": path, "source": source}),
            ) {
                Ok(_) => {
                    tab.new_name = None;
                    tab.files_next = 0.0;
                    open(world, tab, &path, Some(5));
                }
                Err(e) => tab.toast = Some((format!("Can't make it: {e}"), now + 4.0, true)),
            }
        }
    }
    ui.add(
        egui::TextEdit::singleline(&mut tab.filter)
            .hint_text("🔍 Filter")
            .desired_width(f32::INFINITY),
    );
    let half = (ui.available_height() * 0.55).max(120.0);
    let mut open_path = None;
    egui::ScrollArea::vertical()
        .id_salt("script file list")
        .max_height(half)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let filter = tab.filter.to_lowercase();
            let mut folders: BTreeMap<&str, Vec<&FileRow>> = BTreeMap::new();
            for f in &tab.files {
                if !filter.is_empty() && !f.path.to_lowercase().contains(&filter) {
                    continue;
                }
                let dir = f.path.rsplit_once('/').map_or("", |(d, _)| d);
                folders.entry(dir).or_default().push(f);
            }
            let current = tab.docs.get(tab.current).map(|d| d.path.as_str());
            for (dir, rows) in folders {
                let row_ui = |ui: &mut egui::Ui| {
                    for f in rows {
                        let errors = tab.types.reports.get(&f.path).map_or(0, |r| r.errors());
                        let tests = tab.tests.counts(&f.path);
                        if file_row(ui, f, current == Some(f.path.as_str()), errors, tests) {
                            open_path = Some(f.path.clone());
                        }
                    }
                };
                if dir.is_empty() {
                    row_ui(ui);
                } else {
                    egui::CollapsingHeader::new(format!("📁 {dir}"))
                        .default_open(true)
                        .show(ui, row_ui);
                }
            }
        });
    if let Some(path) = open_path {
        open(world, tab, &path, None);
    }
    ui.separator();
    ui.label(
        RichText::new("FUNCTIONS")
            .small()
            .strong()
            .color(theme::TEXT_DIM),
    );
    ui.add(
        egui::TextEdit::singleline(&mut tab.fn_filter)
            .hint_text("🔍 Filter functions")
            .desired_width(f32::INFINITY),
    );
    let Some(doc) = tab.docs.get_mut(tab.current) else {
        return;
    };
    let filter = tab.fn_filter.to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("script functions")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let yarn = doc.path.ends_with(".yarn");
            let rows = if yarn {
                yarn_nodes(&doc.text)
            } else {
                functions(&doc.text)
            };
            for f in rows {
                if !filter.is_empty() && !f.label.to_lowercase().contains(&filter) {
                    continue;
                }
                let color = if f.hook { ENGINE } else { CALL };
                let text = RichText::new(&f.label).monospace().color(color);
                let r = ui
                    .add(egui::Button::selectable(false, text))
                    .on_hover_text(if yarn {
                        "A node (the Story tab draws them as a map)"
                    } else if f.hook {
                        "A hook: the engine calls it"
                    } else {
                        "Your function"
                    });
                if r.clicked() {
                    doc.jump = Some(line_start_char(&doc.text, f.line));
                }
            }
        });
}

/// `examples/new_script.luau` → `NewScript`.
fn class_name(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".luau")
        .trim_end_matches(".lua");
    let mut out = String::new();
    for part in stem.split(|c: char| !c.is_alphanumeric()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, "Script");
    }
    out
}

/// One file in the list: a dot for its state, its name, how many scripts run it. True when
/// clicked.
fn file_row(
    ui: &mut egui::Ui,
    f: &FileRow,
    current: bool,
    type_errors: usize,
    tests: Option<(usize, usize)>,
) -> bool {
    let m = &f.marks;
    let failed = m.error.is_some() || m.fault.is_some();
    let (dot, state) = if failed {
        (ERROR, "has an error")
    } else if m.instances > 0 {
        (theme::PLAY, "running")
    } else if m.loaded {
        (ENGINE, "loaded (a module)")
    } else {
        (LINE_NO, "not running")
    };
    let name = f.path.rsplit('/').next().unwrap_or(&f.path);
    let mut text = egui::text::LayoutJob::default();
    let body = FontId::proportional(13.0);
    // Room for the state dot, painted after (a circle, not a font glyph).
    text.append("     ", 0.0, TextFormat::simple(body.clone(), dot));
    text.append(name, 0.0, TextFormat::simple(body.clone(), theme::TEXT));
    if m.instances > 0 {
        text.append(
            &format!("  ×{}", m.instances),
            0.0,
            TextFormat::simple(FontId::proportional(11.0), theme::TEXT_DIM),
        );
    }
    if type_errors > 0 {
        text.append(
            &format!("  ✖{type_errors}"),
            0.0,
            TextFormat::simple(FontId::proportional(11.0), ERROR),
        );
    }
    // A test file's last run.
    if let Some((passed, failed)) = tests {
        let (label, color) = if failed > 0 {
            (format!("  ✖ {failed} failing"), ERROR)
        } else {
            (format!("  ✔ {passed}"), theme::PLAY)
        };
        text.append(
            &label,
            0.0,
            TextFormat::simple(FontId::proportional(11.0), color),
        );
    }
    let r = ui
        .add(egui::Button::selectable(current, text))
        .on_hover_text(format!("{}: {state}", f.path));
    let at = Pos2::new(
        r.rect.left() + ui.spacing().button_padding.x + 5.0,
        r.rect.center().y,
    );
    ui.painter().circle_filled(at, 3.5, dot);
    r.clicked()
}

struct Function {
    /// 0-based.
    line: usize,
    label: String,
    hook: bool,
}

/// A conversation's nodes: `Start`, `Start (when: once)`; the start node as a hook.
fn yarn_nodes(text: &str) -> Vec<Function> {
    let mut out: Vec<Function> = Vec::new();
    let mut header = true;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t == "---" {
            header = false;
        } else if t == "===" {
            header = true;
        } else if header && let Some(title) = t.strip_prefix("title:") {
            let title = title.trim();
            out.push(Function {
                line: i,
                label: title.to_string(),
                hook: title == "Start",
            });
        } else if header
            && let Some(when) = t.strip_prefix("when:")
            && let Some(last) = out.last_mut()
        {
            last.label = format!("{} (when: {})", last.label, when.trim());
        }
    }
    out
}

/// The functions a file defines: `Lamp:update`, `wave.bob`, `local helper`.
fn functions(text: &str) -> Vec<Function> {
    let hooks: HashSet<&str> = [
        "start",
        "update",
        "fixed_update",
        "parallel_update",
        "on_interact",
        "on_contact",
        "on_message",
        "on_props",
        "on_reload",
        "on_destroy",
        "on_world_shift",
        "construct",
        "draw_gizmos",
        "draw_gizmos_selected",
    ]
    .into();
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        // A test file's groups and tests, indented as they nest.
        let test = [
            "describe(",
            "describe.skip(",
            "describe.only(",
            "it(",
            "it.skip(",
            "it.only(",
        ]
        .into_iter()
        .find(|p| t.starts_with(p));
        if let Some(p) = test {
            let rest = &t[p.len()..];
            let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                continue;
            };
            let name = rest[1..].split(quote).next().unwrap_or("");
            let depth = line.len() - t.len();
            out.push(Function {
                line: i,
                label: format!("{}{} {name}", "  ".repeat(depth), &p[..p.len() - 1]),
                hook: false,
            });
            continue;
        }
        let (rest, local) = if let Some(r) = t.strip_prefix("local function ") {
            (r, true)
        } else if let Some(r) = t.strip_prefix("function ") {
            (r, false)
        } else {
            continue;
        };
        let Some((name, args)) = rest.split_once('(') else {
            continue;
        };
        let name = name.trim();
        let method = name.rsplit([':', '.']).next().unwrap_or(name);
        let args = args.split(')').next().unwrap_or("");
        let args: Vec<&str> = args
            .split(',')
            .map(|a| a.split(':').next().unwrap_or("").trim())
            .filter(|a| !a.is_empty())
            .collect();
        out.push(Function {
            line: i,
            label: format!(
                "{}{name}({})",
                if local { "local " } else { "" },
                args.join(", ")
            ),
            hook: name.contains(':') && hooks.contains(method),
        });
    }
    out
}

// ----------------------------------------------------------------------------- tool bar

fn tool_bar(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab, now: f64) {
    egui::Frame::new()
        .fill(theme::BG)
        .inner_margin(egui::Margin::symmetric(6, 3))
        .show(ui, |ui| {
            // The buttons take about 480 points: in a narrow code view (the States panel open
            // beside it) they get a row of their own instead of covering the file names.
            let right = egui::Layout::right_to_left(egui::Align::Center);
            if ui.available_width() < 780.0 {
                ui.horizontal_wrapped(|ui| doc_tabs(ui, world, tab));
                // Their own row, laid out in a rect of its own: buttons that don't fit are
                // cut off at its left end instead of pushing the code view out sideways (a
                // right-to-left row that overflows widens its parent to the left).
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), ui.spacing().interact_size.y + 4.0),
                    egui::Sense::hover(),
                );
                let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(right));
                buttons.set_clip_rect(row.intersect(ui.clip_rect()));
                tool_buttons(&mut buttons, world, tab, now);
            } else {
                ui.horizontal(|ui| {
                    doc_tabs(ui, world, tab);
                    ui.with_layout(right, |ui| tool_buttons(ui, world, tab, now));
                });
            }
        });
    if tab.vscode {
        egui::Frame::new()
            .fill(theme::WIDGET)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        "In VS Code: the Luau Language Server extension for completion and \
                         checks, and the engine's debugger (crates/script/vscode) for \
                         breakpoints.",
                    );
                    if ui
                        .button("Write types")
                        .on_hover_text("script.types: engine.d.luau for luau-lsp")
                        .clicked()
                    {
                        tab.vscode_status = match call_api(world, "script.types", json!({})) {
                            Ok(v) => {
                                format!("Wrote {}", v["file"].as_str().unwrap_or("engine.d.luau"))
                            }
                            Err(e) => e,
                        };
                    }
                    if ui
                        .button("Start debugger")
                        .on_hover_text(
                            "script.debug: listen on localhost:4711 for VS Code to attach",
                        )
                        .clicked()
                    {
                        tab.vscode_status = match call_api(
                            world,
                            "script.debug",
                            json!({"port": 4711}),
                        ) {
                            Ok(v) => format!(
                                "Listening on localhost:{}; attach with \"Attach to the engine\"",
                                v["port"].as_u64().unwrap_or(4711)
                            ),
                            Err(e) => e,
                        };
                    }
                    if !tab.vscode_status.is_empty() {
                        ui.label(theme::dim(&tab.vscode_status));
                    }
                });
            });
    }
    if let Some(doc) = tab.docs.get_mut(tab.current)
        && doc.conflict
    {
        egui::Frame::new()
            .fill(Color32::from_rgb(0x3a, 0x2c, 0x10))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("The file changed on disk while you edited it here.");
                    if ui.button("Take the file's").clicked() {
                        let full = engine_script::scripts_root(world).join(&doc.path);
                        if let Ok(text) = std::fs::read_to_string(full) {
                            doc.text = text.clone();
                            doc.saved = text;
                        }
                        doc.conflict = false;
                    }
                    if ui.button("Keep mine").clicked() {
                        doc.conflict = false;
                    }
                });
            });
    }
}

/// The open files, one button each (middle click closes).
fn doc_tabs(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab) {
    let mut close = None;
    for (i, doc) in tab.docs.iter().enumerate() {
        let current = i == tab.current;
        let label = format!("{}{}", doc.name(), if doc.dirty() { " •" } else { "" });
        let mut text = RichText::new(label);
        if doc.marks.error.is_some() || doc.marks.fault.is_some() || doc.syntax.is_some() {
            text = text.color(ERROR);
        } else if current {
            text = text.color(Color32::WHITE);
        }
        let r = ui
            .add(egui::Button::selectable(current, text))
            .on_hover_text(format!("{}  (middle click closes)", doc.path));
        if r.clicked() {
            tab.current = i;
            tab.completion = None;
        }
        if r.middle_clicked() {
            close = Some(i);
        }
    }
    if let Some(i) = close {
        let doc = tab.docs.remove(i);
        if !doc.breakpoints.is_empty() {
            debug::set_breakpoints(world, &doc.path, &[]);
        }
        if tab.current >= i && tab.current > 0 {
            tab.current -= 1;
        }
    }
}

/// The tool bar's buttons, right to left: Tools, States, VS Code, Stop on errors, Break,
/// Profile, Go to, Find, Revert, Save.
fn tool_buttons(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab, now: f64) {
    tools_menu(ui, world, tab, now);
    if tab.machine.has
        && ui
            .selectable_label(!tab.machine.hidden, "States")
            .on_hover_text(
                "The script's state machine (its states table) beside the code, \
                 live while playing",
            )
            .clicked()
    {
        tab.machine.hidden = !tab.machine.hidden;
    }
    if ui
        .selectable_label(tab.vscode, "VS Code")
        .on_hover_text("Debug these files in VS Code: breakpoints, stepping, watches")
        .clicked()
    {
        tab.vscode = !tab.vscode;
    }
    if ui
        .selectable_label(tab.debug.break_errors, "Stop on errors")
        .on_hover_text(
            "Stop where an error nothing catches is raised, with the call stack \
             and its values, instead of only reporting it",
        )
        .clicked()
    {
        tab.debug.break_errors = !tab.debug.break_errors;
        tab.debug.apply = true;
    }
    let can_break = tab.playing && debug::stopped(world).is_none();
    if ui
        .add_enabled(can_break, egui::Button::new("⏸ Break"))
        .on_hover_text(
            "Stop the scripts at the next line they run; the world's time holds \
             with them",
        )
        .clicked()
    {
        debug::pause(world);
    }
    let profile = ui
        .selectable_label(tab.profiling, "🔥 Profile")
        .on_hover_text(
            "Record where scripts spend their time while playing; each line's \
             share shows beside it",
        );
    if profile.clicked() {
        tab.profiling = !tab.profiling;
        let args = if tab.profiling {
            json!({"seconds": 0})
        } else {
            json!({"stop": true})
        };
        let _ = call_api(world, "script.profile", args);
    }
    if ui
        .button("Go to")
        .on_hover_text("Go to line (Ctrl+G)")
        .clicked()
    {
        tab.goto = Some(String::new());
    }
    if ui.button("🔍").on_hover_text("Find (Ctrl+F)").clicked() {
        tab.find = Some(tab.find.take().unwrap_or_default());
    }
    let dirty = tab.docs.get(tab.current).is_some_and(Doc::dirty);
    if ui
        .add_enabled(dirty, egui::Button::new("Revert"))
        .on_hover_text("Back to the file on disk")
        .clicked()
        && let Some(doc) = tab.docs.get_mut(tab.current)
    {
        doc.text = doc.saved.clone();
        doc.conflict = false;
    }
    if ui
        .add_enabled(dirty, egui::Button::new("💾 Save"))
        .on_hover_text("Save (Ctrl+S); a running game hot reloads it")
        .clicked()
    {
        save(world, tab, now);
    }
}

fn find_bars(ui: &mut egui::Ui, tab: &mut ScriptsTab) {
    let ctrl = |k: Key| ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
    if ctrl(Key::F) {
        tab.find = Some(tab.find.take().unwrap_or_default());
    }
    if ctrl(Key::G) {
        tab.goto = Some(String::new());
    }
    let Some(doc) = tab.docs.get_mut(tab.current) else {
        return;
    };
    if let Some(find) = &mut tab.find {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label("Find");
            let r = ui.add(egui::TextEdit::singleline(find).desired_width(220.0));
            let matches = find_all(&doc.text, find);
            ui.label(theme::dim(if find.is_empty() {
                String::new()
            } else {
                format!("{} found", matches.len())
            }));
            let next = (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                || ui.small_button("Next").clicked();
            if next && !matches.is_empty() {
                let caret_byte = char_to_byte(&doc.text, doc.caret);
                let m = matches
                    .iter()
                    .find(|(a, _)| *a > caret_byte)
                    .unwrap_or(&matches[0]);
                doc.jump = Some(doc.text[..m.0].chars().count());
            }
            close = ui.small_button("✖").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
        });
        if close {
            tab.find = None;
        }
    }
    if let Some(goto) = &mut tab.goto {
        let mut done = false;
        ui.horizontal(|ui| {
            ui.label("Go to line");
            let r = ui.add(egui::TextEdit::singleline(goto).desired_width(70.0));
            if !r.has_focus() && goto.is_empty() {
                r.request_focus();
            }
            if r.lost_focus() {
                if let Ok(n) = goto.trim().parse::<usize>() {
                    doc.jump = Some(line_start_char(&doc.text, n.saturating_sub(1)));
                }
                done = true;
            }
        });
        if done {
            tab.goto = None;
        }
    }
}

// ----------------------------------------------------------------------------- the code

fn code_view(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab, now: f64) {
    let vocab = tab.vocab.take().expect("built before drawing");
    let i = tab.current;
    let id = egui::Id::new(("script code", tab.docs[i].path.as_str()));
    let heard = heard_marks(world, &tab.docs[i].path);
    let font = FontId::monospace(13.0);
    let row_h = ui.fonts_mut(|f| f.row_height(&font));

    // Keys the completion list and the editor take before the text field sees them.
    let focused = ui.memory(|m| m.has_focus(id));
    if focused && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
        save(world, tab, now);
    }
    if focused && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Space)) {
        tab.complete_now = true;
    }
    if focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F9)) {
        let doc = &mut tab.docs[i];
        let line = line_of(&doc.text, doc.caret) as u32 + 1;
        toggle_breakpoint(doc, &mut tab.debug, line);
    }
    // F12 (or Ctrl+click, below): where the name at the caret is declared.
    let mut ask_definition = focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12));
    let mut accept = None;
    let mut close_list = false;
    if focused && let Some(c) = &mut tab.completion {
        let (up, down, enter, close) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Tab)
                    || i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if up {
            c.selected = c.selected.checked_sub(1).unwrap_or(c.items.len() - 1);
        }
        if down {
            c.selected = (c.selected + 1) % c.items.len();
        }
        if enter {
            accept = Some(c.selected);
        }
        close_list = close;
    }
    if close_list {
        tab.completion = None;
    }
    if let Some(n) = accept
        && let Some(c) = tab.completion.take()
    {
        let doc = &mut tab.docs[i];
        let item = &c.items[n];
        let a = char_to_byte(&doc.text, c.start);
        let b = char_to_byte(&doc.text, doc.caret);
        doc.text.replace_range(a..b, &item.insert);
        doc.jump = Some(c.start + item.insert.chars().count());
    }

    let playing = tab.playing;
    let point_at = tab.point_at;
    let doc = &mut tab.docs[i];
    let dbg = &mut tab.debug;
    let types = &mut tab.types;
    if doc.checked != doc.text {
        doc.syntax = check_text(&doc.path, &doc.text);
        doc.checked = doc.text.clone();
    }
    let mut jump_line = None;
    if let Some(at) = doc.jump.take() {
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
        state.store(ui.ctx(), id);
        ui.memory_mut(|m| m.request_focus(id));
        jump_line = Some(line_of(&doc.text, at));
    }

    let find = tab.find.clone().filter(|f| !f.is_empty());
    // The stop, where it is in this file (the frame picked in the call stack if it's here).
    let stop = debug::stop_at(world, &doc.path, &doc.text, Some(dbg.frame));
    // Breakpoints the running file has no code for yet (drawn hollow, as unverified).
    let unbound: HashSet<u32> = if playing {
        debug::breakpoints(world, &doc.path)
            .into_iter()
            .filter(|b| b.at.is_none())
            .map(|b| b.line)
            .collect()
    } else {
        HashSet::new()
    };
    // A test file's describe and it lines, with how they did in the last run.
    let test_marks: Vec<(TestLine, Option<String>)> =
        if engine_script::testing::is_test_file(&doc.path) {
            test_lines(&doc.text)
                .into_iter()
                .map(|t| {
                    let status = line_status(&tab.tests, &doc.path, &t);
                    (t, status)
                })
                .collect()
        } else {
            Vec::new()
        };
    let test_notes = test_notes(&tab.tests, &doc.path);
    let mut run_test = None;
    let luau = is_luau(&doc.path);
    let yarn = doc.path.ends_with(".yarn");
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
        let job = if yarn {
            crate::story::highlight_yarn(buf.as_str(), &font, find.as_deref())
        } else {
            highlight(buf.as_str(), &font, &vocab, find.as_deref())
        };
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let mut output = None;
    let mut scroll = egui::ScrollArea::both()
        .id_salt(("script scroll", doc.path.as_str()))
        .auto_shrink([false, false]);
    if jump_line.is_some() {
        // A jump shows its line from the start.
        scroll = scroll.horizontal_scroll_offset(0.0);
    }
    scroll.show(ui, |ui| {
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let rows = ((ui.available_height() / row_h) as usize).max(4);
        let out = egui::TextEdit::multiline(&mut doc.text)
            .id(id)
            .code_editor()
            .lock_focus(true)
            .desired_width(f32::INFINITY)
            .desired_rows(rows)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: (GUTTER + 8.0) as i8,
                right: 8,
                top: 4,
                bottom: 4,
            }))
            .layouter(&mut layouter)
            .show(ui);
        let caret = out
            .cursor_range
            .map(|r| r.primary.index.0)
            .unwrap_or(doc.caret);
        if let Some((l, c)) = point_at {
            let at = out
                .galley
                .pos_from_cursor(CCursor::new(char_at(&doc.text, l, c)));
            let p = out.galley_pos + at.center().to_vec2() + Vec2::new(3.0, 0.0);
            if tab.point_sent != Some(p) {
                tab.point_sent = Some(p);
                world
                    .resource_mut::<crate::egui_bridge::EguiInput>()
                    .injected
                    .push(egui::Event::PointerMoved(p));
            }
        }
        let lines = line_rects(&out.galley, out.galley_pos);
        let current_line = line_of(&doc.text, caret);
        paint_backdrop(
            ui,
            backdrop,
            &out.response.rect,
            &lines,
            current_line,
            doc,
            stop.as_ref(),
        );
        paint_gutter(
            ui,
            &out.response.rect,
            &lines,
            current_line,
            doc,
            &font,
            row_h,
            stop.as_ref(),
            &unbound,
        );
        paint_heard(
            ui,
            &out.response.rect,
            &lines,
            &heard,
            row_h,
            &mut tab.drawn_at,
        );
        paint_test_marks(ui, &out.response.rect, &lines, &test_marks, row_h);
        for (t, _) in &test_marks {
            if let Some(r) = lines.get(t.line as usize - 1) {
                let key = format!("test {}", t.line);
                tab.drawn_at.insert(key, r.with_max_x(r.left()));
            }
        }
        let lints = if luau {
            lints(&doc.text, &vocab)
        } else {
            Vec::new()
        };
        let shown = shown_problems(doc, types, &lints);
        paint_notes(
            ui,
            &lines,
            doc,
            &lints,
            &shown,
            &test_notes,
            &font,
            stop.as_ref(),
        );
        paint_type_marks(ui, &out.galley, out.galley_pos, &doc.text, &shown);
        // Stopped: a name's value under the pointer, as Visual Studio's data tips.
        if let Some(st) = &stop
            && let Some(pos) = out.response.hover_pos()
            && pos.x > out.response.rect.left() + GUTTER
        {
            let at = out.galley.cursor_from_pos(pos - out.galley_pos).index.0;
            if let Some(expr) = expression_at(&doc.text, at)
                && let Ok(v) = dbg.answer(world, st.id, st.frame, &expr).clone()
            {
                let tip = debug::Variable { name: expr, ..v };
                let _ = out.response.response.clone().on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(520.0);
                    ui.label(variable_text(ui, &tip, f32::INFINITY).0);
                });
            }
        } else if stop.is_none()
            && let Some(pos) = out.response.hover_pos()
            && pos.x > out.response.rect.left() + GUTTER
        {
            // A name's type and docs, and the problems there, from the checker.
            let at = out.galley.cursor_from_pos(pos - out.galley_pos).index.0;
            let (line, col) = line_col(&doc.text, at);
            let here: Vec<Problem> = shown
                .iter()
                .copied()
                .filter(|p| {
                    p.span.line == line
                        && p.span.col <= col
                        && (col < p.span.end_col.max(p.span.col + 1) || p.span.end_line > line)
                })
                .cloned()
                .collect();
            let word = word_cols(&doc.text, line, col).filter(|_| luau);
            if let Some((a, _)) = word {
                let key = (doc.path.clone(), line, a);
                if types.hover_asked.as_ref() != Some(&key) {
                    types.hover_asked = Some(key);
                    types.hover = None;
                    types.hover_ticket =
                        types.ask(&doc.path, Some(&doc.text), Ask::Hover { line, col });
                }
            }
            let hover = types
                .hover
                .as_ref()
                .filter(|(p, h)| {
                    *p == doc.path
                        && h.span.line == line
                        && word.is_some_and(|(a, _)| h.span.col == a)
                })
                .map(|(_, h)| h);
            if hover.is_some() || !here.is_empty() {
                let _ = out.response.response.clone().on_hover_ui_at_pointer(|ui| {
                    type_tip(ui, hover, &here.iter().collect::<Vec<_>>())
                });
            }
        }
        if let Some(line) = jump_line
            && let Some(r) = lines.get(line)
        {
            // The line's height at the code's left edge: a long line must not scroll the
            // view sideways to its middle.
            let left = out.response.rect.left();
            let at = Rect::from_x_y_ranges(left..=left + GUTTER, r.y_range());
            ui.scroll_to_rect(
                at.expand2(Vec2::new(0.0, row_h * 3.0)),
                Some(egui::Align::Center),
            );
        }
        // Gutter clicks: a breakpoint on that line, or off again; Shift+click shows the
        // line's values live instead (a logpoint); right-click for a condition.
        {
            let gutter = Rect::from_min_max(
                out.response.rect.min,
                Pos2::new(
                    out.response.rect.left() + GUTTER,
                    out.response.rect.bottom(),
                ),
            );
            let click = ui.interact(gutter, id.with("gutter"), egui::Sense::click());
            let line_at = |pos: Pos2| {
                lines
                    .iter()
                    .position(|r| r.top() <= pos.y && pos.y < r.bottom())
            };
            let test_at = |pos: Option<Pos2>| {
                let line = pos.and_then(line_at)? as u32 + 1;
                test_marks.iter().find(|(t, _)| t.line == line)
            };
            let click = match heard_tip(&heard, &tab.drawn_at, click.hover_pos()) {
                _ if test_at(click.hover_pos()).is_some() => {
                    let (t, status) = test_at(click.hover_pos()).expect("just found");
                    let what = if t.describe {
                        "these tests"
                    } else {
                        "this test"
                    };
                    click.on_hover_text(match status.as_deref() {
                        Some("passed") => format!("Passed. Click: run {what} again"),
                        Some("failed") => format!("Failed. Click: run {what} again"),
                        _ => format!("Click: run {what} in the game"),
                    })
                }
                Some(from) => click.on_hover_ui(|ui| {
                    ui.label(RichText::new("Called by signals").strong());
                    for f in from {
                        ui.label(RichText::new(f).monospace());
                    }
                }),
                None => click.on_hover_text(
                    "Click: a breakpoint (the game waits there). Shift+click: the line's \
                         values, live. Right-click: a breakpoint with a condition.",
                ),
            };
            if let Some(line) = click.interact_pointer_pos().and_then(line_at) {
                if click.clicked() {
                    if let Some((t, _)) = test_at(click.interact_pointer_pos()) {
                        run_test = Some(t.line);
                    } else if ui.input(|i| i.modifiers.shift) {
                        toggle_logpoint(world, doc, line);
                    } else {
                        toggle_breakpoint(doc, dbg, line as u32 + 1);
                    }
                }
                if click.secondary_clicked() {
                    dbg.menu_line = line as u32 + 1;
                    dbg.condition = doc
                        .breakpoints
                        .get(&dbg.menu_line)
                        .cloned()
                        .flatten()
                        .unwrap_or_default();
                }
            }
            click.context_menu(|ui| gutter_menu(ui, world, doc, dbg));
        }
        if out.response.clicked() && ui.input(|i| i.modifiers.command) {
            ask_definition = true;
        }
        output = Some((
            out.response.changed(),
            caret,
            out.galley_pos,
            out.galley.clone(),
        ));
    });
    if let Some(line) = run_test {
        tab.tests.run(json!({"file": doc.path, "line": line}));
    }
    let Some((changed, caret, galley_pos, galley)) = output else {
        tab.vocab = Some(vocab);
        return;
    };
    let moved = caret != doc.caret;
    doc.caret = caret;

    // Completion: opened by typing a word, `.`, `:` or a component's quote; Ctrl+Space. After
    // `.`/`:` on a value completion's word list doesn't know (`self.props.`, `target:`), the
    // checker's members, typed.
    let typed = changed && moved && luau;
    if typed || (tab.complete_now && luau) {
        let explicit = std::mem::take(&mut tab.complete_now);
        tab.completion = complete(&doc.text, caret, &vocab, explicit);
        if let Some(start) = typed_member_at(&doc.text, caret, &vocab) {
            match &tab.types.typed {
                Some((p, s, list)) if *p == doc.path && *s == start => {
                    let prefix: String = doc.text.chars().skip(start).take(caret - start).collect();
                    let items = typed_items(list, &receiver_text(&doc.text, start), &prefix);
                    tab.completion = (!items.is_empty()).then_some(Completion {
                        start,
                        prefix,
                        items,
                        selected: 0,
                    });
                }
                _ => {
                    let (line, col) = line_col(&doc.text, caret);
                    tab.types.complete_for = Some((doc.path.clone(), start));
                    tab.types.complete_ticket =
                        tab.types
                            .ask(&doc.path, Some(&doc.text), Ask::Complete { line, col });
                }
            }
        }
    } else if moved {
        tab.completion = None;
    }
    if std::mem::take(&mut tab.types.typed_fresh)
        && let Some((p, start, list)) = &tab.types.typed
        && *p == doc.path
        && typed_member_at(&doc.text, caret, &vocab) == Some(*start)
    {
        let prefix: String = doc.text.chars().skip(*start).take(caret - start).collect();
        let items = typed_items(list, &receiver_text(&doc.text, *start), &prefix);
        if !items.is_empty() {
            tab.completion = Some(Completion {
                start: *start,
                prefix,
                items,
                selected: 0,
            });
        }
    }
    // The call the caret is in: its parameters over the line.
    if luau && (changed || moved) {
        if in_call(&doc.text, caret) {
            let (line, col) = line_col(&doc.text, caret);
            let key = (doc.path.clone(), line, col);
            if tab.types.signature_asked.as_ref() != Some(&key) {
                tab.types.signature_asked = Some(key);
                tab.types.signature_ticket =
                    tab.types
                        .ask(&doc.path, Some(&doc.text), Ask::Signature { line, col });
            }
        } else {
            tab.types.signature = None;
            tab.types.signature_asked = None;
        }
    }
    if ui.memory(|m| m.has_focus(id))
        && let Some((p, line, s)) = &tab.types.signature
        && *p == doc.path
        && *line as usize == line_of(&doc.text, caret)
        && in_call(&doc.text, caret)
    {
        let at = galley.pos_from_cursor(CCursor::new(caret));
        let pos = galley_pos + at.left_top().to_vec2() + Vec2::new(-6.0, -3.0);
        signature_popup(ui, s, pos);
    }
    if ask_definition {
        let (line, col) = line_col(&doc.text, caret);
        tab.types.definition_ticket =
            tab.types
                .ask(&doc.path, Some(&doc.text), Ask::Definition { line, col });
    }
    let clicked = tab.completion.as_ref().and_then(|c| {
        let at = galley.pos_from_cursor(CCursor::new(c.start));
        let pos = galley_pos + at.left_bottom().to_vec2() + Vec2::new(-4.0, 2.0);
        completion_popup(ui, c, pos)
    });
    if let Some(n) = clicked {
        accept_later(tab, n);
    }
    tab.vocab = Some(vocab);
}

/// A click on a completion row: applied like Enter on the next frame.
fn accept_later(tab: &mut ScriptsTab, n: usize) {
    if let Some(c) = tab.completion.take() {
        let doc = &mut tab.docs[tab.current];
        let item = &c.items[n];
        let a = char_to_byte(&doc.text, c.start);
        let b = char_to_byte(&doc.text, doc.caret);
        doc.text.replace_range(a..b, &item.insert);
        doc.jump = Some(c.start + item.insert.chars().count());
    }
}

/// Screen rects of each line (0-based), from the laid out text.
fn line_rects(galley: &egui::Galley, origin: Pos2) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut start_new = true;
    for row in &galley.rows {
        let r = row.rect().translate(origin.to_vec2());
        if start_new {
            out.push(r);
        } else if let Some(last) = out.last_mut() {
            *last = last.union(r);
        }
        start_new = row.ends_with_newline;
    }
    out
}

/// The 0-based line of a char index.
fn line_of(text: &str, char_index: usize) -> usize {
    text.chars().take(char_index).filter(|&c| c == '\n').count()
}

/// The char index where a 0-based line starts (the end of the text past the last line).
fn line_start_char(text: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    let mut seen = 0;
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
            seen += 1;
            if seen == line {
                return i + 1;
            }
        }
    }
    text.chars().count()
}

fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(b, _)| b)
}

/// The line under each one's marks: the caret's line, errors, logpoints, the stop.
fn paint_backdrop(
    ui: &egui::Ui,
    slot: egui::layers::ShapeIdx,
    area: &Rect,
    lines: &[Rect],
    current: usize,
    doc: &Doc,
    stop: Option<&FileStop>,
) {
    let width = area.width().max(ui.clip_rect().width()) + 2000.0;
    let row = |r: &Rect| {
        Rect::from_min_size(
            Pos2::new(area.left() + GUTTER, r.top()),
            Vec2::new(width, r.height()),
        )
    };
    let mut shapes = vec![
        egui::Shape::rect_filled(
            Rect::from_min_size(
                area.min,
                Vec2::new(width, area.height().max(ui.clip_rect().height())),
            ),
            0.0,
            CODE_BG,
        ),
        egui::Shape::rect_filled(
            Rect::from_min_size(
                area.min,
                Vec2::new(GUTTER, area.height().max(ui.clip_rect().height())),
            ),
            0.0,
            GUTTER_BG,
        ),
    ];
    if let Some(r) = lines.get(current) {
        shapes.push(egui::Shape::rect_filled(row(r), 0.0, CURRENT_LINE));
    }
    for line in doc.logpoints.keys() {
        if let Some(r) = lines.get(*line as usize - 1) {
            shapes.push(egui::Shape::rect_filled(row(r), 0.0, VALUE_BG));
        }
    }
    for line in error_lines(doc) {
        if let Some(r) = lines.get(line as usize - 1) {
            shapes.push(egui::Shape::rect_filled(row(r), 0.0, ERROR_BG));
        }
    }
    if let Some(stop) = stop
        && let Some(r) = lines.get((stop.line as usize).saturating_sub(1))
    {
        // Where it stopped in yellow; a caller's line (picked in the call stack) in green.
        let (fill, edge) = if stop.frame == 0 {
            (STOP_BG, STOP)
        } else {
            (CALLER_BG, theme::PLAY)
        };
        shapes.push(egui::Shape::rect_filled(row(r), 0.0, fill));
        shapes.push(egui::Shape::rect_stroke(
            row(r),
            0.0,
            Stroke::new(1.0, edge.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        ));
    }
    ui.painter().set(slot, egui::Shape::Vec(shapes));
}

/// Lines (1-based) with an error on them: the compile check's, the load error's, the last
/// runtime error's.
fn error_lines(doc: &Doc) -> Vec<u32> {
    let mut out = Vec::new();
    if let Some((line, _)) = &doc.syntax {
        out.push((*line).max(1));
    }
    // Marks from the runtime belong to the text on disk; with unsaved edits they may be off.
    for m in [&doc.marks.error, &doc.marks.fault].into_iter().flatten() {
        if let Some(line) = m.line
            && doc.syntax.is_none()
        {
            out.push(line);
        }
    }
    out
}

fn heat_color(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0) * 2.0;
    let (a, b, k) = if t < 1.0 {
        (HEAT[0], HEAT[1], t)
    } else {
        (HEAT[1], HEAT[2], t - 1.0)
    };
    a.lerp_to_gamma(b, k)
}

/// The methods of `path` that signals in the scene call: (1-based line, who calls it), for
/// Godot's connection mark in the margin.
fn heard_marks(world: &mut World, path: &str) -> Vec<(u32, Vec<String>)> {
    let path = engine_script::normalize(path);
    let objects = scripted_objects(world);
    let mut calls: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut q = world.query_filtered::<(Entity, &Name, &Script), With<crate::scene_ops::InScene>>();
    for (e, n, s) in q.iter(world) {
        for c in &s.connections {
            let runs = target_script(&objects, e, &c.target)
                .is_some_and(|f| engine_script::normalize(&f) == path);
            if runs && !c.method.is_empty() {
                let to = if c.target.is_empty() {
                    n.as_str()
                } else {
                    c.target.as_str()
                };
                calls.entry(c.method.clone()).or_default().push(format!(
                    "{} ⚡{} (on {to})",
                    n.as_str(),
                    c.signal
                ));
            }
        }
    }
    if calls.is_empty() {
        return Vec::new();
    }
    let methods = engine_script::props::declared(world, &path)
        .map(|d| d.methods)
        .unwrap_or_default();
    calls
        .into_iter()
        .filter_map(|(m, from)| {
            let line = methods.iter().find(|x| x.name == m)?.line;
            (line > 0).then_some((line, from))
        })
        .collect()
}

/// A small plug in the margin of each method a signal calls; hovering it says whose.
fn paint_heard(
    ui: &egui::Ui,
    area: &Rect,
    lines: &[Rect],
    heard: &[(u32, Vec<String>)],
    row_h: f32,
    drawn_at: &mut HashMap<String, Rect>,
) {
    for (line, _) in heard {
        let Some(r) = lines.get(*line as usize - 1) else {
            continue;
        };
        if r.bottom() < ui.clip_rect().top() || r.top() > ui.clip_rect().bottom() {
            continue;
        }
        let c = Pos2::new(area.left() + 10.0, r.center().y);
        let h = row_h * 0.3;
        let painter = ui.painter();
        // A lightning bolt (Godot shows a connection icon there).
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + Vec2::new(h * 0.25, -h * 1.2),
                c + Vec2::new(-h * 0.6, h * 0.15),
                c + Vec2::new(-h * 0.05, h * 0.15),
            ],
            SIGNAL,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + Vec2::new(0.05, -h * 0.15),
                c + Vec2::new(h * 0.6, -h * 0.15),
                c + Vec2::new(-h * 0.25, h * 1.2),
            ],
            SIGNAL,
            Stroke::NONE,
        ));
        // Its tooltip comes with the gutter's (`heard_tip`), which is on top of it.
        drawn_at.insert(
            format!("heard {line}"),
            Rect::from_center_size(c, Vec2::splat(row_h)),
        );
    }
}

/// The heard plug under the pointer, if any: who calls that method.
fn heard_tip<'h>(
    heard: &'h [(u32, Vec<String>)],
    drawn_at: &HashMap<String, Rect>,
    pointer: Option<Pos2>,
) -> Option<&'h [String]> {
    let p = pointer?;
    heard
        .iter()
        .find(|(line, _)| {
            drawn_at
                .get(&format!("heard {line}"))
                .is_some_and(|r| r.contains(p))
        })
        .map(|(_, from)| from.as_slice())
}

/// Line numbers, the profiler's heat bars and the markers (breakpoint, error, logpoint), and
/// the stop's arrow.
#[allow(clippy::too_many_arguments)]
fn paint_gutter(
    ui: &egui::Ui,
    area: &Rect,
    lines: &[Rect],
    current: usize,
    doc: &Doc,
    font: &FontId,
    row_h: f32,
    stop: Option<&FileStop>,
    unbound: &HashSet<u32>,
) {
    let painter = ui.painter();
    let max_heat = doc
        .marks
        .heat
        .values()
        .cloned()
        .fold(0.0f32, f32::max)
        .max(0.01);
    let errors = error_lines(doc);
    let numbers = FontId::monospace(font.size * 0.92);
    for (n, r) in lines.iter().enumerate() {
        if r.bottom() < ui.clip_rect().top() || r.top() > ui.clip_rect().bottom() {
            continue;
        }
        let line = n as u32 + 1;
        let color = if n == current { theme::TEXT } else { LINE_NO };
        painter.text(
            Pos2::new(area.left() + GUTTER - 8.0, r.center().y),
            Align2::RIGHT_CENTER,
            line.to_string(),
            numbers.clone(),
            color,
        );
        if let Some(&pct) = doc.marks.heat.get(&line) {
            let t = (pct / max_heat).sqrt();
            let w = 3.0 + 13.0 * t;
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(area.left() + 2.0, r.top() + 2.0),
                    Vec2::new(w, (r.height() - 4.0).max(2.0)),
                ),
                1.5,
                heat_color(t),
            );
        }
        let marker = Pos2::new(area.left() + 24.0, r.center().y);
        if let Some(condition) = doc.breakpoints.get(&line) {
            let radius = row_h * 0.3;
            if unbound.contains(&line) {
                painter.circle_stroke(marker, radius - 0.75, Stroke::new(1.5, BREAKPOINT));
            } else {
                painter.circle_filled(marker, radius, BREAKPOINT);
            }
            if condition.is_some() {
                // Visual Studio's conditional mark: a bar across the dot.
                let w = radius * 0.55;
                painter.line_segment(
                    [marker - Vec2::new(w, 0.0), marker + Vec2::new(w, 0.0)],
                    Stroke::new(1.6, Color32::WHITE),
                );
            }
        } else if errors.contains(&line) {
            let s = row_h * 0.2;
            let stroke = Stroke::new(2.0, ERROR);
            painter.line_segment(
                [marker + Vec2::new(-s, -s), marker + Vec2::new(s, s)],
                stroke,
            );
            painter.line_segment(
                [marker + Vec2::new(-s, s), marker + Vec2::new(s, -s)],
                stroke,
            );
        } else if doc.logpoints.contains_key(&line) {
            let s = row_h * 0.28;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    marker + Vec2::new(0.0, -s),
                    marker + Vec2::new(s, 0.0),
                    marker + Vec2::new(0.0, s),
                    marker + Vec2::new(-s, 0.0),
                ],
                VALUE,
                Stroke::NONE,
            ));
        }
    }
    // The stop's arrow over the marker, as Visual Studio's (green on a caller's line).
    if let Some(stop) = stop
        && let Some(r) = lines.get((stop.line as usize).saturating_sub(1))
    {
        let c = Pos2::new(area.left() + 25.0, r.center().y);
        let h = row_h * 0.32;
        let color = if stop.frame == 0 { STOP } else { theme::PLAY };
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + Vec2::new(-h * 1.3, -h * 0.55),
                c + Vec2::new(0.0, -h * 0.55),
                c + Vec2::new(0.0, -h),
                c + Vec2::new(h, 0.0),
                c + Vec2::new(0.0, h),
                c + Vec2::new(0.0, h * 0.55),
                c + Vec2::new(-h * 1.3, h * 0.55),
            ],
            color,
            Stroke::new(1.0, Color32::from_black_alpha(160)),
        ));
    }
}

/// Notes after the end of lines, as Error Lens draws them: errors, unknown engine functions,
/// logpoint values, heat, and while stopped each local's value beside the line declaring it.
#[allow(clippy::too_many_arguments)]
fn paint_notes(
    ui: &egui::Ui,
    lines: &[Rect],
    doc: &Doc,
    lints: &[Lint],
    types: &[&Problem],
    tests: &[(u32, String, Color32)],
    font: &FontId,
    stop: Option<&FileStop>,
) {
    let painter = ui.painter();
    let small = FontId::monospace(font.size * 0.92);
    let mut notes: BTreeMap<usize, Vec<(String, Color32)>> = BTreeMap::new();
    for (line, text, color) in tests {
        notes
            .entry((*line).max(1) as usize - 1)
            .or_default()
            .push((text.clone(), *color));
    }
    if let Some((line, message)) = &doc.syntax {
        notes
            .entry((*line).max(1) as usize - 1)
            .or_default()
            .push((format!("✖ {message}"), ERROR));
    }
    if doc.syntax.is_none() {
        if let Some(e) = &doc.marks.error
            && let Some(line) = e.line
        {
            notes
                .entry(line as usize - 1)
                .or_default()
                .push((format!("✖ didn't load: {}", e.message), ERROR));
        }
        if let Some(f) = &doc.marks.fault
            && let Some(line) = f.line
        {
            let count = if f.count > 1 {
                format!("  (×{})", f.count)
            } else {
                String::new()
            };
            notes
                .entry(line as usize - 1)
                .or_default()
                .push((format!("✖ {}{count}", f.message), ERROR));
        }
    }
    for l in lints {
        notes
            .entry(l.line)
            .or_default()
            .push((format!("⚠ {}", l.message), LINT));
    }
    // The checker's: the first on each line, errors before warnings.
    for p in types {
        let line = notes.entry(p.span.line as usize).or_default();
        if !line.iter().any(|(_, c)| *c == ERROR || *c == LINT) {
            let (icon, color) = if p.error {
                ("✖", ERROR)
            } else {
                ("⚠", LINT)
            };
            line.push((format!("{icon} {}", p.message), color));
        }
    }
    for (shown, lp) in &doc.logpoints {
        let text = doc
            .marks
            .values
            .get(&lp.at)
            .cloned()
            .unwrap_or_else(|| format!("{}  (waiting for the line to run)", lp.message));
        notes
            .entry(*shown as usize - 1)
            .or_default()
            .push((format!("» {text}"), VALUE));
    }
    if let Some(stop) = stop {
        let why = match &stop.exception {
            Some(e) => (format!("⏸ {e}"), ERROR),
            None if stop.frame > 0 => (
                format!("⏸ calls on from here ({})", stop.function),
                theme::PLAY,
            ),
            None => (format!("⏸ paused: {}", stop.reason), STOP),
        };
        notes
            .entry((stop.line as usize).saturating_sub(1))
            .or_default()
            .insert(0, why);
        for (line, values) in &stop.values {
            notes
                .entry(*line as usize - 1)
                .or_default()
                .push((values.clone(), STOP_VALUE));
        }
    }
    for (line, pct) in &doc.marks.heat {
        if *pct >= 0.5 {
            notes
                .entry(*line as usize - 1)
                .or_default()
                .push((format!("{pct:.1} %"), heat_color(0.8)));
        }
    }
    for (line, items) in notes {
        let Some(r) = lines.get(line) else { continue };
        if r.bottom() < ui.clip_rect().top() || r.top() > ui.clip_rect().bottom() {
            continue;
        }
        let mut x = r.right() + 28.0;
        for (text, color) in items {
            // Cut to what fits; the error bar under the code has the whole message.
            let room = ((ui.clip_rect().right() - x - 12.0) / (small.size * 0.6)) as usize;
            if room < 6 {
                break;
            }
            let text = if text.chars().count() > room {
                let cut: String = text.chars().take(room.saturating_sub(1)).collect();
                format!("{cut}…")
            } else {
                text
            };
            let galley = painter.layout_no_wrap(text, small.clone(), color);
            let rect = Rect::from_min_size(
                Pos2::new(x - 4.0, r.top()),
                Vec2::new(galley.size().x + 8.0, r.height()),
            );
            painter.rect_filled(rect, 3.0, color.gamma_multiply(0.12));
            painter.galley(
                Pos2::new(x, r.center().y - galley.size().y / 2.0),
                galley.clone(),
                color,
            );
            x += galley.size().x + 18.0;
        }
    }
    // Squiggles under unknown engine functions.
    for l in lints {
        let Some(r) = lines.get(l.line) else { continue };
        let x0 = r.left() + l.col.0 as f32 * r.width() / l.line_len.max(1) as f32;
        let x1 = r.left() + l.col.1 as f32 * r.width() / l.line_len.max(1) as f32;
        let y = r.bottom() - 1.0;
        let mut points = Vec::new();
        let mut x = x0;
        let mut up = true;
        while x < x1 {
            points.push(Pos2::new(x, if up { y - 2.0 } else { y }));
            x += 2.5;
            up = !up;
        }
        painter.add(egui::Shape::line(points, Stroke::new(1.0, LINT)));
    }
}

/// A click in the gutter: a logpoint showing that line's values, or none again.
fn toggle_logpoint(world: &mut World, doc: &mut Doc, line: usize) {
    let shown = line as u32 + 1;
    if doc.logpoints.remove(&shown).is_none() {
        doc.logpoints.insert(shown, logpoint_for(&doc.text, line));
    }
    apply_logpoints(world, doc);
}

/// What a logpoint on a line shows: an assignment's value (registered on the next line with
/// code, since a logpoint runs before its line), or the locals the line uses.
fn logpoint_for(text: &str, line: usize) -> Logpoint {
    let lines: Vec<&str> = text.lines().collect();
    let code = lines.get(line).map(|l| l.trim()).unwrap_or("");
    let target = code
        .strip_prefix("local ")
        .unwrap_or(code)
        .split_once('=')
        .filter(|(lhs, rhs)| !rhs.starts_with('=') && !lhs.ends_with(['~', '<', '>', '=']))
        .map(|(lhs, _)| lhs.trim().trim_end_matches(['+', '-', '*', '/']).trim())
        .filter(|lhs| {
            !lhs.is_empty()
                && lhs
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ',' || c == ' ')
        });
    if let Some(target) = target {
        let next = (line + 1..lines.len())
            .find(|&n| {
                let t = lines[n].trim();
                !t.is_empty() && !t.starts_with("--")
            })
            .unwrap_or(line);
        let message = target
            .split(',')
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .map(|v| format!("{v} = {{{v}}}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Logpoint {
            at: next as u32 + 1,
            message,
        };
    }
    // The line's own names that are locals of the file.
    let locals = local_names(text);
    let mut names: Vec<String> = Vec::new();
    for word in code.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if locals.contains(word) && !names.iter().any(|n| n == word) && names.len() < 3 {
            names.push(word.to_string());
        }
    }
    let message = if names.is_empty() {
        format!("line {} ran", line + 1)
    } else {
        names
            .iter()
            .map(|v| format!("{v} = {{{v}}}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Logpoint {
        at: line as u32 + 1,
        message,
    }
}

/// Names declared with `local` (and function parameters) anywhere in the file.
fn local_names(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("local ") {
            let rest = rest.strip_prefix("function ").unwrap_or(rest);
            let names = rest.split(['=', '(']).next().unwrap_or("");
            for n in names.split(',') {
                let n = n.split(':').next().unwrap_or("").trim();
                if !n.is_empty() {
                    out.insert(n.to_string());
                }
            }
        }
        if let Some(i) = t.find("function")
            && let Some(args) = t[i..]
                .split_once('(')
                .map(|(_, a)| a.split(')').next().unwrap_or(""))
        {
            for a in args.split(',') {
                let a = a.split(':').next().unwrap_or("").trim();
                if !a.is_empty() && a != "..." {
                    out.insert(a.to_string());
                }
            }
        }
        if let Some(rest) = t.strip_prefix("for ") {
            let vars = rest.split([' ', '=']).next().unwrap_or("");
            let vars = rest.split_once(" in ").map_or(vars, |(v, _)| v);
            for v in vars.split(',') {
                let v = v.trim();
                if !v.is_empty() {
                    out.insert(v.to_string());
                }
            }
        }
    }
    out
}

fn status_line(ui: &mut egui::Ui, editor: &Editor, tab: &mut ScriptsTab) {
    let Some(doc) = tab.docs.get_mut(tab.current) else {
        return;
    };
    egui::Frame::new()
        .fill(theme::BG)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let line = line_of(&doc.text, doc.caret);
                let col = doc.caret - line_start_char(&doc.text, line) + 1;
                ui.label(theme::dim(format!("Ln {}, Col {col}", line + 1)).monospace());
                ui.label(theme::dim("·  Luau"));
                // The checker's verdict on this file.
                let types = &tab.types;
                if let Some(e) = &types.failed {
                    ui.label(theme::dim("·  types off"))
                        .on_hover_text(format!("The type checker didn't start: {e}"));
                } else if let Some(r) = types.reports.get(&doc.path) {
                    let (e, w) = (r.errors(), r.problems.len() - r.errors());
                    let (text, color) = if e + w == 0 {
                        ("·  ✔ types".to_string(), theme::PLAY)
                    } else {
                        (format!("·  types ✖ {e} ⚠ {w}"), if e > 0 { ERROR } else { LINT })
                    };
                    let tip = format!(
                        "Luau's type checker: {e} error{}, {w} warning{} ({:.1} ms). Click: the first.",
                        if e == 1 { "" } else { "s" },
                        if w == 1 { "" } else { "s" },
                        r.micros as f64 / 1000.0
                    );
                    let first = r.problems.first().map(|p| (p.span.line, p.span.col));
                    let label = ui
                        .add(
                            egui::Label::new(RichText::new(text).color(color))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(tip);
                    if label.clicked()
                        && let Some((l, c)) = first
                    {
                        doc.jump = Some(char_at(&doc.text, l, c));
                    }
                }
                let errors = error_lines(doc);
                if !errors.is_empty() {
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "✖ {} error{}",
                                errors.len(),
                                if errors.len() == 1 { "" } else { "s" }
                            ))
                            .color(ERROR),
                        )
                        .sense(egui::Sense::click()),
                    );
                    if r.on_hover_text("Go to it").clicked() {
                        doc.jump = Some(line_start_char(&doc.text, errors[0] as usize - 1));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let m = &doc.marks;
                    let state = match editor.mode {
                        Mode::Edit => "Edit mode: scripts start when you press Play".to_string(),
                        _ if m.instances > 0 => format!(
                            "{} · version {} · {} running · {:.3} ms a frame",
                            if editor.mode == Mode::Paused {
                                "Paused"
                            } else {
                                "Playing"
                            },
                            m.version,
                            m.instances,
                            m.ms
                        ),
                        _ if m.loaded => format!("Playing · version {} · a module", m.version),
                        _ => "Playing · no entity runs this file".to_string(),
                    };
                    let color = if editor.mode == Mode::Edit {
                        theme::TEXT_DIM
                    } else {
                        theme::PLAY
                    };
                    ui.label(RichText::new(state).color(color));
                });
            });
        });
}

/// The first thing wrong in the file, whole: (1-based line, message).
fn first_problem(doc: &Doc, vocab: Option<&Vocab>) -> Option<(u32, String)> {
    if let Some((line, message)) = &doc.syntax {
        return Some(((*line).max(1), format!("Syntax: {message}")));
    }
    if let Some(e) = &doc.marks.error {
        return Some((
            e.line.unwrap_or(1),
            format!(
                "Didn't load (the version before keeps running): {}",
                e.message
            ),
        ));
    }
    if let Some(f) = &doc.marks.fault {
        let count = if f.count > 1 {
            format!(" (×{})", f.count)
        } else {
            String::new()
        };
        return Some((f.line.unwrap_or(1), format!("{}{count}", f.message)));
    }
    if !is_luau(&doc.path) {
        return None;
    }
    let lint = lints(&doc.text, vocab?).into_iter().next()?;
    Some((lint.line as u32 + 1, lint.message))
}

/// Godot's error line under the code: the first problem, whole; a click goes to it.
fn error_bar(ui: &mut egui::Ui, tab: &mut ScriptsTab, line: u32, text: &str) {
    let doc = &mut tab.docs[tab.current];
    let r = egui::Frame::new()
        .fill(Color32::from_rgb(0x2a, 0x12, 0x12))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(format!("✖ line {line}: {text}"))
                        .monospace()
                        .color(ERROR),
                )
                .truncate(),
            )
        });
    if r.response.interact(egui::Sense::click()).clicked() || r.inner.clicked() {
        doc.jump = Some(line_start_char(&doc.text, line as usize - 1));
    }
}

fn toast(ui: &egui::Ui, text: &str, error: bool) {
    let rect = ui.max_rect();
    egui::Area::new(egui::Id::new("script toast"))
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

// ----------------------------------------------------------------------------- highlighting

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tok {
    Keyword,
    Str,
    Number,
    Comment,
    SelfWord,
    Call,
    Engine,
}

/// The colored spans of Luau source: byte ranges, in order.
fn tokens(text: &str, engine: &HashSet<String>) -> Vec<(usize, usize, Tok)> {
    let b = text.as_bytes();
    let n = b.len();
    let mut out = Vec::new();
    let mut i = 0;
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    // A long bracket `[[` or `[==[` at `at`: its level.
    let long_open = |at: usize| -> Option<usize> {
        if b.get(at) != Some(&b'[') {
            return None;
        }
        let mut j = at + 1;
        while b.get(j) == Some(&b'=') {
            j += 1;
        }
        (b.get(j) == Some(&b'[')).then_some(j - at - 1)
    };
    let long_close = |from: usize, level: usize| -> usize {
        let close = format!("]{}]", "=".repeat(level));
        text[from..]
            .find(&close)
            .map_or(n, |k| from + k + close.len())
    };
    while i < n {
        let c = b[i];
        if c == b'-' && b.get(i + 1) == Some(&b'-') {
            let start = i;
            i = match long_open(i + 2) {
                Some(level) => long_close(i + 2, level),
                None => text[i..].find('\n').map_or(n, |k| i + k),
            };
            out.push((start, i, Tok::Comment));
            continue;
        }
        if let Some(level) = long_open(i) {
            let start = i;
            i = long_close(i, level);
            out.push((start, i, Tok::Str));
            continue;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            let start = i;
            i += 1;
            while i < n && b[i] != c && b[i] != b'\n' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(n);
            out.push((start, i, Tok::Str));
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            let start = i;
            while i < n && (ident(b[i]) || b[i] == b'.') {
                i += 1;
            }
            out.push((start, i, Tok::Number));
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < n && ident(b[i]) {
                i += 1;
            }
            let word = &text[start..i];
            let prev = text[..start].trim_end().chars().last();
            let next = text[i..].trim_start().chars().next();
            let member = matches!(prev, Some('.') | Some(':'));
            let kind = if KEYWORDS.contains(&word) {
                Some(Tok::Keyword)
            } else if word == "self" {
                Some(Tok::SelfWord)
            } else if !member && engine.contains(word) {
                Some(Tok::Engine)
            } else if matches!(next, Some('(') | Some('{') | Some('"') | Some('`')) {
                Some(Tok::Call)
            } else {
                None
            };
            if let Some(kind) = kind {
                out.push((start, i, kind));
            }
            continue;
        }
        i += 1;
    }
    out
}

const KEYWORDS: &[&str] = &[
    "and", "break", "continue", "do", "else", "elseif", "end", "export", "false", "for",
    "function", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true",
    "type", "until", "while",
];

/// Every case-insensitive match of `needle` (byte ranges).
fn find_all(text: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let hay = text.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = hay[from..].find(&needle) {
        out.push((from + k, from + k + needle.len()));
        from += k + needle.len().max(1);
    }
    out
}

/// The text as colored sections, with find matches behind and unknown engine functions under.
pub(crate) fn highlight(text: &str, font: &FontId, vocab: &Vocab, find: Option<&str>) -> LayoutJob {
    let toks = tokens(text, &vocab.engine);
    let matches = find.map(|f| find_all(text, f)).unwrap_or_default();
    let mut cuts: Vec<usize> = vec![0, text.len()];
    for (a, b, _) in &toks {
        cuts.extend([*a, *b]);
    }
    for (a, b) in &matches {
        cuts.extend([*a, *b]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let (mut t, mut m) = (0, 0);
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b || !text.is_char_boundary(a) || !text.is_char_boundary(b) {
            continue;
        }
        while t < toks.len() && toks[t].1 <= a {
            t += 1;
        }
        while m < matches.len() && matches[m].1 <= a {
            m += 1;
        }
        let tok = toks.get(t).filter(|x| x.0 <= a).map(|x| x.2);
        let color = match tok {
            Some(Tok::Keyword) => KEYWORD,
            Some(Tok::Str) => STRING,
            Some(Tok::Number) => NUMBER,
            Some(Tok::Comment) => COMMENT,
            Some(Tok::SelfWord) => SELF,
            Some(Tok::Call) => CALL,
            Some(Tok::Engine) => ENGINE,
            None => theme::TEXT,
        };
        let mut format = TextFormat::simple(font.clone(), color);
        if matches.get(m).is_some_and(|x| x.0 <= a) {
            format.background = FIND_BG;
        }
        job.append(&text[a..b], 0.0, format);
    }
    job
}

/// A call to an engine function that doesn't exist.
struct Lint {
    /// 0-based line; the name's chars on it, and the line's length in chars.
    line: usize,
    col: (usize, usize),
    line_len: usize,
    message: String,
}

/// Calls like `fire.ignit {...}` whose name isn't registered, with the registry's "did you
/// mean" (Roblox's script analysis underlines these too).
fn lints(text: &str, vocab: &Vocab) -> Vec<Lint> {
    let toks = tokens(text, &vocab.engine);
    let mut out = Vec::new();
    let b = text.as_bytes();
    for (a, end, kind) in &toks {
        if *kind != Tok::Engine || !vocab.api_tops.contains(&text[*a..*end]) {
            continue;
        }
        // The dotted chain after it.
        let mut j = *end;
        while j < b.len() && b[j] == b'.' {
            let k = j + 1;
            let mut e = k;
            while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'_') {
                e += 1;
            }
            if e == k {
                break;
            }
            j = e;
        }
        let full = &text[*a..j];
        let Some((scope, name)) = full.rsplit_once('.') else {
            continue;
        };
        let called = matches!(text[j..].trim_start().chars().next(), Some('(' | '{' | '"'));
        if !called || vocab.known.contains(&(scope.to_string(), name.to_string())) {
            continue;
        }
        let top = full.split('.').next().unwrap_or("");
        let siblings: Vec<&str> = vocab
            .api_names
            .iter()
            .filter(|n| n.split('.').next() == Some(top))
            .map(String::as_str)
            .collect();
        let line = text[..*a].matches('\n').count();
        let line_start = text[..*a].rfind('\n').map_or(0, |k| k + 1);
        let line_end = text[*a..].find('\n').map_or(text.len(), |k| a + k);
        let c0 = text[line_start..*a].chars().count();
        out.push(Lint {
            line,
            col: (c0, c0 + full.chars().count()),
            line_len: text[line_start..line_end].chars().count(),
            message: unknown_name_error("engine function", full, siblings.into_iter()),
        });
    }
    out
}

// ----------------------------------------------------------------------------- completion

/// What is being typed at the caret, and what fits there. `explicit`: asked for (Ctrl+Space),
/// so an empty word lists everything.
fn complete(text: &str, caret: usize, vocab: &Vocab, explicit: bool) -> Option<Completion> {
    let before: Vec<char> = text.chars().take(caret).collect();
    let mut start = before.len();
    while start > 0 && (before[start - 1].is_alphanumeric() || before[start - 1] == '_') {
        start -= 1;
    }
    let prefix: String = before[start..].iter().collect();
    let line_start = before[..start]
        .iter()
        .rposition(|&c| c == '\n')
        .map_or(0, |k| k + 1);
    let line: String = before[line_start..start].iter().collect();
    let sep = start.checked_sub(1).map(|k| before[k]);
    let quote = matches!(sep, Some('"') | Some('\''));
    // Not in a comment, nor in a string (but a component name's string, below).
    let code_before: String = if quote {
        line.chars().take(line.chars().count() - 1).collect()
    } else {
        line.clone()
    };
    if in_comment_or_string(&code_before) {
        return None;
    }
    let receiver = |end: usize| -> String {
        let mut s = end;
        while s > 0
            && (before[s - 1].is_alphanumeric() || before[s - 1] == '_' || before[s - 1] == '.')
        {
            s -= 1;
        }
        before[s..end].iter().collect()
    };
    let words = &vocab.words;
    let mut items: Vec<Item> = Vec::new();
    let item = |w: &Word, scope_label: &str, sep: &str| -> Item {
        Item {
            label: w.name.clone(),
            insert: match w.kind {
                WordKind::Hook => format!("{}{}", w.name, w.detail),
                _ => w.name.clone(),
            },
            kind: w.kind,
            full: if scope_label.is_empty() {
                w.name.clone()
            } else {
                format!("{scope_label}{sep}{}", w.name)
            },
            detail: w.detail.clone(),
            doc: w.doc.clone(),
        }
    };
    if quote {
        // e:get("Po…, e:set("Po…: component names.
        let call = line.trim_end_matches(['"', '\'']);
        if !["get(", "set(", "has(", "remove("]
            .iter()
            .any(|m| call.ends_with(&format!(":{m}")))
        {
            return None;
        }
        for w in words.iter().filter(|w| w.kind == WordKind::Component) {
            items.push(item(w, "", ""));
        }
    } else if sep == Some('.') || sep == Some(':') {
        let recv = receiver(start - 1);
        if recv.is_empty() || recv.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let colon = sep == Some(':');
        if colon && line.trim_start().starts_with("function ") {
            for w in words.iter().filter(|w| w.kind == WordKind::Hook) {
                items.push(item(w, &recv, ":"));
            }
        } else if !colon && words.iter().any(|w| w.scope == recv) {
            for w in words.iter().filter(|w| w.scope == recv) {
                items.push(item(w, &recv, "."));
            }
        } else if recv == "self" {
            let scope = "ScriptBase";
            for w in words.iter().filter(|w| w.scope == scope) {
                let method = w.kind == WordKind::Function;
                if method == colon {
                    items.push(item(w, "self", if colon { ":" } else { "." }));
                }
            }
            // The class's own methods and fields.
            let (methods, fields) = own_members(text);
            for name in if colon { methods } else { fields } {
                let w = Word {
                    name,
                    scope: "self".into(),
                    kind: if colon {
                        WordKind::Method
                    } else {
                        WordKind::Field
                    },
                    detail: String::new(),
                    doc: "Defined in this script".into(),
                };
                items.push(item(&w, "self", if colon { ":" } else { "." }));
            }
        } else {
            // A value: an entity, a vec3 or a quat.
            for class in ["Entity", "Vec3", "Quat"] {
                for w in words.iter().filter(|w| w.scope == class) {
                    let method = w.kind == WordKind::Method;
                    if method == colon && !items.iter().any(|i| i.label == w.name) {
                        items.push(item(w, class, if colon { ":" } else { "." }));
                    }
                }
            }
        }
    } else {
        if prefix.is_empty() && !explicit {
            return None;
        }
        for w in words.iter().filter(|w| w.scope.is_empty()) {
            items.push(item(w, "", ""));
        }
        for name in local_names(text) {
            if !items.iter().any(|i| i.label == name) {
                let w = Word {
                    name,
                    scope: String::new(),
                    kind: WordKind::Field,
                    detail: "local".into(),
                    doc: String::new(),
                };
                items.push(item(&w, "", ""));
            }
        }
    }
    let p = prefix.to_lowercase();
    let mut ranked: Vec<(u8, Item)> = items
        .into_iter()
        .filter_map(|it| {
            let l = it.label.to_lowercase();
            let rank = if l.starts_with(&p) {
                0
            } else if p.len() >= 2 && l.contains(&p) {
                1
            } else {
                return None;
            };
            (it.label != prefix).then_some((rank, it))
        })
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.label.cmp(&b.1.label)));
    ranked.dedup_by(|a, b| a.1.label == b.1.label);
    if ranked.is_empty() {
        return None;
    }
    Some(Completion {
        start,
        prefix,
        items: ranked.into_iter().map(|(_, it)| it).take(60).collect(),
        selected: 0,
    })
}

/// Whether the end of a line (the text before the caret) is inside a comment or a string; a
/// backtick string's `{expressions}` are code.
fn in_comment_or_string(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let mut quote: Option<char> = None;
    let mut braces = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match quote {
            Some(q) => {
                if c == '\\' {
                    i += 1;
                } else if q == '`' && c == '{' {
                    quote = None;
                    braces = 1;
                } else if c == q {
                    quote = None;
                }
            }
            None => {
                if c == '-' && chars.get(i + 1) == Some(&'-') {
                    return true;
                }
                if braces > 0 && c == '}' {
                    braces -= 1;
                    if braces == 0 {
                        quote = Some('`');
                    }
                } else if braces > 0 && c == '{' {
                    braces += 1;
                } else if matches!(c, '"' | '\'' | '`') {
                    quote = Some(c);
                }
            }
        }
        i += 1;
    }
    quote.is_some()
}

/// The class's methods (`function X:name`) and `self.name =` fields.
fn own_members(text: &str) -> (Vec<String>, Vec<String>) {
    let mut methods = Vec::new();
    let mut fields = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("function ")
            && let Some((_, m)) = rest.split_once(':')
            && let Some(name) = m.split('(').next()
            && !methods.iter().any(|x: &String| x == name)
        {
            methods.push(name.trim().to_string());
        }
        let mut rest = t;
        while let Some(k) = rest.find("self.") {
            let after = &rest[k + 5..];
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() && !fields.contains(&name) && name != "entity" && name != "props" {
                fields.push(name.clone());
            }
            rest = &after[name.len()..];
        }
    }
    (methods, fields)
}

fn kind_color(kind: WordKind) -> (Color32, &'static str) {
    match kind {
        WordKind::Keyword => (KEYWORD, "kw"),
        WordKind::Global => (ENGINE, "fn"),
        WordKind::Namespace => (ENGINE, "ns"),
        WordKind::Function => (CALL, "fn"),
        WordKind::Method => (CALL, "fn"),
        WordKind::Field => (theme::TEXT, "  ."),
        WordKind::Hook => (VALUE, "on"),
        WordKind::Component => (STRING, "C"),
    }
}

/// The completion list at `pos`, with the chosen item's signature and docs beside it.
/// Returns a clicked row.
fn completion_popup(ui: &egui::Ui, c: &Completion, pos: Pos2) -> Option<usize> {
    let mut clicked = None;
    egui::Area::new(egui::Id::new("script completion"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            ui.horizontal_top(|ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::same(3))
                    .show(ui, |ui| {
                        ui.set_width(300.0);
                        ui.vertical(|ui| completion_rows(ui, c, &mut clicked));
                    });
                if let Some(it) = c.items.get(c.selected) {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.vertical(|ui| completion_doc(ui, it));
                    });
                }
            });
        });
    clicked
}

/// The completion list's rows (ten around the chosen one).
fn completion_rows(ui: &mut egui::Ui, c: &Completion, clicked: &mut Option<usize>) {
    let first = c.selected.saturating_sub(8);
    for (n, it) in c.items.iter().enumerate().skip(first).take(10) {
        let (color, tag) = kind_color(it.kind);
        let mut job = LayoutJob::default();
        let mono = FontId::monospace(12.5);
        job.append(
            &format!("{tag:>2}  "),
            0.0,
            TextFormat::simple(FontId::monospace(11.0), color.gamma_multiply(0.8)),
        );
        let typed = c.prefix.chars().count().min(it.label.chars().count());
        let (head, tail) = it.label.split_at(char_to_byte(&it.label, typed));
        let mut strong = TextFormat::simple(mono.clone(), Color32::WHITE);
        strong.underline = Stroke::new(1.0, theme::ACCENT);
        if it
            .label
            .to_lowercase()
            .starts_with(&c.prefix.to_lowercase())
        {
            job.append(head, 0.0, strong);
            job.append(tail, 0.0, TextFormat::simple(mono.clone(), theme::TEXT));
        } else {
            job.append(
                &it.label,
                0.0,
                TextFormat::simple(mono.clone(), theme::TEXT),
            );
        }
        if !it.detail.is_empty() && it.kind != WordKind::Function {
            let short: String = it.detail.chars().take(28).collect();
            job.append(
                &format!("  {short}"),
                0.0,
                TextFormat::simple(FontId::monospace(11.0), theme::TEXT_DIM),
            );
        }
        let r =
            ui.add(egui::Button::selectable(n == c.selected, job).min_size(Vec2::new(294.0, 0.0)));
        if r.clicked() {
            *clicked = Some(n);
        }
    }
    if c.items.len() > 10 {
        ui.label(theme::dim(format!("{} more", c.items.len() - 10)).small());
    }
}

/// The chosen completion's signature and docs.
fn completion_doc(ui: &mut egui::Ui, it: &Item) {
    let sig = match it.kind {
        WordKind::Function | WordKind::Method | WordKind::Global if it.detail.starts_with('(') => {
            format!("{}{}", it.full, it.detail)
        }
        WordKind::Function => format!("{} {}", it.full, it.detail),
        _ if !it.detail.is_empty() => format!("{}: {}", it.full, it.detail),
        _ => it.full.clone(),
    };
    ui.label(RichText::new(sig).monospace().color(CALL));
    if !it.doc.is_empty() {
        ui.add_space(2.0);
        ui.label(&it.doc);
    }
    ui.add_space(2.0);
    ui.label(theme::dim("Tab or Enter puts it in, Esc closes").small());
}

// ----------------------------------------------------------------------------- types

/// Luau's type checker on the scripts (`engine_script::analysis`, on a thread of its own): a
/// report per file, and its answers to what the code view asks (Roblox Studio's script
/// analysis, Godot's typed GDScript: problems as you type, types under the pointer).
#[derive(Default)]
pub struct Types {
    checker: Option<Checker>,
    /// Why there is no checker (the engine's definitions didn't load).
    failed: Option<String>,
    ticket: u64,
    /// The last report for each file.
    pub reports: HashMap<String, Report>,
    /// The text last sent for each open file; the other files' times on disk.
    sent: HashMap<String, String>,
    disk: HashMap<String, Option<SystemTime>>,
    disk_next: f64,
    /// The word under the pointer: asked for at (path, line, word start), and the answer.
    hover_asked: Option<(String, u32, u32)>,
    hover_ticket: u64,
    hover: Option<(String, Hover)>,
    /// Members asked for at (path, char index where the word starts); the last list got.
    complete_ticket: u64,
    complete_for: Option<(String, usize)>,
    typed: Option<(String, usize, Vec<Suggestion>)>,
    /// A new member list came in: show it.
    typed_fresh: bool,
    /// The call the caret is in: asked for at (path, line, col), and the answer.
    signature_asked: Option<(String, u32, u32)>,
    signature_ticket: u64,
    signature: Option<(String, u32, Signature)>,
    /// Go to definition: asked, and where it is.
    definition_ticket: u64,
    goto: Option<(String, u32, u32)>,
    /// The bottom panel shows the problems instead of the output.
    pub show_problems: bool,
    /// The Graphs tab's open graphs: the Luau each was last checked as.
    graph_sent: HashMap<String, String>,
}

impl Types {
    fn next(&mut self) -> u64 {
        self.ticket += 1;
        self.ticket
    }

    fn ask(&mut self, path: &str, text: Option<&str>, ask: Ask) -> u64 {
        let ticket = self.next();
        if let Some(c) = &self.checker {
            c.send(Job {
                ticket,
                path: path.to_string(),
                text: text.map(str::to_string),
                ask,
            });
        }
        ticket
    }

    /// The current problems of `path` (none while it has a syntax error: those come first).
    fn problems(&self, path: &str) -> &[Problem] {
        self.reports
            .get(path)
            .map_or(&[], |r| r.problems.as_slice())
    }

    /// Errors and warnings over every file.
    fn counts(&self) -> (usize, usize) {
        let all = self.reports.values().flat_map(|r| &r.problems);
        let (e, w): (Vec<&Problem>, Vec<&Problem>) = all.partition(|p| p.error);
        (e.len(), w.len())
    }
}

/// Keeps the checker fed: open files as typed, the others when they change on disk; takes its
/// answers.
fn types_poll(world: &mut World, tab: &mut ScriptsTab, now: f64) {
    let t = &mut tab.types;
    if t.checker.is_none() && t.failed.is_none() {
        t.checker = Some(Checker::for_world(world));
    }
    if t.checker.is_none() {
        return;
    }
    for doc in tab.docs.iter().filter(|d| is_luau(&d.path)) {
        if t.sent.get(&doc.path) != Some(&doc.text) {
            t.sent.insert(doc.path.clone(), doc.text.clone());
            t.ask(&doc.path, Some(&doc.text), Ask::Check);
        }
    }
    let closed: Vec<String> = t
        .sent
        .keys()
        .filter(|p| !tab.docs.iter().any(|d| &d.path == *p))
        .cloned()
        .collect();
    for p in closed {
        t.sent.remove(&p);
        t.ask(&p, None, Ask::Closed);
    }
    if now >= t.disk_next && !tab.files.is_empty() {
        t.disk_next = now + FILES_SECS;
        let root = engine_script::scripts_root(world);
        for f in tab.files.iter().filter(|f| is_luau(&f.path)) {
            let stamp = modified(&root.join(&f.path));
            if t.disk.get(&f.path) == Some(&stamp) {
                continue;
            }
            let seen = t.disk.insert(f.path.clone(), stamp).is_some();
            if t.sent.contains_key(&f.path) {
                continue;
            }
            if seen {
                t.ask(&f.path, None, Ask::Touched);
            }
            t.ask(&f.path, None, Ask::Check);
        }
    }
    take_answers(t);
}

/// The Graphs tab's use of the checker: each open graph `(path, its file text, the Luau it
/// compiles to)` is checked when its Luau changes (not on every drag); the answers are taken
/// here too, as the Scripts tab may not be drawn. Returns `path`'s problems, each on the node
/// its line came from.
pub fn graph_types(
    world: &mut World,
    open: &[(String, String, String)],
    path: &str,
) -> Vec<Problem> {
    if !world.contains_resource::<ScriptsTab>() {
        return Vec::new();
    }
    world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
        let t = &mut tab.types;
        if t.checker.is_none() && t.failed.is_none() {
            t.checker = Some(Checker::for_world(world));
        }
        for (p, text, luau) in open {
            if t.graph_sent.get(p) != Some(luau) {
                t.graph_sent.insert(p.clone(), luau.clone());
                t.ask(p, Some(text.as_str()), Ask::Check);
            }
        }
        let closed: Vec<String> = t
            .graph_sent
            .keys()
            .filter(|p| !open.iter().any(|o| &o.0 == *p))
            .cloned()
            .collect();
        for p in closed {
            t.graph_sent.remove(&p);
            t.ask(&p, None, Ask::Closed);
        }
        take_answers(t);
        t.problems(path).to_vec()
    })
}

/// The checker's answers since last frame.
fn take_answers(t: &mut Types) {
    let answers = t.checker.as_ref().map(|c| c.answers()).unwrap_or_default();
    for a in answers {
        match a.reply {
            Reply::Report(r) => {
                t.reports.insert(a.path, r);
            }
            Reply::Hover(h) if a.ticket == t.hover_ticket => {
                t.hover = h.map(|h| (a.path, h));
            }
            Reply::Complete(list) if a.ticket == t.complete_ticket => {
                if let Some((path, start)) = t.complete_for.take() {
                    t.typed = Some((path, start, list));
                    t.typed_fresh = true;
                }
            }
            Reply::Signature(s) if a.ticket == t.signature_ticket => {
                let line = t.signature_asked.as_ref().map_or(0, |s| s.1);
                t.signature = s.map(|s| (a.path, line, s));
            }
            Reply::Definition(d) if a.ticket == t.definition_ticket => {
                t.goto = d;
            }
            Reply::Failed(e) => {
                t.failed = Some(e);
                t.checker = None;
            }
            _ => {}
        }
    }
}

/// The char index of a (0-based line, char column) in `text`.
fn char_at(text: &str, line: u32, col: u32) -> usize {
    let start = line_start_char(text, line as usize);
    let len = text
        .split('\n')
        .nth(line as usize)
        .map_or(0, |l| l.chars().count());
    start + (col as usize).min(len)
}

/// (0-based line, char column) of a char index.
fn line_col(text: &str, at: usize) -> (u32, u32) {
    let line = line_of(text, at);
    (line as u32, (at - line_start_char(text, line)) as u32)
}

/// The identifier around a char index: (start, end) char columns on its line.
fn word_cols(text: &str, line: u32, col: u32) -> Option<(u32, u32)> {
    let chars: Vec<char> = text.split('\n').nth(line as usize)?.chars().collect();
    let w = |c: char| c.is_alphanumeric() || c == '_';
    let mut a = (col as usize).min(chars.len());
    if a == chars.len() || !w(chars[a]) {
        return None;
    }
    while a > 0 && w(chars[a - 1]) {
        a -= 1;
    }
    let mut b = col as usize;
    while b < chars.len() && w(chars[b]) {
        b += 1;
    }
    (!chars[a].is_ascii_digit()).then_some((a as u32, b as u32))
}

/// Whether the caret is inside a call's parentheses on its line (a quick look before asking
/// the checker for the call's parameters).
fn in_call(text: &str, caret: usize) -> bool {
    let (line, col) = line_col(text, caret);
    let Some(l) = text.split('\n').nth(line as usize) else {
        return false;
    };
    let before: String = l.chars().take(col as usize).collect();
    if in_comment_or_string(&before) {
        return false;
    }
    let mut depth = 0i32;
    for c in before.chars().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => return true,
            '(' => depth -= 1,
            _ => {}
        }
    }
    false
}

/// Where completion should ask the checker: a member after `.`/`:` on something completion's
/// word list doesn't know (`self.`, `p.pulse.`, `target:`). Returns the word's start.
fn typed_member_at(text: &str, caret: usize, vocab: &Vocab) -> Option<usize> {
    let before: Vec<char> = text.chars().take(caret).collect();
    let mut start = before.len();
    while start > 0 && (before[start - 1].is_alphanumeric() || before[start - 1] == '_') {
        start -= 1;
    }
    let sep = *before.get(start.checked_sub(1)?)?;
    if sep != '.' && sep != ':' {
        return None;
    }
    let line_start = before[..start]
        .iter()
        .rposition(|&c| c == '\n')
        .map_or(0, |k| k + 1);
    let line: String = before[line_start..start - 1].iter().collect();
    if in_comment_or_string(&line) || (sep == ':' && line.trim_start().starts_with("function ")) {
        return None;
    }
    let mut r = start - 1;
    while r > 0 && (before[r - 1].is_alphanumeric() || before[r - 1] == '_' || before[r - 1] == '.')
    {
        r -= 1;
    }
    let recv: String = before[r..start - 1].iter().collect();
    if recv.is_empty() || recv.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let known = vocab.words.iter().any(|w| w.scope == recv);
    (!known).then_some(start)
}

/// The checker's members as completion rows, filtered by what is typed.
fn typed_items(list: &[Suggestion], recv_sep: &str, prefix: &str) -> Vec<Item> {
    let p = prefix.to_lowercase();
    let mut out: Vec<(u8, Item)> = list
        .iter()
        .filter_map(|s| {
            let l = s.name.to_lowercase();
            let rank = if l.starts_with(&p) {
                0
            } else if p.len() >= 2 && l.contains(&p) {
                1
            } else {
                return None;
            };
            let kind = match s.kind {
                SuggestKind::Field | SuggestKind::Local => WordKind::Field,
                SuggestKind::Method => WordKind::Method,
                SuggestKind::Function => WordKind::Function,
                SuggestKind::Keyword => WordKind::Keyword,
                SuggestKind::Type => WordKind::Global,
                SuggestKind::Module => WordKind::Namespace,
            };
            Some((
                rank,
                Item {
                    label: s.name.clone(),
                    insert: s.name.clone(),
                    kind,
                    full: format!("{recv_sep}{}", s.name),
                    detail: s.ty.clone(),
                    doc: s.doc.clone(),
                },
            ))
        })
        .filter(|(_, it)| it.label != prefix)
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.label.cmp(&b.1.label)));
    out.into_iter().map(|(_, it)| it).take(60).collect()
}

/// The receiver and separator before a member being typed: `self.props.` for `self.props.lu`.
fn receiver_text(text: &str, start: usize) -> String {
    let before: Vec<char> = text.chars().take(start).collect();
    let mut r = before.len().saturating_sub(1);
    while r > 0 && (before[r - 1].is_alphanumeric() || before[r - 1] == '_' || before[r - 1] == '.')
    {
        r -= 1;
    }
    before[r..].iter().collect()
}

/// The type problems to draw for a file: none while it has a syntax error (that one is shown
/// alone), and none where completion's own check already says the same.
fn shown_problems<'a>(doc: &Doc, types: &'a Types, lints: &[Lint]) -> Vec<&'a Problem> {
    if doc.syntax.is_some() {
        return Vec::new();
    }
    types
        .problems(&doc.path)
        .iter()
        .filter(|p| {
            !lints
                .iter()
                .any(|l| l.line as u32 == p.span.line && p.message.contains("not found"))
        })
        .collect()
}

/// Squiggles under the checker's problems (red errors, amber warnings), where the text is.
fn paint_type_marks(
    ui: &egui::Ui,
    galley: &egui::Galley,
    origin: Pos2,
    text: &str,
    problems: &[&Problem],
) {
    let painter = ui.painter();
    let clip = ui.clip_rect();
    for p in problems {
        let a = char_at(text, p.span.line, p.span.col);
        let b = if p.span.end_line == p.span.line && p.span.end_col > p.span.col {
            char_at(text, p.span.line, p.span.end_col)
        } else {
            char_at(text, p.span.line, u32::MAX)
        };
        let ra = galley.pos_from_cursor(CCursor::new(a));
        let rb = galley.pos_from_cursor(CCursor::new(b.max(a + 1)));
        let y = origin.y + ra.max.y - 1.0;
        if y < clip.top() || y > clip.bottom() + 4.0 {
            continue;
        }
        let x0 = origin.x + ra.min.x;
        let x1 = (origin.x + rb.min.x).max(x0 + 6.0);
        let color = if p.error { ERROR } else { LINT };
        let mut points = Vec::new();
        let mut x = x0;
        let mut up = true;
        while x < x1 {
            points.push(Pos2::new(x, if up { y - 2.0 } else { y }));
            x += 2.5;
            up = !up;
        }
        points.push(Pos2::new(x1, if up { y - 2.0 } else { y }));
        painter.add(egui::Shape::line(points, Stroke::new(1.2, color)));
    }
}

/// The tooltip over code: the type of the name and its docs (from the checker), and any
/// problem there.
fn type_tip(ui: &mut egui::Ui, hover: Option<&Hover>, problems: &[&Problem]) {
    ui.set_max_width(560.0);
    if let Some(h) = hover {
        let (name, ty) = h.text.split_once(": ").unwrap_or((&h.text, ""));
        let mono = FontId::monospace(12.5);
        let mut job = LayoutJob::default();
        job.append(name, 0.0, TextFormat::simple(mono.clone(), Color32::WHITE));
        if !ty.is_empty() {
            job.append(": ", 0.0, TextFormat::simple(mono.clone(), theme::TEXT_DIM));
            job.append(ty, 0.0, TextFormat::simple(mono, CALL));
        }
        job.wrap.max_width = 540.0;
        ui.label(job);
        if !h.doc.is_empty() {
            ui.add_space(2.0);
            ui.label(&h.doc);
        }
    }
    for p in problems {
        if hover.is_some() {
            ui.separator();
        }
        let (icon, color) = if p.error {
            ("✖", ERROR)
        } else {
            ("⚠", LINT)
        };
        ui.label(RichText::new(format!("{icon} {}", p.message)).color(color));
        ui.label(theme::dim(p.code.as_str()).small());
    }
}

/// The parameters of the call the caret is in, over the caret's line.
fn signature_popup(ui: &egui::Ui, s: &Signature, pos: Pos2) {
    egui::Area::new(egui::Id::new("script signature"))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_max_width(620.0);
                    let mono = FontId::monospace(12.5);
                    let plain = TextFormat::simple(mono.clone(), theme::TEXT);
                    let mut job = LayoutJob::default();
                    job.append(&s.name, 0.0, TextFormat::simple(mono.clone(), CALL));
                    job.append("(", 0.0, plain.clone());
                    for (k, p) in s.params.iter().enumerate() {
                        if k > 0 {
                            job.append(", ", 0.0, plain.clone());
                        }
                        if k == s.active {
                            let mut f = TextFormat::simple(mono.clone(), Color32::WHITE);
                            f.underline = Stroke::new(1.5, theme::ACCENT);
                            f.background = theme::ACCENT.gamma_multiply(0.18);
                            job.append(p, 0.0, f);
                        } else {
                            job.append(p, 0.0, TextFormat::simple(mono.clone(), theme::TEXT_DIM));
                        }
                    }
                    job.append(")", 0.0, plain.clone());
                    if !s.ret.is_empty() && s.ret != "()" {
                        job.append(": ", 0.0, plain);
                        job.append(&s.ret, 0.0, TextFormat::simple(mono, ENGINE));
                    }
                    ui.label(job);
                    if !s.doc.is_empty() {
                        ui.label(theme::dim(s.doc.as_str()).small());
                    }
                });
        });
}

/// The problems list (Roblox Studio's Script Analysis, Unreal's Compiler Results): every
/// file's type errors and warnings; a click opens the line.
fn problems_list(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab) {
    let mut open_at = None;
    egui::ScrollArea::vertical()
        .id_salt("script problems")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            if let Some(e) = &tab.types.failed {
                ui.label(RichText::new(format!("The type checker didn't start: {e}")).color(ERROR));
                return;
            }
            let mut files: Vec<&Report> = tab
                .types
                .reports
                .values()
                .filter(|r| !r.problems.is_empty())
                .collect();
            files.sort_by(|a, b| b.errors().cmp(&a.errors()).then(a.path.cmp(&b.path)));
            if files.is_empty() {
                ui.label(theme::dim(if tab.types.reports.is_empty() {
                    "Checking the scripts…".to_string()
                } else {
                    format!(
                        "✔ {} scripts, no problems: Luau's type checker found nothing wrong.",
                        tab.types.reports.len()
                    )
                }));
            }
            for r in files {
                ui.label(
                    RichText::new(format!(
                        "{}   {} error{}, {} warning{}",
                        r.path,
                        r.errors(),
                        if r.errors() == 1 { "" } else { "s" },
                        r.problems.len() - r.errors(),
                        if r.problems.len() - r.errors() == 1 {
                            ""
                        } else {
                            "s"
                        },
                    ))
                    .small()
                    .strong()
                    .color(theme::TEXT_DIM),
                );
                for p in &r.problems {
                    let (icon, color) = if p.error {
                        ("✖", ERROR)
                    } else {
                        ("⚠", LINT)
                    };
                    let place = match p.node {
                        Some(n) => format!("node {n}"),
                        None => format!("{}:{}", p.span.line + 1, p.span.col + 1),
                    };
                    let mut job = LayoutJob::default();
                    let mono = FontId::monospace(12.0);
                    job.append(
                        &format!("  {icon} "),
                        0.0,
                        TextFormat::simple(mono.clone(), color),
                    );
                    job.append(
                        &format!("{place:<8} "),
                        0.0,
                        TextFormat::simple(mono.clone(), theme::TEXT_DIM),
                    );
                    job.append(&p.message, 0.0, TextFormat::simple(mono, theme::TEXT));
                    let row = ui
                        .add(egui::Label::new(job).truncate().sense(egui::Sense::click()))
                        .on_hover_text(format!("{} ({}): {}", place, p.code, p.message));
                    if row.clicked() {
                        open_at = Some((r.path.clone(), p.span.line, p.span.col));
                    }
                }
            }
        });
    if let Some((path, line, col)) = open_at {
        if path.ends_with(".graph") {
            open_in_tab(world, &path, Some(line + 1));
        } else {
            open(world, tab, &path, Some(line + 1));
            let doc = &mut tab.docs[tab.current];
            doc.jump = Some(char_at(&doc.text, line, col));
        }
    }
}

// ----------------------------------------------------------------------------- tests

/// The Tests panel, as Unity's Test Runner and VS Code's test explorer: runs of the script
/// tests (`*.test.luau`, [`engine_script::testing`]) and what they found. A run needs the game
/// running, so Run in edit mode presses Play first and Stop after, as Unity's play mode tests
/// do.
#[derive(Default)]
pub struct TestsPanel {
    /// The bottom panel shows the tests (not the output or the problems).
    pub shown: bool,
    /// A run to start (`script.test`'s arguments) once the scripts run.
    pub pending: Option<Value>,
    /// Play was pressed for this run: Stop when it is over.
    started_play: bool,
    /// Frames the pending run has waited for the game to start.
    waited: u32,
    /// A run is going: ask how it does every frame.
    pub running: bool,
    /// The last `script.tests` answer (kept after Stop drops the VM that ran it).
    pub last: Value,
}

impl TestsPanel {
    /// The last run's results for `file`.
    fn results<'a>(&'a self, file: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
        self.last["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(move |r| r["file"] == file)
    }

    /// (passed, failed) in `file`'s last run, when it ran.
    fn counts(&self, file: &str) -> Option<(usize, usize)> {
        let mut any = false;
        let (mut passed, mut failed) = (0, 0);
        for r in self.results(file) {
            any = true;
            match r["status"].as_str() {
                Some("passed") => passed += 1,
                Some("failed") => failed += 1,
                _ => {}
            }
        }
        let broken = self.last["broken"]
            .as_array()
            .is_some_and(|b| b.iter().any(|b| b["file"] == file));
        (any || broken).then_some((passed, failed + usize::from(broken)))
    }

    /// Asks for a run (it starts once the game runs).
    pub fn run(&mut self, args: Value) {
        self.pending = Some(args);
        self.waited = 0;
        self.shown = true;
    }
}

/// A `describe(` or `it(` line of a test file.
#[derive(Debug, Clone, PartialEq)]
struct TestLine {
    /// 1-based.
    line: u32,
    describe: bool,
    /// For a describe, its `end)` line: the tests between are in it.
    end: u32,
}

/// The test file's `describe` and `it` lines (`.skip` and `.only` too).
fn test_lines(text: &str) -> Vec<TestLine> {
    let lines: Vec<&str> = text.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let code = l.trim_start();
        let describe = ["describe(", "describe.skip(", "describe.only("]
            .iter()
            .any(|p| code.starts_with(p));
        let it = ["it(", "it.skip(", "it.only("]
            .iter()
            .any(|p| code.starts_with(p));
        if !describe && !it {
            continue;
        }
        let end = if describe {
            lines[i + 1..]
                .iter()
                .position(|e| indent(e) == indent(l) && e.trim_start().starts_with("end"))
                .map_or(lines.len(), |k| i + 1 + k)
        } else {
            i
        };
        out.push(TestLine {
            line: i as u32 + 1,
            describe,
            end: end as u32 + 1,
        });
    }
    out
}

/// What a test line's mark shows: its test's status, or for a describe the worst of its tests'.
fn line_status(tests: &TestsPanel, file: &str, t: &TestLine) -> Option<String> {
    let statuses: Vec<&str> = tests
        .results(file)
        .filter(|r| {
            let line = r["line"].as_u64().unwrap_or(0) as u32;
            if t.describe {
                line > t.line && line < t.end
            } else {
                line == t.line
            }
        })
        .filter_map(|r| r["status"].as_str())
        .collect();
    [
        "running", "failed", "queued", "stopped", "passed", "skipped",
    ]
    .into_iter()
    .find(|s| statuses.contains(s))
    .map(str::to_string)
}

/// Starts a waiting run once the game runs (pressing Play for it in edit mode), follows the run
/// while it goes, and stops the game after it if it pressed Play.
fn tests_poll(world: &mut World, editor: &mut Editor, tab: &mut ScriptsTab, now: f64) {
    if let Some(args) = tab.tests.pending.clone() {
        if editor.mode != Mode::Play {
            // Saved first: the run reads the files.
            for i in 0..tab.docs.len() {
                if tab.docs[i].dirty() {
                    let current = std::mem::replace(&mut tab.current, i);
                    save(world, tab, now);
                    tab.current = current;
                }
            }
            tab.tests.started_play |= editor.mode == Mode::Edit;
            editor::play(world, editor);
            tab.tests.waited = 0;
            return;
        }
        tab.tests.waited += 1;
        // A couple of frames for the scene's scripts to start.
        if tab.tests.waited < 3 {
            return;
        }
        tab.tests.pending = None;
        match call_api(world, "script.test", args) {
            Ok(_) => {
                tab.tests.running = true;
                tab.tests.shown = true;
                tab.types.show_problems = false;
            }
            Err(e) => {
                tab.toast = Some((e, now + 5.0, true));
                if std::mem::take(&mut tab.tests.started_play) {
                    editor::stop(world, editor);
                }
            }
        }
    }
    if !tab.tests.running {
        return;
    }
    let Ok(v) = call_api(world, "script.tests", json!({})) else {
        return;
    };
    if v["run"] == 0 {
        // The game stopped under it (a new VM never ran it): keep what it got to.
        tab.tests.running = false;
        if let Some(results) = tab.tests.last["results"].as_array_mut() {
            for r in results {
                if r["status"] == "running" || r["status"] == "queued" {
                    r["status"] = json!("stopped");
                }
            }
        }
        tab.tests.last["state"] = json!("done");
        return;
    }
    let done = v["state"] != "running";
    tab.tests.last = v;
    if done {
        tab.tests.running = false;
        let l = &tab.tests.last;
        let (passed, failed) = (
            l["passed"].as_u64().unwrap_or(0),
            l["failed"].as_u64().unwrap_or(0),
        );
        let summary = format!(
            "Tests: {passed} passed, {failed} failed ({:.1} s of game time)",
            l["secs"].as_f64().unwrap_or(0.0)
        );
        let kind = if failed > 0 {
            OutKind::Error
        } else {
            OutKind::Note
        };
        push(tab, kind, summary, None);
        if std::mem::take(&mut tab.tests.started_play) {
            editor::stop(world, editor);
        }
    }
}

/// The Tests panel: Run all, the file's tests, Stop; each test with its status and time, and
/// under a failed one why, with the line (click to open it).
fn tests_list(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab) {
    let busy = tab.tests.running || tab.tests.pending.is_some();
    let current = tab
        .docs
        .get(tab.current)
        .map(|d| d.path.clone())
        .filter(|p| engine_script::testing::is_test_file(p));
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new("▶ Run all"))
            .on_hover_text(
                "Run every test file (*.test.luau) in the game; in edit mode this presses Play \
                 for the run and Stop after it",
            )
            .clicked()
        {
            tab.tests.run(json!({}));
        }
        if let Some(path) = &current
            && ui
                .add_enabled(!busy, egui::Button::new("▶ This file"))
                .on_hover_text(format!("Run {path}"))
                .clicked()
        {
            tab.tests.run(json!({"files": [path]}));
        }
        if ui
            .add_enabled(tab.tests.running, egui::Button::new("⏹ Stop"))
            .clicked()
        {
            let _ = call_api(world, "script.test", json!({"stop": true}));
        }
        let l = &tab.tests.last;
        if !l.is_null() {
            let n = |k: &str| l[k].as_u64().unwrap_or(0);
            let state = if tab.tests.running {
                format!("running… {:.1} s", l["secs"].as_f64().unwrap_or(0.0))
            } else {
                format!("{:.1} s of game time", l["secs"].as_f64().unwrap_or(0.0))
            };
            ui.add_space(10.0);
            ui.label(RichText::new(format!("✔ {} passed", n("passed"))).color(theme::PLAY));
            let failed = n("failed");
            ui.label(
                RichText::new(format!("✖ {failed} failed")).color(if failed > 0 {
                    ERROR
                } else {
                    theme::TEXT_DIM
                }),
            );
            if n("skipped") > 0 {
                ui.label(theme::dim(format!("{} skipped", n("skipped"))));
            }
            ui.label(theme::dim(&state));
        }
    });
    let mut open_at = None;
    // A failed test's run, if the Rewind tab recorded it.
    let recorded = world
        .get_resource::<engine_script::ScriptRewind>()
        .and_then(|r| r.span());
    let mut rewind_to = None;
    egui::ScrollArea::vertical()
        .id_salt("script tests")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let l = &tab.tests.last;
            if l.is_null() {
                ui.label(theme::dim(
                    "Tests are Luau files named name.test.luau: describe groups, it tests, \
                     expect checks (examples/lamp.test.luau). Each test runs in the game, so it \
                     can spawn things, wait, press E and check what the scripts did. Run all \
                     runs them; the ▶ beside a test in its file runs that one.",
                ));
                return;
            }
            let mono = FontId::monospace(12.0);
            for b in l["broken"].as_array().into_iter().flatten() {
                let file = b["file"].as_str().unwrap_or("");
                let line = b["line"].as_u64().map(|n| n as u32);
                let r = ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "✖ {file} didn't load: {}",
                            b["message"].as_str().unwrap_or("")
                        ))
                        .color(ERROR),
                    )
                    .truncate()
                    .sense(egui::Sense::click()),
                );
                if r.clicked() {
                    open_at = Some((file.to_string(), line.unwrap_or(1)));
                }
            }
            let mut file = "";
            for r in l["results"].as_array().into_iter().flatten() {
                let this = r["file"].as_str().unwrap_or("");
                if this != file {
                    file = this;
                    ui.add_space(3.0);
                    ui.label(RichText::new(file).small().strong().color(theme::TEXT_DIM));
                }
                let status = r["status"].as_str().unwrap_or("");
                let (icon, color) = match status {
                    "passed" => ("✔", theme::PLAY),
                    "failed" => ("✖", ERROR),
                    "running" => ("⏳", VALUE),
                    "skipped" => ("○", LINE_NO),
                    "stopped" => ("⏹", LINT),
                    _ => ("○", theme::TEXT_DIM),
                };
                let mut job = LayoutJob::default();
                job.append(
                    &format!("  {icon}  "),
                    0.0,
                    TextFormat::simple(FontId::proportional(13.0), color),
                );
                job.append(
                    r["title"].as_str().unwrap_or(""),
                    0.0,
                    TextFormat::simple(
                        FontId::proportional(13.0),
                        if status == "skipped" {
                            theme::TEXT_DIM
                        } else {
                            theme::TEXT
                        },
                    ),
                );
                if matches!(status, "passed" | "failed") {
                    job.append(
                        &format!("   {:.2} s", r["secs"].as_f64().unwrap_or(0.0)),
                        0.0,
                        TextFormat::simple(mono.clone(), LINE_NO),
                    );
                }
                let line = r["line"].as_u64().unwrap_or(1) as u32;
                let row = ui
                    .add(egui::Label::new(job).truncate().sense(egui::Sense::click()))
                    .on_hover_text(format!("{file}:{line}"));
                if row.clicked() {
                    open_at = Some((file.to_string(), line));
                }
                if let Some(message) = r["message"].as_str() {
                    let at = r["failed_at"].as_u64().map(|n| n as u32).unwrap_or(line);
                    let text = format!("        {message}   ({}:{at})", file);
                    let why = ui
                        .add(
                            egui::Label::new(RichText::new(text).font(mono.clone()).color(ERROR))
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(message);
                    if why.clicked() {
                        open_at = Some((file.to_string(), at));
                    }
                    let start = r["at"].as_f64().unwrap_or(0.0);
                    let end = start + r["secs"].as_f64().unwrap_or(0.0);
                    if status == "failed"
                        && recorded.is_some_and(|(a, b)| start >= a - 0.01 && end <= b + 0.01)
                    {
                        let rewind = ui
                            .horizontal(|ui| {
                                ui.add_space(30.0);
                                ui.small_button("⏪ Rewind to it").on_hover_text(
                                    "See what the scripts did in this test, at the moment it \
                                     failed (the Rewind tab)",
                                )
                            })
                            .inner;
                        if rewind.clicked() {
                            rewind_to = Some((start, end));
                        }
                    }
                }
            }
        });
    if let Some((path, line)) = open_at {
        open(world, tab, &path, Some(line));
    }
    if let Some((from, to)) = rewind_to {
        crate::rewind::open_at(world, from, to, to);
    }
}

/// The marks beside a test file's `describe` and `it` lines: ▶ to run it, or how it did.
fn paint_test_marks(
    ui: &egui::Ui,
    area: &Rect,
    lines: &[Rect],
    marks: &[(TestLine, Option<String>)],
    row_h: f32,
) {
    let painter = ui.painter();
    for (t, status) in marks {
        let Some(r) = lines.get(t.line as usize - 1) else {
            continue;
        };
        if r.bottom() < ui.clip_rect().top() || r.top() > ui.clip_rect().bottom() {
            continue;
        }
        let c = Pos2::new(area.left() + 24.0, r.center().y);
        let s = row_h * 0.3;
        match status.as_deref() {
            Some("passed") => {
                painter.circle_filled(c, s + 1.5, theme::PLAY.gamma_multiply(0.25));
                painter.line_segment(
                    [
                        c + Vec2::new(-s * 0.55, 0.0),
                        c + Vec2::new(-s * 0.1, s * 0.5),
                    ],
                    Stroke::new(2.0, theme::PLAY),
                );
                painter.line_segment(
                    [
                        c + Vec2::new(-s * 0.1, s * 0.5),
                        c + Vec2::new(s * 0.65, -s * 0.5),
                    ],
                    Stroke::new(2.0, theme::PLAY),
                );
            }
            Some("failed") => {
                painter.circle_filled(c, s + 1.5, ERROR);
                let w = s * 0.45;
                let stroke = Stroke::new(1.8, Color32::WHITE);
                painter.line_segment([c + Vec2::new(-w, -w), c + Vec2::new(w, w)], stroke);
                painter.line_segment([c + Vec2::new(-w, w), c + Vec2::new(w, -w)], stroke);
            }
            Some("running") | Some("queued") => {
                painter.circle_stroke(c, s, Stroke::new(2.0, VALUE));
            }
            _ => {
                // Not run: a play triangle.
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        c + Vec2::new(-s * 0.6, -s * 0.8),
                        c + Vec2::new(s * 0.8, 0.0),
                        c + Vec2::new(-s * 0.6, s * 0.8),
                    ],
                    if status.is_some() {
                        LINE_NO
                    } else {
                        theme::PLAY.gamma_multiply(0.75)
                    },
                    Stroke::NONE,
                ));
            }
        }
    }
}

/// Notes for a test file's lines after a run: each test's result on its `it` line, and why a
/// failed one failed on the line it stopped at.
fn test_notes(tests: &TestsPanel, file: &str) -> Vec<(u32, String, Color32)> {
    let mut out = Vec::new();
    for r in tests.results(file) {
        let line = r["line"].as_u64().unwrap_or(0) as u32;
        let secs = r["secs"].as_f64().unwrap_or(0.0);
        match r["status"].as_str() {
            Some("passed") => out.push((line, format!("✔ passed  {secs:.2} s"), theme::PLAY)),
            Some("failed") => {
                let at = r["failed_at"].as_u64().map(|n| n as u32).unwrap_or(line);
                let message = r["message"].as_str().unwrap_or("failed");
                if at != line {
                    out.push((line, format!("✖ failed at line {at}"), ERROR));
                }
                out.push((at, format!("✖ {message}"), ERROR));
            }
            Some("running") => out.push((line, "⏳ running".into(), VALUE)),
            _ => {}
        }
    }
    out
}

// ----------------------------------------------------------------------------- output

fn output(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab) {
    ui.horizontal(|ui| {
        let head = |text: &str, color: Color32| RichText::new(text).small().strong().color(color);
        let output_shown = !tab.types.show_problems && !tab.tests.shown;
        if ui
            .selectable_label(output_shown, head("OUTPUT", theme::TEXT_DIM))
            .clicked()
        {
            tab.types.show_problems = false;
            tab.tests.shown = false;
        }
        let errors = tab
            .output
            .iter()
            .filter(|l| l.kind == OutKind::Error)
            .count();
        if errors > 0 {
            ui.label(RichText::new(format!("✖ {errors}")).small().color(ERROR));
        }
        ui.add_space(8.0);
        let (e, w) = tab.types.counts();
        let color = if e > 0 {
            ERROR
        } else if w > 0 {
            LINT
        } else {
            theme::TEXT_DIM
        };
        if ui
            .selectable_label(
                tab.types.show_problems && !tab.tests.shown,
                head(&format!("PROBLEMS   ✖ {e}   ⚠ {w}"), color),
            )
            .on_hover_text("Luau's type checker on every script: type errors and warnings")
            .clicked()
        {
            tab.types.show_problems = true;
            tab.tests.shown = false;
        }
        ui.add_space(8.0);
        let last = &tab.tests.last;
        let (passed, failed) = (
            last["passed"].as_u64().unwrap_or(0),
            last["failed"].as_u64().unwrap_or(0),
        );
        let (text, color) = if tab.tests.running || tab.tests.pending.is_some() {
            ("TESTS   ⏳".to_string(), VALUE)
        } else if last.is_null() {
            ("TESTS".to_string(), theme::TEXT_DIM)
        } else if failed > 0 {
            (format!("TESTS   ✔ {passed}   ✖ {failed}"), ERROR)
        } else {
            (format!("TESTS   ✔ {passed}"), theme::PLAY)
        };
        if ui
            .selectable_label(tab.tests.shown, head(&text, color))
            .on_hover_text("The script tests (*.test.luau), run in the game")
            .clicked()
        {
            tab.tests.shown = true;
        }
        if output_shown {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Clear").clicked() {
                    tab.output.clear();
                }
            });
        }
    });
    if tab.tests.shown {
        tests_list(ui, world, tab);
        return;
    }
    if tab.types.show_problems {
        problems_list(ui, world, tab);
        return;
    }
    let bar_h = 26.0;
    let mut open_at = None;
    egui::ScrollArea::vertical()
        .id_salt("script output lines")
        .max_height((ui.available_height() - bar_h).max(20.0))
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            if tab.output.is_empty() {
                ui.label(theme::dim(
                    "Prints, warnings and errors from running scripts show here (click one to \
                     open its line). Press Play to run the scripts; type Luau below to run it \
                     in the game.",
                ));
            }
            for l in &tab.output {
                let color = match l.kind {
                    OutKind::Print => theme::TEXT,
                    OutKind::Warn => LINT,
                    OutKind::Error => ERROR,
                    OutKind::Command => theme::TEXT_DIM,
                    OutKind::Result => ENGINE,
                    OutKind::Note => theme::TEXT_DIM,
                };
                let shown = if l.count > 1 {
                    format!("{}   ×{}", l.text, l.count)
                } else {
                    l.text.clone()
                };
                let text = RichText::new(shown).monospace().color(color);
                match &l.at {
                    Some(at) => {
                        let r = ui
                            .add(egui::Label::new(text).sense(egui::Sense::click()))
                            .on_hover_text(format!("Open {}:{}", at.0, at.1));
                        if r.clicked() {
                            open_at = Some(at.clone());
                        }
                    }
                    None => {
                        ui.label(text);
                    }
                }
            }
        });
    if let Some((path, line)) = open_at {
        open(world, tab, &path, Some(line));
    }
    // The command bar: Luau in the live game.
    let id = egui::Id::new("script command bar");
    let focused = ui.memory(|m| m.has_focus(id));
    if focused && !tab.commands.is_empty() {
        let (up, down) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
            )
        });
        if up || down {
            let n = tab.commands.len();
            let at = match (tab.command_at, up) {
                (None, true) => Some(n - 1),
                (Some(i), true) => Some(i.saturating_sub(1)),
                (Some(i), false) if i + 1 < n => Some(i + 1),
                _ => None,
            };
            tab.command_at = at;
            tab.command = at.map(|i| tab.commands[i].clone()).unwrap_or_default();
        }
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(">").monospace().color(theme::ACCENT));
        let r = ui.add(
            egui::TextEdit::singleline(&mut tab.command)
                .id(id)
                .font(egui::TextStyle::Monospace)
                .hint_text("Luau in the game: return world.find(\"Lamp\").position")
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            tab.run_command = true;
            r.request_focus();
        }
    });
    if std::mem::take(&mut tab.run_command) && !tab.command.trim().is_empty() {
        let code = std::mem::take(&mut tab.command);
        tab.command_at = None;
        push(tab, OutKind::Command, format!("> {code}"), None);
        let result = call_api(world, "script.eval", json!({"code": code}));
        match result {
            Ok(v) => push(tab, OutKind::Result, show_value(&v), None),
            Err(e) => {
                let at = None;
                push(tab, OutKind::Error, e, at);
            }
        }
        if tab.commands.last() != Some(&code) {
            tab.commands.push(code);
        }
    }
}

/// A command's result as a line: strings bare, `[x, y, z]` as a vec3.
fn show_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "nil".into(),
        Value::Array(items) if items.len() == 3 && items.iter().all(Value::is_number) => {
            let n: Vec<String> = items
                .iter()
                .map(|x| format!("{:.3}", x.as_f64().unwrap_or(0.0)))
                .collect();
            format!("vec3({})", n.join(", "))
        }
        other => other.to_string(),
    }
}

// ----------------------------------------------------------------------------- debugging

/// The debugger in the tab: the stop it went to, the frame picked in the call stack, the
/// watches, and the answers for this stop (asked once per stop and frame, since a watch may do
/// more than read).
#[derive(Default)]
pub struct DebugState {
    /// Stop on errors nothing catches, where they are raised.
    pub break_errors: bool,
    /// Watch expressions (Luau), run in the picked frame at each stop.
    pub watches: Vec<String>,
    /// The call stack's frame shown (0: where it stopped).
    pub frame: usize,
    /// The stop the tab last went to.
    seen: u64,
    watch_new: String,
    answers: HashMap<String, Result<debug::Variable, String>>,
    answers_for: (u64, usize),
    /// The tab's breakpoints are in the running scripts; set them again.
    applied: bool,
    apply: bool,
    /// The gutter menu's line (1-based) and the condition typed in it.
    menu_line: u32,
    condition: String,
}

impl DebugState {
    /// The answer to `expr` at this stop, in frame `frame`.
    fn answer(
        &mut self,
        world: &mut World,
        stop: u64,
        frame: usize,
        expr: &str,
    ) -> &Result<debug::Variable, String> {
        if self.answers_for != (stop, frame) {
            self.answers.clear();
            self.answers_for = (stop, frame);
        }
        self.answers
            .entry(expr.to_string())
            .or_insert_with(|| debug::evaluate(world, frame, expr))
    }
}

/// Puts the tab's breakpoints in the running scripts. The editor's client attaches with the
/// first one (until then scripts run without the debugger's hooks) and stays for the Play.
fn apply_debugging(world: &mut World, tab: &ScriptsTab) {
    let any = tab.debug.break_errors || tab.docs.iter().any(|d| !d.breakpoints.is_empty());
    if !any && !debug::attached(world) {
        return;
    }
    debug::attach(world);
    debug::set_break_on_errors(world, tab.debug.break_errors);
    for doc in &tab.docs {
        let lines: Vec<(u32, Option<String>)> = doc
            .breakpoints
            .iter()
            .map(|(line, condition)| (*line, condition.clone()))
            .collect();
        debug::set_breakpoints_with(world, &doc.path, &lines);
    }
}

/// Keeps the running scripts' breakpoints the tab's, and goes to each stop: its file at its
/// line, in front (as Roblox Studio and Visual Studio bring the stopped script up), with a
/// note on the editor's status bar.
fn follow_debugger(world: &mut World) {
    let Some(mut tab) = world.remove_resource::<ScriptsTab>() else {
        return;
    };
    if world.contains_resource::<ScriptsHeld>() {
        tab.debug.applied = false;
        tab.debug.seen = 0;
    } else if !tab.debug.applied || std::mem::take(&mut tab.debug.apply) {
        apply_debugging(world, &tab);
        tab.debug.applied = true;
    }
    if let Some(stop) = debug::stopped(world)
        && stop.id != tab.debug.seen
    {
        tab.debug.seen = stop.id;
        tab.debug.frame = 0;
        if let Some(f) = stop.frames.iter().find(|f| openable(&f.path)) {
            let to = if f.path.ends_with(".graph") {
                if let Some(mut graphs) = world.remove_resource::<crate::graphs::GraphsTab>() {
                    crate::graphs::open(world, &mut graphs, &f.path);
                    world.insert_resource(graphs);
                }
                Tab::Graphs
            } else {
                open(world, &mut tab, &f.path, Some(f.line));
                Tab::Scripts
            };
            if let Some(mut dock) = world.get_resource_mut::<EditorDock>()
                && let Some(at) = dock.0.find_tab(&to)
            {
                let _ = dock.0.set_active_tab(at);
            }
        }
        let now = editor::now(world);
        let text = format!(
            "{}: the scripts wait and the world's time is held (F5 goes on)",
            stop_title(&stop)
        );
        if let Some(mut ed) = world.get_resource_mut::<Editor>() {
            ed.info(now, text);
        }
    }
    world.insert_resource(tab);
}

/// A frame's file the editor can show (not the engine's own Luau, nor the command bar's).
fn openable(path: &str) -> bool {
    (is_luau(path) || path.ends_with(".graph") || path.ends_with(".yarn"))
        && !path.starts_with("engine/")
}

/// Luau, which the type checker, lints and completion know (not a conversation or a quest).
fn is_luau(path: &str) -> bool {
    path.ends_with(".luau") || path.ends_with(".lua")
}

/// The compile check for a file of each kind: Luau's, a conversation's, a quest's.
fn check_text(path: &str, text: &str) -> Option<(u32, String)> {
    if path.ends_with(".yarn") {
        engine_script::story::check_yarn(text, path)
    } else if path.ends_with(".quest") {
        engine_script::story::check_quest(text)
    } else {
        editing::check(text)
    }
}

/// "Paused at a breakpoint in Lamp:update (lamp.luau:27)".
pub(crate) fn stop_title(stop: &StopView) -> String {
    let what = match (&stop.exception, stop.reason.as_str()) {
        (Some(_), _) => "Stopped on an error".to_string(),
        (None, "breakpoint") => "Paused at a breakpoint".into(),
        (None, "step") => "Paused after a step".into(),
        (None, "pause") => "Paused".into(),
        (None, other) => format!("Paused ({other})"),
    };
    match stop.frames.iter().find(|f| openable(&f.path)) {
        Some(f) => format!(
            "{what} in {} ({}:{})",
            f.name,
            f.path.rsplit('/').next().unwrap_or(&f.path),
            f.line
        ),
        None => what,
    }
}

/// F5, F10, F11 and Shift+F11 while stopped (taken before the editor's F5, Play/Stop).
fn debug_keys(ui: &egui::Ui, world: &mut World, stop: &StopView) {
    let key = |mods: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(mods, k));
    let go = if key(Modifiers::NONE, Key::F5) {
        Some(Go::Continue)
    } else if key(Modifiers::NONE, Key::F10) {
        Some(Go::StepOver)
    } else if key(Modifiers::SHIFT, Key::F11) {
        Some(Go::StepOut)
    } else if key(Modifiers::NONE, Key::F11) {
        Some(Go::StepIn)
    } else {
        None
    };
    if let Some(go) = go
        && (stop.live || go == Go::Continue)
    {
        debug::go(world, go);
    }
}

/// The strip over the code while stopped: where and why, and the buttons to go on.
fn stop_strip(ui: &mut egui::Ui, world: &mut World, stop: &StopView) {
    egui::Frame::new()
        .fill(STOP_STRIP)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let buttons = [
                    ("▶ Continue", "F5", Go::Continue),
                    ("Step over", "F10", Go::StepOver),
                    ("Step into", "F11", Go::StepIn),
                    ("Step out", "Shift+F11", Go::StepOut),
                ];
                for (label, key, go) in buttons {
                    let enabled = stop.live || go == Go::Continue;
                    let text = if go == Go::Continue {
                        RichText::new(label).color(theme::PLAY).strong()
                    } else {
                        RichText::new(label)
                    };
                    if ui
                        .add_enabled(enabled, egui::Button::new(text))
                        .on_hover_text(key)
                        .on_disabled_hover_text(
                            "The error ended this script's call: look at its values, then go on",
                        )
                        .clicked()
                    {
                        debug::go(world, go);
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new(stop_title(stop)).color(STOP).strong());
                if let Some(e) = &stop.exception {
                    ui.label(RichText::new(e).color(ERROR));
                } else {
                    ui.label(theme::dim("Other scripts wait, the world's time is held."));
                }
            });
        });
}

/// The stop's panel, as Visual Studio's and Roblox Studio's debugger windows: the call stack
/// (click a frame for its line and variables), the frame's variables (tables open up), the
/// watches and every breakpoint.
fn debug_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab, stop: &StopView) {
    let heading = |ui: &mut egui::Ui, text: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(text).small().strong().color(theme::TEXT_DIM));
    };
    egui::ScrollArea::vertical()
        .id_salt("script debugger")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Every row is cut to the panel's width ("…"), never widening it under the code.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            ui.set_max_width(ui.available_width());
            heading(ui, "CALL STACK");
            let mut pick = None;
            for (i, f) in stop.frames.iter().enumerate() {
                let file = f.path.rsplit('/').next().unwrap_or(&f.path);
                let mut job = LayoutJob::default();
                let mono = FontId::monospace(12.5);
                let arrow = if i == 0 { "▶ " } else { "   " };
                job.append(arrow, 0.0, fmt(&mono, STOP));
                let name_color = if openable(&f.path) {
                    theme::TEXT
                } else {
                    theme::TEXT_DIM
                };
                job.append(&f.name, 0.0, fmt(&mono, name_color));
                job.append(
                    &format!("  {file}:{}", f.line),
                    0.0,
                    fmt(&mono, theme::TEXT_DIM),
                );
                let r = ui.add(egui::Button::selectable(i == tab.debug.frame, job));
                if r.clicked() {
                    pick = Some(i);
                }
            }
            if let Some(i) = pick {
                tab.debug.frame = i;
                let f = &stop.frames[i];
                if openable(&f.path) && !f.path.ends_with(".graph") {
                    open(world, tab, &f.path, Some(f.line));
                }
            }
            let frame = tab.debug.frame.min(stop.frames.len().saturating_sub(1));

            heading(ui, "VARIABLES");
            for scope in debug::scopes(world, frame) {
                egui::CollapsingHeader::new(RichText::new(&scope.name).strong())
                    .id_salt(("script scope", frame, &scope.name))
                    .default_open(scope.name == "Locals")
                    .show(ui, |ui| {
                        variable_rows(ui, world, scope.reference, &scope.name, 0)
                    });
            }

            heading(ui, "WATCH");
            let mut remove = None;
            for i in 0..tab.debug.watches.len() {
                let expr = tab.debug.watches[i].clone();
                let answer = tab.debug.answer(world, stop.id, frame, &expr).clone();
                ui.horizontal(|ui| {
                    if ui
                        .small_button("✖")
                        .on_hover_text("Remove the watch")
                        .clicked()
                    {
                        remove = Some(i);
                    }
                    let width = ui.available_width() - 20.0;
                    match answer {
                        Ok(v) if v.reference != 0 => {
                            let (text, _) = variable_text(ui, &v, width);
                            egui::CollapsingHeader::new(text)
                                .id_salt(("script watch", &expr))
                                .show(ui, |ui| variable_rows(ui, world, v.reference, &expr, 1));
                        }
                        Ok(v) => {
                            let (text, cut) = variable_text(ui, &v, width);
                            let r = ui.label(text);
                            if cut {
                                r.on_hover_text(&v.value);
                            }
                        }
                        Err(e) => {
                            ui.label(RichText::new(format!("{expr}: {e}")).color(ERROR))
                                .on_hover_text(e);
                        }
                    }
                });
            }
            if let Some(i) = remove {
                tab.debug.watches.remove(i);
            }
            let r = ui.add(
                egui::TextEdit::singleline(&mut tab.debug.watch_new)
                    .font(egui::TextStyle::Monospace)
                    .hint_text("Add a watch: self.t * 2")
                    .desired_width(f32::INFINITY),
            );
            if r.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter))
                && !tab.debug.watch_new.trim().is_empty()
            {
                let w = std::mem::take(&mut tab.debug.watch_new).trim().to_string();
                tab.debug.watches.push(w);
            }

            heading(ui, "BREAKPOINTS");
            breakpoint_list(ui, world, tab);
        });
}

fn fmt(font: &FontId, color: Color32) -> TextFormat {
    TextFormat::simple(font.clone(), color)
}

/// `name = value`, colored as the code is; a value too long for `width` points is cut with "…"
/// (true when cut: hover shows it whole).
fn variable_text(ui: &egui::Ui, v: &debug::Variable, width: f32) -> (LayoutJob, bool) {
    let mono = FontId::monospace(12.5);
    let em = ui.fonts_mut(|f| f.glyph_width(&mono, '0')).max(1.0);
    let room = ((width / em) as usize)
        .saturating_sub(v.name.chars().count() + 3)
        .max(6);
    let cut = v.value.chars().count() > room;
    let value: String = if cut {
        v.value.chars().take(room - 1).chain(['…']).collect()
    } else {
        v.value.clone()
    };
    let mut job = LayoutJob::default();
    let name_color = if v.name == "self" { SELF } else { theme::TEXT };
    job.append(&v.name, 0.0, fmt(&mono, name_color));
    job.append(" = ", 0.0, fmt(&mono, LINE_NO));
    let value_color = match v.kind.as_str() {
        "number" | "integer" => NUMBER,
        "string" => STRING,
        "boolean" | "nil" => KEYWORD,
        "vec3" | "quat" => ENGINE,
        "function" => CALL,
        _ => theme::TEXT_DIM,
    };
    job.append(&value, 0.0, fmt(&mono, value_color));
    (job, cut)
}

/// A scope's variables or a table's entries; tables open up (their open state kept by the
/// path of names, so it stays from step to step).
fn variable_rows(ui: &mut egui::Ui, world: &World, reference: usize, path: &str, depth: usize) {
    let vars = debug::children(world, reference);
    if vars.is_empty() {
        ui.label(theme::dim("(none)"));
    }
    for v in vars.into_iter().take(300) {
        let at = format!("{path}.{}", v.name);
        // Both kinds of row start after the open/close arrow's room.
        let width = ui.available_width() - 20.0;
        let (text, cut) = variable_text(ui, &v, width);
        let r = if v.reference != 0 && depth < 8 {
            egui::CollapsingHeader::new(text)
                .id_salt(("script variable", &at))
                .show(ui, |ui| {
                    variable_rows(ui, world, v.reference, &at, depth + 1)
                })
                .header_response
        } else {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.label(text)
            })
            .inner
        };
        if cut {
            r.on_hover_ui(|ui| {
                ui.set_max_width(520.0);
                ui.label(RichText::new(&v.value).monospace());
            });
        }
    }
}

/// Every open file's breakpoints, with their conditions and how often they stopped.
fn breakpoint_list(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab) {
    let mut go_to = None;
    let mut remove = None;
    for (d, doc) in tab.docs.iter().enumerate() {
        let hits: HashMap<u32, u64> = debug::breakpoints(world, &doc.path)
            .into_iter()
            .map(|b| (b.line, b.hits))
            .collect();
        for (line, condition) in &doc.breakpoints {
            ui.horizontal(|ui| {
                if ui.small_button("✖").on_hover_text("Remove").clicked() {
                    remove = Some((d, *line));
                }
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.5, BREAKPOINT);
                let mut text = format!("{}:{line}", doc.name());
                if let Some(c) = condition {
                    text.push_str(&format!("  when {c}"));
                }
                if let Some(n) = hits.get(line).filter(|n| **n > 0) {
                    text.push_str(&format!("  · {n} hit{}", if *n == 1 { "" } else { "s" }));
                }
                if ui
                    .add(
                        egui::Label::new(RichText::new(text).monospace())
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text("Open its line")
                    .clicked()
                {
                    go_to = Some((doc.path.clone(), *line));
                }
            });
        }
    }
    if tab.docs.iter().all(|d| d.breakpoints.is_empty()) {
        ui.label(theme::dim("Click left of a line number to stop there."));
    }
    if let Some((d, line)) = remove {
        tab.docs[d].breakpoints.remove(&line);
        tab.debug.apply = true;
    }
    if let Some((path, line)) = go_to {
        open(world, tab, &path, Some(line));
    }
}

/// A click in the gutter: a breakpoint on that line (1-based), or none again.
fn toggle_breakpoint(doc: &mut Doc, debug: &mut DebugState, line: u32) {
    if doc.breakpoints.remove(&line).is_none() {
        doc.breakpoints.insert(line, None);
    }
    debug.apply = true;
}

/// The gutter's right-click menu: a breakpoint, one with a condition, or a logpoint.
fn gutter_menu(ui: &mut egui::Ui, world: &mut World, doc: &mut Doc, debug: &mut DebugState) {
    let line = debug.menu_line;
    ui.set_min_width(260.0);
    let has = doc.breakpoints.contains_key(&line);
    let label = if has {
        "Remove the breakpoint"
    } else {
        "Add a breakpoint (F9)"
    };
    if ui.button(label).clicked() {
        toggle_breakpoint(doc, debug, line);
        ui.close();
    }
    ui.label(theme::dim("Stop only when (Luau, in the line's scope):"));
    let r = ui.add(
        egui::TextEdit::singleline(&mut debug.condition)
            .font(egui::TextStyle::Monospace)
            .hint_text("self.t > 5")
            .desired_width(f32::INFINITY),
    );
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if (ui.button("Set the conditional breakpoint").clicked() || enter)
        && !debug.condition.trim().is_empty()
    {
        doc.breakpoints
            .insert(line, Some(debug.condition.trim().to_string()));
        debug.apply = true;
        ui.close();
    }
    ui.separator();
    let label = if doc.logpoints.contains_key(&line) {
        "Stop showing its values"
    } else {
        "Show its values live (Shift+click)"
    };
    if ui.button(label).clicked() {
        toggle_logpoint(world, doc, line as usize - 1);
        ui.close();
    }
}

/// The name under the pointer in the code, with what leads to it (`self.props.period`), to
/// show its value while stopped.
fn expression_at(text: &str, char_index: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if !chars.get(char_index).is_some_and(|c| word(*c)) {
        return None;
    }
    let mut end = char_index;
    while end < chars.len() && word(chars[end]) {
        end += 1;
    }
    let mut start = char_index;
    while start > 0 && (word(chars[start - 1]) || chars[start - 1] == '.') {
        start -= 1;
    }
    let expr: String = chars[start..end].iter().collect();
    let expr = expr.trim_start_matches('.').to_string();
    const KEYWORDS: &[&str] = &[
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
        "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
        "continue", "export", "type",
    ];
    let first = expr.split('.').next().unwrap_or("");
    (!expr.is_empty()
        && !first.starts_with(|c: char| c.is_ascii_digit())
        && !KEYWORDS.contains(&first)
        && !expr.split('.').any(str::is_empty))
    .then_some(expr)
}

// ----------------------------------------------------------------------------- the Details panel

/// What the Details panel keeps for scripts between frames.
#[derive(Default)]
pub struct PropsPanel {
    /// Scene objects (by [`SceneOrder`]) whose script values Stop keeps, as Unreal's Keep
    /// Simulation Changes: their props as they were last frame.
    keep: BTreeMap<u64, Option<Value>>,
    /// A list prop's text while it is typed (by entity and prop).
    typing: HashMap<(Entity, String), String>,
    /// Each file's props as it last loaded, shown while it has a mistake.
    good: HashMap<String, Vec<Prop>>,
    /// A file and line to show once the panel is drawn (a method just written for a signal).
    open_after: Option<(String, u32)>,
}

/// What a prop's row asks for.
enum RowAction {
    Set(Value),
    /// Back to the script's default.
    Reset,
    /// Show its line in the Scripts tab.
    Open(u32),
}

/// A Script component in the Details panel (inspector.rs), as Unity's inspector shows a
/// MonoBehaviour's fields and Unreal its Instance Editable variables: the file (pick another,
/// or open it), Enabled, and each prop the script declares (`engine_script::props`) as a field
/// of its kind, in its groups, with its comment as the tooltip. A value set here overrides the
/// script's default for this object: bold, with the blue bar of an override (Unity's), and ↺ or
/// right-click puts the default back (Unreal's reset arrow). While playing, changes reach the
/// running script at once (`on_props`), the script's own values show live under its props, and
/// Keep after Stop keeps what was tuned.
pub fn details(
    ui: &mut egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    entity: Entity,
    value: &Value,
) {
    let path = value["path"].as_str().unwrap_or_default().to_string();
    let file = path.rsplit('/').next().unwrap_or(&path).to_string();
    let playing = editor.is_playing();
    let mut after = value.clone();
    let mut open_at: Option<Option<u32>> = None;

    ui.horizontal(|ui| {
        let shown = if path.is_empty() {
            "Choose a script…".to_string()
        } else {
            path.clone()
        };
        egui::ComboBox::from_id_salt(("script file", entity))
            .selected_text(RichText::new(format!("📜 {shown}")).monospace())
            .width((ui.available_width() - 62.0).max(80.0))
            .height(360.0)
            .show_ui(ui, |ui| {
                for f in engine_script::props::files(world) {
                    if ui.selectable_label(f == path, &f).clicked() && f != path {
                        after["path"] = json!(f);
                        // Another script: its own defaults.
                        after["props"] = json!({});
                    }
                }
            });
        if ui
            .add_enabled(!path.is_empty(), egui::Button::new("Open"))
            .on_hover_text("Show the file in the Scripts tab")
            .clicked()
        {
            open_at = Some(None);
        }
    });
    let mut enabled = value["enabled"].as_bool().unwrap_or(true);
    if ui
        .checkbox(&mut enabled, "Enabled")
        .on_hover_text("While off, the script's hooks and tasks pause (its state stays)")
        .changed()
    {
        after["enabled"] = json!(enabled);
    }
    if path.is_empty() {
        commit_script(world, editor, entity, value, after);
        return;
    }

    // What keeps it from running: a file that doesn't load, or an error while playing.
    let schema = engine_script::props::of(world, &path);
    let marks = editing::file_marks(world, &path);
    let problem = match &schema {
        Err(e) => Some((error_line(e), message_gist(e))),
        Ok(_) => marks
            .error
            .as_ref()
            .or(marks.fault.as_ref())
            .map(|m| (m.line, m.message.clone())),
    };
    if let Some((line, message)) = problem {
        let at = line.map(|l| format!("{file}:{l}: ")).unwrap_or_default();
        let r = ui.add(
            egui::Label::new(RichText::new(format!("✖ {at}{message}")).color(ERROR))
                .wrap()
                .sense(egui::Sense::click()),
        );
        if r.on_hover_text("Open its line").clicked() {
            open_at = Some(line);
        }
    }

    // A file with a mistake keeps the fields it had (as the running game keeps its old code).
    let loaded = schema.is_ok();
    let props = {
        let mut tab = world.get_resource_mut::<ScriptsTab>();
        match (schema, tab.as_deref_mut()) {
            (Ok(props), Some(tab)) => {
                tab.props.good.insert(path.clone(), props.clone());
                props
            }
            (Ok(props), None) => props,
            (Err(_), tab) => tab
                .and_then(|t| t.props.good.get(&path).cloned())
                .unwrap_or_default(),
        }
    };
    let shown: Vec<&Prop> = props
        .iter()
        .filter(|p| !p.hidden && !matches!(p.kind, PropKind::Other(_)))
        .collect();
    if shown.is_empty() && loaded && problem_free(&marks) {
        ui.label(theme::dim(
            "No props: settings the script reads as self.props.<name> show here once its \
             props table declares them.",
        ));
    } else if !loaded && !shown.is_empty() {
        ui.label(theme::dim("As they were before the mistake:"));
    }
    let names = if shown.iter().any(|p| has_entity(p)) {
        scene_names(world)
    } else {
        Vec::new()
    };
    let overrides = value["props"].as_object().cloned().unwrap_or_default();
    let mut actions: Vec<(String, RowAction)> = Vec::new();
    {
        let mut typing = world
            .get_resource_mut::<ScriptsTab>()
            .map(|mut t| std::mem::take(&mut t.props.typing))
            .unwrap_or_default();
        let mut row_ctx = RowCtx {
            entity,
            names: &names,
            typing: &mut typing,
        };
        // Props without a group first, then each group (Godot's and Unreal's categories).
        let mut groups: Vec<Option<&str>> = Vec::new();
        for p in &shown {
            if !groups.contains(&p.group.as_deref()) {
                groups.push(p.group.as_deref());
            }
        }
        groups.sort_by_key(|g| g.is_some());
        for group in groups {
            let mut rows = |ui: &mut egui::Ui| {
                for p in shown.iter().filter(|p| p.group.as_deref() == group) {
                    if let Some(a) = prop_row(ui, &mut row_ctx, p, overrides.get(&p.name)) {
                        actions.push((p.name.clone(), a));
                    }
                }
            };
            match group {
                None => rows(ui),
                Some(name) => {
                    egui::CollapsingHeader::new(RichText::new(name).strong().color(theme::TEXT))
                        .id_salt(("script group", entity, name))
                        .default_open(true)
                        .show(ui, rows);
                }
            }
        }
        if let Some(mut t) = world.get_resource_mut::<ScriptsTab>() {
            t.props.typing = typing;
        }
    }
    for (name, action) in actions {
        match action {
            RowAction::Set(v) => {
                let default = props.iter().find(|p| p.name == name).map(|p| &p.default);
                if let Some(map) = after["props"].as_object_mut() {
                    // The default again is no override (the scene stays clean, as Unity's).
                    if default.is_some_and(|d| same(d, &v)) {
                        map.remove(&name);
                    } else {
                        map.insert(name, v);
                    }
                } else {
                    after["props"] = json!({ name: v });
                }
            }
            RowAction::Reset => {
                if let Some(map) = after["props"].as_object_mut() {
                    map.remove(&name);
                }
            }
            RowAction::Open(line) => open_at = Some(Some(line)),
        }
    }

    // Its tool buttons (`@button` methods), before Play too.
    if loaded {
        buttons_section(ui, world, editor, entity, &path);
    }

    // Its signals and who hears them (Godot's signal connections, Unity's events).
    let signals = engine_script::props::declared(world, &path)
        .map(|d| d.signals)
        .unwrap_or_default();
    if let Some(at) = signals_section(ui, world, entity, &signals, &mut after) {
        open_at = Some(Some(at));
    }
    if let Some((file, line)) = heard_section(ui, world, entity) {
        open_in_tab(world, &file, Some(line));
    }
    if let Some(Ok(m)) = engine_script::props::declared(world, &path)
        .ok()
        .and_then(|d| d.machine)
    {
        machine_section(ui, world, entity, &m, playing);
    }

    if playing {
        live_values(ui, world, entity);
        keep_toggle(ui, world, entity);
    }
    commit_script(world, editor, entity, value, after);
    if let Some(line) = open_at {
        open_in_tab(world, &path, line);
    }
    if let Some((file, line)) = world
        .get_resource_mut::<ScriptsTab>()
        .and_then(|mut t| t.props.open_after.take())
    {
        open_in_tab(world, &file, Some(line));
    }
}

// ----------------------------------------------------------------------------- state machines

/// The state machine panel beside the code (`crate::states` draws the diagram).
#[derive(Default)]
pub struct MachinePanel {
    /// Closed with its ✖ or the States button (it opens for every script with states).
    pub hidden: bool,
    /// The open script has a states table.
    has: bool,
    hovered: Option<Pick>,
    pub selected: Option<Pick>,
    /// Showing the machine as it was after this change of the log (its time and state),
    /// PlayMaker's Debug Flow; None: live.
    pub scrub: Option<(f64, String)>,
    /// The state a right-click opened the breakpoint menu on.
    menu: Option<String>,
    /// The breakpoint the game paused on.
    pub hit: Option<Hit>,
}

/// Pauses the game when a state machine reaches a breakpoint set in the States panel, selects
/// the object and shows its script's machine as it was then.
fn pause_on_state_breaks(world: &mut World) {
    let Some(hit) = world
        .get_resource_mut::<StateBreakpoints>()
        .and_then(|mut b| std::mem::take(&mut b.hits).into_iter().next())
    else {
        return;
    };
    let t = editor::now(world);
    let name = world
        .get::<Name>(hit.entity)
        .map(|n| n.as_str().to_string())
        .unwrap_or_else(|| format!("{}", hit.entity));
    let paused = world.resource_scope(|world, mut ed: Mut<Editor>| {
        if ed.mode != Mode::Play {
            return false;
        }
        editor::pause(world, &mut ed);
        ed.select(Some(hit.entity));
        let verb = if hit.kind == "exit" {
            "left"
        } else {
            "entered"
        };
        ed.info(
            t,
            format!(
                "Paused: {name} {verb} {} ({}). Play goes on.",
                hit.state, hit.why
            ),
        );
        true
    });
    if !paused {
        return;
    }
    if hit.path.ends_with(".luau") {
        open_in_tab(world, &hit.path, None);
    }
    let mut tab = world.resource_mut::<ScriptsTab>();
    tab.machine.hidden = false;
    tab.machine.scrub = None;
    tab.machine.hit = Some(hit);
}

/// The machine `path`'s class declares (None: no states table), or why it doesn't run.
fn machine_of(world: &mut World, path: &str) -> Option<Result<Machine, MachineProblem>> {
    engine_script::props::declared(world, path)
        .ok()
        .and_then(|d| d.machine)
}

/// The entity whose run of `path` to show: a selected one, else the first.
fn running_entity(world: &mut World, path: &str, selection: &[Entity]) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Script)>();
    let runs: Vec<Entity> = q
        .iter(world)
        .filter(|(_, s)| s.path == path && s.enabled)
        .map(|(e, _)| e)
        .collect();
    selection
        .iter()
        .copied()
        .find(|e| runs.contains(e))
        .or_else(|| runs.iter().copied().min())
}

/// Beside the code: the script's states and transitions, live while playing, and the log of
/// its changes. A click on a state or a transition goes to its line.
fn states_panel(
    ui: &mut egui::Ui,
    world: &mut World,
    tab: &mut ScriptsTab,
    machine: Result<Machine, MachineProblem>,
    selection: &[Entity],
    paused: bool,
) {
    let path = tab.docs[tab.current].path.clone();
    let entity = running_entity(world, &path, selection);
    let live = entity.and_then(|e| engine_script::states::live(world, e));
    if !paused {
        tab.machine.hit = None;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("STATES").strong().color(theme::TEXT));
        match (&live, entity) {
            (Some(l), Some(e)) => {
                let name = world
                    .get::<Name>(e)
                    .map(|n| n.as_str().to_string())
                    .unwrap_or_else(|| format!("{e}"));
                ui.label(RichText::new(name).color(theme::TEXT));
                if !l.current.is_empty() {
                    ui.label(theme::dim("in"));
                    ui.label(
                        RichText::new(l.current.join(" + "))
                            .color(theme::PLAY)
                            .strong(),
                    );
                }
            }
            _ if tab.playing => {
                ui.label(theme::dim("no entity runs this file"));
            }
            _ => {
                ui.label(theme::dim("Press Play to watch it run"));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("✖")
                .on_hover_text("Hide (the States button shows it again)")
                .clicked()
            {
                tab.machine.hidden = true;
            }
        });
    });
    let m = match machine {
        Err(p) => {
            ui.add_space(8.0);
            let r = ui.add(
                egui::Label::new(
                    RichText::new(format!("✖ line {}: {}", p.line, p.message)).color(ERROR),
                )
                .wrap()
                .sense(egui::Sense::click()),
            );
            if r.on_hover_text("Open its line").clicked() {
                open(world, tab, &path, Some(p.line));
            }
            return;
        }
        Ok(m) => m,
    };
    // Paused on a breakpoint: what reached it.
    if let Some(hit) = &tab.machine.hit {
        let verb = if hit.kind == "exit" {
            "left"
        } else {
            "entered"
        };
        egui::Frame::new()
            .fill(crate::states::BREAK.gamma_multiply(0.18))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("⏸ Paused:")
                            .strong()
                            .color(crate::states::BREAK),
                    );
                    ui.label(
                        RichText::new(format!("{verb} {} ({})", hit.state, hit.why))
                            .color(theme::TEXT),
                    );
                    ui.label(theme::dim("Play goes on, Step one frame."));
                });
            });
    }
    // Ended in a final state at the outer level: nothing changes it until a `go`.
    if let Some(l) = live
        .as_ref()
        .filter(|l| l.over && tab.machine.scrub.is_none())
    {
        egui::Frame::new()
            .fill(theme::PLAY.gamma_multiply(0.14))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("✔ Ended:").strong().color(theme::PLAY));
                    ui.label(
                        RichText::new(format!(
                            "it reached {}, a final state",
                            l.current().unwrap_or_default()
                        ))
                        .color(theme::TEXT),
                    );
                    ui.label(theme::dim("self:go(state) starts it again."));
                });
            });
    }
    // Showing an earlier moment of the log: which, and the way back to live.
    let shown = tab.machine.scrub.as_ref().and_then(|(t, to)| {
        live.as_ref()?
            .log
            .iter()
            .position(|c| c.t == *t && c.to == *to)
    });
    if tab.machine.scrub.is_some() && shown.is_none() {
        tab.machine.scrub = None;
    }
    if let (Some(k), Some(l)) = (shown, &live) {
        let n = l.log.len();
        let mut to = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("⏪").color(theme::ACCENT));
            ui.label(
                RichText::new(format!(
                    "As it was after change {} of {n}, at {:.2} s",
                    k + 1,
                    l.log[k].t
                ))
                .color(theme::TEXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Live")
                    .on_hover_text("Back to now")
                    .clicked()
                {
                    tab.machine.scrub = None;
                }
                if ui
                    .add_enabled(k + 1 < n, egui::Button::new("Later").small())
                    .clicked()
                {
                    to = Some(k + 1);
                }
                if ui
                    .add_enabled(k > 0, egui::Button::new("Earlier").small())
                    .clicked()
                {
                    to = Some(k - 1);
                }
            });
        });
        if let Some(k) = to {
            tab.machine.scrub = Some((l.log[k].t, l.log[k].to.clone()));
        }
    }
    let then: Option<Live> = match (shown, &live) {
        (Some(k), Some(l)) => Some(l.as_of(k, &m)),
        _ => live.clone(),
    };
    let breaks = world
        .get_resource::<StateBreakpoints>()
        .and_then(|b| b.of(&path).cloned());
    let log_h = if live.is_some() { 150.0 } else { 0.0 };
    let h = (ui.available_height() - log_h - 8.0).max(140.0);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::click());
    let placed = crate::states::layout_for(
        &m,
        &BTreeMap::new(),
        Some(rect.width() / rect.height().max(1.0)),
    );
    let (hits, _) = crate::states::fitted(
        ui,
        rect,
        &crate::states::Diagram {
            machine: &m,
            placed: &placed,
            live: then.as_ref(),
            selected: tab.machine.selected.as_ref(),
            hovered: tab.machine.hovered.as_ref(),
            breaks: breaks.as_ref(),
        },
    );
    for (pick, r) in &hits {
        if let Pick::State(name) = pick {
            tab.drawn_at.insert(format!("state {name}"), *r);
        }
    }
    tab.machine.hovered = resp.hover_pos().and_then(|p| crate::states::hit(&hits, p));
    let line_of = |pick: &Pick| match pick {
        Pick::State(name) => m.state(name).map_or(0, |s| s.line),
        Pick::Transition(k) => m.transitions.get(*k).map_or(0, |t| t.line),
    };
    if let Some(pick) = tab.machine.hovered.clone() {
        let tip = match &pick {
            Pick::State(name) => {
                let st = m.state(name);
                let mut lines = vec![format!("state {name}")];
                if let Some(st) = st {
                    if !st.doc.is_empty() {
                        lines.push(st.doc.clone());
                    }
                    if m.is_group(name) && st.parallel {
                        lines.push("a parallel group: all its states run at once".into());
                    } else if m.is_group(name) {
                        lines.push(format!(
                            "a group: starts in {}{}",
                            st.initial.clone().unwrap_or_default(),
                            if st.deep {
                                "; with deep history it goes back to where it was, all the way in"
                            } else if st.history {
                                "; with history it goes back to where it was"
                            } else {
                                ""
                            }
                        ));
                    }
                    if m.is_group(name)
                        && m.transitions.iter().any(|t| {
                            t.from.as_deref() == Some(name.as_str())
                                && matches!(t.trigger, engine_script::states::Trigger::Done)
                        })
                    {
                        lines.push(if st.parallel {
                            "done when every region reaches a final state".into()
                        } else {
                            "done when it reaches a final state".into()
                        });
                    }
                    if st.is_final {
                        lines.push("final: reaching it ends its group".into());
                    }
                    for h in &st.hooks {
                        lines.push(format!("{h}_{name}"));
                    }
                }
                if let Some(secs) = live.as_ref().and_then(|l| l.secs_in(name)) {
                    lines.push(format!("active for {secs:.1} s"));
                }
                lines.join("\n")
            }
            Pick::Transition(k) => m
                .transitions
                .get(*k)
                .map(|t| {
                    format!(
                        "{} ➡ {}: {}",
                        t.from.as_deref().unwrap_or("any state"),
                        t.to,
                        t.label()
                    )
                })
                .unwrap_or_default(),
        };
        let line = line_of(&pick);
        let more = if matches!(pick, Pick::State(_)) {
            "\nright-click: pause the game when it starts or ends"
        } else {
            ""
        };
        resp.clone().on_hover_text(if line > 0 {
            format!("{tip}\nline {line}: click to go there{more}")
        } else {
            format!("{tip}{more}")
        });
    }
    // Breakpoints: right-click a state.
    if resp.secondary_clicked() {
        tab.machine.menu = match &tab.machine.hovered {
            Some(Pick::State(name)) => Some(name.clone()),
            _ => None,
        };
    }
    if let Some(name) = tab.machine.menu.clone() {
        resp.context_menu(|ui| {
            ui.label(RichText::new(format!("state {name}")).strong());
            for (exit, what) in [(false, "starts"), (true, "ends")] {
                let on = breaks.as_ref().is_some_and(|b| {
                    if exit {
                        b.exit.contains(&name)
                    } else {
                        b.enter.contains(&name)
                    }
                });
                let label = format!(
                    "{}Pause the game when it {what}",
                    if on { "✔ " } else { "" }
                );
                if ui.button(label).clicked() {
                    world
                        .resource_mut::<StateBreakpoints>()
                        .set(&path, &name, exit, !on);
                    ui.close();
                }
            }
        });
    }
    if resp.clicked()
        && let Some(pick) = tab.machine.hovered.clone()
    {
        let line = line_of(&pick);
        tab.machine.selected = Some(pick);
        if line > 0 {
            open(world, tab, &path, Some(line));
        }
    }
    if let Some(l) = &live {
        ui.separator();
        // The changes, and beside them the script's values as they were after the one shown.
        let picked = ui
            .horizontal_top(|ui| {
                let values_w = (ui.available_width() * 0.4).min(320.0);
                let log_w = ui.available_width() - values_w - 14.0;
                let picked = ui
                    .allocate_ui(Vec2::new(log_w, log_h - 10.0), |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("CHANGES").small().color(theme::TEXT_DIM))
                                .on_hover_text(
                                    "Click a change to see the machine as it was after it",
                                );
                            egui::ScrollArea::vertical()
                                .id_salt("state log")
                                .max_height(log_h - 30.0)
                                .show(ui, |ui| crate::states::log_rows(ui, l, 64, shown))
                                .inner
                        })
                        .inner
                    })
                    .inner;
                ui.separator();
                ui.vertical(|ui| {
                    let what = if shown.is_some() {
                        "VALUES THEN"
                    } else {
                        "VALUES NOW"
                    };
                    ui.label(RichText::new(what).small().color(theme::TEXT_DIM))
                        .on_hover_text(
                            "The script's props and fields, as they were right after the change \
                             shown above (each change keeps them)",
                        );
                    egui::ScrollArea::vertical()
                        .id_salt("state values")
                        .max_height(log_h - 30.0)
                        .show(ui, |ui| crate::states::value_rows(ui, l, shown));
                });
                picked
            })
            .inner;
        if let Some(k) = picked {
            tab.machine.scrub = Some((l.log[k].t, l.log[k].to.clone()));
        }
    }
}

/// The Details panel's state machine: the diagram, live while playing, and the last changes.
fn machine_section(ui: &mut egui::Ui, world: &World, entity: Entity, m: &Machine, playing: bool) {
    egui::CollapsingHeader::new(RichText::new("State machine").strong().color(theme::TEXT))
        .id_salt(("script states", entity))
        .default_open(true)
        .show(ui, |ui| {
            let live = playing
                .then(|| engine_script::states::live(world, entity))
                .flatten();
            match live.as_ref().and_then(|l| l.current().map(|c| (c, l))) {
                Some((c, l)) => {
                    ui.horizontal(|ui| {
                        ui.label(theme::dim(if l.over { "Ended in" } else { "In" }));
                        ui.label(
                            RichText::new(l.current.join(" + "))
                                .color(theme::PLAY)
                                .strong(),
                        );
                        if let Some(secs) = l.secs_in(c) {
                            ui.label(theme::dim(format!("for {secs:.1} s")));
                        }
                    });
                }
                None => {
                    ui.label(theme::dim(if playing {
                        "Not running (an error stopped it?)"
                    } else {
                        "Press Play to watch it change state."
                    }));
                }
            }
            // As wide as the panel, at most 300 high.
            let w = ui.available_width();
            let placed = crate::states::layout_for(m, &BTreeMap::new(), Some(w / 300.0));
            let h =
                (w * placed.bounds.height() / placed.bounds.width().max(1.0)).clamp(140.0, 300.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
            ui.painter().rect_filled(rect, 6.0, CODE_BG);
            let path = world.get::<Script>(entity).map(|s| s.path.clone());
            let breaks = world
                .get_resource::<StateBreakpoints>()
                .zip(path)
                .and_then(|(b, p)| b.of(&p).cloned());
            crate::states::fitted(
                ui,
                rect,
                &crate::states::Diagram {
                    machine: m,
                    placed: &placed,
                    live: live.as_ref(),
                    selected: None,
                    hovered: None,
                    breaks: breaks.as_ref(),
                },
            );
            if let Some(l) = &live {
                crate::states::log_rows(ui, l, 4, None);
            }
        });
}

/// The scene's objects that run a script: (name, entity, script path), by name.
fn scripted_objects(world: &mut World) -> Vec<(String, Entity, String)> {
    let mut q = world.query_filtered::<(Entity, &Name, &Script), With<crate::scene_ops::InScene>>();
    let mut out: Vec<(String, Entity, String)> = q
        .iter(world)
        .filter(|(_, n, s)| !n.as_str().is_empty() && !s.path.is_empty())
        .map(|(e, n, s)| (n.as_str().to_string(), e, s.path.clone()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

/// The script file the scene object named `target` runs (empty: `me`'s).
fn target_script(objects: &[(String, Entity, String)], me: Entity, target: &str) -> Option<String> {
    objects
        .iter()
        .find(|(n, e, _)| {
            if target.is_empty() {
                *e == me
            } else {
                n == target
            }
        })
        .map(|o| o.2.clone())
}

/// What a connection row asks for.
enum Wire {
    Target(String),
    Method(String),
    Args(Vec<Value>),
    Once(bool),
    Remove,
    /// Write `function Class:name(params) end` into the target's script and wire it.
    NewMethod(String),
}

/// The "Signals" section: each signal the class declares, with its connections (target object,
/// method, fixed values, once) and "+ Connect". Edits go into `after["connections"]`. Returns
/// a line of this script to show (a signal's declaration).
fn signals_section(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    signals: &[engine_script::props::Signal],
    after: &mut Value,
) -> Option<u32> {
    let wired: Vec<engine_script::Connection> =
        serde_json::from_value(after["connections"].clone()).unwrap_or_default();
    if signals.is_empty() && wired.is_empty() {
        return None;
    }
    let objects = scripted_objects(world);
    let mut open = None;
    let mut edits: Vec<(usize, Wire)> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    egui::CollapsingHeader::new(RichText::new("Signals").strong().color(theme::TEXT))
        .id_salt(("script signals", entity))
        .default_open(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let mut names: Vec<&str> = signals.iter().map(|s| s.name.as_str()).collect();
            // Connections to a signal the class no longer declares still show (in red).
            for c in &wired {
                if !names.contains(&c.signal.as_str()) {
                    names.push(c.signal.as_str());
                }
            }
            for name in names {
                let declared = signals.iter().find(|s| s.name == name);
                let head = ui.horizontal(|ui| {
                    let mut job = LayoutJob::default();
                    let mono = FontId::monospace(12.5);
                    let color = if declared.is_some() { SIGNAL } else { ERROR };
                    job.append("⚡ ", 0.0, TextFormat::simple(mono.clone(), color));
                    job.append(name, 0.0, TextFormat::simple(mono.clone(), Color32::WHITE));
                    let params = declared.map(|s| s.params.as_str()).unwrap_or("");
                    job.append(
                        &format!("({params})"),
                        0.0,
                        TextFormat::simple(mono, theme::TEXT_DIM),
                    );
                    ui.add(egui::Label::new(job).sense(egui::Sense::click()))
                });
                let r = head.inner;
                let r = match declared {
                    Some(s) if !s.doc.is_empty() => r.on_hover_text(format!(
                        "{}\n\nThe script fires it with self:emit(\"{}\", ...). Click to see where it \
                         is declared.",
                        s.doc, s.name
                    )),
                    Some(s) => r.on_hover_text(format!(
                        "The script fires it with self:emit(\"{}\", ...).",
                        s.name
                    )),
                    None => r.on_hover_text("The script no longer declares this signal"),
                };
                if r.clicked()
                    && let Some(s) = declared
                {
                    open = Some(s.line);
                }
                let params = declared.map(|s| s.params.clone()).unwrap_or_default();
                for (k, c) in wired.iter().enumerate().filter(|(_, c)| c.signal == name) {
                    for w in connection_row(ui, world, entity, &objects, k, c, &params) {
                        edits.push((k, w));
                    }
                }
                let none = !wired.iter().any(|c| c.signal == name);
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    if ui
                        .small_button("+ Connect")
                        .on_hover_text("Call a method of a scene object's script when this fires")
                        .clicked()
                    {
                        added.push(name.to_string());
                    }
                    if none {
                        ui.label(theme::dim("no one listens yet").small());
                    }
                });
            }
        });
    if edits.is_empty() && added.is_empty() {
        return open;
    }
    let mut wired = wired;
    for name in added {
        // A new wire to the first other scripted object (Godot's dialog starts on one too).
        let target = objects
            .iter()
            .find(|o| o.1 != entity)
            .map(|o| o.0.clone())
            .unwrap_or_default();
        wired.push(engine_script::Connection {
            signal: name,
            target,
            ..Default::default()
        });
    }
    let mut removed = Vec::new();
    for (k, w) in edits {
        let Some(c) = wired.get_mut(k) else { continue };
        match w {
            Wire::Target(t) => {
                c.target = t;
                c.method.clear();
            }
            Wire::Method(m) => c.method = m,
            Wire::Args(a) => c.args = a,
            Wire::Once(o) => c.once = o,
            Wire::Remove => removed.push(k),
            Wire::NewMethod(m) => {
                let params = signals
                    .iter()
                    .find(|s| s.name == c.signal)
                    .map(|s| s.params.clone())
                    .unwrap_or_default();
                if let Some(file) = target_script(&objects, entity, &c.target)
                    && let Some(line) = add_method(world, &file, &m, &params, &c.signal)
                {
                    c.method = m;
                    if let Some(mut t) = world.get_resource_mut::<ScriptsTab>() {
                        t.props.open_after = Some((file, line));
                    }
                }
            }
        }
    }
    let mut k = 0;
    wired.retain(|_| {
        k += 1;
        !removed.contains(&(k - 1))
    });
    after["connections"] = serde_json::to_value(&wired).unwrap_or(Value::Null);
    if wired.is_empty()
        && let Some(map) = after.as_object_mut()
    {
        map.remove("connections");
    }
    open
}

/// One connection: `→ [object] · [method] [values] [once] ✖`, red where the object or the
/// method is missing.
fn connection_row(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    objects: &[(String, Entity, String)],
    k: usize,
    c: &engine_script::Connection,
    params: &str,
) -> Vec<Wire> {
    let mut out = Vec::new();
    let file = target_script(objects, entity, &c.target);
    let methods = file
        .as_deref()
        .and_then(|f| engine_script::props::declared(world, f).ok())
        .map(|d| d.methods)
        .unwrap_or_default();
    let method = methods.iter().find(|m| m.name == c.method);
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label(RichText::new("➡").color(SIGNAL));
        let target_text = if c.target.is_empty() {
            "this object".to_string()
        } else {
            c.target.clone()
        };
        let target_color = if file.is_some() { theme::TEXT } else { ERROR };
        egui::ComboBox::from_id_salt(("signal target", entity, k))
            .selected_text(RichText::new(target_text).color(target_color))
            .width(130.0)
            .height(320.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(c.target.is_empty(), "this object")
                    .clicked()
                    && !c.target.is_empty()
                {
                    out.push(Wire::Target(String::new()));
                }
                for (name, e, path) in objects {
                    if *e == entity {
                        continue;
                    }
                    let r = ui.selectable_label(*name == c.target, name);
                    if r.on_hover_text(path).clicked() && *name != c.target {
                        out.push(Wire::Target(name.clone()));
                    }
                }
            })
            .response
            .on_hover_text(match &file {
                Some(f) => format!("Its script: {f}"),
                None => format!("No scene object named \"{}\" runs a script", c.target),
            });
        ui.label(theme::dim("·"));
        let method_text = match (c.method.is_empty(), method) {
            (true, _) => RichText::new("pick a method").color(ERROR),
            (false, Some(m)) => RichText::new(format!("{}({})", m.name, m.params)).monospace(),
            (false, None) => RichText::new(format!("{}  (missing)", c.method))
                .monospace()
                .color(ERROR),
        };
        let fresh = format!("on_{}", c.signal);
        let combo = egui::ComboBox::from_id_salt(("signal method", entity, k))
            .selected_text(method_text)
            .width(170.0)
            .height(360.0)
            .show_ui(ui, |ui| {
                for m in &methods {
                    let label = RichText::new(format!("{}({})", m.name, m.params)).monospace();
                    let label = if m.hook {
                        label.color(theme::TEXT_DIM)
                    } else {
                        label
                    };
                    if ui.selectable_label(m.name == c.method, label).clicked()
                        && m.name != c.method
                    {
                        out.push(Wire::Method(m.name.clone()));
                    }
                }
                if file.is_some() && !methods.iter().any(|m| m.name == fresh) {
                    ui.separator();
                    if ui
                        .selectable_label(false, format!("+ New method {fresh}({params})"))
                        .on_hover_text("Write it into the object's script and open it there")
                        .clicked()
                    {
                        out.push(Wire::NewMethod(fresh.clone()));
                    }
                }
            });
        if let Some(mut tab) = world.get_resource_mut::<ScriptsTab>() {
            tab.drawn_at
                .insert(format!("signal method {k}"), combo.response.rect);
        }
        // Fixed values (Unity's static parameters): JSON, empty passes the signal's own.
        let mut text = if c.args.is_empty() {
            String::new()
        } else {
            c.args
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let r = ui
            .add(
                egui::TextEdit::singleline(&mut text)
                    .desired_width(70.0)
                    .hint_text(if params.is_empty() { "values" } else { params }),
            )
            .on_hover_text(
                "Values to call it with, as JSON (2, \"open\", true). Empty: the signal's own \
                 values.",
            );
        if r.changed() {
            let parsed: Option<Vec<Value>> = if text.trim().is_empty() {
                Some(Vec::new())
            } else {
                serde_json::from_str::<Vec<Value>>(&format!("[{text}]")).ok()
            };
            if let Some(a) = parsed {
                out.push(Wire::Args(a));
            }
        }
        let mut once = c.once;
        if ui
            .checkbox(&mut once, "once")
            .on_hover_text("Only the first time it fires each play (Godot's one shot)")
            .changed()
        {
            out.push(Wire::Once(once));
        }
        if ui.small_button("✖").on_hover_text("Disconnect").clicked() {
            out.push(Wire::Remove);
        }
    });
    out
}

/// "Heard from": the scene's connections that call this object's script (the other end of
/// the wires, as Godot marks connected methods). Returns a file and line to open.
fn heard_section(ui: &mut egui::Ui, world: &mut World, entity: Entity) -> Option<(String, u32)> {
    let me = world.get::<Name>(entity)?.as_str().to_string();
    let mine = world.get::<Script>(entity)?.path.clone();
    let mut q = world.query_filtered::<(Entity, &Name, &Script), With<crate::scene_ops::InScene>>();
    let heard: Vec<(String, String, String)> = q
        .iter(world)
        .flat_map(|(e, n, s)| {
            s.connections
                .iter()
                .filter(|c| {
                    (c.target.is_empty() && e == entity) || (!me.is_empty() && c.target == me)
                })
                .map(|c| (n.as_str().to_string(), c.signal.clone(), c.method.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    if heard.is_empty() {
        return None;
    }
    let methods = engine_script::props::declared(world, &mine)
        .map(|d| d.methods)
        .unwrap_or_default();
    let mut open = None;
    egui::CollapsingHeader::new(RichText::new("Heard from").strong().color(theme::TEXT))
        .id_salt(("script heard", entity))
        .default_open(true)
        .show(ui, |ui| {
            for (from, signal, method) in &heard {
                let line = methods.iter().find(|m| &m.name == method).map(|m| m.line);
                let mut job = LayoutJob::default();
                let mono = FontId::monospace(12.0);
                job.append(from, 0.0, TextFormat::simple(mono.clone(), theme::TEXT));
                job.append(" ⚡", 0.0, TextFormat::simple(mono.clone(), SIGNAL));
                job.append(
                    signal,
                    0.0,
                    TextFormat::simple(mono.clone(), Color32::WHITE),
                );
                job.append(
                    "  ➡  ",
                    0.0,
                    TextFormat::simple(mono.clone(), theme::TEXT_DIM),
                );
                let color = if line.is_some() { CALL } else { ERROR };
                job.append(method, 0.0, TextFormat::simple(mono, color));
                let r = ui
                    .add(egui::Label::new(job).sense(egui::Sense::click()))
                    .on_hover_text(match line {
                        Some(_) => "Open the method",
                        None => "This script has no such method",
                    });
                if r.clicked()
                    && let Some(l) = line
                {
                    open = Some((mine.clone(), l));
                }
            }
        });
    open
}

/// Writes `function Class:name(params)` (an empty body with a comment) into `file`, before
/// its `return Class`, as Godot's connect dialog makes the receiving method. Returns the new
/// method's first line (1-based).
fn add_method(
    world: &mut World,
    file: &str,
    name: &str,
    params: &str,
    signal: &str,
) -> Option<u32> {
    let full = engine_script::scripts_root(world).join(engine_script::normalize(file));
    let text = std::fs::read_to_string(&full).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let ret = lines
        .iter()
        .rposition(|l| l.trim_start().starts_with("return "))?;
    let class = lines[ret].trim_start().trim_start_matches("return ").trim();
    if class.is_empty() || !class.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let names: Vec<&str> = params
        .split(',')
        .map(|p| p.split(':').next().unwrap_or("").trim())
        .filter(|p| !p.is_empty())
        .collect();
    let method = format!(
        "function {class}:{name}({})\n\t-- {signal} fired\nend\n",
        names.join(", ")
    );
    let mut out = lines[..ret].join("\n");
    if !out.ends_with("\n\n") {
        out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
    }
    let line = out.lines().count() as u32 + 1;
    out.push_str(&method);
    out.push('\n');
    out.push_str(&lines[ret..].join("\n"));
    out.push('\n');
    std::fs::write(&full, out).ok()?;
    Some(line)
}

fn problem_free(marks: &FileMarks) -> bool {
    marks.error.is_none() && marks.fault.is_none()
}

fn has_entity(p: &Prop) -> bool {
    p.kind == PropKind::Entity || p.fields.iter().any(has_entity)
}

/// The scene's object names, for `@entity` props.
fn scene_names(world: &World) -> Vec<String> {
    let mut names: Vec<String> = world
        .iter_entities()
        .filter(|e| e.get::<crate::scene_ops::InScene>().is_some())
        .filter_map(|e| e.get::<Name>().map(|n| n.as_str().to_string()))
        .filter(|n| !n.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Where a message's `file.luau:12:` (or `.graph`) ends, and the line.
fn located(message: &str) -> Option<(usize, u32)> {
    [".luau:", ".graph:"].iter().find_map(|ext| {
        let start = message.find(ext)? + ext.len();
        let digits: String = message[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let line = digits.parse().ok()?;
        let end = start + digits.len();
        Some((end + usize::from(message[end..].starts_with(':')), line))
    })
}

/// `lamp.luau:9: ...` → 9.
fn error_line(message: &str) -> Option<u32> {
    located(message).map(|(_, line)| line)
}

/// The message without its `file:line:` (shown apart) and the traceback.
fn message_gist(message: &str) -> String {
    let first = message.lines().next().unwrap_or(message);
    match located(first) {
        Some((end, _)) => first[end..].trim().to_string(),
        None => first.trim().to_string(),
    }
}

/// Sets the Script component to `after` if anything changed (one undo step per drag).
fn commit_script(
    world: &mut World,
    editor: &mut Editor,
    entity: Entity,
    before: &Value,
    after: Value,
) {
    if &after != before {
        editor::apply(
            world,
            editor,
            Command::Component {
                entity,
                name: "Script".into(),
                before: Some(before.clone()),
                after: Some(after),
            },
        );
    }
}

/// Opens `path` in the Scripts tab (a graph in the Graphs tab) at `line`, and shows that tab.
fn open_in_tab(world: &mut World, path: &str, line: Option<u32>) {
    let to = if path.ends_with(".graph") {
        if let Some(mut graphs) = world.remove_resource::<crate::graphs::GraphsTab>() {
            crate::graphs::open(world, &mut graphs, path);
            world.insert_resource(graphs);
        }
        Tab::Graphs
    } else {
        if let Some(mut tab) = world.remove_resource::<ScriptsTab>() {
            open(world, &mut tab, path, line);
            world.insert_resource(tab);
        }
        Tab::Scripts
    };
    if let Some(mut dock) = world.get_resource_mut::<EditorDock>()
        && let Some(at) = dock.0.find_tab(&to)
    {
        let _ = dock.0.set_active_tab(at);
    }
}

/// JSON values equal as props: numbers by value (`1800` and `1800.0`), arrays and objects
/// entry by entry.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap_or(f64::NAN) - y.as_f64().unwrap_or(f64::NAN)).abs() < 1e-9
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// A number as the scene stores it: whole numbers as integers.
fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

struct RowCtx<'a> {
    entity: Entity,
    names: &'a [String],
    typing: &'a mut HashMap<(Entity, String), String>,
}

/// One prop: its name (the override bar, the tooltip, a right-click menu), its field, and ↺
/// while it differs from the default. A table prop folds out with a row per entry.
fn prop_row(
    ui: &mut egui::Ui,
    ctx: &mut RowCtx,
    p: &Prop,
    current: Option<&Value>,
) -> Option<RowAction> {
    let overridden = current.is_some_and(|c| !same(c, &p.default));
    let mut value = current.cloned().unwrap_or_else(|| p.default.clone());
    if p.kind == PropKind::Table {
        // A part set keeps the rest of the table's defaults (engine_script's props merge).
        let mut set = None;
        let r = egui::CollapsingHeader::new(prop_label(p, overridden))
            .id_salt(("script table", ctx.entity, &p.name))
            .default_open(true)
            .show(ui, |ui| {
                for f in &p.fields {
                    let cur = value.get(&f.name).cloned();
                    match prop_row(ui, ctx, f, cur.as_ref()) {
                        Some(RowAction::Set(v)) => {
                            value[&f.name] = v;
                            set = Some(RowAction::Set(value.clone()));
                        }
                        Some(RowAction::Reset) => {
                            value[&f.name] = f.default.clone();
                            set = Some(RowAction::Set(value.clone()));
                        }
                        other => set = set.take().or(other),
                    }
                }
            });
        if overridden {
            crate::prefab_ui::bar(ui, r.header_response.rect);
        }
        let mut action = set;
        r.header_response
            .on_hover_ui(|ui| prop_tip(ui, p, overridden))
            .context_menu(|ui| {
                if let Some(a) = row_menu(ui, p, overridden) {
                    action = Some(a);
                }
            });
        return action;
    }
    let mut action = None;
    ui.horizontal(|ui| {
        let label_w = (ui.available_width() * 0.36).clamp(80.0, 150.0);
        let r = ui
            .allocate_ui_with_layout(
                Vec2::new(label_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(label_w);
                    ui.add(
                        egui::Label::new(prop_label(p, overridden))
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                },
            )
            .inner;
        if overridden {
            crate::prefab_ui::bar(ui, r.rect);
        }
        r.on_hover_ui(|ui| prop_tip(ui, p, overridden))
            .context_menu(|ui| {
                if let Some(a) = row_menu(ui, p, overridden) {
                    action = Some(a);
                }
            });
        // Room for ↺ at the end, so the fields line up whether or not it shows.
        let width = (ui.available_width() - 30.0).max(60.0);
        if edit_prop(ui, ctx, p, &mut value, width) {
            action = Some(RowAction::Set(value.clone()));
        }
        if overridden
            && ui
                .small_button("↺")
                .on_hover_text(format!(
                    "Back to the script's default ({})",
                    prop_value_text(p, &p.default)
                ))
                .clicked()
        {
            action = Some(RowAction::Reset);
        }
    });
    action
}

/// "Lumens" (bold blue while overridden).
fn prop_label(p: &Prop, overridden: bool) -> RichText {
    let text = RichText::new(crate::inspector::pretty(&p.name));
    if overridden {
        text.strong().color(crate::prefab_ui::PREFAB)
    } else {
        text
    }
}

fn prop_tip(ui: &mut egui::Ui, p: &Prop, overridden: bool) {
    ui.set_max_width(360.0);
    ui.label(RichText::new(&p.name).monospace().strong());
    if !p.doc.is_empty() {
        ui.label(&p.doc);
    }
    let mut facts = vec![format!("Default: {}", prop_value_text(p, &p.default))];
    if let (Some(lo), Some(hi)) = (p.min, p.max) {
        facts.push(format!("from {} to {}", short(lo), short(hi)));
    } else if let Some(lo) = p.min {
        facts.push(format!("at least {}", short(lo)));
    } else if let Some(hi) = p.max {
        facts.push(format!("at most {}", short(hi)));
    }
    ui.label(theme::dim(facts.join(", ")));
    if overridden {
        ui.label(theme::dim(
            "Set on this object (right-click or ↺ for the script's default)",
        ));
    }
}

fn row_menu(ui: &mut egui::Ui, p: &Prop, overridden: bool) -> Option<RowAction> {
    let mut out = None;
    if ui
        .add_enabled(
            overridden,
            egui::Button::new("Reset to the script's default"),
        )
        .clicked()
    {
        out = Some(RowAction::Reset);
        ui.close();
    }
    if p.line > 0 && ui.button(format!("Open its line ({})", p.line)).clicked() {
        out = Some(RowAction::Open(p.line));
        ui.close();
    }
    out
}

fn short(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0');
    s.strip_suffix('.').unwrap_or(s).to_string()
}

/// A value as the tooltip shows it: `1800 lm`, `45°`, `(1, 0.72, 0.42)`.
fn prop_value_text(p: &Prop, v: &Value) -> String {
    let unit = p
        .unit
        .as_deref()
        .map(|u| format!(" {u}"))
        .unwrap_or_default();
    match (&p.kind, v) {
        (PropKind::Angle, Value::Number(n)) => {
            format!("{}°", short(n.as_f64().unwrap_or(0.0).to_degrees()))
        }
        (_, Value::Number(n)) => format!("{}{unit}", short(n.as_f64().unwrap_or(0.0))),
        (_, Value::String(s)) if s.is_empty() => "none".into(),
        (_, Value::String(s)) => format!("\"{s}\""),
        (_, Value::Array(a)) if a.iter().all(|x| x.is_number()) => format!(
            "({})",
            a.iter()
                .map(|x| short(x.as_f64().unwrap_or(0.0)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        (_, other) => other.to_string(),
    }
}

/// How fast a number drags: about 1/200 of its default's size a point.
fn drag_speed(p: &Prop) -> f64 {
    if let Some(step) = p.step {
        return step;
    }
    let size = p.default.as_f64().unwrap_or(1.0).abs().max(0.2);
    size * 0.005
}

/// The field for one prop's value; true when it changed.
fn edit_prop(ui: &mut egui::Ui, ctx: &mut RowCtx, p: &Prop, value: &mut Value, width: f32) -> bool {
    let unit = p
        .unit
        .as_deref()
        .map(|u| format!(" {u}"))
        .unwrap_or_default();
    match &p.kind {
        PropKind::Number | PropKind::Integer => {
            let mut v = value.as_f64().unwrap_or(0.0);
            let changed = if let (true, Some(lo), Some(hi)) = (p.slider, p.min, p.max) {
                // The slider and its number box share the width: the box as wide as its
                // longest value with the unit.
                let digits = format!("{:.2}", hi.abs().max(lo.abs())).len() + usize::from(lo < 0.0);
                let chars = digits + unit.chars().count();
                let number_w = 18.0 + 7.5 * chars as f32;
                ui.spacing_mut().slider_width =
                    (width - number_w - ui.spacing().item_spacing.x).max(40.0);
                let mut s = egui::Slider::new(&mut v, lo..=hi)
                    .suffix(unit)
                    .clamping(egui::SliderClamping::Always);
                if let Some(step) = p.step {
                    s = s.step_by(step);
                }
                if p.kind == PropKind::Integer {
                    s = s.integer();
                }
                ui.add(s).changed()
            } else {
                let mut d = egui::DragValue::new(&mut v)
                    .speed(drag_speed(p))
                    .suffix(unit)
                    .range(p.min.unwrap_or(f64::NEG_INFINITY)..=p.max.unwrap_or(f64::INFINITY));
                d = if p.kind == PropKind::Integer {
                    d.fixed_decimals(0).speed(drag_speed(p).max(0.05))
                } else {
                    d.max_decimals(4)
                };
                ui.add_sized([width, 20.0], d).changed()
            };
            if changed {
                *value = num(p.clamp(v));
            }
            changed
        }
        PropKind::Angle => {
            let mut deg = value.as_f64().unwrap_or(0.0).to_degrees();
            let d = egui::DragValue::new(&mut deg)
                .speed(0.5)
                .suffix("°")
                .max_decimals(2)
                .range(
                    p.min.map_or(f64::NEG_INFINITY, f64::to_degrees)
                        ..=p.max.map_or(f64::INFINITY, f64::to_degrees),
                );
            let changed = ui.add_sized([width, 20.0], d).changed();
            if changed {
                *value = num(p.clamp(deg.to_radians()));
            }
            changed
        }
        PropKind::Bool => {
            let mut b = value.as_bool().unwrap_or(false);
            let changed = ui.checkbox(&mut b, "").changed();
            if changed {
                *value = json!(b);
            }
            changed
        }
        PropKind::Text => {
            let mut s = value.as_str().unwrap_or_default().to_string();
            let changed = ui
                .add(egui::TextEdit::singleline(&mut s).desired_width(width))
                .changed();
            if changed {
                *value = json!(s);
            }
            changed
        }
        PropKind::Choice(list) => {
            let mut s = value.as_str().unwrap_or_default().to_string();
            let before = s.clone();
            egui::ComboBox::from_id_salt(("script choice", ctx.entity, &p.name))
                .selected_text(&s)
                .width(width)
                .show_ui(ui, |ui| {
                    for c in list {
                        ui.selectable_value(&mut s, c.clone(), c);
                    }
                });
            if s != before {
                *value = json!(s);
                return true;
            }
            false
        }
        PropKind::Entity => {
            let mut s = value.as_str().unwrap_or_default().to_string();
            let before = s.clone();
            let missing = !s.is_empty() && !ctx.names.contains(&s);
            let shown = if s.is_empty() {
                RichText::new("None").color(theme::TEXT_DIM)
            } else if missing {
                RichText::new(format!("{s} (not in the scene)")).color(ERROR)
            } else {
                RichText::new(format!("◼ {s}"))
            };
            egui::ComboBox::from_id_salt(("script entity", ctx.entity, &p.name))
                .selected_text(shown)
                .width(width)
                .height(320.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s, String::new(), theme::dim("None"));
                    for n in ctx.names {
                        ui.selectable_value(&mut s, n.clone(), n);
                    }
                });
            if s != before {
                *value = json!(s);
                return true;
            }
            false
        }
        PropKind::Vec3 | PropKind::Color => {
            let mut v = [0.0f64; 3];
            for (i, x) in v.iter_mut().enumerate() {
                *x = value.get(i).and_then(Value::as_f64).unwrap_or(0.0);
            }
            let mut changed = false;
            let mut fields = width;
            if p.kind == PropKind::Color {
                let mut rgb = v.map(|x| x.clamp(0.0, 1.0) as f32);
                if egui::color_picker::color_edit_button_rgb(ui, &mut rgb).changed() {
                    v = rgb.map(f64::from);
                    changed = true;
                }
                fields -= ui.spacing().interact_size.x + ui.spacing().item_spacing.x;
            }
            let each = (fields / 3.0 - ui.spacing().item_spacing.x).max(30.0);
            let speed = if p.kind == PropKind::Color {
                0.005
            } else {
                drag_speed(p).max(0.01)
            };
            for x in &mut v {
                changed |= ui
                    .add_sized(
                        [each, 20.0],
                        egui::DragValue::new(x).speed(speed).max_decimals(3),
                    )
                    .changed();
            }
            if changed {
                *value = json!(v.map(|x| match num(x) {
                    Value::Number(n) => n,
                    _ => serde_json::Number::from(0),
                }));
            }
            changed
        }
        PropKind::Rotation => {
            let get = |i: usize| value.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let q = engine::core::math::Quat::from_xyzw(get(0), get(1), get(2), get(3));
            let (y, x, z) = q.to_euler(engine::core::math::EulerRot::YXZ);
            let mut deg = [x, y, z].map(|a| f64::from(a).to_degrees());
            let each = (width / 3.0 - ui.spacing().item_spacing.x).max(30.0);
            let mut changed = false;
            for a in &mut deg {
                changed |= ui
                    .add_sized(
                        [each, 20.0],
                        egui::DragValue::new(a)
                            .speed(0.5)
                            .suffix("°")
                            .max_decimals(1),
                    )
                    .changed();
            }
            if changed {
                let [x, y, z] = deg.map(|a| a.to_radians() as f32);
                let q = engine::core::math::Quat::from_euler(
                    engine::core::math::EulerRot::YXZ,
                    y,
                    x,
                    z,
                );
                *value = json!([q.x, q.y, q.z, q.w]);
            }
            changed
        }
        PropKind::List => {
            // Typed as JSON; set when it parses and Enter or leaving the field ends it.
            let key = (ctx.entity, p.name.clone());
            let text = ctx
                .typing
                .entry(key.clone())
                .or_insert_with(|| value.to_string());
            let r = ui.add(
                egui::TextEdit::singleline(text)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(width),
            );
            if r.lost_focus() {
                let parsed = serde_json::from_str::<Value>(text);
                ctx.typing.remove(&key);
                if let Ok(v) = parsed
                    && v != *value
                {
                    *value = v;
                    return true;
                }
            }
            false
        }
        PropKind::Table | PropKind::Other(_) => false,
    }
}

/// While playing: the script's own values on this object (`self.t`, `self.lit`, ...), live.
fn live_values(ui: &mut egui::Ui, world: &World, entity: Entity) {
    let Some(state) = engine_script::props::state(world, entity) else {
        return;
    };
    egui::CollapsingHeader::new(RichText::new("Live values").strong().color(theme::TEXT))
        .id_salt(("script live", entity))
        .default_open(true)
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            if state.is_empty() {
                ui.label(theme::dim("(the script keeps no values of its own yet)"));
            }
            for v in &state {
                let (job, cut) = variable_text(ui, v, ui.available_width());
                let r = ui.label(job);
                if cut {
                    r.on_hover_text(&v.value);
                }
            }
        });
}

/// While playing: Keep after Stop (Unreal's Keep Simulation Changes), for scene objects.
fn keep_toggle(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    let Some(order) = world.get::<SceneOrder>(entity).map(|o| o.0) else {
        ui.label(theme::dim("Made while playing: Stop removes it."));
        return;
    };
    let Some(mut tab) = world.get_resource_mut::<ScriptsTab>() else {
        return;
    };
    let mut keep = tab.props.keep.contains_key(&order);
    let r = ui
        .toggle_value(&mut keep, "📌 Keep after Stop")
        .on_hover_text(
            "Stop puts the scene back as it was before Play. Pinned, this object keeps the script \
         values set while playing (one undo step).",
        );
    if r.changed() {
        if keep {
            tab.props.keep.insert(order, None);
        } else {
            tab.props.keep.remove(&order);
        }
    }
    if !keep {
        ui.label(theme::dim("Values set while playing go back at Stop."));
    }
}

/// Keep after Stop: the pinned objects' script props, read every frame while playing, and set
/// again once Stop has put the scene back.
fn keep_play_values(world: &mut World) {
    let Some(mode) = world.get_resource::<Editor>().map(|e| e.mode) else {
        return;
    };
    let mut keep = match world.get_resource_mut::<ScriptsTab>() {
        Some(mut tab) if !tab.props.keep.is_empty() => std::mem::take(&mut tab.props.keep),
        _ => return,
    };
    let mut q = world.query::<(Entity, &SceneOrder, &Script)>();
    if mode != Mode::Edit {
        for (_, order, script) in q.iter(world) {
            if let Some(slot) = keep.get_mut(&order.0) {
                *slot = Some(script.props.clone());
            }
        }
        world.resource_mut::<ScriptsTab>().props.keep = keep;
        return;
    }
    // Stopped: the scene is back as it was; the kept values go on again.
    let changes: Vec<(Entity, Value, Value)> = q
        .iter(world)
        .filter_map(|(e, order, script)| {
            let props = keep.get(&order.0)?.clone()?;
            if script.props == props {
                return None;
            }
            let before = serde_json::to_value(script).ok()?;
            let mut after = before.clone();
            after["props"] = props;
            Some((e, before, after))
        })
        .collect();
    keep.clear();
    if changes.is_empty() {
        return;
    }
    let n = changes.len();
    world.resource_scope(|world, mut editor: Mut<Editor>| {
        for (entity, before, after) in changes {
            editor::apply(
                world,
                &mut editor,
                Command::Component {
                    entity,
                    name: "Script".into(),
                    before: Some(before),
                    after: Some(after),
                },
            );
        }
        let now = editor::now(world);
        editor.info(
            now,
            format!(
                "Kept the script values set while playing on {n} object{}",
                if n == 1 { "" } else { "s" }
            ),
        );
    });
}

// ----------------------------------------------------------------------------- tools

/// The scene as a tool found it: each scene entity's registered components, name and parent,
/// and every entity there was (to tell what the tool made).
struct SceneBefore {
    scene: HashMap<
        Entity,
        (
            engine::core::scene::EntityDoc,
            Option<Entity>,
            Option<SceneOrder>,
        ),
    >,
    all: HashSet<Entity>,
}

fn scene_before(world: &mut World) -> SceneBefore {
    let scene: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<crate::scene_ops::InScene>>();
        q.iter(world).collect()
    };
    let scene = scene
        .into_iter()
        .map(|e| {
            let doc = engine::core::scene::snapshot_entity(world, e, false);
            let parent = world.get::<ChildOf>(e).map(|p| p.parent());
            (e, (doc, parent, world.get::<SceneOrder>(e).copied()))
        })
        .collect();
    let all = world.iter_entities().map(|e| e.id()).collect();
    SceneBefore { scene, all }
}

/// What a tool made becomes part of the scene (saved, listed, undoable): new entities under
/// scene entities, and new named roots. Parts a script's `construct` built stay its own.
fn adopt_made(world: &mut World, before: &SceneBefore) {
    let made: Vec<(Entity, Option<Entity>, bool)> = {
        let mut q = world.query_filtered::<(Entity, Option<&ChildOf>, Has<Name>), (
            Without<crate::scene_ops::InScene>,
            Without<engine_script::Constructed>,
            Without<crate::scene_ops::EditorOnly>,
        )>();
        q.iter(world)
            .filter(|(e, _, _)| !before.all.contains(e))
            .map(|(e, p, named)| (e, p.map(|p| p.parent()), named))
            .collect()
    };
    // Parents first, so a child knows whether it hangs under the scene.
    let mut pending = made;
    loop {
        let mut adopted = false;
        pending.retain(|&(e, parent, named)| {
            let under_scene =
                parent.is_some_and(|p| world.get::<crate::scene_ops::InScene>(p).is_some());
            if under_scene || (parent.is_none() && named) {
                world
                    .entity_mut(e)
                    .insert((crate::scene_ops::InScene, SceneOrder::next()));
                adopted = true;
                false
            } else {
                true
            }
        });
        if !adopted {
            break;
        }
    }
}

/// The scene's changes since `before`, as undo commands: scene entities made (their
/// subtrees), removed, renamed or with components set, added or taken off.
fn scene_changes(world: &mut World, before: &SceneBefore) -> Vec<Command> {
    use crate::scene_ops::{InScene, SavedEntity};
    let now: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<InScene>>();
        q.iter(world).collect()
    };
    let mut commands = Vec::new();
    // Removed: each removed subtree once, from its top, as it was.
    let gone: HashSet<Entity> = before
        .scene
        .keys()
        .copied()
        .filter(|e| world.get::<InScene>(*e).is_none())
        .collect();
    fn saved_from(before: &SceneBefore, e: Entity) -> SavedEntity {
        let (doc, _, order) = before.scene[&e].clone();
        let mut kids: Vec<Entity> = before
            .scene
            .iter()
            .filter(|(_, (_, p, _))| *p == Some(e))
            .map(|(k, _)| *k)
            .collect();
        kids.sort_by_key(|k| before.scene[k].2.map_or(u64::MAX, |o| o.0));
        SavedEntity {
            old: e,
            doc,
            order,
            children: kids.into_iter().map(|k| saved_from(before, k)).collect(),
        }
    }
    for &e in &gone {
        let parent = before.scene[&e].1;
        if parent.is_some_and(|p| gone.contains(&p)) {
            continue;
        }
        commands.push(Command::Despawned {
            saved: saved_from(before, e),
            parent,
        });
    }
    for e in now {
        let parent = world.get::<ChildOf>(e).map(|p| p.parent());
        let Some((doc, _, _)) = before.scene.get(&e) else {
            // Made: each made subtree once, from its top.
            if parent.is_some_and(|p| {
                !before.scene.contains_key(&p) && world.get::<InScene>(p).is_some()
            }) {
                continue;
            }
            commands.push(Command::Spawned {
                saved: crate::scene_ops::save_entity(world, e),
                parent,
            });
            continue;
        };
        let after = engine::core::scene::snapshot_entity(world, e, false);
        if after.name != doc.name {
            commands.push(Command::Rename {
                entity: e,
                before: doc.name.clone(),
                after: after.name.clone(),
            });
        }
        let mut names: Vec<&String> = doc
            .components
            .keys()
            .chain(after.components.keys())
            .collect();
        names.sort();
        names.dedup();
        for name in names {
            let (b, a) = (doc.components.get(name), after.components.get(name));
            if b != a {
                commands.push(Command::Component {
                    entity: e,
                    name: name.clone(),
                    before: b.cloned(),
                    after: a.cloned(),
                });
            }
        }
    }
    commands
}

/// What a tool runs: a button's method on an entity, or a tool file on the selection.
#[derive(Debug, Clone)]
pub enum ToolCall {
    Button { entity: Entity, method: String },
    File { path: String },
}

/// Runs a tool and records what it changed in the scene as one undo step (Unity's
/// `Undo.RecordObject` around a `[ContextMenu]` command; Godot's EditorUndoRedoManager).
pub fn run_tool(world: &mut World, editor: &mut Editor, call: ToolCall, label: &str) {
    let t = editor::now(world);
    let before = scene_before(world);
    let result = match &call {
        ToolCall::Button { entity, method } => call_api(
            world,
            "script.tool",
            json!({"entity": entity.to_bits(), "method": method}),
        ),
        ToolCall::File { path } => {
            let selection: Vec<u64> = editor.selection.iter().map(|e| e.to_bits()).collect();
            call_api(
                world,
                "script.tool",
                json!({"file": path, "selection": selection}),
            )
        }
    };
    adopt_made(world, &before);
    let commands = scene_changes(world, &before);
    let changed = commands.len();
    if !commands.is_empty() {
        editor
            .history
            .record(world, Command::Group(label.to_string(), commands), t);
    }
    match result {
        Ok(_) if changed == 0 => editor.info(t, format!("{label}: nothing in the scene changed")),
        Ok(_) => editor.info(t, format!("{label} (Ctrl+Z undoes it)")),
        Err(e) => editor.error(t, format!("{label}: {}", message_gist(&e))),
    }
}

/// The Details panel's tool buttons for a script's `@button` methods.
fn buttons_section(
    ui: &mut egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    entity: Entity,
    path: &str,
) {
    let methods: Vec<engine_script::props::Method> = engine_script::props::declared(world, path)
        .map(|d| d.methods)
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.button.is_some())
        .collect();
    if methods.is_empty() {
        return;
    }
    let mut pressed = None;
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for m in &methods {
            let label = m.button.clone().unwrap_or_default();
            let tip = if m.doc.is_empty() {
                format!("Runs {}() now, before Play too", m.name)
            } else {
                format!("{}\n\nRuns {}() now, before Play too", m.doc, m.name)
            };
            let r = ui
                .add(egui::Button::new(
                    RichText::new(format!("▶ {label}")).color(theme::TEXT),
                ))
                .on_hover_text(tip);
            if let Some(mut t) = world.get_resource_mut::<ScriptsTab>() {
                t.drawn_at.insert(format!("button {}", m.name), r.rect);
            }
            if r.clicked() {
                pressed = Some((m.name.clone(), label));
            }
        }
    });
    if let Some((method, label)) = pressed {
        let file = path.rsplit('/').next().unwrap_or(path);
        run_tool(
            world,
            editor,
            ToolCall::Button { entity, method },
            &format!("{label} ({file})"),
        );
    }
}

/// The tool files the Tools menu offers, read again when the folder changes.
#[derive(Default)]
pub struct ToolList {
    /// When it was last read (seconds of editor time), and what it said.
    read_at: f64,
    pub tools: Vec<ToolEntry>,
}

#[derive(Clone, Debug)]
pub struct ToolEntry {
    pub file: String,
    pub title: String,
    pub doc: String,
    pub error: Option<String>,
}

/// The Tools menu: each tool file runs on the selection, as one undo step.
fn tools_menu(ui: &mut egui::Ui, world: &mut World, tab: &mut ScriptsTab, now: f64) {
    if now - tab.tools.read_at > 2.0 || tab.tools.read_at == 0.0 {
        tab.tools.read_at = now.max(1e-6);
        if let Ok(Value::Array(list)) = call_api(world, "script.tools", json!({})) {
            tab.tools.tools = list
                .iter()
                .map(|t| ToolEntry {
                    file: t["file"].as_str().unwrap_or_default().to_string(),
                    title: t["title"].as_str().unwrap_or_default().to_string(),
                    doc: t["doc"].as_str().unwrap_or_default().to_string(),
                    error: t["error"].as_str().map(str::to_string),
                })
                .collect();
        }
    }
    let mut run = None;
    let menu = ui.menu_button("🛠 Tools", |ui| {
        if tab.tools.tools.is_empty() {
            ui.label(theme::dim(
                "No tools yet: a file in scripts/tools/ with a run(selection) function",
            ));
        }
        for t in &tab.tools.tools {
            let r = ui.add_enabled(t.error.is_none(), egui::Button::new(&t.title));
            let tip = match &t.error {
                Some(e) => format!("{}: {}", t.file, message_gist(e)),
                None => format!(
                    "{}\n\n{} — on the selection; Ctrl+Z undoes it",
                    t.doc, t.file
                ),
            };
            if r.on_hover_text(tip).clicked() {
                run = Some(t.clone());
                ui.close();
            }
        }
    });
    tab.drawn_at.insert("tools menu".into(), menu.response.rect);
    menu.response
        .on_hover_text("Run a tool script on the selected objects (scripts/tools/)");
    if let Some(t) = run {
        tab.pending_tool = Some(t);
    }
}

// ----------------------------------------------------------------------------- prop handles

/// Handle color, and while hovered or dragged.
const HANDLE: Color32 = Color32::from_rgb(0x5a, 0xd6, 0xd2);
const HANDLE_HOT: Color32 = Color32::from_rgb(0xff, 0xd2, 0x5a);
/// How near the pointer must be to take a handle, points.
const HANDLE_REACH: f32 = 10.0;

/// A prop handle being dragged: the entity, the prop, and the Script as it was (Godot's
/// restore value: letting go makes one undo step from it, Escape puts it back).
pub struct HandleDrag {
    entity: Entity,
    prop: String,
    before: Value,
}

/// One handle on screen: its prop, its point in the world and on screen.
struct Spot {
    prop: Prop,
    kind: engine_script::props::Handle,
    world: DVec3,
    screen: Pos2,
}

/// A prop's value now: the Script's own, or the class's default.
fn prop_value(script: &Script, prop: &Prop) -> Value {
    script
        .props
        .get(&prop.name)
        .cloned()
        .unwrap_or_else(|| prop.default.clone())
}

fn vec3_of(v: &Value) -> Option<DVec3> {
    let a = v.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

/// The axis a handle uses, in the entity's space.
fn axis_of(kind: engine_script::props::Handle) -> DVec3 {
    match kind {
        engine_script::props::Handle::Axis(1) => DVec3::Y,
        engine_script::props::Handle::Axis(2) => DVec3::Z,
        _ => DVec3::X,
    }
}

/// Where a ray meets the plane through `at` across `normal`.
fn ray_plane(o: DVec3, d: DVec3, at: DVec3, normal: DVec3) -> Option<DVec3> {
    let den = d.dot(normal);
    if den.abs() < 1e-6 {
        return None;
    }
    let t = (at - o).dot(normal) / den;
    (t > 0.0).then(|| o + d * t)
}

/// The point of the line through `a` along unit `u` nearest the ray `o + t d`.
fn line_nearest_ray(a: DVec3, u: DVec3, o: DVec3, d: DVec3) -> f64 {
    let w = a - o;
    let (b, dd, e) = (u.dot(d), u.dot(w), d.dot(w));
    let den = 1.0 - b * b;
    if den.abs() < 1e-9 {
        return 0.0;
    }
    (b * e - dd) / den
}

/// Handles for the selected script's `@handle` props in the scene view (Unreal's
/// `MakeEditWidget`, Unity's `Handles`, Godot's gizmo handles): a diamond for a point (a
/// `vec3` in the entity's space), dots around a ring for a radius, a dot on an axis for a
/// distance. Dragging one sets the prop as it goes (in edit mode the script's `construct` builds
/// again, as Unreal's construction script runs on drag); a point moves across the entity's
/// ground plane, or up and down with Shift; Ctrl snaps to the prop's step (a quarter meter when
/// it has none). Letting go is one undo step; Escape puts it back. True while a handle is under
/// the pointer or dragged, so the view neither selects nor box-selects.
pub fn handles(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    view: &crate::view::ViewInfo,
    response: &egui::Response,
) -> bool {
    crate::rewind::overlay(ui, world, view);
    crate::story::overlay(ui, world, editor, view);
    let Some(e) = editor.primary() else {
        return false;
    };
    let Some(script) = world.get::<Script>(e).cloned() else {
        return false;
    };
    let Some(global) = world.get::<GlobalTransform>(e).map(|g| g.0) else {
        return false;
    };
    let Ok(props) = engine_script::props::of(world, &script.path) else {
        return false;
    };
    let mut spots = Vec::new();
    for prop in props.into_iter().filter(|p| p.handle.is_some()) {
        let kind = prop.handle.expect("filtered");
        let value = prop_value(&script, &prop);
        let locals: Vec<DVec3> = match kind {
            engine_script::props::Handle::Point => vec3_of(&value).into_iter().collect(),
            engine_script::props::Handle::Radius => {
                let r = value.as_f64().unwrap_or(0.0);
                vec![DVec3::X * r, DVec3::Z * r, -DVec3::X * r, -DVec3::Z * r]
            }
            engine_script::props::Handle::Axis(_) => {
                vec![axis_of(kind) * value.as_f64().unwrap_or(0.0)]
            }
        };
        let mut debug = world.resource_mut::<DebugDraw>();
        let dim = [0.35, 0.84, 0.82, 0.55];
        match kind {
            engine_script::props::Handle::Radius => {
                let r = value.as_f64().unwrap_or(0.0);
                let up = global.transform_vector3(DVec3::Y).normalize_or(DVec3::Y);
                let scale = global.transform_vector3(DVec3::X).length();
                debug
                    .circle(global.translation, up.as_vec3(), (r * scale) as f32, dim)
                    .on_top();
            }
            engine_script::props::Handle::Axis(_) => {
                let end = global.transform_point3(locals[0]);
                debug.line(global.translation, end, dim).on_top();
            }
            engine_script::props::Handle::Point => {}
        }
        for local in locals {
            let at = global.transform_point3(local);
            if let Some(screen) = view.project(at) {
                spots.push(Spot {
                    prop: prop.clone(),
                    kind,
                    world: at,
                    screen,
                });
            }
        }
    }
    if spots.is_empty() {
        return false;
    }
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let dragging = world
        .resource::<ScriptsTab>()
        .handle
        .as_ref()
        .filter(|d| d.entity == e)
        .map(|d| d.prop.clone());
    let nearest = |at: Option<Pos2>| {
        at.and_then(|p| {
            spots
                .iter()
                .filter(|s| s.screen.distance(p) < HANDLE_REACH)
                .min_by(|a, b| a.screen.distance(p).total_cmp(&b.screen.distance(p)))
                .map(|s| s.prop.name.clone())
        })
    };
    let hovered = match &dragging {
        Some(_) => None,
        None => nearest(pointer),
    };
    // Draw them: a diamond for a point, a dot for the rest, each with its name and value.
    let painter = ui.painter_at(view.screen);
    let mut labelled = HashSet::new();
    for s in &spots {
        let hot = dragging.as_deref() == Some(s.prop.name.as_str())
            || hovered.as_deref() == Some(s.prop.name.as_str());
        let color = if hot { HANDLE_HOT } else { HANDLE };
        let r = if hot { 7.5 } else { 6.0 };
        let outline = Stroke::new(1.5, Color32::from_black_alpha(200));
        match s.kind {
            engine_script::props::Handle::Point => {
                let c = s.screen;
                let pts = vec![
                    c + Vec2::new(0.0, -r - 1.5),
                    c + Vec2::new(r + 1.5, 0.0),
                    c + Vec2::new(0.0, r + 1.5),
                    c + Vec2::new(-r - 1.5, 0.0),
                ];
                painter.add(egui::Shape::convex_polygon(pts, color, outline));
            }
            _ => {
                painter.circle(s.screen, r * 0.8, color, outline);
            }
        }
        let value = prop_value(&script, &s.prop);
        let shown = match s.kind {
            engine_script::props::Handle::Point => vec3_of(&value)
                .map(|v| format!("({:.1}, {:.1}, {:.1})", v.x, v.y, v.z))
                .unwrap_or_default(),
            _ => {
                let unit = s.prop.unit.as_deref().unwrap_or("");
                format!("{:.2} {unit}", value.as_f64().unwrap_or(0.0))
            }
        };
        // A ring of four dots shows its label once.
        if labelled.insert(s.prop.name.clone()) {
            let text = format!("{}  {}", s.prop.name, shown.trim());
            let at = s.screen + Vec2::new(11.0, -11.0);
            let galley = painter.layout_no_wrap(text, FontId::proportional(13.0), color);
            let back = Rect::from_min_size(
                at - Vec2::new(4.0, 2.0),
                galley.size() + Vec2::new(8.0, 4.0),
            );
            painter.rect_filled(back, 3.0, Color32::from_black_alpha(170));
            painter.galley(at, galley, color);
        }
    }
    let shift = ui.input(|i| i.modifiers.shift);
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    // Take one: the handle the button went down on (egui starts a drag once the pointer has
    // moved off it).
    let pressed_on = nearest(ui.input(|i| i.pointer.press_origin()));
    if dragging.is_none()
        && response.drag_started_by(egui::PointerButton::Primary)
        && let Some(name) = pressed_on.or(hovered.clone())
        && let Ok(before) = serde_json::to_value(&script)
    {
        world.resource_mut::<ScriptsTab>().handle = Some(HandleDrag {
            entity: e,
            prop: name,
            before,
        });
        return true;
    }
    let Some(name) = dragging else {
        return hovered.is_some();
    };
    let Some(spot) = spots.iter().find(|s| s.prop.name == name) else {
        return true;
    };
    // Escape: back to how it was, no undo step.
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        if let Some(d) = world.resource_mut::<ScriptsTab>().handle.take()
            && let Ok(back) = serde_json::from_value::<Script>(d.before)
        {
            world.entity_mut(e).insert(back);
        }
        return true;
    }
    if let Some(p) = pointer {
        let (o, d) = view.ray(p);
        let d = d.as_dvec3();
        let inv = global.inverse();
        let up = global.transform_vector3(DVec3::Y).normalize_or(DVec3::Y);
        let snap = |v: f64| {
            if ctrl {
                let step = spot.prop.step.unwrap_or(0.25);
                (v / step).round() * step
            } else {
                (v * 1000.0).round() / 1000.0
            }
        };
        let value = match spot.kind {
            engine_script::props::Handle::Point => {
                let normal = if shift {
                    // Up and down: a plane facing the camera, standing upright.
                    let f = (view.rotation * Vec3::NEG_Z).as_dvec3();
                    (f - up * f.dot(up)).normalize_or(DVec3::Z)
                } else {
                    up
                };
                ray_plane(o, d, spot.world, normal).map(|hit| {
                    let old = inv.transform_point3(spot.world);
                    let mut local = inv.transform_point3(hit);
                    if shift {
                        local = DVec3::new(old.x, local.y, old.z);
                    }
                    serde_json::json!([snap(local.x), snap(local.y), snap(local.z)])
                })
            }
            engine_script::props::Handle::Radius => {
                ray_plane(o, d, global.translation, up).map(|hit| {
                    let local = inv.transform_point3(hit);
                    let r = spot
                        .prop
                        .clamp(snap(DVec3::new(local.x, 0.0, local.z).length()));
                    serde_json::json!(r)
                })
            }
            engine_script::props::Handle::Axis(_) => {
                let axis = global.transform_vector3(axis_of(spot.kind));
                let scale = axis.length().max(1e-9);
                let t = line_nearest_ray(global.translation, axis / scale, o, d);
                Some(serde_json::json!(spot.prop.clamp(snap(t / scale))))
            }
        };
        if let Some(value) = value
            && world
                .get::<Script>(e)
                .is_some_and(|s| s.props.get(&name) != Some(&value))
            && let Some(mut s) = world.get_mut::<Script>(e)
        {
            if !s.props.is_object() {
                s.props = Value::Object(Default::default());
            }
            s.props[name.as_str()] = value;
        }
    }
    // Let go: one undo step from how it was.
    if (response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()))
        && let Some(d) = world.resource_mut::<ScriptsTab>().handle.take()
        && let Some(after) = world
            .get::<Script>(e)
            .and_then(|s| serde_json::to_value(s).ok())
    {
        commit_script(world, editor, e, &d.before, after);
    }
    true
}

// ----------------------------------------------------------------------------- screenshots

/// The example scripts the shots use (in the scripts folder): copied next to the shots, so
/// they edit copies.
const EXAMPLES: &str = "examples";

/// `editor --headless --size 1920x1080 --shots <dir> --script scripts`: the Scripts tab in use,
/// with the starter courtyard's lamp and a stone running the example scripts. The scripts are
/// copied into `<dir>/scripts`, so the run edits copies and leaves the repo's files alone.
pub fn shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            // Dusk, so the lamp's light shows; no icons over the bulb.
            editor.icons = false;
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(world, json!({"hour": 19.3, "hours_per_second": 0.0}));
            }
            // From the scripts folder (before it points at the copies).
            let from = engine_script::scripts_root(world).join(EXAMPLES);
            copy_dir(&from, &root.join(EXAMPLES));
            world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
            world.remove_resource::<ScriptRuntime>();
            for (entity, path) in [
                ("Lamp", "examples/lamp.luau"),
                ("Stone", "examples/float.luau"),
            ] {
                if let Some(e) = crate::shots::find(world, entity) {
                    world.entity_mut(e).insert(Script::new(path));
                }
            }
            world.resource_mut::<EditorDock>().0 = shot_layout();
            world.resource_mut::<ScriptsTab>().files_next = 0.0;
        }
    };
    let open_file = |path: &'static str, line: Option<u32>| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, path, line)
            });
        }
    };
    let with_tab = |f: fn(&mut World, &mut ScriptsTab)| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| f(world, &mut tab));
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Select("Lamp"),
        // No gizmo over the lamp: its glow is part of the picture.
        Step::Tool(crate::editor::Tool::Select),
        // Low, so the stone shows the gap under it.
        Step::Camera(DVec3::new(1.5, 1.3, 9.0), DVec3::new(-0.5, 1.0, 2.5)),
        Step::Do(Box::new(open_file("examples/float.luau", None))),
        Step::Do(Box::new(open_file("examples/lamp.luau", Some(24)))),
        Step::Tab(Tab::Scripts),
        Step::Wait(40),
        Step::Shot("scripts_01_edit_mode"),
        // Play: the scripts start; a logpoint on the glow line and the profiler.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(20),
        Step::Do(Box::new(with_tab(|world, tab| {
            let doc = &mut tab.docs[tab.current];
            if let Some(line) = doc.text.lines().position(|l| l.contains("local glow")) {
                toggle_logpoint(world, doc, line);
            }
            tab.profiling = true;
            let _ = call_api(world, "script.profile", json!({"seconds": 0}));
        }))),
        Step::Wait(150),
        Step::Shot("scripts_02_playing"),
        // An edit, saved: the running lamp hot reloads with its state.
        Step::Do(Box::new(with_tab(|world, tab| {
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.text.replace("period = 2.4", "period = 0.6");
            doc.text = doc
                .text
                .replace("color = vec3(1, 0.72, 0.42)", "color = vec3(0.45, 0.75, 1)");
            let now = editor::now(world);
            save(world, tab, now);
        }))),
        Step::Wait(70),
        Step::Shot("scripts_03_hot_reload"),
        // Typing: a syntax error marked before saving, an engine function that doesn't exist,
        // and completion on `task.`.
        Step::Do(Box::new(with_tab(|_, tab| {
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.text.replace(
                "\tself:every(0.08, \"shake\")\n",
                "\tself:every(0.08, \"shake\")\n\tfire.ignit({ at = self.entity.world_position })\n\ttask.w",
            );
            let at = doc
                .text
                .find("\ttask.w")
                .map(|b| b + "\ttask.w".len())
                .unwrap_or(0);
            doc.jump = Some(doc.text[..at].chars().count());
            tab.complete_now = true;
        }))),
        Step::Wait(4),
        Step::Do(Box::new(with_tab(|_, tab| tab.complete_now = true))),
        Step::Wait(12),
        Step::Shot("scripts_04_typing"),
        // A runtime error, saved: marked on its line with its count; the Output links to it.
        Step::Do(Box::new(with_tab(|world, tab| {
            tab.completion = None;
            let doc = &mut tab.docs[tab.current];
            doc.text = doc
                .saved
                .replace("\"PointLight\", { color", "\"PointLigth\", { color");
            let now = editor::now(world);
            save(world, tab, now);
        }))),
        Step::Wait(80),
        Step::Shot("scripts_05_runtime_error"),
        // Fixed again, and the command bar.
        Step::Do(Box::new(with_tab(|world, tab| {
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.saved.replace("\"PointLigth\"", "\"PointLight\"");
            let now = editor::now(world);
            save(world, tab, now);
        }))),
        Step::Wait(40),
        Step::Do(Box::new(open_file("examples/float.luau", Some(14)))),
        Step::Wait(10),
        Step::Do(Box::new(with_tab(|_, tab| {
            tab.command = "return world.find(\"Lamp\"):get(\"PointLight\").intensity_lm".into();
            tab.run_command = true;
        }))),
        Step::Wait(3),
        Step::Do(Box::new(with_tab(|_, tab| {
            tab.command = "return world.find(\"Stone\").position".into();
            tab.run_command = true;
        }))),
        Step::Wait(3),
        Step::Do(Box::new(with_tab(|_, tab| {
            tab.command = "return #world.find_all(\"Crate\")".into();
            tab.run_command = true;
        }))),
        Step::Wait(6),
        Step::Shot("scripts_06_console"),
        // Debugging: a breakpoint on the lamp's glow line. Its script waits there and the
        // world's time with it, while the editor runs on: the arrow, each local's value beside
        // its line, the call stack, the variables and the watches.
        Step::Do(Box::new(open_file("examples/lamp.luau", Some(26)))),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = debug_layout();
        })),
        Step::Do(Box::new(with_tab(|_, tab| {
            let doc = &mut tab.docs[tab.current];
            if let Some(line) = doc.text.lines().position(|l| l.contains("local glow")) {
                doc.breakpoints.insert(line as u32 + 1, None);
            }
            tab.debug.watches = vec![
                "p.lumens * breath".into(),
                "self.t % p.period".into(),
                "self.props".into(),
            ];
            tab.debug.apply = true;
        }))),
        Step::Wait(40),
        Step::Shot("scripts_07_breakpoint"),
        // Two steps over: the glow is worked out and the light set; the arrow moves on.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            debug::go(world, Go::StepOver);
        })),
        Step::Wait(4),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            debug::go(world, Go::StepOver);
        })),
        Step::Wait(30),
        Step::Shot("scripts_08_stepped"),
        // On again without the breakpoint, and Stop on errors: the light's misspelt name stops
        // where the error is raised, with the values that led to it.
        Step::Do(Box::new(with_tab(|world, tab| {
            for doc in &mut tab.docs {
                doc.breakpoints.clear();
            }
            tab.debug.break_errors = true;
            tab.debug.apply = true;
            debug::go(world, Go::Continue);
            let doc = &mut tab.docs[tab.current];
            doc.text = doc
                .saved
                .replace("\"PointLight\", { color", "\"PointLigth\", { color");
            let now = editor::now(world);
            save(world, tab, now);
        }))),
        Step::Wait(60),
        Step::Shot("scripts_09_error_stop"),
        Step::Do(Box::new(with_tab(|world, tab| {
            tab.debug.break_errors = false;
            tab.debug.apply = true;
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.saved.replace("\"PointLigth\"", "\"PointLight\"");
            let now = editor::now(world);
            save(world, tab, now);
            debug::go(world, Go::Continue);
        }))),
        Step::Wait(10),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed)
        })),
        Step::Wait(5),
    ];
    ShotScript::new(dir, steps)
}

/// The shots' layout: the Scripts tab big on the left, the scene view and Details on the right.
fn shot_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_scripts, right] = surface.split_right(NodeIndex::root(), 0.55, vec![Tab::Viewport]);
    let [_view, _details] = surface.split_below(right, 0.52, vec![Tab::Inspector]);
    dock
}

/// `editor --headless --size 1920x1080 --shots <dir> --script props`: scripts' props in the
/// Details panel. The lamp's sliders with their units; a beacon's groups, table, choice, entity
/// picker and angle; values set on it (the override bar and ↺); playing, with the script's
/// live values and Keep after Stop; after Stop, the kept values; a mistake in its props table.
pub fn props_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(world, json!({"hour": 19.3, "hours_per_second": 0.0}));
        }
        let from = engine_script::scripts_root(world).join(EXAMPLES);
        copy_dir(&from, &root.join(EXAMPLES));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        for (entity, path) in [
            ("Lamp", "examples/lamp.luau"),
            ("Stone", "examples/float.luau"),
        ] {
            if let Some(e) = crate::shots::find(world, entity) {
                world.entity_mut(e).insert(Script::new(path));
            }
        }
        // A beacon in front of the stone, made as a user would: a light with a script.
        let bulb = MeshRenderer::new(
            Shape::Sphere {
                radius: 0.14,
                segments: 0,
            },
            StandardMaterial::hex(0xb8e0ff).with_emissive([0.35, 0.75, 1.0], 2000.0),
        );
        editor::spawn_with(
            world,
            editor,
            "Beacon".into(),
            vec![
                (
                    "MeshRenderer",
                    serde_json::to_value(bulb).unwrap_or_default(),
                ),
                (
                    "PointLight",
                    json!({"color": [0.35, 0.75, 1.0], "intensity_lm": 2400.0, "range": 10.0}),
                ),
                (
                    "Script",
                    serde_json::to_value(Script::new("examples/beacon.luau")).unwrap_or_default(),
                ),
            ],
            Transform::from_translation(DVec3::new(-0.9, 1.1, 5.2)),
        );
        world.resource_mut::<EditorDock>().0 = props_layout();
    };
    // Sets props on an object as the Details panel does (one undo step each).
    let set = |name: &'static str, props: Value| {
        move |world: &mut World, ed: &mut Editor| {
            let Some(e) = crate::shots::find(world, name) else {
                return;
            };
            let Some(before) = world
                .get::<Script>(e)
                .and_then(|s| serde_json::to_value(s).ok())
            else {
                return;
            };
            let mut after = before.clone();
            if let (Some(map), Some(add)) = (after["props"].as_object_mut(), props.as_object()) {
                for (k, v) in add {
                    map.insert(k.clone(), v.clone());
                }
            }
            editor::apply(
                world,
                ed,
                Command::Component {
                    entity: e,
                    name: "Script".into(),
                    before: Some(before),
                    after: Some(after),
                },
            );
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Camera(DVec3::new(1.2, 1.5, 9.2), DVec3::new(-0.6, 1.0, 3.0)),
        Step::Select("Lamp"),
        Step::Wait(40),
        Step::Shot("props_01_lamp_sliders"),
        Step::Select("Beacon"),
        Step::Wait(20),
        Step::Shot("props_02_beacon_groups"),
        // Values set on this beacon: warmer, brighter, blinking, aimed at the lamp.
        Step::Do(Box::new(set(
            "Beacon",
            json!({"lumens": 5200, "color": [1.0, 0.45, 0.2], "mode": "blink",
                   "pulse": {"rate": 1.6, "depth": 0.6}}),
        ))),
        Step::Wait(20),
        Step::Shot("props_03_overrides"),
        // Playing: the script runs with them; tuned live, pinned to keep.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(40),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            if let Some(e) = crate::shots::find(world, "Beacon")
                && let Some(order) = world.get::<SceneOrder>(e).map(|o| o.0)
            {
                world
                    .resource_mut::<ScriptsTab>()
                    .props
                    .keep
                    .insert(order, None);
            }
        })),
        Step::Do(Box::new(set(
            "Beacon",
            json!({"spin": 1.2, "mode": "pulse", "color": [0.55, 1.0, 0.45], "tilt": 0.6}),
        ))),
        Step::Wait(90),
        Step::Shot("props_04_playing_live"),
        // Stop: the scene goes back, but the pinned beacon keeps what was tuned.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed)
        })),
        Step::Wait(20),
        Step::Shot("props_05_kept_after_stop"),
        // A mistake in the props table: the panel says where.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let path = engine_script::scripts_root(world).join("examples/beacon.luau");
            if let Ok(text) = std::fs::read_to_string(&path) {
                let _ = std::fs::write(&path, text.replace("every = 4,", "every = 4 +,"));
            }
        })),
        Step::Wait(20),
        Step::Shot("props_06_mistake"),
    ];
    ShotScript::new(dir, steps)
}

/// `editor --headless --size 1920x1080 --shots <dir> --script types`: Luau's type checker in the
/// Scripts tab: misspelt props and entity fields and a wrong argument underlined as typed (with
/// the Problems list), a field's inferred type under the pointer, the members of `self.props`
/// with their types, and a call's parameters while typing it.
pub fn types_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(world, json!({"hour": 19.3, "hours_per_second": 0.0}));
        }
        let from = engine_script::scripts_root(world).join(EXAMPLES);
        copy_dir(&from, &root.join(EXAMPLES));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        if let Some(e) = crate::shots::find(world, "Lamp") {
            world
                .entity_mut(e)
                .insert(Script::new("examples/beacon.luau"));
        }
        world.resource_mut::<EditorDock>().0 = shot_layout();
        world.resource_mut::<ScriptsTab>().files_next = 0.0;
        world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
            open(world, &mut tab, "examples/beacon.luau", Some(34));
        });
    };
    let with_tab = |f: fn(&mut World, &mut ScriptsTab)| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| f(world, &mut tab));
        }
    };
    /// The caret at the end of the first line holding `needle`.
    fn caret_after(text: &str, needle: &str) -> Option<usize> {
        let b = text.find(needle)? + needle.len();
        Some(text[..b].chars().count())
    }
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Select("Lamp"),
        Step::Tool(crate::editor::Tool::Select),
        Step::Camera(DVec3::new(1.5, 1.3, 9.0), DVec3::new(-0.5, 1.0, 2.5)),
        Step::Tab(Tab::Scripts),
        Step::Wait(30),
        // Three mistakes typed, not saved: a misspelt prop, a misspelt entity field and text
        // where the signal sends a number. Each is underlined where it is; Problems lists them.
        Step::Do(Box::new(with_tab(|_, tab| {
            let doc = &mut tab.docs[tab.current];
            doc.text = doc
                .saved
                .replace("p.lumens * level", "p.lumen * level")
                .replace(
                    "self.entity.position = self.home",
                    "self.entity.positon = self.home",
                )
                .replace(
                    "self:emit(\"flashed\", self.flashes)",
                    "self:emit(\"flashed\", p.mode)",
                );
            doc.jump = caret_after(&doc.text, "p.lumen");
            tab.types.show_problems = true;
        }))),
        Step::Wait(40),
        Step::Shot("types_01_mistakes_underlined"),
        // Fixed; the pointer on a field the script set itself: its type, found by the checker.
        Step::Do(Box::new(with_tab(|_, tab| {
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.saved.clone();
            tab.types.show_problems = false;
            if let Some((l, line)) = doc
                .text
                .split('\n')
                .enumerate()
                .find(|(_, l)| l.contains("= self.home +"))
                && let Some(b) = line.find("self.home")
            {
                tab.point_at = Some((l as u32, line[..b].chars().count() as u32 + 6));
            }
        }))),
        Step::Wait(60),
        Step::Shot("types_02_hover_type"),
        // `self.props.` typed: the props as declared, with their types.
        Step::Do(Box::new(with_tab(|_, tab| {
            tab.point_at = None;
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.saved.replace(
                "\tlocal p = self.props\n",
                "\tlocal p = self.props\n\tlocal q = self.props.\n",
            );
            doc.jump = caret_after(&doc.text, "local q = self.props.");
            tab.complete_now = true;
        }))),
        Step::Wait(4),
        Step::Do(Box::new(with_tab(|_, tab| tab.complete_now = true))),
        Step::Wait(30),
        Step::Shot("types_03_props_members"),
        // A call being typed: its parameters over the line, the one being typed lit.
        Step::Do(Box::new(with_tab(|_, tab| {
            tab.completion = None;
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.saved.replace(
                "\tlocal p = self.props\n",
                "\tlocal p = self.props\n\tlocal lean = quat.axis_angle(vec3.right, \n",
            );
            doc.jump = caret_after(&doc.text, "quat.axis_angle(vec3.right, ");
        }))),
        Step::Wait(30),
        Step::Shot("types_04_call_parameters"),
        Step::Do(Box::new(with_tab(|_, tab| {
            let doc = &mut tab.docs[tab.current];
            doc.text = doc.saved.clone();
        }))),
        Step::Wait(5),
    ];
    ShotScript::new(dir, steps)
}

/// A screenshot step: wires `from`'s signal to `to`'s method as the Details panel does (one
/// undo step), with fixed values when `args` holds some.
pub(crate) fn wire_step(
    from: &'static str,
    signal: &'static str,
    to: &'static str,
    method: &'static str,
    args: Value,
) -> impl Fn(&mut World, &mut Editor) + Send + Sync + 'static {
    move |world: &mut World, ed: &mut Editor| {
        let Some(e) = crate::shots::find(world, from) else {
            return;
        };
        let Some(before) = world
            .get::<Script>(e)
            .and_then(|s| serde_json::to_value(s).ok())
        else {
            return;
        };
        let mut script: Script = serde_json::from_value(before.clone()).unwrap_or_default();
        script.connections.push(engine_script::Connection {
            signal: signal.into(),
            target: to.into(),
            method: method.into(),
            args: args.as_array().cloned().unwrap_or_default(),
            once: false,
        });
        editor::apply(
            world,
            ed,
            Command::Component {
                entity: e,
                name: "Script".into(),
                before: Some(before),
                after: serde_json::to_value(script).ok(),
            },
        );
    }
}

/// `editor --headless --size 1920x1080 --shots <dir> --script signals`: signals wired in the
/// Details panel. The beacon's `flashed` signal wired to the lamp's `flare` (with a fixed
/// value), the list of the lamp's methods with "+ New method", the lamp's side (Heard from,
/// and the bolt by `Lamp:flare` in the code), playing (the lamp flares at each signal), and a
/// misspelt signal caught by the type checker.
pub fn signals_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(world, json!({"hour": 19.6, "hours_per_second": 0.0}));
        }
        let from = engine_script::scripts_root(world).join(EXAMPLES);
        copy_dir(&from, &root.join(EXAMPLES));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        for (entity, path) in [
            ("Lamp", "examples/lamp.luau"),
            ("Stone", "examples/float.luau"),
        ] {
            if let Some(e) = crate::shots::find(world, entity) {
                world.entity_mut(e).insert(Script::new(path));
            }
        }
        let bulb = MeshRenderer::new(
            Shape::Sphere {
                radius: 0.14,
                segments: 0,
            },
            StandardMaterial::hex(0xb8e0ff).with_emissive([0.35, 0.75, 1.0], 2000.0),
        );
        // The beacon flashes often here, so the lamp's flares show in a still.
        let beacon = Script::new("examples/beacon.luau")
            .with_props(json!({"every": 1, "pulse": {"rate": 1.4, "depth": 0.6}}));
        editor::spawn_with(
            world,
            editor,
            "Beacon".into(),
            vec![
                (
                    "MeshRenderer",
                    serde_json::to_value(bulb).unwrap_or_default(),
                ),
                (
                    "PointLight",
                    json!({"color": [0.35, 0.75, 1.0], "intensity_lm": 2400.0, "range": 10.0}),
                ),
                ("Script", serde_json::to_value(beacon).unwrap_or_default()),
            ],
            Transform::from_translation(DVec3::new(-0.9, 1.1, 5.2)),
        );
        world.resource_mut::<EditorDock>().0 = props_layout();
    };
    let wire = wire_step;
    // A click on a widget the panel drew last frame (by its `drawn_at` name).
    let press = |what: &'static str, pressed: bool| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<ScriptsTab>()
                .and_then(|t| t.drawn_at.get(what).copied())
            else {
                return;
            };
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(r.center()));
            input.push(egui::Event::PointerButton {
                pos: r.center(),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
    };
    let hover = |what: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            let at = world.get_resource::<ScriptsTab>().and_then(|t| {
                t.drawn_at
                    .iter()
                    .find(|(k, _)| k.starts_with(what))
                    .map(|(_, r)| r.center())
            });
            if let Some(p) = at {
                world
                    .resource_mut::<crate::egui_bridge::EguiInput>()
                    .injected
                    .push(egui::Event::PointerMoved(p));
            }
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Camera(DVec3::new(1.2, 1.5, 9.2), DVec3::new(-0.6, 1.0, 3.0)),
        Step::Select("Beacon"),
        Step::Wait(30),
        // Beacon ⚡ flashed → Lamp · flare(strength) with 2.5 as its value.
        Step::Do(Box::new(wire(
            "Beacon",
            "flashed",
            "Lamp",
            "flare",
            json!([2.5]),
        ))),
        Step::Wait(30),
        Step::Shot("signals_01_wired"),
        // The lamp's methods to choose from, and a new one to write.
        Step::Do(Box::new(press("signal method 0", true))),
        Step::Wait(1),
        Step::Do(Box::new(press("signal method 0", false))),
        Step::Wait(20),
        Step::Shot("signals_02_methods"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
        })),
        // The other end: the lamp hears it (Details), and its code says so by `flare`.
        Step::Select("Lamp"),
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, "examples/lamp.luau", Some(24));
            });
        })),
        Step::Wait(40),
        Step::Do(Box::new(hover("heard "))),
        Step::Wait(20),
        Step::Shot("signals_03_heard"),
        // A misspelt signal: the type checker knows the beacon's signals.
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, "examples/beacon.luau", Some(50));
                let i = tab.current;
                let doc = &mut tab.docs[i];
                doc.text = doc
                    .saved
                    .replace("self:emit(\"flashed\"", "self:emit(\"flash\"");
                tab.types.show_problems = true;
            });
        })),
        Step::Wait(40),
        Step::Shot("signals_05_misspelt"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let mut tab = world.resource_mut::<ScriptsTab>();
            let i = tab.current;
            let doc = &mut tab.docs[i];
            doc.text = doc.saved.clone();
        })),
        Step::Wait(5),
        // Playing: each flash of the beacon flares the lamp.
        Step::Tab(Tab::Viewport),
        Step::Select("Beacon"),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(10),
        // Play starts the sky from the scene's time; back to the evening.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(world, json!({"hour": 19.6, "hours_per_second": 0.0}));
            }
        })),
        Step::Wait(140),
        Step::Shot("signals_04_playing"),
    ];
    ShotScript::new(dir, steps)
}

/// Screenshots of the script tests: a test file with a ▶ beside each test, a run in the game
/// (Run all presses Play, each test spawns its own lamp or beacon, Stop after), every test
/// passed, then a bug put into the lamp script caught by its test, on the line that checks it.
pub fn tests_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        dusk_sky(world);
        let from = engine_script::scripts_root(world).join(EXAMPLES);
        copy_dir(&from, &root.join(EXAMPLES));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        world.resource_mut::<EditorDock>().0 = tests_layout();
        let mut tab = world.resource_mut::<ScriptsTab>();
        tab.tests.shown = true;
        tab.files_next = 0.0;
    };
    let open_file = |path: &'static str, line: u32| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, path, Some(line));
            });
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Camera(DVec3::new(0.4, 2.4, 10.5), DVec3::new(0.0, 1.3, 4.0)),
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(open_file("examples/lamp.test.luau", 1))),
        Step::Wait(40),
        Step::Shot("tests_01_test_file"),
        // Run all: Play, then each test in turn with a lamp or beacon of its own.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<ScriptsTab>().tests.run(json!({}));
        })),
        Step::Wait(8),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Wait(22),
        Step::Shot("tests_02_running_in_the_game"),
        Step::Wait(400),
        Step::Shot("tests_03_all_passed"),
        // A bug in the lamp: pressing E no longer puts it out. Its test catches it.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, "examples/lamp.luau", Some(44));
                let i = tab.current;
                let doc = &mut tab.docs[i];
                doc.text = doc
                    .saved
                    .replace("self.lit = not self.lit", "self.lit = self.lit or true");
                open(world, &mut tab, "examples/lamp.test.luau", Some(1));
                tab.tests.run(json!({"files": ["examples/lamp.test.luau"]}));
            });
        })),
        Step::Wait(8),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Wait(300),
        Step::Shot("tests_04_caught_a_bug"),
    ];
    ShotScript::new(dir, steps)
}

/// Where the state machine shots' gate stands, and the camera on it.
const GATE_AT: DVec3 = DVec3::new(-0.3, 0.0, -0.5);
/// Where the states shots put the rune seal, once the gate is gone.
const SEAL_AT: DVec3 = DVec3::new(-0.3, 0.0, -2.0);

/// `editor --headless --size 1920x1080 --shots <dir> --script states`: a gate run by its
/// `states` table (examples/gate.luau): the diagram beside its code, live while it opens, waits
/// and goes back up for someone under it, in the Details panel, its mistakes, its tests, and a
/// graph's States view.
pub fn states_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        dusk_sky(world);
        let from = engine_script::scripts_root(world).join(EXAMPLES);
        copy_dir(&from, &root.join(EXAMPLES));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        if let Some(e) = crate::shots::find(world, "Lamp") {
            world
                .entity_mut(e)
                .insert(Script::new("examples/pulse.graph"));
        }
        // The gate, made as a user would: an empty object that can be used, with the script.
        editor::spawn_with(
            world,
            editor,
            "Gate".into(),
            vec![
                (
                    "Interactable",
                    json!({"verb": "Raise", "reach_m": 3.0, "offset": [0.0, 1.2, 0.0]}),
                ),
                (
                    "Script",
                    serde_json::to_value(Script::new("examples/gate.luau")).unwrap_or_default(),
                ),
            ],
            Transform::from_translation(GATE_AT),
        );
        // Someone to press E and to stand under it (the gate's `blocker` is "Player").
        let body = MeshRenderer::new(
            Shape::Capsule {
                radius: 0.28,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x3d6fb6),
        );
        editor::spawn_with(
            world,
            editor,
            "Player".into(),
            vec![(
                "MeshRenderer",
                serde_json::to_value(body).unwrap_or_default(),
            )],
            Transform::from_translation(GATE_AT + DVec3::new(0.9, 0.88, 3.0)),
        );
        world.resource_mut::<EditorDock>().0 = tests_layout();
        let mut tab = world.resource_mut::<ScriptsTab>();
        tab.files_next = 0.0;
        tab.tests.shown = false;
    };
    let open_file = |path: &'static str, line: u32| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, path, Some(line));
            });
        }
    };
    // E on `target`, by the player.
    let press = |target: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            // The runes are the seal's own parts, not scene entities: any entity by that name.
            let named = |world: &mut World, name: &str| {
                let mut q = world.query::<(Entity, &Name)>();
                q.iter(world)
                    .find(|(_, n)| n.as_str() == name)
                    .map(|(e, _)| e)
            };
            let (Some(target), Some(actor)) =
                (named(world, target), crate::shots::find(world, "Player"))
            else {
                return;
            };
            let from = world
                .get::<Transform>(actor)
                .map_or(DVec3::ZERO, |t| t.translation);
            world.write_message(engine::world::Interact {
                actor,
                target,
                from,
            });
        }
    };
    let player_to = |at: DVec3| {
        move |world: &mut World, _: &mut Editor| {
            if let Some(e) = crate::shots::find(world, "Player")
                && let Some(mut t) = world.get_mut::<Transform>(e)
            {
                t.translation = at;
            }
        }
    };
    // The pointer onto something drawn (a state: "state closing"), and the right button
    // pressed or let go there.
    let pointer = |what: &'static str, right: Option<bool>| {
        move |world: &mut World, _: &mut Editor| {
            let at = world
                .get_resource::<ScriptsTab>()
                .and_then(|t| t.drawn_at.get(what).map(|r| r.center()));
            if let Some(p) = at {
                let mut input = world.resource_mut::<crate::egui_bridge::EguiInput>();
                input.injected.push(egui::Event::PointerMoved(p));
                if let Some(pressed) = right {
                    input.injected.push(egui::Event::PointerButton {
                        pos: p,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
            }
        }
    };
    let gate_breaks = |on: bool| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_mut::<StateBreakpoints>().set(
                "examples/gate.luau",
                "closing",
                false,
                on,
            );
        }
    };
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Camera(DVec3::new(1.3, 2.1, 6.4), DVec3::new(-0.3, 1.45, -0.5)),
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(open_file("examples/gate.luau", 18))),
        Step::Wait(40),
        Step::Shot("states_01_gate_and_its_states"),
        // Play, and E on the gate: it opens, the lamp blinking amber.
        Step::Select("Gate"),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Wait(20),
        // Frames take longer than a quarter second here, so the world steps 0.25 s each (its
        // longest step): the waits below are counted in those.
        Step::Do(Box::new(press("Gate"))),
        Step::Wait(4),
        Step::Shot("states_02_opening_live"),
        // Open: its `after hold` timer fills.
        Step::Wait(10),
        Step::Shot("states_03_open_waits_hold"),
        // Closing, someone steps under it: `when blocked` sends it back up.
        Step::Wait(7),
        Step::Do(Box::new(player_to(GATE_AT + DVec3::new(0.2, 0.88, 0.3)))),
        Step::Wait(5),
        Step::Shot("states_04_blocked_goes_back_up"),
        // The selected gate's Details: the same machine, live.
        Step::Do(Box::new(player_to(GATE_AT + DVec3::new(0.9, 0.88, 3.0)))),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = props_layout();
        })),
        Step::Wait(24),
        Step::Shot("states_05_details_panel"),
        // Stopped, two mistakes: a state name misspelt in code (the type checker underlines
        // it) and a transition to a state that isn't there (saved: the panel says where).
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed);
            world.resource_mut::<EditorDock>().0 = tests_layout();
        })),
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, "examples/gate.luau", Some(24));
                let i = tab.current;
                let doc = &mut tab.docs[i];
                doc.text = doc.saved.replace(
                    r#"closing = { done = "closed","#,
                    r#"closing = { done = "closd","#,
                );
                save(world, &mut tab, 0.0);
                let i = tab.current;
                let doc = &mut tab.docs[i];
                doc.text = doc.saved.replace(
                    r#"self:in_state("opening") or"#,
                    r#"self:in_state("openning") or"#,
                );
                tab.toast = None;
            });
        })),
        Step::Wait(60),
        Step::Do(Box::new(open_file("examples/gate.luau", 30))),
        Step::Wait(10),
        Step::Shot("states_06_mistakes"),
        // Put right, and every example's tests run in the game (the gate's among them).
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, "examples/gate.luau", Some(1));
                let i = tab.current;
                let doc = &mut tab.docs[i];
                doc.text = doc
                    .saved
                    .replace(r#"done = "closd","#, r#"done = "closed","#);
                save(world, &mut tab, 0.0);
                open(world, &mut tab, "examples/gate.test.luau", Some(1));
                tab.tests.run(json!({}));
                tab.toast = None;
            });
        })),
        Step::Wait(8),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Wait(700),
        Step::Shot("states_07_all_tests_pass"),
        // A breakpoint on `closing` (its red dot): Play, E, and the game pauses as the gate
        // starts to close, the panel saying what reached it.
        Step::Do(Box::new(gate_breaks(true))),
        Step::Do(Box::new(open_file("examples/gate.luau", 18))),
        Step::Select("Gate"),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Wait(4),
        Step::Do(Box::new(press("Gate"))),
        Step::Wait(34),
        Step::Shot("states_09_paused_as_it_starts_closing"),
        // Still paused: a click on an earlier change shows the machine as it was then.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let Some(gate) = crate::shots::find(world, "Gate") else {
                return;
            };
            let opened = engine_script::states::live(world, gate)
                .and_then(|l| l.log.iter().rev().find(|c| c.to == "opening").cloned());
            if let Some(c) = opened {
                world.resource_mut::<ScriptsTab>().machine.scrub = Some((c.t, c.to));
            }
        })),
        Step::Wait(3),
        Step::Shot("states_10_back_to_an_earlier_change"),
        // Back to now; a right-click on `closing` shows its breakpoints, the one on its start
        // ticked.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<ScriptsTab>().machine.scrub = None;
        })),
        Step::Wait(2),
        Step::Do(Box::new(pointer("state closing", None))),
        Step::Wait(1),
        Step::Do(Box::new(pointer("state closing", Some(true)))),
        Step::Do(Box::new(pointer("state closing", Some(false)))),
        Step::Wait(3),
        Step::Shot("states_11_breakpoint_menu"),
        // Stopped, the breakpoint off. A sentry turret: its aim and its gun are two regions
        // that run at once (`parallel = true`); someone walks up and it turns and fires.
        Step::Do(Box::new(move |world: &mut World, ed: &mut Editor| {
            let mut input = world.resource_mut::<crate::egui_bridge::EguiInput>();
            input.injected.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            });
            input.injected.push(egui::Event::PointerGone);
            gate_breaks(false)(world, ed);
        })),
        Step::Wait(2),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed);
            let turret = Script::new("examples/turret.luau")
                .with_props(json!({"target": "Player", "range": 4.5}));
            editor::spawn_with(
                world,
                ed,
                "Turret".into(),
                vec![("Script", serde_json::to_value(turret).unwrap_or_default())],
                // Right of the gate, facing the camera's side.
                Transform::from_translation(GATE_AT + DVec3::new(2.6, 0.0, 1.6))
                    .with_rotation(engine::core::math::Quat::from_rotation_y(2.6)),
            );
        })),
        Step::Do(Box::new(open_file("examples/turret.luau", 16))),
        Step::Select("Turret"),
        Step::Wait(4),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Wait(6),
        // Beside the gate, so the turret turns side on to the camera.
        Step::Do(Box::new(player_to(GATE_AT + DVec3::new(0.9, 0.88, 1.5)))),
        Step::Wait(9),
        Step::Shot("states_12_two_regions_at_once"),
        // Stopped. A rune seal in their place: each of its three runes is a region that ends in
        // a final state, and the seal opens once all three have (examples/seal.luau).
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed);
            for name in ["Turret", "Gate"] {
                ed.select(crate::shots::find(world, name));
                editor::delete_selection(world, ed);
            }
            editor::spawn_with(
                world,
                ed,
                "Seal".into(),
                vec![(
                    "Script",
                    serde_json::to_value(Script::new("examples/seal.luau")).unwrap_or_default(),
                )],
                Transform::from_translation(SEAL_AT),
            );
        })),
        Step::Camera(
            SEAL_AT + DVec3::new(1.6, 2.5, 7.6),
            SEAL_AT + DVec3::new(0.0, 1.2, 0.6),
        ),
        Step::Do(Box::new(open_file("examples/seal.luau", 18))),
        Step::Select("Seal"),
        Step::Wait(4),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Do(Box::new(player_to(SEAL_AT + DVec3::new(1.2, 0.88, 3.6)))),
        Step::Wait(4),
        // E on the left rune, then the right: two of three regions done, the seal still shut.
        Step::Do(Box::new(press("Left rune"))),
        Step::Wait(3),
        Step::Do(Box::new(press("Right rune"))),
        Step::Wait(8),
        Step::Shot("states_13_two_runes_two_regions_done"),
        // The middle rune: every region is done, so `sealed`'s done opens it.
        Step::Do(Box::new(press("Middle rune"))),
        Step::Wait(14),
        Step::Shot("states_14_every_region_done_it_opens"),
        // Back to the first rune's change: the values as they were then, and now beside them.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let Some(e) = crate::shots::find(world, "Seal") else {
                return;
            };
            let first = engine_script::states::live(world, e)
                .and_then(|l| l.log.into_iter().find(|c| c.to == "left_lit"));
            if let Some(c) = first {
                world.resource_mut::<ScriptsTab>().machine.scrub = Some((c.t, c.to));
            }
        })),
        Step::Wait(3),
        Step::Shot("states_15_values_then_and_now"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<ScriptsTab>().machine.scrub = None;
        })),
    ];
    steps.extend(crate::graphs::states_steps());
    ShotScript::new(dir, steps)
}

/// Where the turret and the patrol drone stand in the gizmos shots (the seal at [`SEAL_AT`]).
const TURRET_AT: DVec3 = DVec3::new(3.9, 0.0, 1.2);
const PATROL_AT: DVec3 = DVec3::new(-5.6, 0.0, 2.4);

/// Screenshots of scripts in the editor's view (`--script gizmos`): the rune seal, a turret and
/// a patrol drone built by their `construct` in edit mode, with their gizmos; prop handles
/// dragged (the turret's range, the seal's spread, a waypoint), the parts building again as
/// they go; then playing, the gizmos live.
pub fn gizmos_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        dusk_sky(world);
        let from = engine_script::scripts_root(world).join(EXAMPLES);
        copy_dir(&from, &root.join(EXAMPLES));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        let script = |path: &str, props: Value| {
            vec![(
                "Script",
                serde_json::to_value(Script::new(path).with_props(props)).unwrap_or_default(),
            )]
        };
        editor::spawn_with(
            world,
            editor,
            "Rune seal".into(),
            script("examples/seal.luau", json!({})),
            Transform::from_translation(SEAL_AT),
        );
        editor::spawn_with(
            world,
            editor,
            "Turret".into(),
            script(
                "examples/turret.luau",
                json!({"target": "Player", "range": 4.0}),
            ),
            Transform::from_translation(TURRET_AT)
                .with_rotation(engine::core::math::Quat::from_rotation_y(1.2)),
        );
        editor::spawn_with(
            world,
            editor,
            "Patrol".into(),
            script("examples/patrol.luau", json!({})),
            Transform::from_translation(PATROL_AT),
        );
        let body = MeshRenderer::new(
            Shape::Capsule {
                radius: 0.28,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x3d6fb6),
        );
        editor::spawn_with(
            world,
            editor,
            "Player".into(),
            vec![(
                "MeshRenderer",
                serde_json::to_value(body).unwrap_or_default(),
            )],
            Transform::from_translation(DVec3::new(1.6, 0.88, 5.6)),
        );
        world.resource_mut::<EditorDock>().0 = props_layout();
        world.resource_mut::<ScriptsTab>().files_next = 0.0;
    };
    // The pointer onto a point in an entity's own space, the left button pressed or let go
    // there (a drag, as a hand would make it).
    let point = |name: &'static str, local: DVec3, press: Option<bool>| {
        move |world: &mut World, ed: &mut Editor| {
            let (Some(e), Some(view)) = (crate::shots::find(world, name), ed.view) else {
                return;
            };
            let Some(g) = world.get::<GlobalTransform>(e).map(|g| g.0) else {
                return;
            };
            let Some(p) = view.project(g.transform_point3(local)) else {
                return;
            };
            let mut input = world.resource_mut::<crate::egui_bridge::EguiInput>();
            input.injected.push(egui::Event::PointerMoved(p));
            if let Some(pressed) = press {
                input.injected.push(egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
        }
    };
    // A drag of a handle from `from` to `to` (both in the entity's space), stopping before the
    // button is let go so a shot can show it mid-drag.
    let drag = |name: &'static str, from: DVec3, to: DVec3| -> Vec<Step> {
        let mid = from.lerp(to, 0.3);
        vec![
            Step::Do(Box::new(point(name, from, None))),
            Step::Wait(1),
            Step::Do(Box::new(point(name, from, Some(true)))),
            Step::Wait(1),
            Step::Do(Box::new(point(name, mid, None))),
            Step::Wait(1),
            Step::Do(Box::new(point(name, to, None))),
            Step::Wait(3),
        ]
    };
    let open_file = |path: &'static str, line: u32| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, path, Some(line));
            });
        }
    };
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Camera(DVec3::new(1.4, 6.4, 13.2), DVec3::new(-0.9, 0.9, -0.2)),
        Step::Select(""),
        Step::Wait(40),
        Step::Shot("gizmos_01_built_in_edit_mode"),
        // The turret selected: its range handle (four dots on the ring) and where it aims.
        Step::Select("Turret"),
        Step::Camera(
            TURRET_AT + DVec3::new(-1.0, 6.0, 7.5),
            TURRET_AT + DVec3::new(-0.6, 0.4, 0.0),
        ),
        Step::Wait(12),
        Step::Shot("gizmos_02_turret_range_handle"),
    ];
    // Its range dragged out from 4 m to 6.5 m.
    steps.extend(drag("Turret", DVec3::X * 4.0, DVec3::X * 6.5));
    steps.extend([
        Step::Shot("gizmos_03_dragging_the_range"),
        Step::Do(Box::new(point("Turret", DVec3::X * 6.5, Some(false)))),
        Step::Wait(2),
        // The seal: where each rune's touch reaches and the socket it lights; its spread
        // dragged wider, the runes rebuilt where it puts them as the drag goes.
        Step::Select("Rune seal"),
        Step::Camera(
            SEAL_AT + DVec3::new(1.2, 5.2, 9.4),
            SEAL_AT + DVec3::new(0.0, 1.0, 0.8),
        ),
        Step::Wait(12),
        Step::Shot("gizmos_04_seal_selected"),
    ]);
    steps.extend(drag("Rune seal", DVec3::X * 2.4, DVec3::X * 3.7));
    steps.extend([
        Step::Shot("gizmos_05_spread_dragged_runes_follow"),
        Step::Do(Box::new(point("Rune seal", DVec3::X * 3.7, Some(false)))),
        Step::Wait(2),
        // The drone's route: a handle on each waypoint; the second one dragged.
        Step::Select("Patrol"),
        Step::Camera(
            PATROL_AT + DVec3::new(3.0, 6.0, 9.0),
            PATROL_AT + DVec3::new(0.0, 1.8, -1.0),
        ),
        Step::Wait(12),
        Step::Shot("gizmos_06_patrol_waypoints"),
    ]);
    steps.extend(drag(
        "Patrol",
        DVec3::new(3.0, 2.6, -1.0),
        DVec3::new(4.2, 2.6, 2.4),
    ));
    steps.extend([
        Step::Shot("gizmos_07_waypoint_dragged"),
        Step::Do(Box::new(point(
            "Patrol",
            DVec3::new(4.2, 2.6, 2.4),
            Some(false),
        ))),
        Step::Wait(2),
        // Playing: the gizmos live (the turret's ring red once it tracks the player, the
        // drone's place on its route), with the code that draws them.
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = tests_layout();
        })),
        Step::Do(Box::new(open_file("examples/turret.luau", 186))),
        Step::Select("Turret"),
        Step::Camera(DVec3::new(2.4, 7.4, 13.6), DVec3::new(-0.4, 0.8, 0.2)),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world);
            if let Some(e) = crate::shots::find(world, "Player")
                && let Some(mut t) = world.get_mut::<Transform>(e)
            {
                t.translation = TURRET_AT + DVec3::new(-2.6, 0.88, 2.0);
            }
        })),
        Step::Wait(14),
        Step::Shot("gizmos_08_playing_live"),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed)
        })),
        Step::Wait(2),
    ]);
    ShotScript::new(dir, steps)
}

const SCATTER_AT: DVec3 = DVec3::new(-2.6, 0.0, 1.8);
const CRATES_AT: DVec3 = DVec3::new(2.2, 0.0, 3.6);

/// `editor --headless --size 1920x1080 --shots <dir> --script tools`: tool buttons and tool
/// scripts. A stone scatter tuned, reseeded and baked into scene objects by the buttons in its
/// Details panel, a baked stone moved, both undone; then five crates lined up and varied by
/// the Tools menu's tool files.
pub fn tools_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        dusk_sky(world);
        let scripts = engine_script::scripts_root(world);
        copy_dir(&scripts.join(EXAMPLES), &root.join(EXAMPLES));
        copy_dir(
            &scripts.join(engine_script::TOOLS),
            &root.join(engine_script::TOOLS),
        );
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        editor::spawn_with(
            world,
            editor,
            "Stone scatter".into(),
            vec![(
                "Script",
                serde_json::to_value(
                    Script::new("examples/scatter.luau")
                        .with_props(json!({"count": 22, "radius": 3.0})),
                )
                .unwrap_or_default(),
            )],
            Transform::from_translation(SCATTER_AT),
        );
        // Five crates set down anyhow.
        let spots = [
            (0.0, 0.3, 0.2),
            (1.2, -0.5, -0.4),
            (2.9, 0.6, 0.9),
            (3.6, -0.2, -0.3),
            (5.0, 0.4, 0.5),
        ];
        for (i, (x, z, yaw)) in spots.into_iter().enumerate() {
            let crate_box = MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.8, 0.8, 0.8],
                },
                StandardMaterial::hex(0x8a6a44),
            );
            editor::spawn_with(
                world,
                editor,
                format!("Crate {}", i + 1),
                vec![(
                    "MeshRenderer",
                    serde_json::to_value(crate_box).unwrap_or_default(),
                )],
                Transform::from_translation(CRATES_AT + DVec3::new(x, 0.4, z))
                    .with_rotation(engine::core::math::Quat::from_rotation_y(yaw)),
            );
        }
        world.resource_mut::<EditorDock>().0 = tools_layout();
        world.resource_mut::<ScriptsTab>().files_next = 0.0;
    };
    // The pointer onto something the tab drew (a button, the Tools menu), still, so its
    // tooltip shows; with `click`, pressed and let go there.
    let pointer = |what: &'static str, click: bool| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<ScriptsTab>()
                .and_then(|t| t.drawn_at.get(what).copied())
            else {
                return;
            };
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(r.center()));
            if click {
                for pressed in [true, false] {
                    input.push(egui::Event::PointerButton {
                        pos: r.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
        }
    };
    let button = |method: &'static str, label: &'static str| {
        move |world: &mut World, ed: &mut Editor| {
            if let Some(e) = crate::shots::find(world, "Stone scatter") {
                run_tool(
                    world,
                    ed,
                    ToolCall::Button {
                        entity: e,
                        method: method.into(),
                    },
                    &format!("{label} (scatter.luau)"),
                );
            }
        }
    };
    let crates = |world: &mut World, ed: &mut Editor| {
        ed.selection = (1..=5)
            .filter_map(|i| crate::shots::find(world, &format!("Crate {i}")))
            .collect();
    };
    let tool = |file: &'static str, title: &'static str| {
        move |world: &mut World, ed: &mut Editor| {
            run_tool(world, ed, ToolCall::File { path: file.into() }, title);
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select("Stone scatter"),
        Step::Camera(
            SCATTER_AT + DVec3::new(0.6, 5.2, 7.4),
            SCATTER_AT + DVec3::new(0.0, 0.2, 0.2),
        ),
        Step::Wait(30),
        // Its buttons, under its props; the pointer resting on Bake shows what it does.
        Step::Do(Box::new(pointer("button bake", false))),
        Step::Wait(3),
        Step::Shot("tools_01_scatter_and_its_buttons"),
        // Reseed: another scatter, before Play.
        Step::Do(Box::new(button("reseed", "Reseed"))),
        Step::Wait(4),
        Step::Shot("tools_02_reseeded"),
        // Bake: the stones are scene objects now, listed under it; one step in History.
        Step::Do(Box::new(button("bake", "Bake"))),
        Step::Wait(4),
        Step::Select("Stone 7"),
        Step::Wait(3),
        Step::Shot("tools_03_baked_into_the_scene"),
        // A baked stone is the scene's own: moved like any object.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            let Some(e) = crate::shots::find(world, "Stone 7") else {
                return;
            };
            let Some(before) = world.get::<Transform>(e).copied() else {
                return;
            };
            let mut after = before;
            after.translation += DVec3::new(0.0, 0.9, 1.6);
            editor::apply(
                world,
                ed,
                Command::Component {
                    entity: e,
                    name: "Transform".into(),
                    before: serde_json::to_value(before).ok(),
                    after: serde_json::to_value(after).ok(),
                },
            );
        })),
        Step::Wait(3),
        Step::Shot("tools_04_a_baked_stone_moved"),
        // Ctrl+Z twice: the move, then the whole bake, undone.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::undo(world, ed);
            editor::undo(world, ed);
        })),
        Step::Select("Stone scatter"),
        Step::Wait(4),
        Step::Shot("tools_05_undone_back_to_the_scatter"),
        // The Tools menu, with the crates selected.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = tests_layout();
        })),
        Step::Tab(Tab::Scripts),
        Step::Do(Box::new(crates)),
        Step::Camera(
            CRATES_AT + DVec3::new(2.4, 4.6, 7.0),
            CRATES_AT + DVec3::new(2.4, 0.3, 0.0),
        ),
        Step::Wait(4),
        Step::Do(Box::new(pointer("tools menu", true))),
        Step::Wait(3),
        Step::Shot("tools_06_tools_menu"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
        })),
        // Escape closed the menu and cleared the selection: the crates again.
        Step::Do(Box::new(crates)),
        Step::Wait(2),
        Step::Do(Box::new(tool("tools/line_up.luau", "Line up"))),
        Step::Wait(4),
        Step::Shot("tools_07_crates_lined_up"),
        Step::Do(Box::new(tool("tools/vary.luau", "Turn and size randomly"))),
        Step::Wait(4),
        Step::Shot("tools_08_turned_and_sized"),
    ];
    ShotScript::new(dir, steps)
}

/// The tools shots' layout: the Scene list and History on the left, the view, Details.
fn tools_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport]);
    let surface = dock.main_surface_mut();
    let [view, _details] = surface.split_right(NodeIndex::root(), 0.7, vec![Tab::Inspector]);
    let [_list, left] = surface.split_left(view, 0.22, vec![Tab::Outliner]);
    let [_list, _history] = surface.split_below(left, 0.62, vec![Tab::History]);
    dock
}

// ----------------------------------------------------------------------------- rewind shots

const REWIND_PATROL_AT: DVec3 = DVec3::new(0.0, 0.0, 1.0);
const REWIND_TURRET_AT: DVec3 = DVec3::new(4.4, 0.0, 2.2);
const REWIND_SPOT_AT: DVec3 = DVec3::new(-3.8, 0.0, -0.8);

/// The rewind shots' spotlight: it turns on the drone while the drone is near, and has a bug
/// for the Rewind tab to find (it forgets its target a line before it says which it lost).
const SPOTLIGHT: &str = r#"-- A spotlight that lights the drone while the drone is near. It has a bug to find with the
-- Rewind tab: it forgets its target a line before it says which one it lost.
local Spot = {}
Spot.props = { target = "Drone", range = 3 }

local POST = { base_color = { 0.08, 0.085, 0.09, 1 }, metallic = 0.8, perceptual_roughness = 0.4 }
local LAMP = { base_color = { 0.05, 0.05, 0.04, 1 }, emissive = { 1, 0.85, 0.4 }, emissive_strength = 25 }

function Spot:construct()
	self.entity:spawn({
		name = "Post",
		components = {
			Transform = { translation = vec3(0, 0.75, 0) },
			MeshRenderer = { mesh = { shape = { Cylinder = { radius = 0.07, height = 1.5, segments = 16 } } }, material = { inline = POST } },
		},
	})
	self.lamp = self.entity:spawn({
		name = "Lamp",
		components = {
			Transform = { translation = vec3(0, 1.6, 0) },
			MeshRenderer = { mesh = { shape = { Sphere = { radius = 0.16, segments = 16 } } }, material = { inline = LAMP } },
			PointLight = { color = { 1, 0.85, 0.4 }, intensity_lm = 300, range = 5, radius = 0.05 },
		},
	})
end

function Spot:start()
	self.target = nil
	self.lost = 0
end

function Spot:update(dt)
	local who = world.find(self.props.target)
	local near = who ~= nil and (who.position - self.entity.position):flat():length() < self.props.range
	if near and not self.target then
		self.target = who
		print(`Spotlight: found {who.name}`)
	elseif not near and self.target then
		self.target = nil
		self.lost += 1
		print(`Spotlight: lost {self.target.name}`)
	end
	if self.target then
		draw.line(self.lamp.position, self.target.position, { color = "yellow", on_top = true })
	end
end

function Spot:draw_gizmos()
	draw.circle(vec3(0, 0.05, 0), self.props.range, { color = if self.target then "yellow" else "gray", alpha = 0.7 })
end

return Spot
"#;

/// The Rewind tab: a patrol drone, a turret watching it and a spotlight with a bug play for
/// nine seconds while everything is recorded; then scrubbing back (the game pauses and the
/// drone and the turret's head go back to where they were, with the drone's path), the
/// turret's values, the jump to the spotlight's error and the frame before it, and the
/// recording after Stop. `editor --headless --size 1920x1080 --shots <dir> --script rewind`.
pub fn rewind_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        dusk_sky(world);
        let scripts = engine_script::scripts_root(world);
        copy_dir(&scripts.join(EXAMPLES), &root.join(EXAMPLES));
        let _ = std::fs::write(root.join(EXAMPLES).join("spotlight.luau"), SPOTLIGHT);
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        let script = |path: &str, props: Value| {
            vec![(
                "Script",
                serde_json::to_value(Script::new(path).with_props(props)).unwrap_or_default(),
            )]
        };
        editor::spawn_with(
            world,
            editor,
            "Patrol drone".into(),
            script("examples/patrol.luau", json!({})),
            Transform::from_translation(REWIND_PATROL_AT),
        );
        editor::spawn_with(
            world,
            editor,
            "Turret".into(),
            script(
                "examples/turret.luau",
                json!({"target": "Drone", "range": 4.5, "sweep": 60}),
            ),
            Transform::from_translation(REWIND_TURRET_AT)
                .with_rotation(engine::core::math::Quat::from_rotation_y(1.35)),
        );
        editor::spawn_with(
            world,
            editor,
            "Spotlight".into(),
            script("examples/spotlight.luau", json!({})),
            Transform::from_translation(REWIND_SPOT_AT),
        );
        world.resource_mut::<EditorDock>().0 = rewind_layout();
        world.resource_mut::<ScriptsTab>().files_next = 0.0;
    };
    let open_track = |name: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            if let Some(e) = crate::shots::find(world, name) {
                world
                    .resource_mut::<crate::rewind::RewindTab>()
                    .open
                    .insert(e);
            }
        }
    };
    // The pointer resting on something the Rewind tab drew; with `click`, pressed there.
    let pointer = |what: String, click: bool, along: f32| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<crate::rewind::RewindTab>()
                .and_then(|t| t.drawn_at.get(&what).copied())
            else {
                return;
            };
            let at = Pos2::new(r.left() + r.width() * along, r.center().y);
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(at));
            if click {
                for pressed in [true, false] {
                    input.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
        }
    };
    let since_start = |secs: f64| {
        move |world: &mut World, ed: &mut Editor| {
            if let Some((from, _)) = world.resource::<engine_script::ScriptRewind>().span() {
                crate::rewind::show_at(world, ed, from + secs);
            }
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(0.4, 4.2, 7.0), DVec3::new(0.3, 1.0, -0.2)),
        Step::Wait(24),
        // Play: every script recorded as it runs (the Live playhead at the right).
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed);
        })),
        Step::Wait(2),
        Step::Do(Box::new(open_track("Patrol drone"))),
        Step::Wait(36),
        Step::Shot("rewind_01_recording_while_playing"),
        // A click back on the timeline: paused there, the drone and the turret's head where
        // they were, the drone's path, the gizmos as they were.
        Step::Do(Box::new(since_start(3.6))),
        Step::Wait(4),
        Step::Shot("rewind_02_scrubbed_back"),
        // The turret's values, its head's turn (yaw) as a curve under the pointer.
        Step::Select("Turret"),
        Step::Do(Box::new(open_track("Turret"))),
        Step::Wait(3),
        Step::Do(Box::new(pointer("value Turret yaw".into(), false, 0.55))),
        Step::Wait(3),
        Step::Shot("rewind_03_turret_values"),
        // The spotlight's error: the button jumps to it.
        Step::Select("Spotlight"),
        Step::Do(Box::new(open_track("Spotlight"))),
        Step::Wait(3),
        Step::Do(Box::new(pointer("errors".into(), true, 0.5))),
        Step::Wait(4),
        Step::Shot("rewind_04_at_the_error"),
        // A frame before: the target still there; it was cleared before the print read it.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            crate::rewind::step(world, ed, -1);
        })),
        Step::Wait(4),
        Step::Shot("rewind_05_a_frame_before"),
        // Stop: the scene is back, the recording stays to look through.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed);
        })),
        Step::Select(""),
        Step::Wait(6),
        Step::Do(Box::new(since_start(5.4))),
        Step::Wait(4),
        Step::Shot("rewind_06_after_stop"),
    ];
    ShotScript::new(dir, steps)
}

/// The rewind shots' layout: the scene view over the Rewind tab, full width.
fn rewind_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport]);
    let surface = dock.main_surface_mut();
    let [_view, _rewind] = surface.split_below(NodeIndex::root(), 0.52, vec![Tab::Rewind]);
    dock
}

// ----------------------------------------------------------------------------- tween shots

const TWEEN_BRIDGE_AT: DVec3 = DVec3::new(-2.6, 0.0, 0.4);
const TWEEN_RACE_AT: DVec3 = DVec3::new(1.4, 0.0, -6.2);

/// The Curves tab: a drawbridge on a timeline and the ease race play; the game paused part way
/// down shows the bridge's curve with the timeline's playhead and events, the landing key's
/// broken tangent, a key dragged (the bridge follows at once), a key's menu, the ease gallery
/// and the tweens running. `editor --headless --size 1920x1080 --shots <dir> --script tweens`.
pub fn tweens_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        editor.icons = false;
        dusk_sky(world);
        let scripts = engine_script::scripts_root(world);
        copy_dir(&scripts.join(EXAMPLES), &root.join(EXAMPLES));
        copy_dir(&scripts.join("curves"), &root.join("curves"));
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        let script = |path: &str, props: Value| {
            (
                "Script",
                serde_json::to_value(Script::new(path).with_props(props)).unwrap_or_default(),
            )
        };
        editor::spawn_with(
            world,
            editor,
            "Drawbridge".into(),
            vec![script(
                "examples/drawbridge.luau",
                json!({"span": 4.2, "width": 2.4}),
            )],
            Transform::from_translation(TWEEN_BRIDGE_AT).with_rotation(
                engine::core::math::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            ),
        );
        editor::spawn_with(
            world,
            editor,
            "Ease race".into(),
            vec![script(
                "examples/ease_race.luau",
                json!({"length": 4.5, "secs": 1.4}),
            )],
            Transform::from_translation(TWEEN_RACE_AT),
        );
        world.resource_mut::<EditorDock>().0 = curves_layout();
        world.resource_mut::<ScriptsTab>().files_next = 0.0;
    };
    let eval = |code: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            if let Err(e) = call_api(world, "script.eval", json!({ "code": code })) {
                engine::core::log::warn!("tween shots: {code}: {e}");
            }
        }
    };
    let curves = |f: fn(&mut crate::curves::CurvesTab)| {
        move |world: &mut World, _: &mut Editor| {
            f(&mut world.resource_mut::<crate::curves::CurvesTab>());
        }
    };
    // The pointer on something the Curves tab drew; with `button`, clicked there.
    let pointer = |what: &'static str, button: Option<egui::PointerButton>| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<crate::curves::CurvesTab>()
                .and_then(|t| t.drawn_at.get(what).copied())
            else {
                return;
            };
            let at = r.center();
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(at));
            if let Some(button) = button {
                for pressed in [true, false] {
                    input.push(egui::Event::PointerButton {
                        pos: at,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(2.2, 5.6, 8.4), DVec3::new(1.6, 0.9, -2.0)),
        Step::Wait(24),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed);
        })),
        Step::Wait(20),
        // Lowering, paused 1.15 s into its timeline: the deck part way down, the lamps lit.
        Step::Do(Box::new(eval(
            "local b = world.find('Drawbridge').script b:raise_now() b:toggle()",
        ))),
        Step::Wait(6),
        Step::Do(Box::new(eval(
            "world.find('Drawbridge').script:timeline('lower'):seek(1.15)",
        ))),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::pause(world, ed);
        })),
        Step::Select("Drawbridge"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            if let Some(e) = crate::shots::find(world, "Drawbridge") {
                crate::curves::show_track(world, e, "lower", "swing");
            }
        })),
        Step::Wait(6),
        Step::Shot("tweens_01_timeline_on_its_curve"),
        // The landing key: its two tangents set apart (fast in, a bounce out).
        Step::Do(Box::new(curves(|t| t.picked = Some(2)))),
        Step::Wait(3),
        Step::Shot("tweens_02_landing_key_tangents"),
        // The second key raised: the deck starts faster, and the paused bridge moves with it.
        Step::Do(Box::new(curves(|t| {
            t.picked = Some(1);
            t.edit(|c| c.keys[1].v = 0.46);
        }))),
        Step::Wait(3),
        Step::Do(Box::new(eval(
            "world.find('Drawbridge').script:timeline('lower'):seek(1.15)",
        ))),
        Step::Wait(4),
        Step::Shot("tweens_03_key_dragged_live"),
        // A key's menu: how the curve leaves it, and its tangent.
        Step::Do(Box::new(pointer(
            "key 2",
            Some(egui::PointerButton::Secondary),
        ))),
        Step::Wait(3),
        Step::Shot("tweens_04_key_menu"),
        Step::Do(Box::new(pointer(
            "canvas",
            Some(egui::PointerButton::Primary),
        ))),
        Step::Wait(2),
        // Every named ease, moving.
        Step::Do(Box::new(curves(|t| t.view = crate::curves::View::Eases))),
        Step::Wait(8),
        Step::Shot("tweens_05_ease_gallery"),
        // Going on: the runners race, the orb springs after the ring, the list shows each.
        Step::Do(Box::new(curves(|t| t.view = crate::curves::View::Curve))),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed);
        })),
        Step::Select("Ease race"),
        Step::Wait(14),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::pause(world, ed);
        })),
        Step::Wait(3),
        Step::Shot("tweens_06_tweens_running"),
        // The winch's keys are in the script: shown, with Save as file.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            if let Some(e) = crate::shots::find(world, "Drawbridge") {
                crate::curves::show_track(world, e, "lower", "winch");
            }
        })),
        Step::Wait(4),
        Step::Shot("tweens_07_keys_in_the_script"),
    ];
    ShotScript::new(dir, steps)
}

/// Where the cutscene shots' drawbridge stands (as in the showcase's script courtyard).
const CINEMATIC_BRIDGE_AT: DVec3 = DVec3::new(-2.69, 0.0, 10.05);
const CINEMATIC_PATH: &str = "cutscenes/courtyard.cutscene";

/// `--script cutscenes`: the courtyard cutscene in the Sequencer, posed as it is scrubbed with
/// motion trails and the cut camera in the corner, axes unfolded, auto key, the add-track
/// menu, an axis in the Curves tab, and playing in the game.
pub fn cutscenes_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        dusk_sky(world);
        let scripts = engine_script::scripts_root(world);
        for folder in [EXAMPLES, "curves", "cutscenes"] {
            copy_dir(&scripts.join(folder), &root.join(folder));
        }
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        editor::spawn_with(
            world,
            editor,
            "Drawbridge".into(),
            vec![(
                "Script",
                serde_json::to_value(
                    Script::new("examples/drawbridge.luau")
                        .with_props(json!({"span": 3.4, "width": 2.2})),
                )
                .unwrap_or_default(),
            )],
            Transform::from_translation(CINEMATIC_BRIDGE_AT)
                .with_rotation(engine::core::math::Quat::from_rotation_y(2.88)),
        );
        let orb = MeshRenderer::new(
            Shape::Sphere {
                radius: 0.24,
                segments: 24,
            },
            StandardMaterial::color(0.3, 0.22, 0.1).with_emissive([1.0, 0.72, 0.36], 2.0),
        )
        .without_shadows();
        editor::spawn_with(
            world,
            editor,
            "Herald".into(),
            vec![
                (
                    "MeshRenderer",
                    serde_json::to_value(orb).unwrap_or_default(),
                ),
                (
                    "PointLight",
                    json!({"color": [1.0, 0.72, 0.42], "intensity_lm": 0.0, "range": 9.0, "radius": 0.24}),
                ),
            ],
            Transform::from_xyz(0.0, 4.6, 0.0),
        );
        for (name, eye, target, fov) in [
            ("Cam wide", [9.5, 8.6, 13.5], [0.0, 4.6, 0.0], 50.0),
            ("Cam herald", [2.48, 4.84, 1.94], [-0.48, 4.18, 2.72], 44.0),
            ("Cam bridge", [-6.7, 1.05, 5.3], [-2.3, 1.2, 8.0], 40.0),
        ] {
            let camera = Camera {
                active: false,
                ..Camera::perspective(fov)
            };
            editor::spawn_with(
                world,
                editor,
                name.into(),
                vec![("Camera", serde_json::to_value(camera).unwrap_or_default())],
                Transform::from_xyz(eye[0], eye[1], eye[2])
                    .looking_at(DVec3::new(target[0], target[1], target[2]), Vec3::Y),
            );
        }
        editor::spawn_with(
            world,
            editor,
            "Courtyard cinematic".into(),
            vec![(
                "CutscenePlayer",
                json!({"path": "cutscenes/courtyard", "autoplay": false}),
            )],
            Transform::default(),
        );
        world.resource_mut::<EditorDock>().0 = sequencer_layout();
        crate::sequencer::open(world, CINEMATIC_PATH);
    };
    let seq = |f: fn(&mut crate::sequencer::SequencerTab)| {
        move |world: &mut World, _: &mut Editor| {
            f(&mut world.resource_mut::<crate::sequencer::SequencerTab>());
        }
    };
    // The index of the Herald's position track.
    let herald_position = |world: &World| {
        world
            .get_resource::<engine_script::CutsceneFiles>()
            .and_then(|f| f.loaded(CINEMATIC_PATH))
            .and_then(|c| {
                c.tracks
                    .iter()
                    .position(|t| t.bind() == "Herald" && t.label() == "position")
            })
    };
    // The pointer clicked on something the Sequencer drew.
    let click = |what: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<crate::sequencer::SequencerTab>()
                .and_then(|t| t.drawn_at.get(what).copied())
            else {
                return;
            };
            let at = r.center();
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                input.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select("Herald"),
        Step::Camera(DVec3::new(13.5, 7.4, 7.5), DVec3::new(-1.4, 2.4, 5.2)),
        Step::Wait(20),
        // 2.5 s in: the herald risen and lit, the wide camera in the corner, every object's
        // path drawn through the scene.
        Step::Do(Box::new(seq(|t| t.seek(2.5)))),
        Step::Wait(8),
        Step::Shot("cutscenes_01_sequencer"),
        // 5 s, in the blend to the herald's camera: its position unfolded into axes, the keys
        // at 5 s picked.
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            let Some(i) = herald_position(world) else {
                return;
            };
            let mut tab = world.resource_mut::<crate::sequencer::SequencerTab>();
            tab.unfolded.insert(i);
            tab.selected = vec![crate::sequencer::Sel {
                track: i,
                axis: None,
                t: 5.0,
            }];
            tab.seek(5.0);
        })),
        Step::Wait(6),
        Step::Shot("cutscenes_02_axes_unfolded"),
        // Auto key at 7 s: the herald lifted 0.9 m keys only its height; the trail bends.
        Step::Do(Box::new(seq(|t| {
            t.auto_key = true;
            t.selected.clear();
            t.seek(7.0);
        }))),
        Step::Wait(4),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            if let Some(e) = crate::shots::find(world, "Herald")
                && let Some(mut t) = world.get_mut::<Transform>(e)
            {
                t.translation.y += 0.9;
            }
        })),
        Step::Wait(6),
        Step::Shot("cutscenes_03_auto_key"),
        // ➕ Track for the selection: its transform, its numbers, an event, a cut.
        Step::Do(Box::new(seq(|t| t.auto_key = false))),
        Step::Do(Box::new(click("add track"))),
        Step::Wait(4),
        Step::Shot("cutscenes_04_add_track"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
        })),
        Step::Wait(2),
        // The height axis in the Curves tab (a double-click on its row).
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            if let Some(i) = herald_position(world) {
                crate::curves::show_channel(world, CINEMATIC_PATH, i, "y");
            }
        })),
        Step::Wait(6),
        Step::Shot("cutscenes_05_axis_in_curves"),
        // Playing in the game: the drawbridge lowers on its event, the corner shows the
        // cutscene's camera, the playhead follows.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            crate::sequencer::open(world, CINEMATIC_PATH);
            editor::play(world, ed);
        })),
        Step::Wait(4),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let args =
                json!({"path": "cutscenes/courtyard", "play": true, "at": "Courtyard cinematic"});
            if let Err(e) = call_api(world, "script.cutscene", args) {
                engine::core::log::warn!("cutscene shots: {e}");
            }
        })),
        Step::Wait(27),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::pause(world, ed);
        })),
        Step::Wait(3),
        Step::Shot("cutscenes_06_playing"),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed);
        })),
        Step::Wait(10),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::pause(world, ed);
        })),
        Step::Wait(3),
        Step::Shot("cutscenes_07_bridge_cut"),
    ];
    ShotScript::new(dir, steps)
}

/// Where the story shots put the keeper: beside the rune seal ([`SEAL_AT`]), turned to where
/// the player stands.
const STORY_KEEPER_AT: DVec3 = DVec3::new(2.5, 0.0, -0.6);
const STORY_PLAYER_AT: DVec3 = DVec3::new(0.9, 0.88, 1.6);
/// Where the story shots muster the captain's company (he faces +Z, to his rank), west of the
/// seal.
const STORY_MUSTER_AT: DVec3 = DVec3::new(-4.0, 0.0, 6.0);
/// The drawbridge of the captain's quest, east of the muster.
const STORY_BRIDGE_AT: DVec3 = DVec3::new(3.2, 0.0, 8.4);

/// Screenshots of conversations and quests (`--script story`): the keeper's conversation
/// (dialogue/keeper.yarn) as a map in the Story tab; talked to in the game, its node lit and
/// its options beside it; the quest it gives following the seal's runes by itself; the thanks
/// once the door is open; a node played a line at a time; the file in the Scripts tab; then a
/// choice made by walking and its skill checks (dialogue/muster.yarn): planned from above with
/// each check's odds, open in the game, the player out of the rank (the soldiers turn and
/// mutter), at the captain's ear, the check rolled over the ring, and his answer.
pub fn story_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        dusk_sky(world);
        let scripts = engine_script::scripts_root(world);
        for folder in [EXAMPLES, "dialogue", "quests", "cutscenes", "curves"] {
            copy_dir(&scripts.join(folder), &root.join(folder));
        }
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        let _ = call_api(world, "story.quests", json!({"reset": true}));
        editor::spawn_with(
            world,
            editor,
            "Seal".into(),
            vec![(
                "Script",
                serde_json::to_value(Script::new("examples/seal.luau")).unwrap_or_default(),
            )],
            Transform::from_translation(SEAL_AT),
        );
        editor::spawn_with(
            world,
            editor,
            "Keeper".into(),
            vec![
                (
                    "Script",
                    serde_json::to_value(Script::new("examples/keeper.luau")).unwrap_or_default(),
                ),
                (
                    "Interactable",
                    json!({"verb": "Talk", "reach_m": 2.6, "offset": [0.0, 1.5, 0.0], "enabled": true}),
                ),
            ],
            Transform::from_translation(STORY_KEEPER_AT)
                .with_rotation(engine::core::math::Quat::from_rotation_y(-0.45)),
        );
        let body = MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x3d6fb6),
        );
        // The player's body: what walks to the spots of a choice made by walking.
        editor::spawn_with(
            world,
            editor,
            "Player".into(),
            vec![
                (
                    "MeshRenderer",
                    serde_json::to_value(body).unwrap_or_default(),
                ),
                (
                    "Interactor",
                    serde_json::to_value(engine::world::Interactor).unwrap_or_default(),
                ),
            ],
            Transform::from_translation(STORY_PLAYER_AT),
        );
        world.resource_mut::<EditorDock>().0 = story_layout();
        crate::story::open(world, "dialogue/keeper");
    };
    // E on `target` (a scene entity or a part, by name), by the player.
    let press = |target: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            let named = |world: &mut World, name: &str| {
                let mut q = world.query::<(Entity, &Name)>();
                q.iter(world)
                    .find(|(_, n)| n.as_str() == name)
                    .map(|(e, _)| e)
            };
            let (Some(target), Some(actor)) =
                (named(world, target), crate::shots::find(world, "Player"))
            else {
                return;
            };
            let from = world
                .get::<Transform>(actor)
                .map_or(DVec3::ZERO, |t| t.translation);
            world.write_message(engine::world::Interact {
                actor,
                target,
                from,
            });
        }
    };
    // A click on something the Story tab drew ("option 2", "talk", "node Lore").
    let click = |what: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<crate::story::StoryTab>()
                .and_then(|t| t.drawn_at.get(what).copied())
            else {
                engine::core::log::warn!("story shots: nothing drawn as {what}");
                return;
            };
            let at = r.center();
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                input.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
        }
    };
    let play = |world: &mut World, ed: &mut Editor| editor::play(world, ed);
    // The captain and his company, his spots as his children (as a scene has them), and the
    // player in the gap of his rank.
    let muster = |world: &mut World, ed: &mut Editor| {
        world.resource_mut::<EditorDock>().0 = story_layout();
        let script = Script::new("examples/captain.luau").with_props(json!({"recruit": false}));
        let captain = editor::spawn_with(
            world,
            ed,
            "Captain".into(),
            vec![
                ("Script", serde_json::to_value(script).unwrap_or_default()),
                (
                    "Interactable",
                    json!({"verb": "Talk", "reach_m": 2.6, "offset": [0.0, 1.5, 0.0], "enabled": true}),
                ),
            ],
            Transform::from_translation(STORY_MUSTER_AT),
        );
        for (name, [x, y, z], radius) in engine_script::demo::MUSTER_SPOTS {
            crate::story::place_spot(world, ed, Some(captain), name, DVec3::new(x, y, z), radius);
        }
        if let Some(p) = crate::shots::find(world, "Player")
            && let Some(mut t) = world.get_mut::<Transform>(p)
        {
            t.translation = STORY_MUSTER_AT + DVec3::new(0.0, 0.88, 3.2);
        }
        // The drawbridge the captain's quest sends you to, north-east of the muster, its deck
        // lowering south.
        let bridge = Script::new(engine_script::demo::BRIDGE_SCRIPT)
            .with_props(json!({"span": 3.4, "width": 2.2}));
        editor::spawn_with(
            world,
            ed,
            engine_script::demo::BRIDGE_NAME.into(),
            vec![
                ("Script", serde_json::to_value(bridge).unwrap_or_default()),
                (
                    "Interactable",
                    json!({"verb": "Lower or raise", "reach_m": 3.5, "offset": [0.0, 1.0, 1.2], "enabled": true}),
                ),
            ],
            Transform::from_translation(STORY_BRIDGE_AT)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        );
        crate::story::open(world, "dialogue/muster");
        // The scene starts with the parley orders read: +2 on the whisper's check.
        let _ = call_api(world, "story.facts", json!({"set": {"read_orders": true}}));
    };
    // The player out of the rank (in no ring), then at the captain's ear.
    let step_out = |world: &mut World, _: &mut Editor| {
        if let Some(p) = crate::shots::find(world, "Player")
            && let Some(mut t) = world.get_mut::<Transform>(p)
        {
            t.translation = STORY_MUSTER_AT + DVec3::new(-1.0, 0.88, 1.9);
        }
    };
    let to_ear = |world: &mut World, _: &mut Editor| {
        if let Some(p) = crate::shots::find(world, "Player")
            && let Some(mut t) = world.get_mut::<Transform>(p)
        {
            t.translation = STORY_MUSTER_AT + DVec3::new(-0.62, 0.88, -0.18);
        }
    };
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select("Keeper"),
        Step::Camera(DVec3::new(2.3, 2.3, 6.4), DVec3::new(1.0, 1.15, -1.2)),
        Step::Wait(20),
        // Before Play: the conversation's nodes, where each goes, the quest not started.
        Step::Shot("story_01_map"),
        Step::Do(Box::new(play)),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Select(""),
        // Beside the player, the keeper and the seal ahead.
        Step::Camera(DVec3::new(-0.4, 1.9, 3.2), DVec3::new(1.9, 1.1, -0.3)),
        Step::Wait(2),
        // Talk (E): the first meeting's node of the Start group, its lines, its options.
        Step::Do(Box::new(press("Keeper"))),
        Step::Wait(6),
        Step::Shot("story_02_talking"),
        // "Can it be opened?": Offer; <<raise_staff>> holds the conversation while it plays.
        Step::Do(Box::new(click("option 2"))),
        Step::Wait(4),
        Step::Shot("story_03_raise_staff"),
        Step::Wait(14),
        // The quest it gave follows the runes by itself: two touched, 2 of 3.
        Step::Do(Box::new(press("Left rune"))),
        Step::Wait(3),
        Step::Do(Box::new(press("Right rune"))),
        Step::Wait(8),
        Step::Shot("story_04_quest_follows_the_runes"),
        // The last rune: the door sinks; back to the keeper, whose open-door node thanks you,
        // and that ends the quest.
        Step::Do(Box::new(press("Middle rune"))),
        Step::Wait(16),
        Step::Do(Box::new(press("Keeper"))),
        Step::Wait(8),
        Step::Shot("story_05_door_open_quest_done"),
        Step::Do(Box::new(click("option 2"))),
        Step::Wait(4),
        // ▶ Talk from Lore: the node played a line at a time (Continue), from the tab.
        Step::Do(Box::new(click("node Lore"))),
        Step::Wait(2),
        Step::Do(Box::new(click("talk"))),
        Step::Wait(3),
        Step::Do(Box::new(click("continue"))),
        Step::Wait(3),
        Step::Shot("story_06_a_line_at_a_time"),
        // The file in the Scripts tab, its nodes listed; a jump to a node that isn't there.
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::stop(world, ed);
            world.resource_mut::<EditorDock>().0 = story_text_layout();
            world.resource_scope(|world, mut tab: Mut<ScriptsTab>| {
                open(world, &mut tab, "dialogue/keeper.yarn", Some(36));
                let i = tab.current;
                if let Some(doc) = tab.docs.get_mut(i) {
                    doc.text = doc.text.replacen("<<jump Offer>>", "<<jump Ofer>>", 1);
                }
            });
        })),
        Step::Wait(8),
        Step::Shot("story_07_yarn_in_scripts"),
        // A choice made by walking (dialogue/muster.yarn): its options name the captain's
        // spots, two are skill checks (their odds on the cards, the dice under Checks); the
        // plan from above beside the map, a spot selected; the scene view looks down as the
        // game's view will.
        Step::Do(Box::new(muster)),
        Step::Select("Spot ear"),
        Step::Camera(
            STORY_MUSTER_AT + DVec3::new(2.8, 2.4, -3.6),
            STORY_MUSTER_AT + DVec3::new(0.0, 0.6, 1.6),
        ),
        Step::Wait(8),
        Step::Do(Box::new(click("view from above"))),
        Step::Wait(10),
        Step::Shot("story_08_spots_plan"),
        // Play, E on the captain: he asks, and the choice waits for a walk, its rings and
        // labels as in the game (each check's odds, what makes them in the panel), the game's
        // view from above in the corner.
        Step::Do(Box::new(play)),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            dusk_sky(world)
        })),
        Step::Select(""),
        Step::Do(Box::new(press("Captain"))),
        Step::Wait(10),
        Step::Shot("story_09_choosing"),
        // Out of the rank, seen from behind him: the soldiers turn their heads to follow,
        // and one mutters (a bark, over his head).
        Step::Do(Box::new(step_out)),
        Step::Camera(
            STORY_MUSTER_AT + DVec3::new(2.3, 1.9, -2.0),
            STORY_MUSTER_AT + DVec3::new(-0.5, 1.0, 2.0),
        ),
        Step::Wait(5),
        Step::Shot("story_10_out_of_the_rank"),
        // Once that bark is said, to his ear: the ring fills and another mutters.
        Step::Wait(26),
        Step::Do(Box::new(to_ear)),
        Step::Wait(3),
        Step::Shot("story_11_at_his_ear"),
        // Stood there long enough: the whisper is taken and its check rolled, over the ring
        // and in the transcript.
        Step::Wait(8),
        Step::Shot("story_12_the_roll"),
        // His answer, by how it went.
        Step::Wait(30),
        Step::Shot("story_13_his_answer"),
        // The quest the muster started (quests/dawn_parley.quest), its stages as a map: the
        // muster passed, the branch your answer picked now; in the scene view its marker over
        // the drawbridge, with how far it is.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            crate::story::open(world, "quests/dawn_parley.quest")
        })),
        Step::Camera(
            STORY_MUSTER_AT + DVec3::new(-1.6, 3.4, 6.4),
            STORY_BRIDGE_AT + DVec3::new(-3.4, 0.4, -2.6),
        ),
        Step::Wait(16),
        Step::Shot("story_14_quest_branch"),
        // Had you taken the front: the fork, two stages at once (the keeper's terms, the
        // ground), a marker over each.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            // (The answer first: a quest leaves its first stage as it starts when an exit holds.)
            let _ = call_api(
                world,
                "story.facts",
                json!({"set": {"spoke_up": true, "whispered": false}}),
            );
            let _ = call_api(
                world,
                "story.quests",
                json!({"reset": true, "start": "dawn_parley"}),
            );
        })),
        Step::Camera(DVec3::new(-5.2, 3.6, 3.6), DVec3::new(2.8, 1.0, 3.8)),
        Step::Wait(10),
        Step::Shot("story_15_the_fork"),
        // ⏭ Go to stage: the join by hand, its marker on the drawbridge to lower.
        Step::Do(Box::new(click("node speak"))),
        Step::Wait(2),
        Step::Do(Box::new(click("go to stage"))),
        Step::Wait(8),
        Step::Shot("story_16_go_to_stage"),
        // E on the drawbridge: it lowers, the story hears it ($bridge_down), and the quest
        // completes, the way it came lit.
        Step::Do(Box::new(press(engine_script::demo::BRIDGE_NAME))),
        Step::Camera(
            STORY_BRIDGE_AT + DVec3::new(-5.0, 2.6, -5.5),
            STORY_BRIDGE_AT + DVec3::new(0.0, 0.8, -0.8),
        ),
        Step::Wait(90),
        Step::Shot("story_17_quest_complete"),
    ];
    ShotScript::new(dir, steps)
}

/// Where the jobs shots put the innkeeper, the notice board and the two wolf dens, around the
/// player.
const JOBS_PLAYER_AT: DVec3 = DVec3::new(0.0, 0.88, 3.0);
const JOBS_INNKEEPER_AT: DVec3 = DVec3::new(1.7, 0.0, 1.3);
const JOBS_BOARD_AT: DVec3 = DVec3::new(-2.2, 0.0, 1.0);
/// (Clear of the starter scene's walls, crate stack, barrel and ramp, so every wolf shows.)
const JOBS_DENS: [(&str, DVec3, &str); 2] = [
    ("Kennel yard", DVec3::new(-4.9, 0.0, -3.0), "kennel"),
    ("Old well", DVec3::new(5.8, 0.0, 2.6), "well"),
];

/// Screenshots of radiant jobs and talking (`--script jobs`): an innkeeper with no
/// conversation of her own greets and lists the topics that fit her (dialogue/shared/), her
/// rumour; reading the notice board starts one of its jobs, its roles filled from the world
/// (the innkeeper, a den), shown on its card and marked in the scene; the den's wolves, then
/// struck there and counted (story events), the quest moves on to the bounty; the console's
/// sqo; ⏵ Play every path; paid at the innkeeper's topic, the quest completed.
pub fn jobs_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = move |world: &mut World, editor: &mut Editor| {
        dusk_sky(world);
        let scripts = engine_script::scripts_root(world);
        for folder in [
            EXAMPLES,
            "dialogue",
            "quests",
            "cutscenes",
            "curves",
            "places",
        ] {
            copy_dir(&scripts.join(folder), &root.join(folder));
        }
        world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
        world.remove_resource::<ScriptRuntime>();
        let _ = call_api(world, "story.quests", json!({"reset": true}));
        let script = |path: &str, props: Value| {
            serde_json::to_value(Script::new(path).with_props(props)).unwrap_or_default()
        };
        editor::spawn_with(
            world,
            editor,
            engine_script::demo::INNKEEPER_NAME.into(),
            vec![
                (
                    "Script",
                    script(engine_script::demo::INNKEEPER_SCRIPT, json!({})),
                ),
                ("Talk", json!({"tags": ["innkeeper", "gossip"]})),
                (
                    "Interactable",
                    json!({"verb": "Talk", "reach_m": 2.6, "offset": [0.0, 1.5, 0.0], "enabled": true}),
                ),
            ],
            Transform::from_translation(JOBS_INNKEEPER_AT)
                .with_rotation(Quat::from_rotation_y(-0.8)),
        );
        editor::spawn_with(
            world,
            editor,
            engine_script::demo::NOTICE_NAME.into(),
            vec![
                (
                    "Script",
                    script(engine_script::demo::NOTICE_SCRIPT, json!({})),
                ),
                (
                    "Interactable",
                    json!({"verb": "Read", "reach_m": 2.4, "offset": [0.0, 1.5, 0.2], "enabled": true}),
                ),
            ],
            Transform::from_translation(JOBS_BOARD_AT).with_rotation(Quat::from_rotation_y(0.75)),
        );
        for (d, (name, at, look)) in JOBS_DENS.into_iter().enumerate() {
            editor::spawn_with(
                world,
                editor,
                name.into(),
                vec![(
                    "Script",
                    script(engine_script::demo::DEN_SCRIPT, json!({"look": look})),
                )],
                Transform::from_translation(at),
            );
            let place = if d == 0 { "kennel_yard" } else { "old_well" };
            for (k, (ox, oz, yaw)) in engine_script::demo::WOLVES.into_iter().enumerate() {
                editor::spawn_with(
                    world,
                    editor,
                    format!("{name} wolf {}", k + 1),
                    vec![
                        (
                            "Script",
                            script(
                                engine_script::demo::WOLF_SCRIPT,
                                json!({"den": place, "coat": (k as f64 * 0.37 + d as f64 * 0.5) % 1.0}),
                            ),
                        ),
                        (
                            "Interactable",
                            json!({"verb": "Strike", "reach_m": 2.2, "enabled": true}),
                        ),
                    ],
                    Transform::from_translation(at + DVec3::new(ox, 0.0, oz))
                        .with_rotation(Quat::from_rotation_y(yaw)),
                );
            }
        }
        let body = MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x3d6fb6),
        );
        editor::spawn_with(
            world,
            editor,
            "Player".into(),
            vec![
                (
                    "MeshRenderer",
                    serde_json::to_value(body).unwrap_or_default(),
                ),
                (
                    "Interactor",
                    serde_json::to_value(engine::world::Interactor).unwrap_or_default(),
                ),
            ],
            Transform::from_translation(JOBS_PLAYER_AT),
        );
        world.resource_mut::<EditorDock>().0 = story_layout();
        crate::story::open(world, "quests/wolf_bounty.quest");
    };
    let named = |world: &mut World, name: &str| {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
    };
    // E on `target`, by the player.
    let press_now = move |world: &mut World, target: &str| {
        let (Some(target), Some(actor)) =
            (named(world, target), crate::shots::find(world, "Player"))
        else {
            engine::core::log::warn!("jobs shots: no {target}");
            return;
        };
        let from = world
            .get::<Transform>(actor)
            .map_or(DVec3::ZERO, |t| t.translation);
        world.write_message(engine::world::Interact {
            actor,
            target,
            from,
        });
    };
    let press = move |target: &'static str| {
        move |world: &mut World, _: &mut Editor| press_now(world, target)
    };
    let click = |what: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            let Some(r) = world
                .get_resource::<crate::story::StoryTab>()
                .and_then(|t| t.drawn_at.get(what).copied())
            else {
                engine::core::log::warn!("jobs shots: nothing drawn as {what}");
                return;
            };
            let at = r.center();
            let input = &mut world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected;
            input.push(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                input.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
        }
    };
    let aim = |world: &mut World, ed: &Editor, eye: DVec3, target: DVec3| {
        if let Some(mut t) = world.get_mut::<Transform>(ed.camera) {
            *t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
            let fwd = t.forward();
            if let Some(mut cam) = world.get_mut::<crate::camera::EditorCamera>(ed.camera) {
                *cam = crate::camera::EditorCamera::looking(fwd);
            }
        }
    };
    // The den the bounty picked: its scene entity's name and middle.
    let den_of = |world: &mut World| -> Option<(&'static str, DVec3)> {
        let all = call_api(world, "story.quests", json!({})).ok()?;
        let q = all
            .as_array()?
            .iter()
            .find(|q| q["id"] == "wolf_bounty")?
            .clone();
        let den = q["roles"]["den"].as_str()?.to_string();
        let k = if den == "kennel_yard" { 0 } else { 1 };
        Some((JOBS_DENS[k].0, JOBS_DENS[k].1))
    };
    let console = |lines: &'static [&'static str]| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                for l in lines {
                    tab.console_line = (*l).to_string();
                    crate::story::run_console(world, &mut tab);
                }
                tab.scroll_to = Some("console".into());
            });
        }
    };
    // The newest conversation: read on until `text` is an option, then pick it (once).
    let pick = |text: &'static str| {
        move |world: &mut World, _: &mut Editor| {
            let now = call_api(world, "story.state", json!({})).unwrap_or_default();
            let run = &now["current"];
            let Some(id) = run["id"].as_u64() else {
                return;
            };
            let picked = run["lines"]
                .as_array()
                .is_some_and(|l| l.iter().any(|l| l["choice"] == true && l["text"] == text));
            if picked || run["done"] == true {
                return;
            }
            // story.choose counts options from 1; 0 reads on.
            let index = run["options"]
                .as_array()
                .and_then(|o| o.iter().position(|o| o == text))
                .map(|k| k + 1);
            match index {
                Some(index) => {
                    let _ = call_api(world, "story.choose", json!({"id": id, "index": index}));
                }
                None if run["waiting"] == "reading" => {
                    let _ = call_api(world, "story.choose", json!({"id": id, "index": 0}));
                }
                None => {}
            }
        }
    };
    let overview = (DVec3::new(0.4, 6.4, 9.6), DVec3::new(0.0, 0.4, -4.8));
    let at_inn = (DVec3::new(1.0, 2.0, 4.1), DVec3::new(1.6, 1.25, 1.3));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(0.6, 3.4, 8.6), DVec3::new(0.0, 0.6, -2.4)),
        Step::Wait(24),
        // Before Play: the bounty's stages as a map, the innkeeper, the board and both dens.
        Step::Shot("jobs_01_the_board_and_the_dens"),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        // Play starts the sky from the scene's time: a summer evening, held.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(
                    world,
                    json!({"hour": 18.2, "day_of_year": 165.0, "hours_per_second": 0.0}),
                );
            }
        })),
        // The story's clock to the same evening (greetings go by the hour).
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let _ = call_api(world, "story.console", json!({"command": "wait 18"}));
        })),
        Step::Select(""),
        Step::Wait(90),
        // Talk (E) to the innkeeper: the shared greeting, then the topics that fit her (the
        // conversation shows beside the quest it is not in, with a link to its file).
        Step::Camera(at_inn.0, at_inn.1),
        Step::Do(Box::new(press(engine_script::demo::INNKEEPER_NAME))),
        Step::Wait(8),
        Step::Shot("jobs_02_innkeeper_greets_with_topics"),
        // Heard anything? Her rumour (the board's bounty, as none is running).
        Step::Do(Box::new(click("option 2"))),
        Step::Wait(6),
        Step::Shot("jobs_03_a_rumour"),
    ];
    for _ in 0..3 {
        steps.push(Step::Do(Box::new(pick("Goodbye."))));
        steps.push(Step::Wait(3));
    }
    steps.extend([
        // Read the board: one of its jobs starts (here the bounty), its roles filled.
        // (The letter's Keeper and Captain aren't in this scene, so the letter can't start.)
        Step::Do(Box::new(press(engine_script::demo::NOTICE_NAME))),
        Step::Wait(3),
        Step::Camera(overview.0, overview.1),
        Step::Wait(12),
        Step::Shot("jobs_04_the_board_gives_a_job"),
        // At the den it picked, its wolves on their feet.
        Step::Do(Box::new(move |world: &mut World, ed: &mut Editor| {
            let Some((_, at)) = den_of(world) else {
                return;
            };
            if let Some(p) = crate::shots::find(world, "Player")
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                t.translation = at + DVec3::new(0.0, 0.88, 2.4);
            }
            let side = if at.x < 0.0 { 1.0 } else { -1.0 };
            aim(
                world,
                ed,
                at + DVec3::new(side * 3.9, 4.2, 4.8),
                at + DVec3::new(0.0, 0.3, -0.3),
            );
        })),
        Step::Wait(20),
        Step::Shot("jobs_05_at_the_den"),
        // Three wolves struck, each a kill story event there: the quest moves on.
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            let Some((name, _)) = den_of(world) else {
                return;
            };
            for k in 1..=3 {
                press_now(world, &format!("{name} wolf {k}"));
            }
        })),
        Step::Wait(40),
        Step::Shot("jobs_06_wolves_struck_quest_moves_on"),
        // The console: sqo, getstage.
        Step::Camera(overview.0, overview.1),
        Step::Do(Box::new(console(&["sqo", "getstage wolf_bounty"]))),
        Step::Wait(8),
        Step::Shot("jobs_07_console"),
        // ⏵ Play every path: each quest plays itself and is put back.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                crate::story::play_quest(world, &mut tab, "wolf_bounty");
                crate::story::play_quest(world, &mut tab, "board_letter");
                tab.scroll_to = Some("play wolf_bounty".into());
            });
        })),
        Step::Wait(8),
        Step::Shot("jobs_08_play_every_path"),
        // Back to the innkeeper: "About the wolves." pays, and the quest completes.
        Step::Do(Box::new(move |world: &mut World, ed: &mut Editor| {
            if let Some(p) = crate::shots::find(world, "Player")
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                t.translation = JOBS_PLAYER_AT;
            }
            aim(world, ed, at_inn.0, at_inn.1);
            press_now(world, engine_script::demo::INNKEEPER_NAME);
        })),
        Step::Wait(8),
    ]);
    for _ in 0..3 {
        steps.push(Step::Do(Box::new(pick("About the wolves."))));
        steps.push(Step::Wait(4));
    }
    steps.extend([Step::Wait(8), Step::Shot("jobs_09_paid_quest_complete")]);
    ShotScript::new(dir, steps)
}

/// Stand-in bodies for the people a stage brings in (Kit Fenn, the grey coats), stood on the
/// ground when brought in at its height; the dead lie down. Anyone NPC AI already gives a body
/// (the wolves, the rat) keeps theirs.
fn dress(world: &mut World) {
    let bare: Vec<(Entity, String)> = world
        .query_filtered::<(Entity, &Name, &engine_script::quest_do::QuestSpawned), (
            Without<MeshRenderer>,
            Without<engine_npc::StandIn>,
        )>()
        .iter(world)
        .filter(|(_, _, q)| !q.prop)
        .map(|(e, n, _)| (e, n.as_str().to_string()))
        .collect();
    for (e, name) in bare {
        let hex = if name.starts_with("Kit") {
            0x9c4a2a
        } else if name.starts_with("Grey coat") {
            0x80868e
        } else {
            0x7a6a52
        };
        let mut ent = world.entity_mut(e);
        if let Some(mut t) = ent.get_mut::<Transform>()
            && t.translation.y < 0.5
        {
            t.translation.y += 0.88;
        }
        ent.insert(MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(hex),
        ));
    }
    let dead = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|s| s.dead.clone())
        .unwrap_or_default();
    if dead.is_empty() {
        return;
    }
    let lying: Vec<Entity> = world
        .query_filtered::<(Entity, &Name), With<MeshRenderer>>()
        .iter(world)
        .filter(|(_, n)| dead.contains(n.as_str()))
        .map(|(e, _)| e)
        .collect();
    for e in lying {
        if let Some(mut t) = world.get_mut::<Transform>(e)
            && t.translation.y > 0.5
        {
            t.translation.y = 0.32;
            t.rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        }
    }
}

/// A line of `who`'s beginning `start` has been up a moment (over their head).
fn said(world: &mut World, who: &str, start: &str) -> bool {
    world
        .get_resource::<engine_script::story::StoryBarks>()
        .is_some_and(|b| {
            b.lines
                .iter()
                .any(|l| l.speaker == who && l.text.starts_with(start) && l.age > 0.6)
        })
}

/// Where the opening's tavern stands in the starter courtyard for these shots (the Valley's
/// `places/valley.places` puts it in the village; the scene plays the same in either).
const OPENING_TAVERN: [(&str, [f64; 3], f64); 5] = [
    ("tavern", [0.0, 0.0, 0.0], 9.0),
    ("tavern.common", [0.0, 0.0, 1.0], 6.0),
    ("tavern.door", [-3.2, 0.0, 3.6], 1.5),
    ("tavern.hearth", [2.6, 0.0, -0.4], 1.5),
    ("tavern.back", [0.0, 0.0, -4.6], 2.0),
];
const OPENING_PLAYER_AT: DVec3 = DVec3::new(-0.6, 0.88, 4.4);
const OPENING_QUESTS: [&str; 6] = [
    "valley_dawn",
    "a_rat_in_the_cellar",
    "the_bell_road",
    "first_blood",
    "wolves_at_the_woodline",
    "boat_on_the_lake",
];

/// `editor --headless --size 2560x1440 --shots <dir> --script opening`: the Valley opening's
/// quests in the Story tab (the RPG's scripts folder before them, A Rat in the Cellar and The
/// Bell Road as stage maps, every path of all six played), then Kit Fenn's death played as a
/// scene in the courtyard: he comes in and walks to the hearth, the innkeeper calls for the
/// healer, he waits for the player, his last words, and the grey coats at the door. People a
/// stage brings in get stand-in capsules here (the game gives them bodies).
pub fn opening_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let rpg = std::sync::Arc::new(std::sync::Mutex::new(std::path::PathBuf::new()));
    // Before: the RPG's scripts folder as it was (one stand-in quest).
    let before = {
        let root = root.clone();
        let rpg = rpg.clone();
        move |world: &mut World, editor: &mut Editor| {
            dusk_sky(world);
            // Steady steps for the scene's timing: a tenth of a second a frame.
            world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: 0.1 });
            let from = engine_script::scripts_root(world)
                .parent()
                .map(|p| p.join("rpg").join("scripts"))
                .unwrap_or_default();
            *rpg.lock().unwrap() = from.clone();
            let _ = std::fs::create_dir_all(root.join("quests"));
            let _ = std::fs::copy(
                from.join("quests/board_and_bed.quest"),
                root.join("quests/board_and_bed.quest"),
            );
            world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
            world.remove_resource::<ScriptRuntime>();
            let _ = call_api(world, "story.quests", json!({"reset": true}));
            let body = |hex: u32| {
                serde_json::to_value(MeshRenderer::new(
                    Shape::Capsule {
                        radius: 0.3,
                        height: 1.2,
                        segments: 0,
                    },
                    StandardMaterial::hex(hex),
                ))
                .unwrap_or_default()
            };
            editor::spawn_with(
                world,
                editor,
                "Player".into(),
                vec![
                    ("MeshRenderer", body(0x3d6fb6)),
                    (
                        "Interactor",
                        serde_json::to_value(engine::world::Interactor).unwrap_or_default(),
                    ),
                ],
                Transform::from_translation(OPENING_PLAYER_AT),
            );
            editor::spawn_with(
                world,
                editor,
                "Innkeeper".into(),
                vec![
                    ("MeshRenderer", body(0xb08a5a)),
                    ("Talk", json!({"tags": ["innkeeper"]})),
                    (
                        "Interactable",
                        json!({"verb": "Talk", "reach_m": 2.6, "offset": [0.0, 1.5, 0.0], "enabled": true}),
                    ),
                ],
                Transform::from_translation(DVec3::new(1.4, 0.88, -1.9))
                    .with_rotation(Quat::from_rotation_y(0.4)),
            );
            world.resource_mut::<EditorDock>().0 = story_layout();
            crate::story::open(world, "quests/board_and_bed.quest");
        }
    };
    // After: the opening's quests, talk, places and prop scripts, the tavern in the courtyard.
    let after = {
        let root = root.clone();
        move |world: &mut World, _: &mut Editor| {
            let from = rpg.lock().unwrap().clone();
            for folder in ["quests", "dialogue", "places", "actors"] {
                copy_dir(&from.join(folder), &root.join(folder));
            }
            let path = root.join("places/valley.places");
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let json: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            if let Ok(mut v) = serde_json::from_str::<Value>(&json) {
                if let Some(list) = v["places"].as_array_mut() {
                    for p in list {
                        let id = p["id"].as_str().unwrap_or("").to_string();
                        if let Some((_, at, r)) = OPENING_TAVERN.iter().find(|(n, _, _)| *n == id) {
                            p["at"] = json!(at);
                            p["radius"] = json!(r);
                        }
                    }
                }
                let _ = std::fs::write(
                    &path,
                    format!(
                        "// The Valley's places, the tavern moved into the editor's courtyard for \
                         these shots.\n{}",
                        serde_json::to_string_pretty(&v).unwrap_or_default()
                    ),
                );
            }
            world.remove_resource::<ScriptRuntime>();
            let _ = call_api(world, "story.quests", json!({"reset": true}));
            crate::story::open(world, "quests/a_rat_in_the_cellar.quest");
        }
    };
    // Plays on until `when` holds, then holds the world still (time stops) for the shot.
    let until = move |when: fn(&mut World) -> bool, frames: u32| -> Vec<Step> {
        (0..frames)
            .map(|_| {
                Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
                    dress(world);
                    let held =
                        world.resource::<Time>().source() == TimeSource::Manual { step_secs: 0.0 };
                    if !held && when(world) {
                        world
                            .resource_mut::<Time>()
                            .set_source(TimeSource::Manual { step_secs: 0.0 });
                    }
                }))
            })
            .collect()
    };
    let go_on = || {
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: 0.1 });
        }))
    };
    let console = |lines: &'static [&'static str]| {
        move |world: &mut World, _: &mut Editor| {
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                for l in lines {
                    tab.console_line = (*l).to_string();
                    crate::story::run_console(world, &mut tab);
                }
            });
        }
    };
    let put_player = |at: DVec3| {
        move |world: &mut World, _: &mut Editor| {
            if let Some(p) = crate::shots::find(world, "Player")
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                t.translation = at;
                t.rotation = Quat::from_rotation_y(-0.9);
            }
        }
    };
    let wide = (DVec3::new(-2.2, 3.4, 9.4), DVec3::new(0.6, 0.7, 0.2));
    let close = (DVec3::new(-1.4, 2.3, 4.6), DVec3::new(2.0, 1.1, -0.2));
    let door = (DVec3::new(1.8, 2.6, 7.6), DVec3::new(-2.0, 1.0, 1.6));
    let mut steps = vec![
        Step::Do(Box::new(before)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(wide.0, wide.1),
        Step::Wait(24),
        Step::Shot("opening_00_before_one_stand_in_quest"),
        // The stage maps across the whole window (17 and 18 stages).
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = graph_layout();
        })),
        Step::Wait(2),
        Step::Do(Box::new(after)),
        Step::Wait(24),
        Step::Shot("opening_01_a_rat_in_the_cellar"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            crate::story::open(world, "quests/the_bell_road.quest");
        })),
        Step::Wait(12),
        Step::Shot("opening_02_the_bell_road"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = story_layout();
        })),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        // Play starts the sky from the scene's time: supper time, held.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(
                    world,
                    json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
                );
            }
        })),
        // ⏵ Play every path, all six: each quest plays itself through and is put back.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            crate::story::open(world, "quests/a_rat_in_the_cellar.quest");
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                for q in OPENING_QUESTS {
                    crate::story::play_quest(world, &mut tab, q);
                }
                tab.scroll_to = Some("play a_rat_in_the_cellar".into());
            });
        })),
        Step::Wait(12),
        Step::Shot("opening_03_every_path_of_six_quests"),
        // Supper: the courier comes in (the stage brings him and starts his scene).
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = scene_layout();
        })),
        Step::Do(Box::new(console(&[
            "wait 19",
            "startquest a_rat_in_the_cellar",
            "setstage a_rat_in_the_cellar courier",
        ]))),
        Step::Camera(wide.0, wide.1),
    ];
    steps.extend(until(|w| said(w, "Innkeeper", "Gods."), 160));
    steps.extend([
        Step::Wait(4),
        Step::Shot("opening_04_kit_at_the_hearth"),
        go_on(),
    ]);
    steps.extend(until(|w| said(w, "Kit Fenn", "You. Come here."), 160));
    steps.extend([
        Step::Wait(4),
        Step::Shot("opening_05_kit_calls_the_player_over"),
        go_on(),
        // The scene holds until the player walks over; walk over.
        Step::Wait(30),
        Step::Do(Box::new(put_player(DVec3::new(1.4, 0.88, 0.9)))),
        Step::Camera(close.0, close.1),
    ]);
    steps.extend(until(|w| said(w, "Kit Fenn", "Take this"), 160));
    steps.extend([
        Step::Wait(4),
        Step::Shot("opening_06_kits_last_words"),
        go_on(),
        Step::Camera(door.0, door.1),
    ]);
    steps.extend(until(
        |w| {
            w.get_resource::<engine_script::story::StoryBarks>()
                .is_some_and(|b| {
                    b.lines
                        .iter()
                        .any(|l| l.speaker.starts_with("Grey coat") && l.age > 0.6)
                })
        },
        320,
    ));
    steps.extend([
        Step::Wait(4),
        Step::Shot("opening_07_grey_coats_at_the_door"),
        go_on(),
    ]);
    ShotScript::new(dir, steps)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script translate` (round 35): Kit
/// Fenn's death played in the courtyard as written, then in German from the Valley's
/// stand-in table (strings/de.csv) as it goes on, the grey coats at the door in the
/// pseudo-language; then the Lines view: the wardens' lines as written, beside their German
/// (one line rewritten since its translation, so stale), and what is left to translate.
pub fn translate_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            dusk_sky(world);
            world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: 0.1 });
            let from = engine_script::scripts_root(world)
                .parent()
                .map(|p| p.join("rpg").join("scripts"))
                .unwrap_or_default();
            for folder in ["quests", "dialogue", "places", "actors", "strings"] {
                copy_dir(&from.join(folder), &root.join(folder));
            }
            // A line rewritten since it was translated: its German is stale.
            let wardens = root.join("dialogue/valley/wardens.yarn");
            if let Ok(t) = std::fs::read_to_string(&wardens) {
                let _ = std::fs::write(
                    &wardens,
                    t.replace(
                        "Good evening. Forgive the interruption.",
                        "Good evening. Forgive us for interrupting your supper.",
                    ),
                );
            }
            let path = root.join("places/valley.places");
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let json: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            if let Ok(mut v) = serde_json::from_str::<Value>(&json) {
                if let Some(list) = v["places"].as_array_mut() {
                    for p in list {
                        let id = p["id"].as_str().unwrap_or("").to_string();
                        if let Some((_, at, r)) = OPENING_TAVERN.iter().find(|(n, _, _)| *n == id) {
                            p["at"] = json!(at);
                            p["radius"] = json!(r);
                        }
                    }
                }
                let _ = std::fs::write(
                    &path,
                    format!(
                        "// The Valley's places, the tavern moved into the editor's courtyard for \
                         these shots.\n{}",
                        serde_json::to_string_pretty(&v).unwrap_or_default()
                    ),
                );
            }
            world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
            world.remove_resource::<ScriptRuntime>();
            let _ = call_api(world, "story.quests", json!({"reset": true}));
            let _ = call_api(world, "story.language", json!({"lang": ""}));
            let body = |hex: u32| {
                serde_json::to_value(MeshRenderer::new(
                    Shape::Capsule {
                        radius: 0.3,
                        height: 1.2,
                        segments: 0,
                    },
                    StandardMaterial::hex(hex),
                ))
                .unwrap_or_default()
            };
            editor::spawn_with(
                world,
                editor,
                "Player".into(),
                vec![
                    ("MeshRenderer", body(0x3d6fb6)),
                    (
                        "Interactor",
                        serde_json::to_value(engine::world::Interactor).unwrap_or_default(),
                    ),
                ],
                Transform::from_translation(OPENING_PLAYER_AT),
            );
            editor::spawn_with(
                world,
                editor,
                "Innkeeper".into(),
                vec![
                    ("MeshRenderer", body(0xb08a5a)),
                    ("Talk", json!({"tags": ["innkeeper"]})),
                    (
                        "Interactable",
                        json!({"verb": "Talk", "reach_m": 2.6, "offset": [0.0, 1.5, 0.0], "enabled": true}),
                    ),
                ],
                Transform::from_translation(DVec3::new(1.4, 0.88, -1.9))
                    .with_rotation(Quat::from_rotation_y(0.4)),
            );
            world.resource_mut::<EditorDock>().0 = scene_layout();
            crate::story::open(world, "quests/a_rat_in_the_cellar.quest");
        }
    };
    let until = move |when: fn(&mut World) -> bool, frames: u32| -> Vec<Step> {
        (0..frames)
            .map(|_| {
                Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
                    dress(world);
                    let held =
                        world.resource::<Time>().source() == TimeSource::Manual { step_secs: 0.0 };
                    if !held && when(world) {
                        world
                            .resource_mut::<Time>()
                            .set_source(TimeSource::Manual { step_secs: 0.0 });
                    }
                }))
            })
            .collect()
    };
    let go_on = || {
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: 0.1 });
        }))
    };
    let speak = |lang: &'static str| {
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            if let Err(e) = call_api(world, "story.language", json!({"lang": lang})) {
                engine::core::log::warn!("translate shots: {e}");
            }
        }))
    };
    let lines = |lang: &'static str, here: bool, todo: bool| {
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = graph_layout();
            let mut tab = world.resource_mut::<crate::story::StoryTab>();
            tab.view = crate::story::StoryView::Lines;
            tab.path = "dialogue/valley/wardens.yarn".into();
            tab.lines_here = here;
            tab.lines_lang = lang.into();
            tab.lines_todo = todo;
        }))
    };
    let wide = (DVec3::new(-2.2, 3.4, 9.4), DVec3::new(0.6, 0.7, 0.2));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(wide.0, wide.1),
        Step::Wait(24),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(
                    world,
                    json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
                );
            }
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                for l in [
                    "wait 19",
                    "startquest a_rat_in_the_cellar",
                    "setstage a_rat_in_the_cellar courier",
                ] {
                    tab.console_line = l.to_string();
                    crate::story::run_console(world, &mut tab);
                }
            });
        })),
        Step::Camera(wide.0, wide.1),
    ];
    steps.extend(until(|w| said(w, "Innkeeper", "Gods."), 160));
    steps.extend([
        Step::Wait(4),
        Step::Shot("r35_01_as_written_the_innkeeper_calls_for_the_healer"),
        speak("de"),
        go_on(),
    ]);
    steps.extend(until(|w| said(w, "Kit Fenn", "Du. Komm her."), 160));
    steps.extend([
        Step::Wait(4),
        Step::Shot("r35_02_in_german_kit_calls_you_over"),
        go_on(),
        Step::Wait(30),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            if let Some(p) = crate::shots::find(world, "Player")
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                t.translation = DVec3::new(1.4, 0.88, 0.9);
                t.rotation = Quat::from_rotation_y(-0.9);
            }
        })),
    ]);
    steps.extend(until(|w| said(w, "Kit Fenn", "Bring das"), 160));
    steps.extend([
        Step::Wait(4),
        Step::Shot("r35_03_in_german_kits_last_words"),
        speak("qps"),
        go_on(),
    ]);
    steps.extend(until(
        |w| {
            w.get_resource::<engine_script::story::StoryBarks>()
                .is_some_and(|b| {
                    b.lines
                        .iter()
                        .any(|l| l.speaker.starts_with("Grey coat") && l.age > 0.6)
                })
        },
        320,
    ));
    steps.extend([
        Step::Wait(4),
        Step::Shot("r35_04_the_pseudo_language_at_the_door"),
        speak("de"),
        lines("", true, false),
        Step::Wait(12),
        Step::Shot("r35_05_the_wardens_lines_as_written"),
        lines("de", true, false),
        Step::Wait(12),
        Step::Shot("r35_06_the_wardens_lines_in_german"),
        lines("de", false, true),
        Step::Wait(12),
        Step::Shot("r35_07_what_is_left_to_translate"),
    ]);
    ShotScript::new(dir, steps)
}

/// Round 28's shots: the opening's lines as round 27 left them and with this round's ids and
/// statuses (the Lines view), Kit Fenn's lines, every way through the wardens' question at
/// the door (a walk), and the story's loose ends.
pub fn lines_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let rpg = std::sync::Arc::new(std::sync::Mutex::new(std::path::PathBuf::new()));
    // Before: the opening's files with no #line: ids and no #status: marks (round 27's).
    let before = {
        let root = root.clone();
        let rpg = rpg.clone();
        move |world: &mut World, _: &mut Editor| {
            dusk_sky(world);
            let from = engine_script::scripts_root(world)
                .parent()
                .map(|p| p.join("rpg").join("scripts"))
                .unwrap_or_default();
            *rpg.lock().unwrap() = from.clone();
            for folder in ["quests", "dialogue", "places", "actors"] {
                copy_dir(&from.join(folder), &root.join(folder));
            }
            for f in engine_script::story::find_files(&root, "dialogue", "yarn") {
                let path = root.join(&f);
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let bare: Vec<String> = text
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("#status:"))
                    .map(|l| {
                        l.split(' ')
                            .filter(|w| !w.starts_with("#line:") && !w.starts_with("#status:"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect();
                let _ = std::fs::write(&path, bare.join("\n") + "\n");
            }
            // And the quests as round 27 left them: the arena's bouts and Sorrel's surrender
            // waited for facts nothing set.
            let fb = root.join("quests/first_blood.quest");
            let text = std::fs::read_to_string(&fb).unwrap_or_default();
            let mut kept = Vec::new();
            let mut skip = false;
            for l in text.lines() {
                if l.trim_start().starts_with("\"from_game\"") {
                    skip = true;
                } else if skip {
                    skip = !l.trim_start().starts_with('}');
                } else {
                    kept.push(l);
                }
            }
            let _ = std::fs::write(&fb, kept.join("\n") + "\n");
            let br = root.join("quests/the_bell_road.quest");
            let text = std::fs::read_to_string(&br).unwrap_or_default();
            let _ = std::fs::write(
                &br,
                text.replace(
                    r#"happened(\"surrender\", \"Old Sorrel\")"#,
                    "$sorrel_yields",
                ),
            );
            world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
            world.remove_resource::<ScriptRuntime>();
            let _ = call_api(world, "story.quests", json!({"reset": true}));
            world.resource_mut::<EditorDock>().0 = graph_layout();
            crate::story::open(world, "dialogue/valley/courier.yarn");
            world.resource_mut::<crate::story::StoryTab>().view = crate::story::StoryView::Lines;
        }
    };
    // After: the files as this round leaves them.
    let after = move |world: &mut World, _: &mut Editor| {
        let from = rpg.lock().unwrap().clone();
        for folder in ["quests", "dialogue"] {
            copy_dir(&from.join(folder), &root.join(folder));
        }
        crate::story::reread(world);
        world.resource_mut::<crate::story::StoryTab>().view = crate::story::StoryView::Lines;
    };
    let steps = vec![
        Step::Do(Box::new(before)),
        Step::Wait(20),
        Step::Shot("lines_00_before_no_ids"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<crate::story::StoryTab>().view = crate::story::StoryView::Loose;
        })),
        Step::Wait(10),
        Step::Shot("lines_01_before_loose_ends"),
        Step::Do(Box::new(after)),
        Step::Wait(12),
        Step::Shot("lines_02_every_line_has_an_id"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<crate::story::StoryTab>().lines_speaker = "Kit Fenn".into();
        })),
        Step::Wait(8),
        Step::Shot("lines_03_kit_fenn"),
        // Every way through the wardens' question at the door.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            {
                let mut tab = world.resource_mut::<crate::story::StoryTab>();
                tab.lines_speaker.clear();
                tab.view = crate::story::StoryView::Map;
            }
            crate::story::open(world, "dialogue/shared/opening.yarn");
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            crate::story::focus(world, "WardensCase");
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                crate::story::walk_from(world, &mut tab, "WardensCase", 0.0);
            });
        })),
        Step::Wait(10),
        Step::Shot("lines_04_every_way_through_the_wardens_question"),
        // With the case in hand (set in the Facts panel), "Here. Take it." is offered too.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let _ = call_api(world, "story.facts", json!({"set": {"has_kits_case": 1}}));
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                crate::story::walk_from(world, &mut tab, "WardensCase", 0.0);
            });
        })),
        Step::Wait(10),
        Step::Shot("lines_05_with_the_case_in_hand"),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<crate::story::StoryTab>().view = crate::story::StoryView::Loose;
        })),
        Step::Wait(10),
        Step::Shot("lines_06_no_loose_ends"),
    ];
    ShotScript::new(dir, steps)
}

/// The tavern for the live shots, all of it in the starter courtyard at the stand-in capsules'
/// height (0.88 m up): the common room, the kitchen and cellar the fire scene leads through out
/// in the open right of the courtyard (its back wall is at z -6, x -7..7), the coal store's
/// back door past the wall's end, and the river bank and road beyond.
const LIVE_PLACES: [(&str, [f64; 3], f64); 11] = [
    ("tavern", [0.0, 0.88, 0.0], 9.0),
    ("tavern.common", [0.0, 0.88, 1.0], 6.0),
    ("tavern.door", [-1.5, 0.88, 6.0], 1.5),
    ("tavern.hearth", [2.6, 0.88, -0.4], 1.5),
    ("tavern.back", [0.0, 0.88, -4.6], 2.0),
    ("tavern.kitchen", [6.5, 0.88, 2.5], 2.0),
    ("tavern.rooms", [0.0, 3.6, 0.0], 5.0),
    ("tavern.cellar", [9.5, 0.88, -2.0], 2.5),
    ("tavern.coal_store", [11.0, 0.88, -5.0], 1.4),
    ("river_bank", [13.0, 0.88, -10.0], 3.0),
    ("river_road", [9.0, 0.88, -18.0], 4.0),
];

/// One moment the live shots wait for: when it holds, the world stops, the camera goes there
/// and the shot is taken.
struct LiveMoment {
    /// The shot's name; empty: the camera only moves there (no shot, time goes on).
    name: &'static str,
    when: fn(&mut World) -> bool,
    /// Where the camera goes (from, looking at), worked out when the moment comes.
    camera: fn(&mut World) -> (DVec3, DVec3),
    layout: fn() -> DockState<Tab>,
}

/// Where the player the story drives is (its `Interactor`, as the live run finds it; not the
/// scene's own copy, which stays where it was put).
fn live_player_at(world: &mut World) -> Option<DVec3> {
    let p = engine_script::quest_world::player(world)?;
    world.get::<Transform>(p).map(|t| t.translation)
}

/// Where an entity named `name` is (the nearest to the player of those whose names begin
/// with it, for "Grey coat").
fn live_pos(world: &mut World, name: &str) -> Option<DVec3> {
    let player = live_player_at(world);
    let mut q = world.query::<(&Name, &Transform)>();
    q.iter(world)
        .filter(|(n, _)| n.as_str() == name || n.as_str().starts_with(name))
        .map(|(_, t)| t.translation)
        .min_by(|a, b| {
            let p = player.unwrap_or_default();
            (*a - p)
                .length()
                .partial_cmp(&(*b - p).length())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

/// What stands in the starter courtyard (`sample.rs`) that a camera mustn't look through: posts,
/// crates, the barrel, the plank, the ball and the rocks as circles (x, z, radius), and the back
/// and side walls as segments.
const COURTYARD_BLOCKS: [(f64, f64, f64); 9] = [
    (2.5, 1.5, 0.35),
    (-2.5, -3.5, 1.3),
    (1.8, -4.2, 0.6),
    (3.0, -1.5, 0.6),
    (4.0, -1.5, 0.6),
    (5.0, -1.5, 0.6),
    (6.2, -1.5, 0.8),
    (-4.5, 2.5, 1.1),
    (-2.8, 3.6, 0.7),
];
const COURTYARD_WALLS: [((f64, f64), (f64, f64)); 2] =
    [((-7.4, -6.0), (7.4, -6.0)), ((-7.0, -6.5), (-7.0, 7.5))];

/// How far point p is from the segment a-b (on the ground plane).
fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dz * dz;
    let t = if len2 > 1e-9 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, z) = (a.0 + dx * t - p.0, a.1 + dz * t - p.1);
    (x * x + z * z).sqrt()
}

/// Whether segments a-b and c-d cross (on the ground plane).
fn crosses(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// A camera on the player and `who` together: round them in steps, the angle whose view of
/// both is clear of the courtyard's things and walls, nearest the open side (+x, +z), a
/// little above, far enough back for both, looking between them.
fn frame_with(world: &mut World, who: &str) -> (DVec3, DVec3) {
    let a = live_player_at(world).unwrap_or(OPENING_PLAYER_AT);
    let b = live_pos(world, who).unwrap_or(a + DVec3::new(1.5, 0.0, -1.5));
    let mid = (a + b) * 0.5;
    let d = DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    let gap = d.length();
    let dir = if gap > 1e-3 {
        d / gap
    } else {
        DVec3::new(0.0, 0.0, -1.0)
    };
    let back = (gap * 1.1 + 2.8).max(3.6);
    let open = DVec3::new(0.45, 0.0, 0.9).normalize();
    let mut best = (f64::MAX, mid + open * back);
    for k in 0..24 {
        let ang = k as f64 * std::f64::consts::TAU / 24.0;
        let (sn, cs) = ang.sin_cos();
        // Around the pair, measured from square-on to the line between them.
        let side = DVec3::new(-dir.z, 0.0, dir.x);
        let off = side * cs + dir * sn;
        let cam = mid + off * back;
        let c = (cam.x, cam.z);
        let mut cost = (1.0 - off.dot(open)) * 4.0 + (sn.abs() * 3.0);
        for target in [(a.x, a.z), (b.x, b.z), (mid.x, mid.z)] {
            for (x, z, r) in COURTYARD_BLOCKS {
                if seg_dist((x, z), c, target) < r + 0.25 {
                    cost += 100.0;
                }
            }
            for (p, q) in COURTYARD_WALLS {
                if crosses(c, target, p, q) {
                    cost += 200.0;
                }
            }
        }
        for (p, q) in COURTYARD_WALLS {
            if seg_dist(c, p, q) < 0.8 {
                cost += 300.0;
            }
        }
        if cost < best.0 {
            best = (cost, cam);
        }
    }
    let from = best.1 + DVec3::new(0.0, 1.9, 0.0);
    engine::core::log::info!(
        "live shots: framing the player at {a:.1} with {who} at {b:.1} from {from:.1}"
    );
    (from, DVec3::new(mid.x, 1.0, mid.z))
}

/// A camera high on the courtyard's open side (+x, +z) over the player and everyone whose
/// name begins with one of `who` (within 15 m of the player), far enough back for them all:
/// from up there the crates, posts and barrel don't hide anyone, and the walls stand behind.
fn frame_on(world: &mut World, who: &[&str]) -> (DVec3, DVec3) {
    frame_people(world, who, true)
}

/// [`frame_on`], with the player in the frame or not (then everyone named, wherever).
fn frame_people(world: &mut World, who: &[&str], with_player: bool) -> (DVec3, DVec3) {
    let me = live_player_at(world).unwrap_or(OPENING_PLAYER_AT);
    let mut at = if with_player { vec![me] } else { Vec::new() };
    let mut q = world.query::<(&Name, &Transform)>();
    for (n, t) in q.iter(world) {
        if n.as_str() != "Player"
            && who.iter().any(|w| n.as_str().starts_with(w))
            && (!with_player || (t.translation - me).length() < 15.0)
        {
            at.push(t.translation);
        }
    }
    if at.is_empty() {
        at.push(me);
    }
    let lo = at.iter().fold(DVec3::splat(f64::MAX), |m, p| m.min(*p));
    let hi = at.iter().fold(DVec3::splat(f64::MIN), |m, p| m.max(*p));
    let mid = (lo + hi) * 0.5;
    let reach = at
        .iter()
        .map(|p| DVec3::new(p.x - mid.x, 0.0, p.z - mid.z).length())
        .fold(0.0, f64::max);
    // The scene view is about square beside the Story tab: far enough back for everyone.
    let back = (reach * 2.6 + 4.5).max(6.0);
    let open = DVec3::new(0.45, 0.0, 0.9).normalize();
    let from = DVec3::new(mid.x, 0.88, mid.z) + open * back + DVec3::new(0.0, back * 0.62, 0.0);
    engine::core::log::info!(
        "live shots: framing {} people round {mid:.1} from {from:.1}",
        at.len()
    );
    (from, DVec3::new(mid.x, 1.25, mid.z))
}

/// The live run's log has a line containing `text`.
fn live_said(world: &mut World, text: &str) -> bool {
    world
        .get_resource::<engine_script::live::LiveRun>()
        .is_some_and(|r| r.log.iter().any(|l| l.text.contains(text)))
}

/// The player is within `m` of place `id` while the quest is in `stage`.
fn player_near(world: &mut World, id: &str, m: f64, stage: &str) -> bool {
    let at = LIVE_PLACES
        .iter()
        .find(|(n, _, _)| *n == id)
        .map(|(_, a, _)| DVec3::new(a[0], a[1], a[2]));
    let in_stage = world
        .get_resource::<engine_script::story::QuestBook>()
        .and_then(|b| b.runs.get("a_rat_in_the_cellar"))
        .is_some_and(|r| r.active.iter().any(|s| s == stage));
    match (at, live_player_at(world)) {
        (Some(a), Some(t)) => in_stage && DVec3::new(t.x - a.x, 0.0, t.z - a.z).length() < m,
        _ => false,
    }
}

/// The story shots' courtyard: the RPG's quests, talk, places and actors copied to `root` with
/// the tavern's `places` moved into the starter courtyard, a stand-in player and innkeeper,
/// the Story tab on A Rat in the Cellar, and time stepped 0.2 s a frame.
fn story_courtyard(
    world: &mut World,
    editor: &mut Editor,
    root: &Path,
    places: &[(&str, [f64; 3], f64)],
) {
    dusk_sky(world);
    world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.2 });
    let from = engine_script::scripts_root(world)
        .parent()
        .map(|p| p.join("rpg").join("scripts"))
        .unwrap_or_default();
    for folder in ["quests", "dialogue", "places", "actors", "films"] {
        copy_dir(&from.join(folder), &root.join(folder));
    }
    let path = root.join("places/valley.places");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let json: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    if let Ok(mut v) = serde_json::from_str::<Value>(&json) {
        if let Some(list) = v["places"].as_array_mut() {
            for p in list {
                let id = p["id"].as_str().unwrap_or("").to_string();
                if let Some((_, at, r)) = places.iter().find(|(n, _, _)| *n == id) {
                    p["at"] = json!(at);
                    p["radius"] = json!(r);
                }
            }
        }
        let _ = std::fs::write(
            &path,
            format!(
                "// The Valley's places, the tavern and the river moved into the \
                     editor's courtyard for these shots.\n{}",
                serde_json::to_string_pretty(&v).unwrap_or_default()
            ),
        );
    }
    world.resource_mut::<ScriptSettings>().folder = root.to_string_lossy().to_string();
    world.remove_resource::<ScriptRuntime>();
    let _ = call_api(world, "story.quests", json!({"reset": true}));
    let body = |hex: u32| {
        serde_json::to_value(MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(hex),
        ))
        .unwrap_or_default()
    };
    editor::spawn_with(
        world,
        editor,
        "Player".into(),
        vec![
            ("MeshRenderer", body(0x3d6fb6)),
            (
                "Interactor",
                serde_json::to_value(engine::world::Interactor).unwrap_or_default(),
            ),
        ],
        Transform::from_translation(OPENING_PLAYER_AT),
    );
    editor::spawn_with(
        world,
        editor,
        "Innkeeper".into(),
        vec![
            ("MeshRenderer", body(0xb08a5a)),
            ("Talk", json!({"tags": ["innkeeper"]})),
            (
                "Interactable",
                json!({"verb": "Talk", "reach_m": 2.6, "offset": [0.0, 1.5, 0.0], "enabled": true}),
            ),
        ],
        Transform::from_translation(DVec3::new(1.4, 0.88, -1.9))
            .with_rotation(Quat::from_rotation_y(0.4)),
    );
    world.resource_mut::<EditorDock>().0 = story_layout();
    crate::story::open(world, "quests/a_rat_in_the_cellar.quest");
}

/// `editor --headless --size 2560x1440 --shots <dir> --script live`: A Rat in the Cellar
/// played live, the way a player would (story.live, research §34). Every path is played
/// first (⏵ Play every path, each with ▶ Live), then the way with the rat killed and a lie
/// told at the door plays live in the courtyard: the player walks to the innkeeper and takes
/// the job, goes down to the cellar for the rat, walks over to Kit Fenn when his scene asks,
/// lies to the grey coats, and is led out of the burning tavern through the kitchen, the
/// cellar and the coal store's back door. Shots are taken as each moment comes (the world held
/// still for them), and the editor quits after the last.
pub fn live_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &LIVE_PLACES);
        }
    };
    // Plays every path, then the way with the rat killed and the lie at the door, live.
    let go_live = |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 17.6, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
            crate::story::play_quest(world, &mut tab, "a_rat_in_the_cellar");
            let ways = tab
                .plays
                .get("a_rat_in_the_cellar")
                .and_then(|r| r["paths"].as_array().cloned())
                .unwrap_or_default();
            let way = ways.iter().position(|p| {
                let has = |x: &str| {
                    p["moves"]
                        .as_array()
                        .is_some_and(|m| m.iter().any(|l| l == x))
                };
                has("cellar ➡ killed") && has("door ➡ talked")
            });
            match way {
                Some(n) => {
                    let r = call_api(
                        world,
                        "story.live",
                        json!({"quest": "a_rat_in_the_cellar", "moves": ways[n]["moves"], "speed": 2}),
                    );
                    if let Err(e) = r {
                        engine::core::log::warn!("live shots: {e}");
                    }
                }
                None => engine::core::log::warn!("live shots: no way with the rat and the lie"),
            }
            tab.scroll_to = Some("live panel a_rat_in_the_cellar".into());
        });
    };
    let close = (DVec3::new(-1.2, 2.4, 3.2), DVec3::new(1.2, 1.0, -1.6));
    let moments = [
        LiveMoment {
            name: "r29_01_asks_the_innkeeper_for_work",
            when: |w| live_said(w, "“Have you any work?”"),
            camera: |w| frame_with(w, "Innkeeper"),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r29_02_down_in_the_cellar_for_the_rat",
            // Struck down (npc.kill, a blow, or the stand-in): it falls as it dies.
            when: |w| {
                [
                    "Cellar rat is killed",
                    "killing blow on Cellar rat",
                    "Cellar rat dies",
                ]
                .iter()
                .any(|t| live_said(w, t))
            },
            camera: |w| frame_with(w, "Cellar rat"),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r29_03_walked_over_to_kit_as_he_dies",
            when: |w| said(w, "Kit Fenn", "Take this"),
            camera: |w| frame_with(w, "Kit Fenn"),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r29_04_the_lie_at_the_door",
            // As the talk opens: the option that answers them sends them off at once.
            when: |w| live_said(w, "talk to Grey coat"),
            camera: |w| frame_on(w, &["Grey coat"]),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r29_05_led_out_through_the_kitchen",
            when: |w| player_near(w, "tavern.kitchen", 2.4, "fire"),
            camera: |w| frame_on(w, &["Innkeeper"]),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r29_06_out_by_the_coal_store_door",
            when: |w| said(w, "Innkeeper", "There, the back door."),
            camera: |w| frame_on(w, &["Innkeeper"]),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r29_07_played_live_start_to_finish",
            when: |w| {
                w.get_resource::<engine_script::live::LiveRun>()
                    .is_some_and(|r| !r.playing)
            },
            camera: |_| (DVec3::new(1.0, 11.0, 9.0), DVec3::new(8.0, 0.6, -7.0)),
            layout: story_layout,
        },
    ];
    let director = std::sync::Arc::new(live_director(dir.clone(), moments.into()));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(close.0, close.1),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go_live)),
        // The view's exposure settles as the run begins (the player sets off).
        Step::Wait(16),
        Step::Shot("r29_00_every_path_with_live_and_the_run_begun"),
    ];
    // Up to about 9 minutes of game time; it quits after the last shot.
    for _ in 0..2700 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The moment shots' director, run every frame: the next moment is waited for, the world held
/// still, framed and shot, then gone on from; the editor quits after the last.
fn live_director(
    dir: String,
    moments: Vec<LiveMoment>,
) -> impl Fn(&mut World, &mut Editor) + Send + Sync + 'static {
    live_director_at(dir, moments, "live panel a_rat_in_the_cellar")
}

/// [`live_director`], with the Story tab's side panel kept on `panel` (a `drawn_at` key).
fn live_director_at(
    dir: String,
    moments: Vec<LiveMoment>,
    panel: &'static str,
) -> impl Fn(&mut World, &mut Editor) + Send + Sync + 'static {
    // (the moment, frames left before the shot, frames left after it).
    let state = std::sync::Arc::new(std::sync::Mutex::new((0usize, None::<u32>, None::<u32>)));
    let shots_dir = std::path::PathBuf::from(&dir);
    move |world: &mut World, editor: &mut Editor| {
        dress(world);
        let mut st = state.lock().unwrap();
        let Some(m) = moments.get(st.0) else {
            return;
        };
        if let Some(left) = st.2 {
            // The shot was asked for: go on once it is saved.
            if left > 0 {
                st.2 = Some(left - 1);
                return;
            }
            st.2 = None;
            st.0 += 1;
            if st.0 >= moments.len() {
                engine::core::log::info!("live shots: done");
                world.write_message(AppExit::Success);
                return;
            }
            world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: 0.2 });
            return;
        }
        match st.1 {
            None => {
                if (m.when)(world) {
                    if !m.name.is_empty() {
                        world
                            .resource_mut::<Time>()
                            .set_source(TimeSource::Manual { step_secs: 0.0 });
                    }
                    world.resource_mut::<EditorDock>().0 = (m.layout)();
                    // The shot's own framing, not the conversation camera's.
                    let _ = call_api(world, "anim.talk_camera", json!({"off": true}));
                    let (from, at) = (m.camera)(world);
                    if let Some(mut t) = world.get_mut::<Transform>(editor.camera) {
                        *t = Transform::from_translation(from).looking_at(at, Vec3::Y);
                        let fwd = t.forward();
                        if let Some(mut cam) =
                            world.get_mut::<crate::camera::EditorCamera>(editor.camera)
                        {
                            *cam = crate::camera::EditorCamera::looking(fwd);
                        }
                    }
                    world.resource_mut::<crate::story::StoryTab>().scroll_to = Some(panel.into());
                    if m.name.is_empty() {
                        // Only a camera move: on to the next moment.
                        st.0 += 1;
                        return;
                    }
                    st.1 = Some(6);
                }
            }
            Some(0) => {
                let path = shots_dir.join(format!("{}.png", m.name));
                engine::core::log::info!("shot {}", path.display());
                world
                    .resource_mut::<engine::render::Screenshots>()
                    .request(path.to_string_lossy().to_string());
                st.1 = None;
                st.2 = Some(2);
            }
            Some(n) => st.1 = Some(n - 1),
        }
    }
}

/// The walled common room of the room shots (round 38): inside its walls, from the floor to its
/// ceiling.
const ROOM_LO: DVec3 = DVec3::new(-3.2, 0.0, -3.6);
const ROOM_HI: DVec3 = DVec3::new(4.6, 2.9, 3.2);

/// The names of the room's ceiling and roof, taken off for the view from above.
const ROOM_LID: [&str; 2] = ["Common room ceiling", "Common room roof"];

/// The common room the innkeeper keeps, built round her in the courtyard: plaster walls (a door
/// in the front one), a plank ceiling under a slate roof, a bar before her, two lamps, and its
/// engine_world `Room` (roofed), all solid.
fn film_room(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    // The courtyard's crates, barrel, ramp and stones stand where the room goes.
    let props: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| {
            let n = n.as_str();
            n.starts_with("Crate")
                || ["Barrel", "Ramp", "Marble ball", "Stone", "Boulder"].contains(&n)
        })
        .map(|(e, _)| e)
        .collect();
    for e in props {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let (lo, hi, t) = (ROOM_LO, ROOM_HI, 0.3);
    let c = (lo + hi) * 0.5;
    let (w, d) = (hi.x - lo.x, hi.z - lo.z);
    let wall_h = hi.y + 0.25;
    let door = (-1.5, 1.4);
    let left_front = door.0 - door.1 * 0.5 - (lo.x - t);
    let right_front = (hi.x + t) - (door.0 + door.1 * 0.5);
    let pieces = [
        (
            "Common room back wall",
            DVec3::new(c.x, wall_h * 0.5, lo.z - t * 0.5),
            Vec3::new((w + 2.0 * t) as f32, wall_h as f32, t as f32),
            MaterialPreset::Plaster,
        ),
        (
            "Common room west wall",
            DVec3::new(lo.x - t * 0.5, wall_h * 0.5, c.z),
            Vec3::new(t as f32, wall_h as f32, d as f32),
            MaterialPreset::Plaster,
        ),
        (
            "Common room east wall",
            DVec3::new(hi.x + t * 0.5, wall_h * 0.5, c.z),
            Vec3::new(t as f32, wall_h as f32, d as f32),
            MaterialPreset::Plaster,
        ),
        (
            "Common room front wall",
            DVec3::new(lo.x - t + left_front * 0.5, wall_h * 0.5, hi.z + t * 0.5),
            Vec3::new(left_front as f32, wall_h as f32, t as f32),
            MaterialPreset::Plaster,
        ),
        (
            "Common room front wall east",
            DVec3::new(hi.x + t - right_front * 0.5, wall_h * 0.5, hi.z + t * 0.5),
            Vec3::new(right_front as f32, wall_h as f32, t as f32),
            MaterialPreset::Plaster,
        ),
        (
            "Common room lintel",
            DVec3::new(door.0, 2.45 + (wall_h - 2.45) * 0.5, hi.z + t * 0.5),
            Vec3::new(door.1 as f32, (wall_h - 2.45) as f32, t as f32),
            MaterialPreset::Plaster,
        ),
        (
            ROOM_LID[0],
            DVec3::new(c.x, hi.y + 0.125, c.z),
            Vec3::new(w as f32, 0.25, d as f32),
            MaterialPreset::WoodPlanks,
        ),
        (
            ROOM_LID[1],
            DVec3::new(c.x, wall_h + 0.2, c.z),
            Vec3::new((w + 2.0 * t + 0.8) as f32, 0.4, (d + 2.0 * t + 0.8) as f32),
            MaterialPreset::Rock,
        ),
        (
            "Common room floor",
            DVec3::new(c.x, -0.03, c.z),
            Vec3::new(w as f32, 0.06, d as f32),
            MaterialPreset::WoodPlanks,
        ),
        (
            "Bar",
            DVec3::new(1.6, 0.53, -0.7),
            Vec3::new(3.2, 1.06, 0.5),
            MaterialPreset::WoodPlanks,
        ),
    ];
    for (name, at, size, p) in pieces {
        film_block(world, editor, name, at, size, 0.0, preset(p));
    }
    editor::spawn_with(
        world,
        editor,
        "Room tavern.common".into(),
        vec![(
            "Room",
            json!({"name": "tavern.common", "indoor": true, "reverb_s": 0.6, "exposure_ev": 0.0,
                   "priority": 1,
                   "boxes": [{"center": [0.0, 0.0, 0.0],
                              "half_extents": [w * 0.5, hi.y * 0.5, d * 0.5]}]}),
        )],
        Transform::from_translation(DVec3::new(c.x, hi.y * 0.5, c.z)),
    );
    for (name, at) in [
        ("Lamp by the door", DVec3::new(-1.6, 2.5, 1.4)),
        ("Lamp over the bar", DVec3::new(2.4, 2.5, -1.8)),
    ] {
        editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![(
                "PointLight",
                json!({"color": [1.0, 0.78, 0.5], "intensity_lm": 2600.0, "range": 9.0}),
            )],
            Transform::from_translation(at),
        );
    }
}

/// The director's shots so far, as small balls where each camera stood (gold: a two-shot,
/// blue: over the shoulder, white: anything else), with the room's ceiling and roof off: the
/// view from above of where the camera was.
fn film_room_overview(world: &mut World) -> (DVec3, DVec3) {
    film_lens(world, None);
    let lid: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| ROOM_LID.contains(&n.as_str()))
        .map(|(e, _)| e)
        .collect();
    for e in lid {
        world.entity_mut(e).remove::<MeshRenderer>();
    }
    // With its lid off the room is lit as the courtyard is (a roofed room is lit by the sky
    // only through its doors and windows).
    let rooms: Vec<Entity> = world
        .query_filtered::<Entity, With<engine::world::interior::Room>>()
        .iter(world)
        .collect();
    for e in rooms {
        world
            .entity_mut(e)
            .remove::<engine::world::interior::Room>();
    }
    let shots = world
        .get_resource::<engine_script::film::Filming>()
        .map(|f| f.shots.clone())
        .unwrap_or_default();
    engine::core::log::info!(
        "film room shots: {}",
        serde_json::to_string(&shots).unwrap_or_default()
    );
    for s in shots {
        let hex = shot_ball_hex(&s);
        let rgb = [
            ((hex >> 16) & 0xff) as f32 / 255.0,
            ((hex >> 8) & 0xff) as f32 / 255.0,
            (hex & 0xff) as f32 / 255.0,
        ];
        let ball = MeshRenderer::new(
            Shape::Sphere {
                radius: 0.22,
                segments: 0,
            },
            StandardMaterial::hex(hex).with_emissive(rgb, 600.0),
        );
        world.spawn((
            Name::new(format!("Camera at {:.1} s", s.t)),
            Transform::from_translation(DVec3::from_array(s.from)),
            ball,
        ));
    }
    let c = (ROOM_LO + ROOM_HI) * 0.5;
    (
        c + DVec3::new(0.0, 15.0, 9.0),
        c + DVec3::new(0.0, 0.0, -0.6),
    )
}

/// The scene view alone, for the pictures of what the film's camera sees.
fn film_view_layout() -> DockState<Tab> {
    DockState::new(vec![Tab::Viewport])
}

/// How many of the film's shots are of a conversation.
fn film_talk_shots(world: &World) -> usize {
    world
        .get_resource::<engine_script::film::Filming>()
        .map_or(0, |f| {
            f.shots
                .iter()
                .filter(|s| matches!(s.idiom, "talk" | "scene"))
                .count()
        })
}

/// Seconds since the film began.
fn film_clock(world: &World) -> f64 {
    world
        .get_resource::<engine_script::film::Filming>()
        .map_or(0.0, |f| f.clock)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script film_room`: a conversation
/// filmed in a small walled room (round 38, research §43). The innkeeper's common room is
/// built round her in the courtyard, walls, ceiling, slate roof and bar all solid, and A Rat in
/// the Cellar is filmed as it is played: the two-shot that opens the conversation, over the
/// shoulder onto her and onto the player, through the film's camera; then the room from above
/// with its roof off and a ball where each of the director's cameras stood.
pub fn film_room_shots(dir: String) -> ShotScript {
    let moments = vec![
        LiveMoment {
            name: "r38_01_the_conversation_opens",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.2)
                    && film_shot(w).is_some_and(|s| s.who.is_empty())
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r38_02_over_her_shoulder_onto_the_player",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| s.who == "@player")
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r38_03_the_film_panel_says_where_the_camera_is",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| !s.who.is_empty())
            },
            camera: film_pose,
            layout: story_layout,
        },
        LiveMoment {
            name: "r38_04_where_each_camera_stood",
            when: |w| {
                let clock = w
                    .get_resource::<engine_script::film::Filming>()
                    .map_or(0.0, |f| f.clock);
                (film_talk_shots(w) >= 3
                    && film_shot(w).is_some_and(|s| !matches!(s.idiom, "talk" | "scene")))
                    || clock > 90.0
            },
            camera: film_room_overview,
            layout: film_view_layout,
        },
    ];
    film_room_script(dir, moments, "r38_00_the_common_room", false)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script film_compose`: how the film's
/// shots are composed (round 41, research §46). The conversation of [`film_room_shots`], watched
/// with Thirds on (the frame's thirds, a ring on everyone's eyes): the two-shot, over the
/// shoulder onto the player, the walk to the cellar, the innkeeper speaking in Kit Fenn's
/// scene, and the film panel.
pub fn film_compose_shots(dir: String) -> ShotScript {
    // In the order the film takes them (a moment not come by its time is taken anyway, so a
    // run can't hang on it): the job's two-shot and the player picking what to say, the walk
    // to the cellar, then Kit Fenn's scene.
    let moments = vec![
        LiveMoment {
            name: "r41_01_the_two_shot",
            when: |w| {
                (film_held(w, &["talk", "scene"], 1.2)
                    && film_shot(w).is_some_and(|s| s.who.is_empty()))
                    || film_clock(w) > 20.0
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r41_02_onto_the_player",
            when: |w| {
                (film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| s.who == "@player"))
                    || film_clock(w) > 30.0
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r41_03_walking",
            when: |w| film_held(w, &["travel"], 1.0) || film_clock(w) > 40.0,
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r41_04_the_innkeeper_speaks",
            when: |w| {
                (film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| s.who == "Innkeeper"))
                    || film_clock(w) > 60.0
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r41_05_the_film_panel",
            when: |w| {
                (film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| !s.who.is_empty() && s.who != "Innkeeper"))
                    || film_clock(w) > 80.0
            },
            camera: film_pose,
            layout: story_layout,
        },
    ];
    film_room_script(dir, moments, "r41_00_the_common_room", true)
}

/// The film room's conversation filmed live (rounds 38 and 41), `moments` taken as they come,
/// with Thirds over the film when `thirds`.
fn film_room_script(
    dir: String,
    moments: Vec<LiveMoment>,
    first: &'static str,
    thirds: bool,
) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            // Places are where feet go: on the floor, not at a capsule's middle (0.88 m up,
            // where the courtyard's stand-ins were put before, floating).
            let places: Vec<(&str, [f64; 3], f64)> = FILM_PLACES
                .iter()
                .map(|(n, a, r)| {
                    let y = if (a[1] - 0.88).abs() < 1e-9 {
                        0.0
                    } else {
                        a[1]
                    };
                    (*n, [a[0], y, a[2]], *r)
                })
                .collect();
            story_courtyard(world, editor, &root, &places);
            film_valley(world, editor);
            film_room(world, editor);
            let lamp: Vec<Entity> = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .filter(|(_, n)| n.as_str() == "Lamp post")
                .map(|(e, _)| e)
                .collect();
            for e in lamp {
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    t.translation = DVec3::new(8.0, 0.0, -6.5);
                }
            }
            // The player comes in by the door.
            let me = live_player_at(world);
            let player = engine_script::quest_world::player(world);
            if let (Some(_), Some(p)) = (me, player)
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                t.translation = DVec3::new(-1.5, 0.88, 2.2);
            }
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(0, 18.4)
        });
        world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
            tab.film_watch = true;
            tab.film_thirds = thirds;
            tab.film_speed = 1.0;
            tab.scroll_to = Some("film panel".into());
            let film = json!({"inline": {
                "title": "A rat in the cellar",
                "parts": [{"quest": "a_rat_in_the_cellar",
                           "through": ["cellar ➡ killed", "door ➡ talked"]}],
                "director": {"min_shot": 2.5, "activate_after": 0.4, "fov": 45, "talk_m": 2.0,
                             "travel_m": 5.5, "establish_secs": 4, "end_secs": 3}
            }});
            if let Err(e) = call_api(world, "story.film", film) {
                engine::core::log::warn!("film room shots: {e}");
            }
        });
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "film panel"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(-6.0, 9.0, 14.0), DVec3::new(0.7, 1.0, -0.2)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(10),
        Step::Shot(first),
    ];
    for _ in 0..2400 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Where the law shots are (round 42): when the theft was told, when the watchman stopped the
/// player, whether the conversation's pick was made.
#[derive(Resource, Default)]
struct LawShot {
    began: Option<f64>,
    stolen: Option<f64>,
    stopped: Option<f64>,
    /// When the Story tab was sent to the watch's script.
    opened: Option<f64>,
    /// When the Story tab's side was sent to the law panel.
    panel: Option<f64>,
    chose: bool,
    /// Round 43: when the watchman set off with them, whether "keep up" was shot (then they
    /// follow), when they were let out, and how far along their way in and out they are.
    escorted: Option<f64>,
    /// Where the watchman was when he set off.
    guard_from: Option<DVec3>,
    kept_up: bool,
    released: Option<f64>,
    way_in: usize,
    way_out: usize,
    /// Round 44: the player runs for the shrine after the theft; when they got there, when they
    /// confessed, and when they set off out of the yard.
    sanctuary: bool,
    at_shrine: Option<f64>,
    confessed: Option<f64>,
    leaving: Option<f64>,
    /// Round 45: after dark the player crosses the yard toward the watch's post; when the
    /// night watchman asked who goes there, and when they were let out at first light.
    night: bool,
    asked: Option<f64>,
    morning: Option<f64>,
}

/// The cell door of the law shots: what the stand-in `game.door` was told, and how far open
/// it has swung (0 shut, 1 open).
#[derive(Resource, Default)]
struct CellDoor {
    open: bool,
    locked: bool,
    swing: f64,
}

/// The game's doors as the law shots stand them in (the editor has no RPG): only the cell's,
/// swung by [`law_escort_drive`]. SHOT-ONLY.
fn stand_in_cell_door(world: &mut World) {
    world.insert_resource(CellDoor::default());
    let registry = world.resource::<engine::core::registry::ApiRegistry>();
    if registry.get("game.door").is_some() {
        return;
    }
    world
        .resource_mut::<engine::core::registry::ApiRegistry>()
        .register(
            "game.door",
            "SHOT-ONLY stand-in: the law shots' cell door {name, open, locked} -> {open, locked}.",
            r#"{"name": "village cell door", "open": true}"#,
            |w, args| {
                let name = args["name"].as_str().unwrap_or_default();
                if !name.eq_ignore_ascii_case(LAW_DOOR) {
                    return Err(format!("no door called '{name}'"));
                }
                let mut d = w.resource_mut::<CellDoor>();
                if let Some(open) = args["open"].as_bool() {
                    d.open = open;
                }
                if let Some(locked) = args["locked"].as_bool() {
                    d.locked = locked;
                }
                Ok(json!({"open": d.open, "locked": d.locked}))
            },
        );
}

/// Whether the watchman shouted something (NPC AI's bark: his "Stop right there!" while the
/// cry was up) in the last 3 s, so it is still drawn over him.
fn guard_barked_lately(world: &mut World) -> bool {
    let now = law_now(world);
    let Some(g) = crate::shots::find(world, "Watchman Aldo") else {
        return false;
    };
    world
        .get_resource::<engine_npc::bark::Barks>()
        .is_some_and(|b| b.said.iter().any(|s| s.speaker == g && now - s.time < 3.2))
}

/// Where the walk to the lockup has got to (None: no walk).
fn escort_leg(world: &World) -> Option<engine_script::bounty::Leg> {
    world
        .get_resource::<engine_script::bounty::Law>()
        .and_then(|l| l.escort.as_ref().map(|e| e.leg))
}

/// Whether a line beginning `start` has been over someone's head a moment.
fn said_over_head(world: &World, start: &str) -> bool {
    world
        .get_resource::<engine_script::story::StoryBarks>()
        .is_some_and(|b| {
            b.lines
                .iter()
                .any(|l| l.text.starts_with(start) && l.age > 0.4)
        })
}

/// The escort shots' player (round 43), a frame at a time: stands there when the watchman
/// sets off (so he waits and says "keep up"), then follows two meters behind him; at the cell
/// walks in at its door, and once let out walks back out. The cell door swings as it was
/// told. SHOT-ONLY: in the game the player walks.
fn law_escort_drive(world: &mut World) {
    use engine_script::bounty::Leg;
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs_f64());
    if let Some(mut d) = world.get_resource_mut::<CellDoor>() {
        let goal = if d.open { 1.0 } else { 0.0 };
        let step = 1.6 * dt;
        d.swing += (goal - d.swing).clamp(-step, step);
        let swing = d.swing;
        let door = crate::shots::find(world, LAW_DOOR);
        if let Some(mut t) = door.and_then(|e| world.get_mut::<Transform>(e)) {
            t.rotation = Quat::from_rotation_y(-(swing * 1.55) as f32);
        }
    }
    let Some(shot) = world.get_resource::<LawShot>() else {
        return;
    };
    let (kept_up, released, way_in, way_out) =
        (shot.kept_up, shot.released, shot.way_in, shot.way_out);
    let (sanctuary, stolen, leaving) = (shot.sanctuary, shot.stolen.is_some(), shot.leaving);
    let night = shot.night;
    let Some(me) = engine_script::quest_world::player(world) else {
        return;
    };
    let Some(p) = world.get::<Transform>(me).map(|t| t.translation) else {
        return;
    };
    let flat = |a: DVec3, b: DVec3| DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    // Round 45: after dark they cross the yard toward the watch's post, until he asks.
    if night && escort_leg(world).is_none() && released.is_none() {
        if night_asked(world) || law_clock(world) < 1.0 {
            return;
        }
        let d = flat(p, LAW_NIGHT_STOP);
        let step = (1.1 * dt).min(d.length());
        if step > 1e-6
            && let Some(mut t) = world.get_mut::<Transform>(me)
        {
            t.translation += d.normalize() * step;
            t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
        }
        return;
    }
    // Round 44: from the stall they run for the shrine, and once sworn to leave walk off.
    if sanctuary && stolen {
        let (goal, speed) = if leaving.is_some() {
            (LAW_GONE, 1.4)
        } else {
            (LAW_SHRINE_FEET, 3.2)
        };
        let d = flat(p, goal);
        if d.length() < 0.05 {
            if leaving.is_none() && world.resource::<LawShot>().at_shrine.is_none() {
                let now = law_now(world);
                world.resource_mut::<LawShot>().at_shrine = Some(now);
            }
            return;
        }
        let step = (speed * dt).min(d.length());
        if let Some(mut t) = world.get_mut::<Transform>(me) {
            t.translation += d.normalize() * step;
            t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
        }
        return;
    }
    let (goal, speed) = match escort_leg(world) {
        // Let out: back out of the cell.
        _ if released.is_some() => {
            let Some(&w) = LAW_WAY_OUT.get(way_out) else {
                return;
            };
            if flat(p, w).length() < 0.12 {
                world.resource_mut::<LawShot>().way_out += 1;
            }
            (w, 1.3)
        }
        // Hanging back by the market (so he waits for them), until "keep up" is shot.
        Some(Leg::Leading | Leg::Waiting) if !kept_up => (LAW_DAWDLE, 0.5),
        Some(Leg::Leading | Leg::Waiting) => {
            let Some(g) = law_guard_at(world) else {
                return;
            };
            let back = flat(g, p);
            let back = if back.length() < 1e-3 {
                DVec3::X
            } else {
                back.normalize()
            };
            (g + back * 2.0, 2.0)
        }
        Some(Leg::AtCell | Leg::Locked) => {
            let Some(&w) = LAW_WAY_IN.get(way_in) else {
                return;
            };
            if flat(p, w).length() < 0.12 {
                world.resource_mut::<LawShot>().way_in += 1;
            }
            (w, 1.3)
        }
        _ => return,
    };
    let d = flat(p, goal);
    let step = (speed * dt).min(d.length());
    if step > 1e-6
        && let Some(mut t) = world.get_mut::<Transform>(me)
    {
        t.translation += d.normalize() * step;
    }
}

/// The law shots' market in the courtyard: its yard, the cloth stall and a bolt of cloth on it,
/// places to lean about it, the watchman's post across the yard, and the village lockup's cell
/// against the courtyard's corner (open-topped, a barred door, a cot).
const LAW_STALL: DVec3 = DVec3::new(1.0, 0.0, 1.0);
const LAW_POST: DVec3 = DVec3::new(10.5, 0.0, 6.0);
const LAW_CELL: DVec3 = DVec3::new(-5.4, 0.0, -4.4);
/// Where the player stands (the courtyard's 1.2 m capsule, its middle 0.6 m up, on the ground).
const LAW_PLAYER: DVec3 = DVec3::new(1.3, 0.6, 2.25);
/// Where the player hangs back to when the watchman sets off, away from the lockup.
const LAW_DAWDLE: DVec3 = DVec3::new(4.3, 0.6, 2.7);
/// The shrine of the sanctuary shots (round 44) against the yard's back wall: its altar, and
/// where the player stands before it.
const LAW_SHRINE: DVec3 = DVec3::new(4.0, 0.0, -4.95);
const LAW_SHRINE_FEET: DVec3 = DVec3::new(4.0, 0.6, -3.55);
/// Where the player walks off to once they have sworn to leave: out across the yard.
const LAW_GONE: DVec3 = DVec3::new(8.5, 0.6, 9.0);
/// The night shots (round 45): the hour, and where the player crossing the yard toward the
/// watch's post stops (a few meters in front of it, where he makes them out in the dark).
const LAW_NIGHT_HOUR: f64 = 23.0;
const LAW_NIGHT_STOP: DVec3 = DVec3::new(7.0, 0.6, 4.4);
/// The cell's barred door (`game.door`'s name for it), hung at the doorway's west side.
const LAW_DOOR: &str = "village cell door";
const LAW_HINGE: DVec3 = DVec3::new(-5.45, 0.0, -3.175);
/// Where the watchman waits while the player goes in (the lockup's guard room).
const LAW_GUARD_ROOM: DVec3 = DVec3::new(-3.6, 0.0, -2.4);
/// The player's way into the cell (past the watchman, in at the door, to the cot) and out.
const LAW_WAY_IN: [DVec3; 4] = [
    DVec3::new(-4.0, 0.0, -1.2),
    DVec3::new(-5.1, 0.0, -2.0),
    DVec3::new(-5.1, 0.0, -3.7),
    DVec3::new(-5.35, 0.0, -4.3),
];
const LAW_WAY_OUT: [DVec3; 3] = [
    DVec3::new(-5.1, 0.0, -3.6),
    DVec3::new(-5.1, 0.0, -2.0),
    DVec3::new(-4.9, 0.0, -0.9),
];

/// One of the law shots' townsfolk: name, record id, role (their day: NPC AI's trades), home,
/// work, stand-in colour, where they start.
type LawFolk = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u32,
    [f64; 2],
);

/// The townsfolk of the law shots.
const LAW_FOLK: [LawFolk; 6] = [
    (
        "Ilse",
        "npc.merchant",
        "cloth merchant",
        "town.inn",
        "market",
        0x8a5a9a,
        [1.0, 0.2],
    ),
    (
        "Maud",
        "npc.maud",
        "the smith's wife",
        "town.ward",
        "",
        0xb07a4a,
        [-2.5, 4.5],
    ),
    (
        "Edda",
        "npc.edda",
        "the miller's wife",
        "town.mill",
        "",
        0x6a8a5a,
        [3.5, 6.5],
    ),
    (
        "Pip",
        "npc.pip",
        "the smith's daughter",
        "town.ward",
        "",
        0xd0b060,
        [-0.5, 7.0],
    ),
    (
        "Agnes",
        "npc.agnes",
        "old widow",
        "town.cottage",
        "",
        0x9a9aa0,
        [5.5, 3.0],
    ),
    (
        "Watchman Aldo",
        "npc.watchman",
        "town guard",
        "town.watch",
        "town.watch",
        0x4a4a5a,
        [10.5, 6.0],
    ),
];

fn law_market(world: &mut World, editor: &mut Editor, root: &Path, shrine: bool, night: bool) {
    use engine::render::MaterialPreset;
    use engine::world::{SpotKind, UseSpot};
    // The courtyard's crates, barrel, ramp and stones stand where the market goes, and the
    // innkeeper has no part in it.
    let gone: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| {
            let n = n.as_str();
            n.starts_with("Crate")
                || [
                    "Barrel",
                    "Ramp",
                    "Marble ball",
                    "Stone",
                    "Boulder",
                    "Innkeeper",
                ]
                .contains(&n)
        })
        .map(|(e, _)| e)
        .collect();
    for e in gone {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    film_block(
        world,
        editor,
        "Cloth stall",
        LAW_STALL + DVec3::new(0.0, 0.5, 0.0),
        Vec3::new(2.6, 1.0, 0.7),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    editor::spawn_with(
        world,
        editor,
        "Bolt of cloth".into(),
        vec![(
            "MeshRenderer",
            serde_json::to_value(MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.9, 0.22, 0.3],
                },
                StandardMaterial::hex(0xa83a3a),
            ))
            .unwrap_or_default(),
        )],
        Transform::from_translation(LAW_STALL + DVec3::new(0.6, 1.11, 0.0)),
    );
    // The cell: three stone walls and the courtyard's corner, a barred door in the front.
    let (lo, hi, t, h) = (
        DVec3::new(-6.5, 0.0, -5.5),
        DVec3::new(-4.3, 0.0, -3.3),
        0.25,
        2.6,
    );
    let walls = [
        (
            "Lockup back wall",
            DVec3::new((lo.x + hi.x) * 0.5, h * 0.5, lo.z - t * 0.5),
            Vec3::new((hi.x - lo.x + 2.0 * t) as f32, h as f32, t as f32),
        ),
        (
            "Lockup west wall",
            DVec3::new(lo.x - t * 0.5, h * 0.5, (lo.z + hi.z) * 0.5),
            Vec3::new(t as f32, h as f32, (hi.z - lo.z) as f32),
        ),
        (
            "Lockup east wall",
            DVec3::new(hi.x + t * 0.5, h * 0.5, (lo.z + hi.z) * 0.5),
            Vec3::new(t as f32, h as f32, (hi.z - lo.z) as f32),
        ),
        (
            "Lockup front wall",
            DVec3::new(lo.x - t + 0.65, h * 0.5, hi.z + t * 0.5),
            Vec3::new(1.3, h as f32, t as f32),
        ),
        (
            "Lockup front wall east",
            DVec3::new(hi.x + t - 0.35, h * 0.5, hi.z + t * 0.5),
            Vec3::new(0.7, h as f32, t as f32),
        ),
    ];
    for (name, at, size) in walls {
        film_block(
            world,
            editor,
            name,
            at,
            size,
            0.0,
            preset(MaterialPreset::Rock),
        );
    }
    // The barred door (round 43: it swings, by the stand-in game.door), hung on the doorway's
    // west side: bars and three rails, no collider (the player is walked through it).
    let door = editor::spawn_with(
        world,
        editor,
        LAW_DOOR.into(),
        vec![],
        Transform::from_translation(LAW_HINGE),
    );
    let bars = (0..5).map(|k| {
        (
            DVec3::new(0.07 + k as f64 * 0.14, 1.1, 0.0),
            [0.04, 2.2, 0.04],
        )
    });
    let rails = [0.12, 1.1, 2.12].map(|y| (DVec3::new(0.35, y, 0.0), [0.7, 0.06, 0.06]));
    for (k, (at, size)) in bars.chain(rails).enumerate() {
        world.spawn((
            Name::new(format!("Lockup door bar {k}")),
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Cuboid { size },
                StandardMaterial::preset(MaterialPreset::PaintedMetal),
            ),
            ChildOf(door),
        ));
    }
    film_block(
        world,
        editor,
        "Lockup cot",
        DVec3::new(-6.05, 0.22, -4.4),
        Vec3::new(0.75, 0.44, 1.9),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    // The yards NPC AI's days name, and the spots in them.
    for (name, at, half) in [
        ("market", DVec3::new(1.5, 1.5, 3.5), [5.5, 1.5, 4.5]),
        (
            "town.watch",
            LAW_POST + DVec3::new(0.0, 1.5, 0.0),
            [2.5, 1.5, 2.5],
        ),
    ] {
        editor::spawn_with(
            world,
            editor,
            format!("Room {name}"),
            vec![(
                "Room",
                json!({"name": name, "indoor": false, "priority": 1,
                       "boxes": [{"center": [0.0, 0.0, 0.0], "half_extents": half}]}),
            )],
            Transform::from_translation(at),
        );
    }
    let spots = [
        (
            LAW_STALL + DVec3::new(0.0, 0.0, -0.8),
            SpotKind::Stall,
            "npc.merchant",
            "market",
        ),
        (DVec3::new(-2.5, 0.0, 4.0), SpotKind::Lean, "", "market"),
        (DVec3::new(-0.5, 0.0, 6.5), SpotKind::Lean, "", "market"),
        (DVec3::new(3.5, 0.0, 6.0), SpotKind::Lean, "", "market"),
        (DVec3::new(5.5, 0.0, 3.0), SpotKind::Lean, "", "market"),
        (LAW_POST, SpotKind::Post, "npc.watchman", "town.watch"),
    ];
    for (at, kind, owner, room) in spots {
        world.spawn((
            Name::new(format!("{kind:?} spot")),
            Transform::from_translation(at),
            UseSpot {
                kind,
                owner: owner.into(),
                room: room.into(),
                ..Default::default()
            },
        ));
    }
    // The townsfolk: NPC AI's residents with their trades' days, stand-in capsules (a child
    // lifted so its feet are on the ground).
    for (name, id, role, home, work, hex, at) in LAW_FOLK {
        // Round 45's night: the village abed (not shot), Aldo keeping the night watch.
        if night && id != "npc.watchman" {
            continue;
        }
        let role = if night { "night watchman" } else { role };
        let r = engine_npc::days::Resident::living(id, role, home, work);
        let feet = DVec3::new(at[0], 0.0, at[1]);
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Resident", serde_json::to_value(&r).unwrap_or_default())],
            Transform::from_translation(feet),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
    // Round 44: a shrine against the yard's back wall (a stone altar, a standing stone behind
    // it, two candles), the Valley's sanctuary.
    if shrine {
        law_shrine(world, editor);
    }
    // Round 45's night: the courtyard's lamp post is gone (a village with no street lamps:
    // one crossing the yard has only the moon), a lantern on the watch house behind the post
    // (about a lux where the player stops) and one over the lockup's door.
    if night {
        let lamp: Vec<Entity> = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .filter(|(_, n)| n.as_str() == "Lamp post")
            .map(|(e, _)| e)
            .collect();
        for e in lamp {
            if let Ok(ent) = world.get_entity_mut(e) {
                ent.despawn();
            }
        }
        for (name, at, lm) in [
            ("Watch post lantern", DVec3::new(13.2, 2.4, 8.4), 700.0),
            ("Lockup lantern", DVec3::new(-4.9, 2.3, -2.7), 600.0),
        ] {
            editor::spawn_with(
                world,
                editor,
                name.into(),
                vec![(
                    "PointLight",
                    json!({"color": [1.0, 0.7, 0.4], "intensity_lm": lm, "range": 8.0,
                           "radius": 0.06}),
                )],
                Transform::from_translation(at),
            );
        }
    }
    // The lockup's cell, a place of the Valley's (the courtyard is in the village's ring), its
    // door, and the guard room in front of it where the watchman waits (round 43); the shrine.
    let mut places = vec![
        json!({"id": "village.lockup.cell", "name": "the village lockup", "kind": "cell",
               "region": "the Valley", "at": [LAW_CELL.x, 0.0, LAW_CELL.z], "radius": 1.0,
               "door": LAW_DOOR}),
        json!({"id": "village.lockup", "name": "the village lockup's guard room",
               "kind": "lockup", "region": "the Valley",
               "at": [LAW_GUARD_ROOM.x, 0.0, LAW_GUARD_ROOM.z], "radius": 1.2}),
    ];
    if shrine {
        places.push(json!({"id": "village.shrine", "name": "the village shrine",
                           "kind": "shrine", "region": "the Valley",
                           "at": [LAW_SHRINE_FEET.x, 0.0, LAW_SHRINE_FEET.z - 0.4],
                           "radius": 1.6}));
    }
    let _ = std::fs::write(
        root.join("places/law_shots.places"),
        format!(
            "// The law shots' lockup and shrine (rounds 42 to 44), in the courtyard: \
             SHOT-ONLY.\n[{}]\n",
            places
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join(",\n")
        ),
    );
    let player = engine_script::quest_world::player(world);
    if let Some(mut t) = player.and_then(|p| world.get_mut::<Transform>(p)) {
        *t = Transform::from_translation(LAW_PLAYER).with_rotation(Quat::from_rotation_y(0.15));
    }
}

/// Seconds since the law shots' clock was set going.
fn law_clock(world: &World) -> f64 {
    let now = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    world
        .get_resource::<LawShot>()
        .and_then(|s| s.began)
        .map_or(0.0, |b| now - b)
}

fn law_now(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64())
}

/// The camera on the market from across the yard.
fn law_market_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.0, 5.0, 13.5), DVec3::new(1.5, 0.6, 2.5))
}

/// Close on the player, the villagers round them.
fn law_hue_view(world: &mut World) -> (DVec3, DVec3) {
    let p = live_player_at(world).unwrap_or(LAW_PLAYER);
    (
        p + DVec3::new(5.5, 3.6, 6.5),
        p + DVec3::new(0.0, -0.3, 0.0),
    )
}

/// Where the watchman stands (by his exact name: his stand-in body is a child of the same
/// name and more, placed relative to him).
fn law_guard_at(world: &mut World) -> Option<DVec3> {
    let e = crate::shots::find(world, "Watchman Aldo")?;
    world.get::<Transform>(e).map(|t| t.translation)
}

/// The player and the watchman side on, from the side away from the stall: both of them,
/// facing each other.
fn law_guard_view(world: &mut World) -> (DVec3, DVec3) {
    let mut p = live_player_at(world).unwrap_or(LAW_PLAYER);
    let g = law_guard_at(world).unwrap_or(LAW_POST);
    p.y = 0.0;
    let mut along = DVec3::new(g.x - p.x, 0.0, g.z - p.z);
    if along.length() < 1e-3 {
        along = DVec3::X;
    }
    let along = along.normalize();
    let mid = (p + DVec3::new(g.x, 0.0, g.z)) * 0.5;
    let mut side = DVec3::new(-along.z, 0.0, along.x);
    if side.dot(DVec3::new(LAW_STALL.x - mid.x, 0.0, LAW_STALL.z - mid.z)) > 0.0 {
        side = -side;
    }
    (mid + side * 3.6 + DVec3::Y * 1.5, mid + DVec3::Y * 0.8)
}

/// The lockup's cell from high over its barred front, so its floor shows over the front wall.
fn law_cell_view(_: &mut World) -> (DVec3, DVec3) {
    (
        LAW_CELL + DVec3::new(1.6, 6.2, 3.0),
        LAW_CELL + DVec3::new(0.0, 0.4, -0.1),
    )
}

/// Once the watchman has stopped the player and his options show: the guard's "Stop right
/// there!" still over them (or, before round 42, the guard just standing there).
fn law_stopped(w: &mut World) -> bool {
    let now = law_now(w);
    let stopped = w
        .get_resource::<engine_script::bounty::Law>()
        .is_some_and(|l| l.stop.is_some());
    if stopped && w.resource::<LawShot>().stopped.is_none() {
        w.resource_mut::<LawShot>().stopped = Some(now);
    }
    let since = w.resource::<LawShot>().stopped.map_or(0.0, |s| now - s);
    (stopped && law_options(w) && since > 0.8) || since > 2.0 || law_clock(w) > 120.0
}

/// Whether the watchman's conversation shows its options.
fn law_options(world: &mut World) -> bool {
    call_api(world, "story.state", json!({}))
        .map(|s| s["current"]["waiting"] == "options")
        .unwrap_or(false)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script law`: NPC AI's hue and cry with
/// the game's side of it (engine_script::bounty, round 42), in a market built in the courtyard
/// on market day: the villagers at the cloth stall, the player takes a bolt of cloth (told as
/// the RPG tells a theft: the editor has no RPG), the witnesses shout and close in, the
/// watchman comes and stops them and says what they owe, the player goes quietly, a day in the
/// lockup, and the Story tab's law panel. `law_before`: the same with the watch's conversation
/// taken out of the scripts, as NPC AI's law played before this round (no game side).
pub fn law_shots(dir: String, before: bool) -> ShotScript {
    law_script(dir, before, false, false, false)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script escort`: round 43's walk to the
/// lockup, after the law shots' theft and stop (not shot again): the player goes quietly, the
/// watchman sets off for the lockup and waits when they lag ("keep up"), opens the cell's door
/// at it ("in you go"), shuts and locks it on them, and opens it again when the day has passed;
/// then the Story tab's law panel. The player is walked by the shot (SHOT-ONLY), the door is
/// the shot's stand-in game.door.
pub fn escort_shots(dir: String) -> ShotScript {
    law_script(dir, false, true, false, false)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script sanctuary`: round 44's sanctuary,
/// after the law shots' theft (not shot again): the player runs from the stall to the shrine
/// against the yard's back wall before the watchman gets to them; he can't take them there and
/// says so (law.yarn `Sanctuary`, in the Story tab); they confess and abjure the Valley (the
/// cloth and the chits forfeit, a day to be gone, then barred), and the law panel shows it
/// with a charge on the Bell Road fading (SHOT-ONLY: set back on the clock, the clock being
/// stopped for the shots); then they walk off across the yard and nobody stops them. The
/// player is walked by the shot.
pub fn sanctuary_shots(dir: String) -> ShotScript {
    law_script(dir, false, false, true, false)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script night_watch`: round 45's night
/// watch. At eleven at night (the yard dark, the village abed) the player crosses the yard
/// toward the watch's post without a light (SHOT-ONLY: the light on them stands in for the
/// RPG's measure); NPC AI's night watchman, lantern in hand, walks up and asks who goes there,
/// and the law's talk opens (law.yarn `WhoGoesThere`, in the Story tab). "That's no business of
/// yours": he holds them in the lockup till morning, and at first light lets them out with
/// nothing against them; then the law panel. `night_watch_before`: the same with the law's
/// lines taken out of the scripts (NPC AI's question with nobody to answer it, before this
/// round). The player is walked by the shot.
pub fn night_watch_shots(dir: String, before: bool) -> ShotScript {
    law_script(dir, before, false, false, true)
}

// Rounds 46 to 55 of the shot scripts live in scripts/rounds_46_55.rs.

// ------------------------------------------------------------------ market day (round 56)

/// The market's things in the law shots' yard (SHOT-ONLY positions: the Valley's cross and
/// pillory stand by its square, where the RPG builds them): the market cross, where the court
/// sits and the king's standard is kept; the king's beam on its trestle beside it; the pillory
/// at the end of the back wall; Ama Brisk's bread board; the farm gate the forestaller meets the
/// carrier at (the Valley's is up the farm road; here across the yard); where Aldous Penn, the
/// market's steward, keeps by the cross.
const FAIR_CROSS: DVec3 = DVec3::new(4.6, 0.0, -1.0);
const FAIR_BEAM: DVec3 = DVec3::new(2.7, 0.0, -2.0);
const FAIR_PILLORY: DVec3 = DVec3::new(7.6, 0.0, -4.3);
const FAIR_BREAD: DVec3 = DVec3::new(6.6, 0.0, 3.3);
const FAIR_GATE: DVec3 = DVec3::new(12.4, 0.0, 0.8);
const FAIR_STEWARD: DVec3 = DVec3::new(3.4, 0.0, 0.2);

/// The market shots' state: when the court's hour was called (law clock seconds).
#[derive(Resource, Default)]
struct FairShot {
    court: Option<f64>,
}

/// The RPG's side of the market (rpg.pay, rpg.bar, rpg.market), SHOT-ONLY: the editor has no
/// RPG. What was paid and barred is kept; every shop says it is open (the story shuts a barred
/// one itself).
#[derive(Resource, Clone, Default)]
struct FairStandIn(Value);

fn fair_stand_in_rpg(world: &mut World) {
    world.insert_resource(FairStandIn(json!({"paid": [], "bars": []})));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.pay", "SHOT-ONLY stand-in", "{}", |w, args| {
        if let Some(p) = w.resource_mut::<FairStandIn>().0["paid"].as_array_mut() {
            p.push(args.clone());
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.bar", "SHOT-ONLY stand-in", "{}", |w, args| {
        if let Some(p) = w.resource_mut::<FairStandIn>().0["bars"].as_array_mut() {
            p.push(args.clone());
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.market", "SHOT-ONLY stand-in", "{}", |_, _| {
        Ok(json!({"ok": true, "open": true, "opens": 8.0}))
    });
}

/// The cross, the beam, the pillory, the bread board and the farm gate (stand-in blocks), Tobb
/// Lowe and Joss Arn at the gate with the farm's basket, and Aldous Penn moved to the cross.
fn fair_props(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let up = |at: DVec3, x: f64, y: f64, z: f64| at + DVec3::new(x, y, z);
    // The market cross: two steps, its shaft and head.
    for (name, at, size) in [
        (
            "Market cross step",
            up(FAIR_CROSS, 0.0, 0.15, 0.0),
            Vec3::new(1.9, 0.3, 1.9),
        ),
        (
            "Market cross upper step",
            up(FAIR_CROSS, 0.0, 0.45, 0.0),
            Vec3::new(1.2, 0.3, 1.2),
        ),
        (
            "Market cross shaft",
            up(FAIR_CROSS, 0.0, 1.9, 0.0),
            Vec3::new(0.26, 2.6, 0.26),
        ),
        (
            "Market cross head",
            up(FAIR_CROSS, 0.0, 3.0, 0.0),
            Vec3::new(0.86, 0.2, 0.2),
        ),
    ] {
        film_block(
            world,
            editor,
            name,
            at,
            size,
            0.0,
            preset(MaterialPreset::Rock),
        );
    }
    // The king's beam: a trestle, the beam on its post, a loaf in one pan (high: short) and the
    // standard weight in the other.
    film_block(
        world,
        editor,
        "Beam trestle",
        up(FAIR_BEAM, 0.0, 0.8, 0.0),
        Vec3::new(1.5, 0.08, 0.7),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    for (i, x) in [-0.62f64, 0.62].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Beam trestle leg {}", i + 1),
            up(FAIR_BEAM, x, 0.38, 0.0),
            Vec3::new(0.08, 0.76, 0.6),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    for (name, at, size, hex) in [
        (
            "King's beam post",
            up(FAIR_BEAM, 0.0, 1.2, 0.0),
            Vec3::new(0.06, 0.72, 0.06),
            0x3a3634,
        ),
        (
            "King's beam",
            up(FAIR_BEAM, 0.0, 1.56, 0.0),
            Vec3::new(1.0, 0.05, 0.05),
            0x3a3634,
        ),
        (
            "Beam pan (loaf)",
            up(FAIR_BEAM, -0.45, 1.3, 0.0),
            Vec3::new(0.34, 0.03, 0.34),
            0xb08a3a,
        ),
        (
            "Beam pan (weight)",
            up(FAIR_BEAM, 0.45, 1.06, 0.0),
            Vec3::new(0.34, 0.03, 0.34),
            0xb08a3a,
        ),
        (
            "Loaf on the beam",
            up(FAIR_BEAM, -0.45, 1.38, 0.0),
            Vec3::new(0.24, 0.13, 0.16),
            0xc08a4a,
        ),
        (
            "Standard weight",
            up(FAIR_BEAM, 0.45, 1.13, 0.0),
            Vec3::new(0.12, 0.11, 0.12),
            0x55524e,
        ),
    ] {
        film_block(
            world,
            editor,
            name,
            at,
            size,
            0.0,
            StandardMaterial::hex(hex),
        );
    }
    // The pillory: two posts and its board at a standing head's height.
    for (i, x) in [-0.8f64, 0.8].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Pillory post {}", i + 1),
            up(FAIR_PILLORY, x, 0.8, 0.0),
            Vec3::new(0.16, 1.6, 0.16),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    film_block(
        world,
        editor,
        "Pillory board",
        up(FAIR_PILLORY, 0.0, 1.02, 0.0),
        Vec3::new(1.76, 0.3, 0.12),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    // Ama Brisk's bread board.
    film_block(
        world,
        editor,
        "Bread board",
        up(FAIR_BREAD, 0.0, 0.76, 0.0),
        Vec3::new(1.2, 0.06, 0.6),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    for (i, x) in [-0.5f64, 0.5].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Bread board leg {}", i + 1),
            up(FAIR_BREAD, x, 0.37, 0.0),
            Vec3::new(0.08, 0.74, 0.5),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    for i in 0..5 {
        film_block(
            world,
            editor,
            &format!("Loaf {}", i + 1),
            up(
                FAIR_BREAD,
                -0.44 + 0.22 * i as f64,
                0.86,
                if i % 2 == 0 { -0.1 } else { 0.12 },
            ),
            Vec3::new(0.18, 0.12, 0.13),
            0.2 * i as f32,
            StandardMaterial::hex(0xc8904c),
        );
    }
    // The farm gate: two posts and three rails, and the farm's basket of cheese and butter.
    for (i, z) in [-1.2f64, 1.2].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Farm gate post {}", i + 1),
            up(FAIR_GATE, 0.0, 0.65, z),
            Vec3::new(0.16, 1.3, 0.16),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    for (i, y) in [0.4f64, 0.75, 1.1].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Farm gate rail {}", i + 1),
            up(FAIR_GATE, 0.0, y, 0.0),
            Vec3::new(0.07, 0.1, 2.3),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    film_block(
        world,
        editor,
        "Basket of cheese and butter",
        up(FAIR_GATE, -0.2, 0.18, 1.7),
        Vec3::new(0.55, 0.36, 0.42),
        0.3,
        StandardMaterial::hex(0x9a7a4a),
    );
    // Tobb Lowe and Joss Arn at the gate, facing each other.
    let tobb = up(FAIR_GATE, -0.9, 0.0, 0.9);
    let joss = up(FAIR_GATE, -0.6, 0.0, 2.2);
    for (name, tag, hex, at, toward) in [
        ("Tobb Lowe", "chapman", 0x6a4a3a, tobb, joss),
        ("Joss Arn", "carrier", 0x8a8a5a, joss, tobb),
    ] {
        let face = toward - at;
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
    // The steward keeps by the cross.
    if let Some(e) = named_entity(world, "Aldous Penn")
        && let Some(mut t) = world.get_mut::<Transform>(e)
    {
        let face = DVec3::new(2.0, 0.0, 4.0) - FAIR_STEWARD;
        *t = Transform::from_translation(FAIR_STEWARD)
            .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32));
    }
}

/// `editor --headless --size 2560x1440 --shots <dir> --script market` (`market_before`):
/// round 56, market day, in the word shots' yard and folk with the market's things set up in it
/// (SHOT-ONLY positions), the RPG's purse stood in (SHOT-ONLY). At half past six, before the
/// bell, Tobb Lowe buys up all Joss Arn's cheese and butter at the farm gate, the player
/// watching: Before the Bell starts. At eight the steward rings the market open (SHOT-ONLY:
/// rung through the story's API; by itself it rings at eight). The player buys a loaf of Ama
/// Brisk's (the RPG's buy, told as it tells it) where three saw it sold, has the steward weigh
/// it at the cross (three-quarters of the assize) and pleads it: the court sits at the cross an
/// hour on, two traders judging, those who saw it saying so, and finds a first fault, amerced.
/// Her next fault (SHOT-ONLY: her second set, and the third loaf bought, weighed and pleaded
/// through the API, to skip a court) puts her in the pillory, jeered at. The forestalling is
/// pleaded and found; a baker beaten down 12 chits (the RPG's haggle, told) remembers it;
/// a fourth short loaf bars Ama from the market a week. Before this round the same yard has
/// none of it.
pub fn market_shots(dir: String, before: bool) -> ShotScript {
    let moments = if before {
        market_before_moments()
    } else {
        market_moments()
    };
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, true, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 6.2;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        fence_put_player(world, FAIR_GATE + DVec3::new(-6.4, 0.6, 3.6), FAIR_GATE);
        let _ = call_api(world, "story.quests", json!({}));
        let _ = call_api(world, "story.fair", json!({"act": "quiet"}));
        let (c, p, g) = (FAIR_CROSS, FAIR_PILLORY, FAIR_GATE);
        let _ = call_api(
            world,
            "story.fair",
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z],
                   "meet": [g.x - 0.7, g.y, g.z + 1.5], "who": "Tobb Lowe"}),
        );
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: Some(if before { "conversation" } else { "market" }),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(
            FAIR_GATE + DVec3::new(-5.5, 2.2, 4.0),
            FAIR_GATE + DVec3::new(0.0, 0.9, 1.0),
        ),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..4200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The story's market (null before this round).
fn fair_state(world: &mut World) -> Value {
    call_api(world, "story.fair", json!({})).unwrap_or_default()
}

fn fair_last_plea(world: &mut World) -> Value {
    fair_state(world)["pleas"]
        .as_array()
        .and_then(|p| p.last().cloned())
        .unwrap_or_default()
}

/// The last plea heard and nothing more being said over heads.
fn fair_heard(world: &mut World) -> bool {
    let st = fair_state(world);
    let last = st["pleas"].as_array().and_then(|p| p.last().cloned());
    last.is_some_and(|p| p["state"] == "heard") && st["saying"] != true
}

/// The shared talk with `who`, the Story tab on market.yarn (before this round, talk.yarn).
fn fair_talk(world: &mut World, who: &str) -> bool {
    road_talk(world, who, "dialogue/shared/market.yarn")
}

/// Half past six by the clock, a moment over (the forestaller's hour).
fn fair_dawn(world: &mut World) -> bool {
    purge_pass_to(world, 6.52);
    let panel = if case_before(world) {
        "conversation"
    } else {
        "market"
    };
    case_show(world, Some(panel))
}

/// Eight o'clock, the player by the cross, and the bell (SHOT-ONLY: rung through the story's
/// API; by itself it rings at eight, kept quiet here with the forestaller's walking).
fn fair_bell(world: &mut World) -> bool {
    purge_pass_to(world, 8.02);
    fence_put_player(world, FAIR_CROSS + DVec3::new(2.6, 0.6, 3.6), FAIR_CROSS);
    let _ = call_api(world, "story.fair", json!({"act": "ring"}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "market"
    };
    case_show(world, Some(panel))
}

/// The player before `who`, a step and a half off on the yard's side (no talk).
fn fair_before(world: &mut World, who: &str) -> Option<DVec3> {
    let at =
        named_entity(world, who).and_then(|e| world.get::<Transform>(e).map(|t| t.translation))?;
    let toward_yard = DVec3::new(2.0 - at.x, 0.0, 4.0 - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    fence_put_player(world, DVec3::new(at.x, 0.6, at.z) + toward_yard * 1.4, at);
    Some(at)
}

/// A loaf bought of Ama Brisk at her board (the RPG's `buy`, told as it tells it, SHOT-ONLY).
fn fair_buy(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    if fair_before(world, "Ama Brisk").is_none() {
        return false;
    }
    let me = engine_script::quest_world::player(world);
    let ama = named_entity(world, "Ama Brisk");
    world.write_message(engine::world::StoryEvent {
        kind: "buy".into(),
        actor: me,
        target: ama,
        item: "item.bread".into(),
        place: String::new(),
        amount: 1.0,
    });
    let panel = if case_before(world) {
        "conversation"
    } else {
        "market"
    };
    case_show(world, Some(panel))
}

/// The court's hour: the clock on to it (the words going round meanwhile), the player by the
/// cross.
fn fair_court(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    match fair_last_plea(world)["due_h"].as_f64() {
        Some(due) if fair_last_plea(world)["state"] == "summoned" => {
            purge_pass_until(world, due + 0.02)
        }
        _ => {
            let _ = call_api(world, "story.fair", json!({"act": "sit"}));
        }
    }
    fence_put_player(world, FAIR_CROSS + DVec3::new(2.8, 0.6, 3.8), FAIR_CROSS);
    let now = law_now(world);
    world.resource_mut::<FairShot>().court = Some(now);
    case_show(world, Some("market"))
}

fn fair_court_since(world: &World) -> f64 {
    let now = law_now(world);
    now - world
        .get_resource::<FairShot>()
        .and_then(|s| s.court)
        .unwrap_or(now)
}

/// Another short loaf of Ama Brisk's, weighed and pleaded through the story's API (SHOT-ONLY,
/// as the talk does), her faults first set to `faults` where given (SHOT-ONLY: a court
/// skipped); then the court's hour.
fn fair_again(world: &mut World, faults: Option<u32>) -> bool {
    if !fair_heard(world) {
        return false;
    }
    if let Some(n) = faults {
        let _ = call_api(
            world,
            "story.fair",
            json!({"act": "fault", "who": "Ama Brisk", "n": n}),
        );
    }
    fair_before(world, "Ama Brisk");
    for args in [
        json!({"act": "bought", "merchant": "Ama Brisk", "item": "bread"}),
        json!({"act": "weigh"}),
        json!({"act": "plead", "kind": "short_weight"}),
    ] {
        let _ = call_api(world, "story.fair", args);
    }
    fair_court(world)
}

/// Rolf Brisk the baker beaten down 12 chits (the RPG's haggle, told as it tells it,
/// SHOT-ONLY), the player coming by him in the lane after; the market's own doings no longer
/// kept quiet.
fn fair_haggle(world: &mut World) -> bool {
    if !fair_heard(world) {
        return false;
    }
    let _ = call_api(world, "story.fair", json!({"act": "quiet", "quiet": false}));
    let me = engine_script::quest_world::player(world);
    let rolf = named_entity(world, "Rolf Brisk");
    world.write_message(engine::world::StoryEvent {
        kind: "haggled".into(),
        actor: me,
        target: rolf,
        item: "item.bread".into(),
        place: String::new(),
        amount: 12.0,
    });
    fair_before(world, "Rolf Brisk");
    case_show(world, Some("market"))
}

/// Whether a line starting `needle` is said over a head now, or the court has gone on `secs`.
fn fair_said(world: &mut World, needle: &str, secs: f64) -> bool {
    purge_barked(world, needle) || fair_court_since(world) > secs
}

/// The farm gate at dawn: Tobb Lowe and Joss Arn, the basket between them.
fn fair_gate_view(_: &mut World) -> (DVec3, DVec3) {
    (
        FAIR_GATE + DVec3::new(-5.2, 2.0, 4.6),
        FAIR_GATE + DVec3::new(-0.6, 0.9, 1.4),
    )
}

/// The cross from the open side of the yard, the back wall behind it: the court round it.
fn fair_cross_view(_: &mut World) -> (DVec3, DVec3) {
    (
        FAIR_CROSS + DVec3::new(5.8, 2.5, 4.4),
        FAIR_CROSS + DVec3::new(-0.6, 1.0, -0.5),
    )
}

/// The pillory from the front, whoever is in it, and those jeering.
fn fair_pillory_view(_: &mut World) -> (DVec3, DVec3) {
    (
        FAIR_PILLORY + DVec3::new(-1.4, 1.7, 5.2),
        FAIR_PILLORY + DVec3::new(-0.3, 0.9, 0.0),
    )
}

/// Ama Brisk's board, Ama and the player buying.
fn fair_stall_view(_: &mut World) -> (DVec3, DVec3) {
    (
        FAIR_BREAD + DVec3::new(-3.6, 2.0, 4.6),
        FAIR_BREAD + DVec3::new(-0.8, 0.8, 0.6),
    )
}

/// The player and `who`, side on.
fn fair_pair_view(world: &mut World, who: &str) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = named_entity(world, who)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(LAW_STALL);
    let (from, at) = side_on(p, q, LAW_SHRINE);
    (from + DVec3::Y * 0.3, at)
}

fn fair_rolf_view(world: &mut World) -> (DVec3, DVec3) {
    fair_pair_view(world, "Rolf Brisk")
}

fn fair_ama_view(world: &mut World) -> (DVec3, DVec3) {
    fair_pair_view(world, "Ama Brisk")
}

fn market_moments() -> Vec<LiveMoment> {
    vec![
        // Half past six at the farm gate: the forestaller's deal.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && fair_dawn(w),
            camera: fair_gate_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_00_ill_take_the_lot",
            when: |w| {
                purge_barked(w, "I'll take the lot")
                    || purge_barked(w, "The whole basket")
                    || case_since(w) > 20.0
            },
            camera: fair_gate_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_01_saves_my_legs",
            when: |w| {
                purge_barked(w, "Saves my legs")
                    || purge_barked(w, "Done. Don't tell")
                    || case_since(w) > 25.0
            },
            camera: fair_gate_view,
            layout: story_layout,
        },
        // Eight: the bell.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_bell(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_02_the_bell",
            when: |w| {
                purge_barked(w, "The bell!")
                    || purge_barked(w, "Market's open!")
                    || case_since(w) > 20.0
            },
            camera: purge_bark_view,
            layout: story_layout,
        },
        // A loaf of Ama Brisk's.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_buy(w),
            camera: fair_ama_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_03_a_loaf_of_ama_brisks",
            when: |w| case_since(w) > 5.0,
            camera: fair_ama_view,
            layout: story_layout,
        },
        // Weighed at the cross, and pleaded.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fair_talk(w, "Aldous Penn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Weigh a loaf", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_04_three_quarters_of_the_assize",
            when: |w| case_heard(w, "three-quarters of the assize"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Then I've a plea against", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_05_summoned",
            when: |w| {
                (case_said(w, "The market court sits at the cross") && case_since(w) > 2.0)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // The hour: the court at the cross.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 4.0 && fair_court(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_06_the_court_sits",
            when: |w| fair_said(w, "The market court sits.", 60.0),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_07_its_a_lie",
            when: |w| fair_said(w, "It's a lie.", 65.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_08_on_the_kings_beam",
            when: |w| fair_said(w, "On the king's beam", 70.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_09_i_saw_it_sold",
            when: |w| purge_barked(w, "I saw it sold") || fair_said(w, "I was at the stall", 75.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_10_short_is_short",
            when: |w| fair_said(w, "Short is short", 85.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_11_amerced",
            when: |w| fair_said(w, "Ama Brisk: a first fault", 95.0),
            camera: fair_cross_view,
            layout: story_layout,
        },
        // A third fault: the pillory.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_again(w, Some(2)),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_12_a_third_fault",
            when: |w| fair_said(w, "Ama Brisk: a third fault", 100.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_13_the_pillory",
            when: |w| {
                purge_barked(w, "Short weight! There's")
                    || purge_barked(w, "Fair weight next time")
                    || fair_said(w, "Look at them", 140.0)
            },
            camera: fair_pillory_view,
            layout: story_layout,
        },
        // The forestalling pleaded.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_heard(w) && fair_talk(w, "Aldous Penn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I saw Tobb Lowe", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_14_thats_forestalling",
            when: |w| {
                (case_said(w, "The court sits at the cross") && case_since(w) > 2.0)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_court(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_15_i_saw_it_done",
            when: |w| {
                purge_barked(w, "I saw it done") || fair_said(w, "Met at the farm gate", 70.0)
            },
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_16_forfeit",
            when: |w| fair_said(w, "Tobb Lowe: a first fault", 95.0),
            camera: fair_cross_view,
            layout: story_layout,
        },
        // A hard bargain remembered.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_haggle(w),
            camera: fair_rolf_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_17_you_again",
            when: |w| {
                purge_barked(w, "You again")
                    || purge_barked(w, "Oh, it's you")
                    || case_since(w) > 25.0
            },
            camera: fair_rolf_view,
            layout: story_layout,
        },
        // A fourth fault: barred.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 4.0 && fair_again(w, None),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_18_barred",
            when: |w| fair_said(w, "Ama Brisk: fault upon fault", 100.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && fair_heard(w) && fair_talk(w, "Ama Brisk"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Are you open?", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_19_a_week_they_said",
            when: |w| {
                (case_said(w, "The market court's barred me") && case_since(w) > 2.0)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Market day, all of it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && case_show(w, Some("market")),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56_20_market_day",
            when: |w| case_since(w) > 3.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
    ]
}

fn market_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && fair_dawn(w),
            camera: fair_gate_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56b_00_nothing_at_the_gate",
            when: |w| case_since(w) > 8.0,
            camera: fair_gate_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fair_bell(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56b_01_no_bell",
            when: |w| case_since(w) > 5.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fair_buy(w),
            camera: fair_stall_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fair_talk(w, "Aldous Penn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56b_02_the_reeve",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fair_talk(w, "Ama Brisk"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r56b_03_ama",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
    ]
}

/// The lodge shots' yard (round 57), SHOT-ONLY positions in the law shots' courtyard: Garr
/// Holm's smithy out past the pillory, the lodge's hall (its anvil, the forge under its hood,
/// the quench tub and the tool rack); the Holm house's lean-to on the yard's left, where Edric's
/// bundle lies under sacking; Corwen's bench by the Brand house; where the false work is burnt,
/// beside the market cross (the story lights it a step off the cross: `guild.rs` burn()).
const LODGE_ANVIL: DVec3 = DVec3::new(9.6, 0.0, -2.0);
const LODGE_FORGE: DVec3 = DVec3::new(10.9, 0.0, -3.4);
const LODGE_HOLM: DVec3 = DVec3::new(-3.0, 0.0, 2.8);
const LODGE_BENCH: DVec3 = DVec3::new(-5.6, 0.0, 6.6);
const LODGE_FIRE: DVec3 = DVec3::new(FAIR_CROSS.x + 1.2, 0.0, FAIR_CROSS.z + 0.6);
/// Where the smiths of the lodge stand: name, talk tag, home, colour, feet, what they face.
const LODGE_FOLK: [(&str, &str, &str, u32, DVec3, DVec3); 3] = [
    (
        "Garr Holm",
        "smith",
        "westend.holm",
        0x5a4a40,
        DVec3::new(10.2, 0.0, -1.1),
        LODGE_ANVIL,
    ),
    (
        "Edric Holm",
        "smith",
        "westend.holm",
        0x9a6a4a,
        DVec3::new(-2.3, 0.0, 2.3),
        DVec3::new(1.0, 0.0, 2.0),
    ),
    (
        "Bertil Dunmore",
        "smith",
        "halfbell.bunks",
        0x6a6a7a,
        DVec3::new(5.4, 0.0, -3.5),
        FAIR_CROSS,
    ),
];

/// What the RPG was asked for the lodge (SHOT-ONLY: the editor has no RPG): the last thing the
/// player made as its log has it (`rpg.events`), what the lodge kept (`rpg.take`) and its
/// promotions (`rpg.promote`).
#[derive(Resource, Clone, Default)]
struct LodgeStandIn(Value);

fn lodge_stand_in_rpg(world: &mut World) {
    world.insert_resource(LodgeStandIn(
        json!({"crafted": null, "taken": [], "promotes": []}),
    ));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    for (api, key) in [("rpg.take", "taken"), ("rpg.promote", "promotes")] {
        apis.register(api, "SHOT-ONLY stand-in", "{}", move |w, args| {
            if let Some(p) = w.resource_mut::<LodgeStandIn>().0[key].as_array_mut() {
                p.push(args.clone());
            }
            Ok(json!({"ok": true}))
        });
    }
    apis.register("rpg.events", "SHOT-ONLY stand-in", "{}", |w, _| {
        let c = w.resource::<LodgeStandIn>().0["crafted"].clone();
        Ok(json!({"total": 1, "last": [{"t": 0, "text": "", "event": {"Crafted": c}}]}))
    });
}

/// The smithy (anvil on its stump, the forge's brick hearth under a hood and chimney, the
/// quench tub, the tool rack and the lodge's board of pieces), the Holm house's lean-to with
/// the bundle under sacking, Corwen's bench of copper pots, and the lodge's smiths.
fn lodge_props(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let up = |at: DVec3, x: f64, y: f64, z: f64| at + DVec3::new(x, y, z);
    let iron = StandardMaterial::preset(MaterialPreset::RustySteel);
    let blocks: Vec<(&str, DVec3, Vec3, f32, StandardMaterial)> = vec![
        // The anvil on its stump.
        (
            "Anvil stump",
            up(LODGE_ANVIL, 0.0, 0.25, 0.0),
            Vec3::new(0.5, 0.5, 0.5),
            0.2,
            preset(MaterialPreset::Bark),
        ),
        (
            "Anvil",
            up(LODGE_ANVIL, 0.0, 0.62, 0.0),
            Vec3::new(0.62, 0.24, 0.24),
            0.2,
            StandardMaterial::hex(0x2f2d2b),
        ),
        (
            "Anvil horn",
            up(LODGE_ANVIL, 0.38, 0.66, -0.08),
            Vec3::new(0.2, 0.12, 0.12),
            0.2,
            StandardMaterial::hex(0x2f2d2b),
        ),
        // The forge: its brick hearth, the hood on two posts and the chimney.
        (
            "Forge hearth",
            up(LODGE_FORGE, 0.0, 0.4, 0.0),
            Vec3::new(1.5, 0.8, 1.2),
            0.0,
            preset(MaterialPreset::Brick),
        ),
        (
            "Forge hood",
            up(LODGE_FORGE, 0.0, 2.05, 0.0),
            Vec3::new(1.6, 0.14, 1.3),
            0.0,
            preset(MaterialPreset::Brick),
        ),
        (
            "Forge chimney",
            up(LODGE_FORGE, 0.0, 2.9, -0.2),
            Vec3::new(0.5, 1.6, 0.5),
            0.0,
            preset(MaterialPreset::Brick),
        ),
        (
            "Forge hood post 1",
            up(LODGE_FORGE, -0.72, 1.4, 0.56),
            Vec3::new(0.12, 1.2, 0.12),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Forge hood post 2",
            up(LODGE_FORGE, 0.72, 1.4, 0.56),
            Vec3::new(0.12, 1.2, 0.12),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Bellows",
            up(LODGE_FORGE, -1.0, 0.55, 0.1),
            Vec3::new(0.5, 0.22, 0.7),
            0.0,
            StandardMaterial::hex(0x5a3a26),
        ),
        // The quench tub.
        (
            "Quench tub",
            up(LODGE_ANVIL, -1.0, 0.25, -0.9),
            Vec3::new(0.6, 0.5, 0.6),
            0.3,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Quench water",
            up(LODGE_ANVIL, -1.0, 0.47, -0.9),
            Vec3::new(0.5, 0.04, 0.5),
            0.3,
            StandardMaterial::hex(0x1e2a30),
        ),
        // The tool rack: a board on two legs, tongs and hammers hung on it.
        (
            "Tool rack",
            up(LODGE_FORGE, 1.55, 1.0, 0.7),
            Vec3::new(0.08, 1.1, 1.3),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Tongs",
            up(LODGE_FORGE, 1.5, 1.05, 0.35),
            Vec3::new(0.03, 0.7, 0.05),
            0.0,
            iron,
        ),
        (
            "Hammer",
            up(LODGE_FORGE, 1.5, 1.2, 0.7),
            Vec3::new(0.03, 0.42, 0.05),
            0.0,
            iron,
        ),
        (
            "Hammer head",
            up(LODGE_FORGE, 1.48, 1.42, 0.7),
            Vec3::new(0.07, 0.07, 0.16),
            0.0,
            iron,
        ),
        (
            "Fuller",
            up(LODGE_FORGE, 1.5, 1.15, 1.05),
            Vec3::new(0.03, 0.55, 0.05),
            0.0,
            iron,
        ),
        // The lodge's board: the pieces its masters made, hung by the hall's door.
        (
            "The lodge's board",
            up(LODGE_ANVIL, 2.4, 1.3, 0.9),
            Vec3::new(0.08, 1.0, 1.4),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "A master's sword",
            up(LODGE_ANVIL, 2.34, 1.32, 0.9),
            Vec3::new(0.03, 0.06, 1.0),
            0.0,
            StandardMaterial::hex(0xa8acb0),
        ),
        (
            "A master's hatchet",
            up(LODGE_ANVIL, 2.34, 1.05, 0.65),
            Vec3::new(0.03, 0.14, 0.32),
            0.0,
            iron,
        ),
        // The Holm house's lean-to: its back wall, two posts, the roof, the sacking on its
        // bundle by the wall.
        (
            "Holm house wall",
            up(LODGE_HOLM, -1.0, 1.1, 0.0),
            Vec3::new(0.2, 2.2, 2.6),
            0.0,
            preset(MaterialPreset::Plaster),
        ),
        (
            "Holm lean-to post 1",
            up(LODGE_HOLM, 0.5, 0.95, -1.15),
            Vec3::new(0.12, 1.9, 0.12),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Holm lean-to post 2",
            up(LODGE_HOLM, 0.5, 0.95, 1.15),
            Vec3::new(0.12, 1.9, 0.12),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Holm lean-to roof",
            up(LODGE_HOLM, -0.25, 2.05, 0.0),
            Vec3::new(1.8, 0.08, 2.7),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Sacking over a bundle",
            up(LODGE_HOLM, -0.5, 0.14, 0.6),
            Vec3::new(0.5, 0.28, 0.9),
            0.15,
            StandardMaterial::hex(0x8a7a58),
        ),
        (
            "Holm house bench",
            up(LODGE_HOLM, -0.6, 0.24, -0.6),
            Vec3::new(0.4, 0.48, 1.0),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        ),
        // Corwen's bench of copper pots.
        (
            "Corwen's bench",
            up(LODGE_BENCH, 0.0, 0.74, 0.0),
            Vec3::new(1.2, 0.06, 0.6),
            0.4,
            preset(MaterialPreset::WoodPlanks),
        ),
        (
            "Corwen's bench legs",
            up(LODGE_BENCH, 0.0, 0.36, 0.0),
            Vec3::new(1.0, 0.72, 0.5),
            0.4,
            preset(MaterialPreset::WoodPlanks),
        ),
    ];
    for (name, at, size, yaw, mat) in blocks {
        film_block(world, editor, name, at, size, yaw, mat);
    }
    for (i, (x, z, h)) in [
        (-0.35f64, -0.1f64, 0.22f32),
        (0.0, 0.12, 0.3),
        (0.38, -0.05, 0.18),
    ]
    .into_iter()
    .enumerate()
    {
        world.spawn((
            Name::new(format!("Copper pot {}", i + 1)),
            Transform::from_translation(up(LODGE_BENCH, x, 0.77 + h as f64 * 0.5, z)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.13,
                    height: h,
                    segments: 0,
                },
                StandardMaterial::hex(0xb8733a),
            ),
        ));
    }
    for (name, tag, _, hex, feet, toward) in LODGE_FOLK {
        let face = toward - feet;
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
    // Corwen keeps by his bench.
    if let Some(e) = named_entity(world, "Corwen")
        && let Some(mut t) = world.get_mut::<Transform>(e)
    {
        let at = LODGE_BENCH + DVec3::new(0.3, 0.0, 0.9);
        let face = LODGE_BENCH - at;
        *t = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32));
    }
}

/// The forge lit (the fire module's forge: coals, short flames and the bellows), once playing.
fn lodge_light_forge(world: &mut World) {
    world.spawn((
        engine_fire::forge(Vec3::new(0.0, 2.75, -0.2)),
        Transform::from_translation(LODGE_FORGE + DVec3::new(0.0, 0.84, 0.0)),
    ));
}

/// The faggots laid by the cross for the burning (SHOT-ONLY: laid by the shot; the story
/// lights whatever burns there through the fire module's `fire.ignite`): a cone of sticks over
/// two logs, and the fire's own fuel, unlit, among them.
fn lodge_lay_faggots(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Faggots by the cross").is_some() {
        return;
    }
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    for i in 0..9 {
        let yaw = i as f32 * std::f32::consts::TAU / 9.0;
        let tilt = 0.5f32;
        let out = DVec3::new(yaw.sin() as f64, 0.0, yaw.cos() as f64) * 0.24;
        world.spawn((
            Name::new(if i == 0 {
                "Faggots by the cross".to_string()
            } else {
                format!("Faggot {}", i + 1)
            }),
            Transform::from_translation(LODGE_FIRE + out + DVec3::Y * 0.44)
                .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-tilt)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.035,
                    height: 1.0,
                    segments: 0,
                },
                bark,
            ),
        ));
    }
    for (i, yaw) in [0.3f32, 1.9].into_iter().enumerate() {
        world.spawn((
            Name::new(format!("Log by the cross {}", i + 1)),
            Transform::from_translation(LODGE_FIRE + DVec3::Y * (0.07 + 0.1 * i as f64))
                .with_rotation(
                    Quat::from_rotation_y(yaw) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                ),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.07,
                    height: 0.9,
                    segments: 0,
                },
                bark,
            ),
        ));
    }
    world.spawn((
        Name::new("The lodge's fire by the cross"),
        Transform::from_translation(LODGE_FIRE + DVec3::Y * 0.05),
        engine::world::Combustible {
            fuel_kg: 2.0,
            moisture: 0.05,
            ignition_c: 250.0,
            ..Default::default()
        },
        engine_fire::FlameShape {
            radius: 0.38,
            height: 1.3,
            offset: [0.0; 3],
        },
        engine_fire::FlameLines(engine_fire::props::campfire_flame_lines(0x10D6E)),
        engine_fire::ContainedFire { perpetual: true },
    ));
}

/// `editor --headless --size 2560x1440 --shots <dir> --script lodge` (`lodge_before`): round
/// 57, the lodge, in the word shots' yard with a smithy, the Holm house's lean-to and Corwen's
/// bench set up in it (SHOT-ONLY positions) and the RPG's purse, faction and crafting log stood
/// in (SHOT-ONLY). The player joins the smiths' lodge at Garr Holm's anvil, sits its three
/// questions and misses one, and brings a Common hatchet to the two wardens, who fail it; a
/// second try (SHOT-ONLY: answered and shown through the story's API) passes a Fine one. A dirk
/// of their own make sold to Garr is blank work, fined; Corwen vouches (SHOT-ONLY: the RPG's
/// regard stood in; Bertil vouches through the API), and the fee and the oath make them free of
/// the lodge. A dirk bought of Tobb Lowe bends: pressed, he names Edric Holm; told, Garr will
/// not search his own house. The searchers go round (SHOT-ONLY: sent through the API, not on
/// their day), find the bundle under the sacking and burn it at the cross, the fire module's
/// fire lit by the story, Edric standing by. A Masterwork arming sword is the masterpiece the
/// lodge keeps. Before this round the same yard has none of it.
pub fn lodge_shots(dir: String, before: bool) -> ShotScript {
    let moments = if before {
        lodge_before_moments()
    } else {
        lodge_moments()
    };
    lodge_film(dir, before, moments)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script lodge_master`: the masterpiece
/// alone, the player made free of the lodge through the story's API (SHOT-ONLY, the film's
/// first hour skipped): a Masterwork arming sword shown at Garr Holm's anvil and judged.
pub fn lodge_master_shots(dir: String) -> ShotScript {
    lodge_film(dir, false, lodge_master_moments())
}

fn lodge_film(dir: String, before: bool, moments: Vec<LiveMoment>) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, true, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            lodge_props(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.5;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64 + 1, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        lodge_stand_in_rpg(world);
        lodge_light_forge(world);
        fence_put_player(world, LODGE_ANVIL + DVec3::new(-5.0, 0.6, 4.0), LODGE_ANVIL);
        let _ = call_api(world, "story.quests", json!({}));
        for (name, _, home, _, _) in WORD_FOLK {
            let _ = call_api(
                world,
                "story.rumour",
                json!({"act": "home", "who": name, "home": home}),
            );
        }
        for (name, _, home, _, _, _) in LODGE_FOLK {
            let _ = call_api(
                world,
                "story.rumour",
                json!({"act": "home", "who": name, "home": home}),
            );
        }
        let _ = call_api(world, "story.fair", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let p = |v: DVec3| json!([v.x, v.y, v.z]);
        let corwen = LODGE_BENCH + DVec3::new(0.3, 0.0, 0.9);
        let edric = LODGE_FOLK[1].4;
        for args in [
            json!({"act": "at", "hall": p(LODGE_ANVIL + DVec3::new(1.0, 0.0, 0.4)),
                   "cross": p(FAIR_CROSS), "shop": p(LODGE_ANVIL), "who": "Garr Holm"}),
            json!({"act": "at", "shop": p(corwen), "who": "Corwen"}),
            json!({"act": "at", "shop": p(edric), "who": "Edric Holm"}),
        ] {
            let _ = call_api(world, "story.guild", args);
        }
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: Some(if before { "conversation" } else { "lodge" }),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(
            LODGE_ANVIL + DVec3::new(-2.2, 2.3, 4.4),
            LODGE_ANVIL + DVec3::new(0.6, 0.9, -0.4),
        ),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6000 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The story's lodge (null before this round).
fn lodge_state(world: &mut World) -> Value {
    call_api(world, "story.guild", json!({})).unwrap_or_default()
}

/// The shared talk with `who` begun afresh (its topics as they stand now), the Story tab on
/// lodge.yarn (before this round, talk.yarn).
fn lodge_talk(world: &mut World, who: &str) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    if !lodge_put(world, who) {
        return false;
    }
    fence_talk(world, who, "dialogue/shared/talk.yarn");
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    if !case_before(world) {
        crate::story::open(world, "dialogue/shared/lodge.yarn");
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The player put before `who`, a step and a half off, facing them, on the side with room: the
/// yard's side first, else the nearest turn of it with nobody (and none of the yard's things)
/// within 1.3 m. (Put down against someone, the player's body shoves them: a blow, and the hue
/// and cry.)
fn lodge_put(world: &mut World, who: &str) -> bool {
    let Some(at) =
        named_entity(world, who).and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
    else {
        return false;
    };
    let me = engine_script::quest_world::player(world);
    let mut clear: Vec<DVec3> = world
        .query::<(Entity, &Transform, &engine_script::quest_world::Talk)>()
        .iter(world)
        .filter(|(e, _, _)| Some(*e) != me)
        .map(|(_, t, _)| t.translation)
        .filter(|p| (*p - at).length() > 0.2)
        .collect();
    clear.extend([
        LODGE_ANVIL,
        LODGE_ANVIL + DVec3::new(-1.0, 0.0, -0.9),
        LODGE_FORGE,
        LODGE_ANVIL + DVec3::new(2.4, 0.0, 0.9),
        LODGE_BENCH,
        LODGE_HOLM + DVec3::new(-1.0, 0.0, 0.0),
        FAIR_CROSS,
        FAIR_BEAM,
        FAIR_BREAD,
        FAIR_GATE + DVec3::new(0.0, 0.0, -1.2),
        FAIR_GATE + DVec3::new(0.0, 0.0, 1.2),
    ]);
    let yard = DVec3::new(2.0 - at.x, 0.0, 4.0 - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let base = yard.z.atan2(yard.x);
    let mut spot = at + yard * 1.4;
    for k in [0i32, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6] {
        let a = base + k as f64 * std::f64::consts::PI / 6.0;
        let p = at + DVec3::new(a.cos(), 0.0, a.sin()) * 1.4;
        let room = clear
            .iter()
            .map(|c| DVec3::new(c.x - p.x, 0.0, c.z - p.z).length())
            .fold(f64::MAX, f64::min);
        if room >= 1.3 {
            spot = p;
            break;
        }
    }
    fence_put_player(world, DVec3::new(spot.x, 0.6, spot.z), at);
    true
}

/// The player made `item` at the anvil (the RPG's `craft`, told as it tells it, its quality
/// in the RPG's log: SHOT-ONLY), standing at the anvil.
fn lodge_forge(world: &mut World, item: &str, quality: &str) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    if let Some(mut s) = world.get_resource_mut::<LodgeStandIn>() {
        s.0["crafted"] = json!({"item": item, "quality": quality, "craft": "smithing",
                                "wild": false, "count": 1});
    }
    let me = engine_script::quest_world::player(world);
    world.write_message(engine::world::StoryEvent {
        kind: "craft".into(),
        actor: me,
        target: None,
        item: format!("item.{item}"),
        place: "anvil".into(),
        amount: 1.0,
    });
    lodge_at_anvil(world)
}

/// The player waits by the anvil, the lodge's panel shown.
fn lodge_at_anvil(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(
        world,
        LODGE_ANVIL + DVec3::new(-1.3, 0.6, 0.8),
        LODGE_ANVIL + DVec3::new(0.3, 0.0, 0.0),
    );
    let panel = if case_before(world) {
        "conversation"
    } else {
        "lodge"
    };
    case_show(world, Some(panel))
}

/// The wardens have judged a piece and nothing more is said over heads.
fn lodge_judged(world: &mut World) -> bool {
    let g = lodge_state(world);
    g["exam"].is_null() && g["last_exam"]["state"] == "done" && g["saying"] != true
}

/// The searchers are done and nothing more is said over heads.
fn lodge_searched(world: &mut World) -> bool {
    let g = lodge_state(world);
    g["searches"]
        .as_array()
        .and_then(|s| s.last())
        .is_some_and(|s| s["state"] == "done")
        && g["saying"] != true
}

/// Whether a line starting `needle` is said over a head now, or `secs` have gone since the step.
fn lodge_said(world: &mut World, needle: &str, secs: f64) -> bool {
    purge_barked(world, needle) || case_since(world) > secs
}

/// The lodge's test tried again (SHOT-ONLY, as the talk does: asked again, the three answers
/// right), and a Fine hatchet made.
fn lodge_try_again(world: &mut World) -> bool {
    let _ = call_api(world, "story.guild", json!({"act": "ask_again"}));
    for _ in 0..3 {
        let _ = call_api(
            world,
            "story.guild",
            json!({"act": "answer", "right": true}),
        );
    }
    lodge_forge(world, "hatchet", "Fine")
}

/// The Fine hatchet shown to the wardens (SHOT-ONLY: through the story's API, as the talk
/// does), the lodge's fee for a second try paid.
fn lodge_show_test(world: &mut World) -> bool {
    let _ = call_api(world, "story.guild", json!({"act": "show", "kind": "test"}));
    lodge_at_anvil(world)
}

/// A dirk of the player's own make sold to Garr Holm (the RPG's `craft` and `sell`, told as it
/// tells them, SHOT-ONLY), the player before him.
fn lodge_sell_blank(world: &mut World) -> bool {
    lodge_forge(world, "dirk", "Common");
    let me = engine_script::quest_world::player(world);
    let garr = named_entity(world, "Garr Holm");
    world.write_message(engine::world::StoryEvent {
        kind: "sell".into(),
        actor: me,
        target: garr,
        item: "item.dirk".into(),
        place: String::new(),
        amount: 1.0,
    });
    lodge_put(world, "Garr Holm");
    let panel = if case_before(world) {
        "conversation"
    } else {
        "lodge"
    };
    case_show(world, Some(panel))
}

/// The smiths know the player (SHOT-ONLY: the RPG's regard, as working beside them would earn).
fn lodge_known(world: &mut World) -> bool {
    use engine::world::{Regard, RegardTier};
    let Some(me) = engine_script::quest_world::player(world) else {
        return true;
    };
    for name in ["Corwen", "Bertil Dunmore", "Garr Holm"] {
        if let Some(e) = named_entity(world, name) {
            world.entity_mut(e).insert(Regard {
                of: me,
                value: 30,
                tier: RegardTier::Known,
                fears: false,
            });
        }
    }
    true
}

/// Bertil Dunmore vouches too (SHOT-ONLY: through the story's API, as his talk does).
fn lodge_bertil_vouches(world: &mut World) -> bool {
    let _ = call_api(
        world,
        "story.guild",
        json!({"act": "vouch", "who": "Bertil Dunmore"}),
    );
    true
}

/// A dirk bought of Tobb Lowe at the farm gate (the RPG's `buy`, told as it tells it,
/// SHOT-ONLY), the player before him.
fn lodge_buy_dirk(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let me = engine_script::quest_world::player(world);
    let tobb = named_entity(world, "Tobb Lowe");
    world.write_message(engine::world::StoryEvent {
        kind: "buy".into(),
        actor: me,
        target: tobb,
        item: "item.dirk".into(),
        place: String::new(),
        amount: 1.0,
    });
    lodge_put(world, "Tobb Lowe");
    let panel = if case_before(world) {
        "conversation"
    } else {
        "lodge"
    };
    case_show(world, Some(panel))
}

/// The searchers set out now (SHOT-ONLY: through the story's API; by themselves they go on the
/// lodge's day, every seventh at ten), the faggots laid by the cross, the player by the smithy.
fn lodge_search(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    lodge_lay_faggots(world);
    let _ = call_api(world, "story.guild", json!({"act": "search"}));
    fence_put_player(world, LODGE_ANVIL + DVec3::new(-2.6, 0.6, 2.4), LODGE_ANVIL);
    case_show(world, Some("lodge"))
}

/// The wardens back at the smithy from the cross and kept there through the masterpiece
/// (SHOT-ONLY: the walk across the yard is skipped; sent home from the burning, they would
/// walk off out of the yard), Garr Holm at his anvil and Corwen by the hall's side of it.
fn lodge_wardens_back(world: &mut World) -> bool {
    for (who, at) in [
        ("Garr Holm", LODGE_ANVIL + DVec3::new(0.6, 0.0, 0.9)),
        ("Corwen", LODGE_ANVIL + DVec3::new(1.4, 0.0, 0.2)),
    ] {
        let Some(e) = named_entity(world, who) else {
            continue;
        };
        let face = LODGE_ANVIL - at;
        if let Some(mut t) = world.get_mut::<Transform>(e)
            && DVec3::new(t.translation.x - at.x, 0.0, t.translation.z - at.z).length() > 0.5
        {
            *t = Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32));
        }
    }
    true
}

/// The player follows the searchers to the cross (a few meters off, on the yard's side).
fn lodge_to_cross(world: &mut World) -> bool {
    fence_put_player(world, LODGE_FIRE + DVec3::new(2.2, 0.6, 1.6), LODGE_FIRE);
    true
}

/// The smithy from the open yard: the anvil, the forge under its hood behind it, the wardens by
/// the hall's side of the anvil (the player waiting off to the left).
fn lodge_smithy_view(_: &mut World) -> (DVec3, DVec3) {
    (
        LODGE_ANVIL + DVec3::new(-2.2, 2.3, 4.4),
        LODGE_ANVIL + DVec3::new(0.6, 0.9, -0.4),
    )
}

/// The Holm house's lean-to, the sacking by its wall and whoever stands before it.
fn lodge_holm_view(_: &mut World) -> (DVec3, DVec3) {
    (
        LODGE_HOLM + DVec3::new(4.4, 2.1, 3.0),
        LODGE_HOLM + DVec3::new(-0.2, 0.8, 0.0),
    )
}

/// The fire by the cross, the cross behind it, the smiths about it.
fn lodge_fire_view(_: &mut World) -> (DVec3, DVec3) {
    (
        LODGE_FIRE + DVec3::new(3.4, 2.0, 4.6),
        LODGE_FIRE + DVec3::new(-0.9, 0.8, -0.7),
    )
}

fn lodge_garr_view(world: &mut World) -> (DVec3, DVec3) {
    lodge_pair(world, "Garr Holm")
}

/// The player and both wardens together, from the open yard (the forge behind them), as far
/// back as their spread needs.
fn lodge_judge_view(world: &mut World) -> (DVec3, DVec3) {
    let mut at = vec![fence_player_at(world).with_y(0.0)];
    for who in ["Garr Holm", "Corwen"] {
        if let Some(p) =
            named_entity(world, who).and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        {
            at.push(p.with_y(0.0));
        }
    }
    let mid = at.iter().copied().sum::<DVec3>() / at.len() as f64;
    let spread = at.iter().map(|p| p.distance(mid)).fold(0.0, f64::max);
    let back = DVec3::new(-0.45, 0.0, 0.89).normalize();
    let far = (spread * 1.9 + 3.2).max(4.2);
    (
        mid + back * far + DVec3::Y * (1.6 + spread * 0.35),
        mid + DVec3::Y * 0.9,
    )
}

/// The player and whoever they talk to, side on, from the yard's west side (the gate's folk
/// behind them, not in front); with Tobb Lowe at the gate, from the smithy's side (Joss Arn
/// and the lane behind him).
fn lodge_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .unwrap_or_default();
    lodge_pair(world, &who)
}

fn lodge_pair(world: &mut World, who: &str) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = named_entity(world, who)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(LODGE_ANVIL);
    let away = if who == "Tobb Lowe" {
        DVec3::new(11.0, 0.0, 9.0)
    } else {
        DVec3::new(16.0, 0.0, 0.0)
    };
    let (from, at) = side_on(p, q, away);
    (from + DVec3::Y * 0.3, at)
}

fn lodge_moments() -> Vec<LiveMoment> {
    vec![
        // Joining, at Garr Holm's anvil.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && lodge_talk(w, "Garr Holm"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'd join the smiths' lodge", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_00_the_compact_takes_anyone",
            when: |w| case_heard(w, "The Makers' Compact takes anyone"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Then I'm an apprentice", None) || case_since(w) > 20.0,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_01_an_apprentice",
            when: |w| case_heard(w, "An apprentice of the lodge"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        // The three questions, one missed.
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'd sit the lodge's test", None) || case_since(w) > 20.0,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_02_what_colour",
            when: |w| case_heard(w, "What colour do you strike steel at?"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Straw going to orange", None) || case_since(w) > 20.0,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 1.5 && case_choose(w, "It rings when you strike it", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 1.5 && case_choose(w, "So a buyer knows", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_03_you_missed_one",
            when: |w| case_heard(w, "You missed 1"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        // A Common hatchet made and shown: the two wardens fail it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && lodge_forge(w, "hatchet", "Common"),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && lodge_talk(w, "Garr Holm"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I've made a hatchet", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                ((case_said(w, "We'll look at it together") && case_since(w) > 2.5)
                    || case_since(w) > 20.0)
                    && lodge_at_anvil(w)
            },
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_04_the_lodges_test",
            when: |w| lodge_said(w, "The lodge's test:", 60.0),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_05_drawn_too_soft",
            when: |w| lodge_said(w, "The file bites the edge", 70.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_06_not_this_time",
            when: |w| lodge_said(w, "Not this time", 90.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        // Tried again: a Fine hatchet passes.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && lodge_judged(w) && lodge_try_again(w),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && lodge_show_test(w),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_07_true_from_the_tang",
            when: |w| lodge_said(w, "True from the tang", 60.0),
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_08_a_journeyman",
            when: |w| lodge_said(w, "That'll do. You're a journeyman", 80.0),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        // A dirk of their own make sold to Garr: blank work, fined.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && lodge_judged(w) && lodge_sell_blank(w),
            camera: lodge_garr_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_09_no_mark_on_it",
            when: |w| {
                purge_barked(w, "No mark on it")
                    || purge_barked(w, "Blank work. I'll take it")
                    || case_since(w) > 20.0
            },
            camera: lodge_garr_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && lodge_talk(w, "Garr Holm"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the work I sold", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_10_blank_work",
            when: |w| case_heard(w, "Blank work, sold in the valley"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'll pay it", None) || case_since(w) > 20.0,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        // Vouched for, the fee paid and the oath sworn: free of the lodge.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && lodge_known(w) && lodge_talk(w, "Corwen"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Will you vouch for me", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_11_ill_vouch_for_you",
            when: |w| {
                (case_said(w, "I've seen your work") && case_since(w) > 2.0) || case_since(w) > 20.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && lodge_bertil_vouches(w) && lodge_talk(w, "Garr Holm"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "What does the freedom", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_12_the_fee_and_the_oath",
            when: |w| case_heard(w, "2 of the lodge to vouch for you"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I've my vouchers", None) || case_since(w) > 20.0,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_13_swear_it",
            when: |w| lodge_said(w, "Swear it, then", 20.0),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_14_free_of_the_lodge",
            when: |w| lodge_said(w, "Then you're free of the lodge", 30.0),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        // A dirk of Tobb Lowe's that bends: who made it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && lodge_buy_dirk(w),
            camera: fair_gate_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && lodge_talk(w, "Tobb Lowe"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "What you sold me bends", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_15_bends",
            when: |w| case_heard(w, "Bends? It's got Garr Holm's mark"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_choose(w, "The mark's struck over bog iron", Some(true))
                    || case_since(w) > 20.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_16_the_boys",
            when: |w| {
                (case_said(w, "... Not Garr's. The boy's.") && case_since(w) > 2.0)
                    || case_since(w) > 20.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && lodge_talk(w, "Garr Holm"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I know who's making false work", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_17_my_own",
            when: |w| {
                (case_said(w, "I'll not search my own house") && case_since(w) > 2.0)
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        // The searchers go round, and burn what they find at the cross.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && lodge_search(w),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_18_ill_stand_aside",
            when: |w| lodge_said(w, "This is my house. I'll stand aside", 90.0),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_19_lay_out_your_work",
            when: |w| {
                purge_barked(w, "The lodge's search. Lay out your work, Corwen")
                    || purge_barked(w, "Searchers. Show us your work, Corwen")
                    || case_since(w) > 160.0
            },
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_20_under_the_sacking",
            when: |w| lodge_said(w, "And under the sacking?", 230.0),
            camera: lodge_holm_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && lodge_to_cross(w),
            camera: lodge_fire_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_21_into_the_fire",
            when: |w| lodge_said(w, "By the lodge's ordinance", 300.0),
            camera: lodge_fire_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_22_my_own_money",
            when: |w| lodge_said(w, "... I only wanted my own money", 310.0),
            camera: lodge_fire_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_23_amerced",
            when: |w| lodge_said(w, "Edric Holm is amerced", 320.0),
            camera: lodge_fire_view,
            layout: story_layout,
        },
        // The masterpiece.
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 3.0
                    && lodge_searched(w)
                    && lodge_wardens_back(w)
                    && lodge_forge(w, "arming_sword", "Masterwork")
                    && lodge_talk(w, "Garr Holm")
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'd make my masterpiece", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 1.5 && case_choose(w, "Here it is", None)) || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                ((case_said(w, "Wait by the anvil") && case_since(w) > 2.0) || case_since(w) > 20.0)
                    && lodge_at_anvil(w)
            },
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_24_a_masterpiece",
            when: |w| lodge_wardens_back(w) && lodge_said(w, "A masterpiece, for the lodge", 60.0),
            camera: lodge_judge_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_25_not_a_hammer_mark",
            when: |w| lodge_wardens_back(w) && lodge_said(w, "Not a hammer mark", 70.0),
            camera: lodge_garr_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_26_the_lodge_accepts_it",
            when: |w| lodge_wardens_back(w) && lodge_said(w, "The lodge accepts it", 90.0),
            camera: lodge_judge_view,
            layout: story_layout,
        },
        // The lodge, all of it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && case_show(w, Some("lodge")),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_27_the_lodge",
            when: |w| case_since(w) > 3.0,
            camera: lodge_smithy_view,
            layout: story_layout,
        },
    ]
}

/// The player free of the lodge (SHOT-ONLY: set through the story's API, the film's joining,
/// test, vouching and oath skipped).
fn lodge_made_free(world: &mut World) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static MADE: AtomicBool = AtomicBool::new(false);
    if !MADE.swap(true, Ordering::Relaxed) {
        let _ = call_api(
            world,
            "story.guild",
            json!({"act": "rank", "rank": "member"}),
        );
    }
    true
}

/// Corwen at the far side of the yard once (the full film's wardens are at the cross then), so the
/// exam's gather waits for shot 24 to bring both wardens to the anvil.
fn lodge_corwen_off(world: &mut World) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SENT: AtomicBool = AtomicBool::new(false);
    if !SENT.swap(true, Ordering::Relaxed)
        && let Some(e) = named_entity(world, "Corwen")
        && let Some(mut t) = world.get_mut::<Transform>(e)
    {
        *t = Transform::from_translation(LODGE_ANVIL + DVec3::new(11.0, 0.0, 7.0));
    }
    true
}

fn lodge_master_moments() -> Vec<LiveMoment> {
    vec![
        // The masterpiece.
        LiveMoment {
            name: "",
            when: |w| {
                law_clock(w) > 3.0
                    && lodge_made_free(w)
                    && lodge_corwen_off(w)
                    && lodge_forge(w, "arming_sword", "Masterwork")
                    && lodge_talk(w, "Garr Holm")
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'd make my masterpiece", None))
                    || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 1.5 && case_choose(w, "Here it is", None)) || case_since(w) > 25.0
            },
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                ((case_said(w, "Wait by the anvil") && case_since(w) > 2.0) || case_since(w) > 20.0)
                    && lodge_at_anvil(w)
            },
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_24_a_masterpiece",
            when: |w| lodge_wardens_back(w) && lodge_said(w, "A masterpiece, for the lodge", 60.0),
            camera: lodge_judge_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_25_not_a_hammer_mark",
            when: |w| lodge_wardens_back(w) && lodge_said(w, "Not a hammer mark", 70.0),
            camera: lodge_garr_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57_26_the_lodge_accepts_it",
            when: |w| lodge_wardens_back(w) && lodge_said(w, "The lodge accepts it", 90.0),
            camera: lodge_judge_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && case_show(w, Some("lodge")),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
    ]
}

fn lodge_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && lodge_talk(w, "Garr Holm"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57b_00_the_smith",
            when: standing_greeted,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && lodge_buy_dirk(w),
            camera: fair_gate_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && lodge_talk(w, "Tobb Lowe"),
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57b_01_tobb",
            when: standing_greeted,
            camera: lodge_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && lodge_at_anvil(w),
            camera: lodge_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r57b_02_the_smithy",
            when: |w| case_since(w) > 4.0,
            camera: lodge_smithy_view,
            layout: story_layout,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tool's changes to the scene (an entity moved, one made under it and one at the root,
    /// one removed) are adopted into the scene and undone and redone as one step; what a
    /// script's `construct` built stays out of both.
    #[test]
    fn a_tools_changes_are_one_undo_step() {
        use crate::scene_ops::InScene;
        let mut app = App::new();
        app.update();
        let w = &mut app.world;
        let named = |w: &mut World, name: &str| {
            let mut q = w.query_filtered::<(Entity, &Name), With<InScene>>();
            q.iter(w).find(|(_, n)| n.as_str() == name).map(|(e, _)| e)
        };
        let a = w
            .spawn((
                InScene,
                SceneOrder::next(),
                Name::new("A"),
                Transform::default(),
            ))
            .id();
        let gone = w
            .spawn((
                InScene,
                SceneOrder::next(),
                Name::new("Gone"),
                Transform::from_xyz(0.0, 2.0, 0.0),
            ))
            .id();
        let before = scene_before(w);
        w.get_mut::<Transform>(a).unwrap().translation = DVec3::X;
        let kid = w
            .spawn((Name::new("Kid"), Transform::default(), ChildOf(a)))
            .id();
        w.entity_mut(gone).despawn();
        let root = w.spawn((Name::new("New"), Transform::default())).id();
        let part = w
            .spawn((
                Name::new("Part"),
                Transform::default(),
                ChildOf(a),
                engine_script::Constructed { by: a },
            ))
            .id();
        adopt_made(w, &before);
        assert!(w.get::<InScene>(kid).is_some() && w.get::<InScene>(root).is_some());
        assert!(
            w.get::<InScene>(part).is_none(),
            "built parts stay the script's"
        );
        let commands = scene_changes(w, &before);
        assert_eq!(commands.len(), 4, "{commands:?}");
        let mut history = crate::undo::History::default();
        history.record(w, Command::Group("Tool".into(), commands), 0.0);

        history.undo(w).unwrap();
        assert_eq!(w.get::<Transform>(a).unwrap().translation, DVec3::ZERO);
        assert!(w.get_entity(kid).is_err() && w.get_entity(root).is_err());
        let back = named(w, "Gone").expect("put back");
        assert_eq!(
            w.get::<Transform>(back).unwrap().translation,
            DVec3::new(0.0, 2.0, 0.0)
        );

        history.redo(w).unwrap();
        assert_eq!(w.get::<Transform>(a).unwrap().translation, DVec3::X);
        assert!(named(w, "Gone").is_none());
        assert!(named(w, "New").is_some());
        let kid = named(w, "Kid").expect("made again");
        assert_eq!(w.get::<ChildOf>(kid).map(|p| p.parent()), Some(a));
    }

    #[test]
    fn test_files_mark_their_groups_and_tests() {
        let text = "local x = 1\ndescribe(\"Lamp\", function()\n\tit(\"lights\", function(t)\n\
                    \tend)\n\tit.skip('later', function(t) end)\nend)\nit(\"alone\", function() end)\n";
        let lines = test_lines(text);
        let at: Vec<(u32, bool, u32)> = lines.iter().map(|t| (t.line, t.describe, t.end)).collect();
        assert_eq!(
            at,
            vec![(2, true, 6), (3, false, 3), (5, false, 5), (7, false, 7)]
        );
        let tests = TestsPanel {
            last: json!({"results": [
                {"file": "a.test.luau", "line": 3, "status": "passed", "secs": 0.1},
                {"file": "a.test.luau", "line": 5, "status": "failed", "failed_at": 4,
                 "message": "expected 1, got 2", "secs": 0.2},
            ]}),
            ..Default::default()
        };
        let status = |n: usize| line_status(&tests, "a.test.luau", &lines[n]);
        assert_eq!(
            status(0).as_deref(),
            Some("failed"),
            "a group shows its worst"
        );
        assert_eq!(status(1).as_deref(), Some("passed"));
        assert_eq!(status(3), None, "not run");
        assert_eq!(tests.counts("a.test.luau"), Some((1, 1)));
        let notes = test_notes(&tests, "a.test.luau");
        assert!(
            notes
                .iter()
                .any(|(l, t, _)| *l == 4 && t == "✖ expected 1, got 2"),
            "{notes:?}"
        );
        let listed: Vec<String> = functions(text).into_iter().map(|f| f.label).collect();
        assert_eq!(
            listed,
            [
                "describe Lamp",
                "  it lights",
                "  it.skip later",
                "it alone"
            ]
        );
    }

    fn vocab() -> Vocab {
        let mut world = World::new();
        let mut api = engine::core::registry::ApiRegistry::default();
        api.register(
            "fire.ignite",
            "Sets something alight.",
            r#"{"at": [0, 0, 0], "radius": 1.0}"#,
            |_: &mut World, _| Ok(Value::Null),
        );
        world.insert_resource(api);
        Vocab::new(&world)
    }

    #[test]
    fn completion_knows_the_engine() {
        let v = vocab();
        let text = "function S:update(dt)\n\ttask.w";
        let c = complete(text, text.chars().count(), &v, false).expect("a list");
        assert_eq!(c.items[0].label, "wait");
        assert!(c.items[0].doc.contains("Pauses"));
        let text = "\tfire.";
        let c = complete(text, text.chars().count(), &v, false).expect("a list");
        assert_eq!(c.items[0].label, "ignite");
        assert!(
            c.items[0].detail.contains("radius = 1.0"),
            "{}",
            c.items[0].detail
        );
        let text = "function Lamp:on_i";
        let c = complete(text, text.chars().count(), &v, false).expect("hooks");
        assert_eq!(c.items[0].insert, "on_interact(by)");
        let text = "\tself.entity:se";
        let c = complete(text, text.chars().count(), &v, false).expect("entity methods");
        assert!(
            c.items
                .iter()
                .any(|i| i.label == "set" && i.full == "Entity:set")
        );
        for text in ["-- task.w", "print(\"task.w", "local x = 1.", "x = 'ab"] {
            assert!(
                complete(text, text.chars().count(), &v, false).is_none(),
                "{text}"
            );
        }
        let text = "print(`{self.entity:se";
        assert!(complete(text, text.chars().count(), &v, false).is_some());
        let text = "self.entity:set(\"Poi";
        assert!(
            complete(text, text.chars().count(), &v, false).is_none(),
            "no components here"
        );
        let text = "local glow = 1\nlocal x = gl";
        let c = complete(text, text.chars().count(), &v, false).expect("locals");
        assert_eq!(c.items[0].label, "glow");
    }

    #[test]
    fn unknown_engine_functions_are_underlined() {
        let v = vocab();
        let found = lints(
            "fire.ignite { at = p }\nfire.ignit { at = p }\n-- fire.nope()\n",
            &v,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 1);
        assert_eq!(found[0].col, (0, 10));
        assert!(
            found[0].message.contains("fire.ignite"),
            "{}",
            found[0].message
        );
        assert!(lints("local fire = 1\nprint(math.floor(2))", &v).is_empty());
    }

    #[test]
    fn logpoints_show_what_a_line_computes() {
        let text = "local S = {}\nfunction S:update(dt)\n\tlocal glow = 0.5 * dt\n\n\tself.entity:set(\"PointLight\", { intensity_lm = 900 * glow })\nend";
        let lp = logpoint_for(text, 2);
        assert_eq!(lp.message, "glow = {glow}");
        assert_eq!(lp.at, 5, "the next line with code");
        let lp = logpoint_for(text, 4);
        assert_eq!(lp.message, "glow = {glow}");
        assert_eq!(lp.at, 5);
        let lp = logpoint_for("self.t += dt\nprint(1)", 0);
        assert_eq!(lp.message, "self.t = {self.t}");
    }

    #[test]
    fn hovering_a_name_asks_for_it_and_what_leads_to_it() {
        let text = "local glow = self.props.lumens * k2\nif x then end";
        let at = |needle: &str, k: usize| text.find(needle).unwrap() + k;
        assert_eq!(
            expression_at(text, at("lumens", 2)).as_deref(),
            Some("self.props.lumens")
        );
        assert_eq!(
            expression_at(text, at("props", 0)).as_deref(),
            Some("self.props")
        );
        assert_eq!(expression_at(text, at("glow", 1)).as_deref(), Some("glow"));
        assert_eq!(expression_at(text, at("k2", 1)).as_deref(), Some("k2"));
        assert_eq!(expression_at(text, at("local", 1)), None);
        assert_eq!(expression_at(text, at(" = ", 1)), None);
        assert_eq!(expression_at(text, at("then", 0)), None);
    }

    #[test]
    fn props_compare_by_value_and_store_whole_numbers_as_integers() {
        assert!(same(&json!(1800), &json!(1800.0)));
        assert!(same(&json!([1, 0.5, 0]), &json!([1.0, 0.5, 0.0])));
        assert!(same(
            &json!({"rate": 2, "depth": 0.5}),
            &json!({"depth": 0.5, "rate": 2.0})
        ));
        assert!(!same(&json!({"rate": 2}), &json!({"rate": 2, "depth": 1})));
        assert!(!same(&json!("calm"), &json!("storm")));
        assert_eq!(num(4.0), json!(4));
        assert!(num(4.0).is_i64());
        assert_eq!(num(0.25), json!(0.25));
    }

    #[test]
    fn load_errors_give_their_line_and_gist() {
        let e = "beacon.luau:23: Expected identifier when parsing expression, got ','\nstack";
        assert_eq!(error_line(e), Some(23));
        assert_eq!(
            message_gist(e),
            "Expected identifier when parsing expression, got ','"
        );
        assert_eq!(error_line("can't read x"), None);
        assert_eq!(message_gist("can't read x"), "can't read x");
        assert_eq!(error_line("crystal.graph:4: node 3 has no input"), Some(4));
    }

    #[test]
    fn tokens_color_luau() {
        let engine: HashSet<String> = ["vec3".to_string()].into();
        let text = "local v = vec3(1, 2) -- up\nprint(\"hi\") self.x = [[long]]";
        let toks = tokens(text, &engine);
        let kinds: Vec<(&str, Tok)> = toks.iter().map(|(a, b, k)| (&text[*a..*b], *k)).collect();
        assert!(kinds.contains(&("local", Tok::Keyword)));
        assert!(kinds.contains(&("vec3", Tok::Engine)));
        assert!(kinds.contains(&("1", Tok::Number)));
        assert!(kinds.contains(&("-- up", Tok::Comment)));
        assert!(kinds.contains(&("print", Tok::Call)));
        assert!(kinds.contains(&("\"hi\"", Tok::Str)));
        assert!(kinds.contains(&("self", Tok::SelfWord)));
        assert!(kinds.contains(&("[[long]]", Tok::Str)));
    }

    #[test]
    fn functions_list_hooks_and_helpers() {
        let text = "local function helper(a: number, b)\nend\nfunction Lamp:update(dt: number)\nend\nfunction wave.bob(t)\nend";
        let f = functions(text);
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].label, "local helper(a, b)");
        assert!(f[1].hook && f[1].line == 2);
        assert_eq!(f[2].label, "wave.bob(t)");
        assert_eq!(class_name("examples/new_script.luau"), "NewScript");
    }

    #[test]
    fn the_checker_is_asked_where_the_word_list_knows_nothing() {
        let v = vocab();
        let at = |text: &str| typed_member_at(text, text.chars().count(), &v);
        // `self.props.` and a local's members: only the checker knows them.
        assert_eq!(at("\tlocal q = self.props.lu"), Some(22));
        assert_eq!(at("\tp.pulse."), Some(9));
        assert!(at("\ttask.w").is_none(), "the word list has task");
        assert!(at("-- p.pulse.").is_none() && at("print(\"p.").is_none());
        assert!(
            at("function Lamp:on_i").is_none(),
            "hooks come from the word list"
        );
        assert_eq!(
            receiver_text("\tlocal q = self.props.lu", 22),
            "self.props."
        );
        // A call's parameters: inside its parentheses, not in a string or after it closed.
        let caret = |t: &str| t.chars().count();
        assert!(in_call(
            "quat.axis_angle(vec3.up, ",
            caret("quat.axis_angle(vec3.up, ")
        ));
        assert!(!in_call("f(a)", caret("f(a)")));
        assert!(!in_call("print(\"(", caret("print(\"(")));
        // The word under the pointer, and positions both ways.
        assert_eq!(word_cols("\tself.home + x", 0, 8), Some((6, 10)));
        assert_eq!(word_cols("x = 12", 0, 5), None);
        let text = "ab\ncdé\nf";
        assert_eq!(char_at(text, 1, 2), 5);
        assert_eq!(char_at(text, 1, 99), 6, "clamped to the line");
        assert_eq!(line_col(text, 7), (2, 0));
    }

    #[test]
    fn lines_and_chars() {
        let text = "ab\ncdé\nf";
        assert_eq!(line_start_char(text, 1), 3);
        assert_eq!(line_start_char(text, 2), 7);
        assert_eq!(line_of(text, 8), 2);
        assert_eq!(char_to_byte(text, 6), 7);
    }
}

// ------------------------------------------------------------------ round 58: the reeve's chase

/// The chase shots' wood (round 58), SHOT-ONLY positions on the editor's courtyard floor (its
/// walls, crates and lamp taken away, a forest floor laid over the stones, and oaks, beeches,
/// birches, hazel, fern and bluebells planted by the foliage module): where the player takes a
/// deer, the woodmote oak the court sits under, the old stand where the poacher waits at dusk,
/// and the Saddlers' back door at the wood's edge, where the meat hangs.
const CHASE_KILL: DVec3 = DVec3::new(12.0, 0.0, -12.0);
const CHASE_OAK: DVec3 = DVec3::new(-12.0, 0.0, 11.0);
const CHASE_OAK_TREE: DVec3 = DVec3::new(-14.6, 0.0, 13.6);
const CHASE_STAND: DVec3 = DVec3::new(13.0, 0.0, 13.0);
const CHASE_DOOR: DVec3 = DVec3::new(-14.0, 0.0, -12.0);
/// Where the player watches the stand from at dusk, among the trees (15 m off).
const CHASE_WATCH: DVec3 = DVec3::new(0.0, 0.0, 6.0);
/// Where the keeper starts the day: 13 m from the kill, in sight of it.
const CHASE_KEEPER: DVec3 = DVec3::new(15.5, 0.0, 0.5);
/// Who is in the wood by day: name, talk tag, colour, feet, what they face. Everyone but the
/// keeper stands more than 30 m from the kill (who is within 30 m of a kill saw it, and a
/// witness won't stand pledge).
const CHASE_FOLK: [(&str, &str, u32, DVec3, DVec3); 10] = [
    ("Edda Brand", "forester", 0x4f5b38, CHASE_KEEPER, CHASE_KILL),
    (
        "Aldous Penn",
        "reeve",
        0x6a4a6a,
        DVec3::new(-12.8, 0.0, 12.2),
        DVec3::new(-8.0, 0.0, 7.0),
    ),
    (
        "Ostrow",
        "farmer",
        0x8a7a4a,
        DVec3::new(-10.4, 0.0, 12.8),
        DVec3::new(-8.0, 0.0, 7.0),
    ),
    (
        "Joss Arn",
        "farmhand",
        0x7a6a3a,
        DVec3::new(-7.6, 0.0, 15.6),
        DVec3::new(-2.0, 0.0, 10.0),
    ),
    (
        "Wenna Kell",
        "villager",
        0xa05a5a,
        DVec3::new(-5.4, 0.0, 14.8),
        DVec3::new(-2.0, 0.0, 10.0),
    ),
    (
        "Tam Kell",
        "villager",
        0x5a6aa0,
        DVec3::new(-4.2, 0.0, 16.6),
        DVec3::new(-2.0, 0.0, 10.0),
    ),
    (
        "Fenwick Marsh",
        "villager",
        0x6a8a6a,
        DVec3::new(-8.8, 0.0, 17.6),
        DVec3::new(-2.0, 0.0, 10.0),
    ),
    (
        "Una Vell",
        "healer",
        0x9ab0c0,
        DVec3::new(-6.4, 0.0, 18.4),
        DVec3::new(-2.0, 0.0, 10.0),
    ),
    (
        "Orm Saddler",
        "gardener",
        0x8a8a5a,
        DVec3::new(-18.6, 0.0, 17.0),
        DVec3::new(0.0, 0.0, 0.0),
    ),
    (
        "Wat Saddler",
        "villager",
        0x5a4632,
        DVec3::new(-19.0, 0.0, 18.6),
        DVec3::new(0.0, 0.0, 0.0),
    ),
];

/// Trees in the wood's middle, at spots clear of the kill and the keeper's way to it, the
/// court, the stand, the door, the folk and the blood trail's line (species, where, size).
const CHASE_TREES: [(&str, DVec3, f32); 10] = [
    ("oak", DVec3::new(4.0, 0.0, -6.0), 0.85),
    ("beech", DVec3::new(8.0, 0.0, 3.0), 0.8),
    ("birch", DVec3::new(-6.0, 0.0, 4.0), 0.75),
    ("oak", DVec3::new(-3.0, 0.0, -9.0), 0.9),
    ("beech", DVec3::new(5.0, 0.0, 15.0), 0.85),
    ("alder", DVec3::new(18.5, 0.0, -6.0), 0.85),
    ("beech", DVec3::new(-15.0, 0.0, 6.5), 0.9),
    ("birch", DVec3::new(2.0, 0.0, -15.0), 0.8),
    ("oak", DVec3::new(-9.0, 0.0, -3.0), 0.8),
    ("beech", DVec3::new(11.0, 0.0, -1.5), 0.85),
];

/// Where folk are sent home at dusk, along the wood's west edge (more than 30 m from the
/// stand), and the Saddlers at their back door.
fn chase_dusk_spots() -> Vec<(&'static str, DVec3)> {
    vec![
        ("Edda Brand", DVec3::new(-19.0, 0.0, -6.0)),
        ("Aldous Penn", DVec3::new(-19.0, 0.0, -4.0)),
        ("Ostrow", DVec3::new(-19.0, 0.0, -2.0)),
        ("Joss Arn", DVec3::new(-19.0, 0.0, 0.0)),
        ("Wenna Kell", DVec3::new(-19.0, 0.0, 2.0)),
        ("Tam Kell", DVec3::new(-19.0, 0.0, 4.0)),
        ("Fenwick Marsh", DVec3::new(-19.0, 0.0, 6.0)),
        ("Una Vell", DVec3::new(-19.5, 0.0, 7.5)),
        ("Orm Saddler", DVec3::new(-12.4, 0.0, -10.6)),
        ("Wat Saddler", DVec3::new(-15.4, 0.0, -10.8)),
    ]
}

/// Where everyone stands the next morning: the village by the oak, the Saddlers with them (Wat
/// at home), the keeper by the player.
fn chase_morning_spots() -> Vec<(&'static str, DVec3)> {
    let mut v: Vec<(&'static str, DVec3)> = CHASE_FOLK
        .iter()
        .map(|(n, _, _, feet, _)| (*n, *feet))
        .collect();
    for (n, at) in v.iter_mut() {
        match *n {
            "Edda Brand" => *at = DVec3::new(2.5, 0.0, 3.0),
            "Orm Saddler" => *at = DVec3::new(-3.0, 0.0, 14.6),
            "Wat Saddler" => *at = DVec3::new(-15.4, 0.0, -10.8),
            _ => {}
        }
    }
    v
}

/// Folk put where they stand (SHOT-ONLY: their walks skipped), facing the wood's middle.
fn chase_put_folk(world: &mut World, spots: &[(&str, DVec3)]) {
    for (who, at) in spots {
        let Some(e) = named_entity(world, who) else {
            continue;
        };
        let face = DVec3::new(-at.x, 0.0, -at.z);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            *t = Transform::from_translation(*at)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32));
        }
    }
}

/// What the RPG was asked for the chase (SHOT-ONLY: the editor has no RPG): the remains the
/// keeper took (`rpg.take`), the blood trail laid (`rpg.lay_trail`, drawn here as drops on the
/// forest floor), the day (`rpg.date`) and a stay in the lockup (`rpg.jail`).
#[derive(Resource, Clone, Default)]
struct ChaseStandIn(Value);

/// A blood trail asked for, drawn on the next frame (the API has no `Editor`).
#[derive(Resource, Clone, Default)]
struct ChaseTrails(Vec<(DVec3, DVec3)>);

fn chase_stand_in_rpg(world: &mut World) {
    world.insert_resource(ChaseStandIn(
        json!({"taken": [], "trails": [], "jailed": []}),
    ));
    world.insert_resource(ChaseTrails::default());
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.take", "SHOT-ONLY stand-in", "{}", |w, args| {
        if let Some(p) = w.resource_mut::<ChaseStandIn>().0["taken"].as_array_mut() {
            p.push(args.clone());
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.jail", "SHOT-ONLY stand-in", "{}", |w, args| {
        if let Some(p) = w.resource_mut::<ChaseStandIn>().0["jailed"].as_array_mut() {
            p.push(args.clone());
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.date", "SHOT-ONLY stand-in", "{}", |_, _| {
        // The 14th of Bloom: the fence month comes a month later.
        Ok(json!({"month": 2, "day_of_month": 14, "weekday": 3}))
    });
    apis.register("rpg.lay_trail", "SHOT-ONLY stand-in", "{}", |w, args| {
        let xz = |k: &str| {
            let a = &args[k];
            DVec3::new(
                a[0].as_f64().unwrap_or(0.0),
                0.0,
                a[1].as_f64().unwrap_or(0.0),
            )
        };
        let (from, to) = (xz("from"), xz("to"));
        w.resource_mut::<ChaseTrails>().0.push((from, to));
        if let Some(p) = w.resource_mut::<ChaseStandIn>().0["trails"].as_array_mut() {
            p.push(args.clone());
        }
        Ok(json!({"ok": true}))
    });
}

/// Draws the blood trails asked for: the gralloch and a pool where the beast was opened, then
/// drops and smears every metre or so to where it was carried (a step to either side of the
/// line, the way a dripping carcass on someone's back leaves them).
fn chase_draw_trails(world: &mut World) -> bool {
    let trails = std::mem::take(&mut world.resource_mut::<ChaseTrails>().0);
    let blood = StandardMaterial::hex(0x4a0707).with_roughness(0.25);
    let dark = StandardMaterial::hex(0x3a1010).with_roughness(0.35);
    for (from, to) in trails {
        let disc = |w: &mut World, name: String, at: DVec3, r: f32, m: StandardMaterial| {
            w.spawn((
                Name::new(name),
                Transform::from_translation(at),
                MeshRenderer::new(
                    Shape::Cylinder {
                        radius: r,
                        height: 0.006,
                        segments: 0,
                    },
                    m,
                ),
            ));
        };
        disc(
            world,
            "Blood pool".into(),
            from + DVec3::new(0.3, 0.012, 0.2),
            0.5,
            blood,
        );
        world.spawn((
            Name::new("Gralloch"),
            Transform::from_translation(from + DVec3::new(0.5, 0.1, 0.35))
                .with_scale(Vec3::new(1.3, 0.55, 0.9)),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.2,
                    segments: 0,
                },
                StandardMaterial::hex(0x5a2a2e).with_roughness(0.3),
            ),
        ));
        let along = to - from;
        let len = along.length();
        let dir = along / len.max(0.01);
        let side = DVec3::new(-dir.z, 0.0, dir.x);
        let mut d = 1.4;
        let mut n = 0;
        while d < len - 0.8 {
            n += 1;
            let wob = ((n as f64) * 2.39).sin() * 0.28;
            let at = from + dir * d + side * wob + DVec3::Y * 0.012;
            let r = 0.05 + 0.04 * (((n as f64) * 1.7).cos().abs() as f32);
            disc(world, format!("Blood drop {n}"), at, r, blood);
            if n % 3 == 0 {
                world.spawn((
                    Name::new(format!("Blood smear {n}")),
                    Transform::from_translation(at + side * 0.12 + DVec3::Y * 0.002)
                        .with_rotation(Quat::from_rotation_y(f64::atan2(dir.x, dir.z) as f32)),
                    MeshRenderer::new(
                        Shape::Cuboid {
                            size: [0.07, 0.004, 0.32],
                        },
                        dark,
                    ),
                ));
            }
            d += 0.9 + 0.35 * ((n as f64) * 0.77).sin().abs();
        }
    }
    true
}

/// The wood: the courtyard's walls, crates, barrel, lamp and stones taken away (and the
/// innkeeper), a forest floor over the cobbles, the trees, hazel, fern and bluebells, the
/// woodmote oak and its log, the old stand, the Saddlers' back wall and lean-to with the meat
/// hanging under it, and the chase's folk.
fn chase_woods(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let gone = [
        "Back wall",
        "Side wall",
        "Crate stack",
        "Barrel",
        "Boulder",
        "Lamp post",
        "Lamp",
        "Marble ball",
        "Stone",
        "Innkeeper",
    ];
    let doomed: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| gone.contains(&n.as_str()))
        .map(|(e, _)| e)
        .collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    world.spawn((
        Name::new("Forest floor"),
        Transform::from_xyz(0.0, 0.004, 0.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [72.0, 72.0],
                subdivisions: 1,
            },
            StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world(),
        ),
    ));
    let plant = |w: &mut World, sp: &str, at: DVec3, size: f32| {
        let _ = engine_foliage::api::spawn_plant(w, sp, at, size, None);
    };
    // The woodmote oak, the oldest tree in the chase.
    plant(world, "oak", CHASE_OAK_TREE, 1.0);
    for (sp, at, size) in CHASE_TREES {
        plant(world, sp, at, size);
    }
    // The wood all round, thicker towards the edge (a ring 16 to 28 m out).
    let mut seed = 0x5eed_c4a5u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f64) / ((1u64 << 31) as f64)
    };
    let species = [
        "oak", "beech", "beech", "oak", "birch", "alder", "beech", "oak",
    ];
    for i in 0..34 {
        let a = i as f64 / 34.0 * std::f64::consts::TAU + rnd() * 0.15;
        let r = 16.5 + rnd() * 11.0;
        let at = DVec3::new(a.cos() * r, 0.0, a.sin() * r);
        plant(
            world,
            species[i % species.len()],
            at,
            0.75 + rnd() as f32 * 0.25,
        );
    }
    // Hazel, fern and bluebells under them, clear of where people stand and the trail's line.
    let keep_clear = |p: DVec3| {
        let spots = [
            CHASE_KILL,
            CHASE_OAK,
            CHASE_STAND,
            CHASE_DOOR,
            CHASE_WATCH,
            CHASE_KEEPER,
            DVec3::new(13.8, 0.0, -6.0),
            DVec3::new(-6.0, 0.0, 16.0),
            DVec3::new(2.5, 0.0, 3.0),
        ];
        // The woodmote's camera looks in from the open side: nothing tall on its line.
        let open = (CHASE_OAK - CHASE_OAK_TREE + DVec3::new(0.8, 0.0, 0.0)).normalize();
        let court_line = (1..=5).any(|k| {
            let c = CHASE_OAK + open * (k as f64 * 2.0);
            DVec3::new(p.x - c.x, 0.0, p.z - c.z).length() < 3.0
        });
        let near = court_line
            || spots
                .iter()
                .any(|s| DVec3::new(p.x - s.x, 0.0, p.z - s.z).length() < 3.2);
        let d = (CHASE_DOOR - CHASE_STAND).normalize();
        let n = DVec3::new(-d.z, 0.0, d.x);
        let off = (p - CHASE_STAND).dot(n).abs();
        let t = (p - CHASE_STAND).dot(d);
        let on_trail = off < 1.4 && t > -1.0 && t < (CHASE_DOOR - CHASE_STAND).length() + 1.0;
        near || on_trail
    };
    let mut put = 0;
    let mut tries = 0;
    while put < 46 && tries < 400 {
        tries += 1;
        let p = DVec3::new(rnd() * 34.0 - 17.0, 0.0, rnd() * 34.0 - 17.0);
        if keep_clear(p) {
            continue;
        }
        let sp = match put % 5 {
            0 => "hazel",
            1 | 3 => "fern",
            _ => "bluebell",
        };
        plant(world, sp, p, 0.6 + rnd() as f32 * 0.4);
        put += 1;
    }
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let up = |at: DVec3, x: f64, y: f64, z: f64| at + DVec3::new(x, y, z);
    // The woodmote's log, where the verderers sit, under the oak.
    film_block(
        world,
        editor,
        "Woodmote log",
        up(CHASE_OAK_TREE, 2.0, 0.22, -0.4),
        Vec3::new(2.8, 0.44, 0.48),
        0.5,
        preset(MaterialPreset::Bark),
    );
    // The old stand: two posts, a platform and a ladder.
    for (i, (x, z)) in [(-0.6, -0.6), (0.6, -0.6), (-0.6, 0.6), (0.6, 0.6)]
        .into_iter()
        .enumerate()
    {
        film_block(
            world,
            editor,
            &format!("Stand post {}", i + 1),
            up(CHASE_STAND, x + 1.4, 1.2, z + 1.2),
            Vec3::new(0.14, 2.4, 0.14),
            0.2,
            preset(MaterialPreset::Bark),
        );
    }
    film_block(
        world,
        editor,
        "Stand platform",
        up(CHASE_STAND, 1.4, 2.3, 1.2),
        Vec3::new(1.6, 0.12, 1.6),
        0.2,
        preset(MaterialPreset::WoodPlanks),
    );
    for k in 0..5 {
        film_block(
            world,
            editor,
            &format!("Stand rung {}", k + 1),
            up(CHASE_STAND, 0.55, 0.3 + k as f64 * 0.42, 0.45),
            Vec3::new(0.06, 0.06, 0.6),
            0.2,
            StandardMaterial::hex(0x6a5236),
        );
    }
    // The Saddlers' back wall, their door, the lean-to and the meat hanging under it.
    film_block(
        world,
        editor,
        "Saddlers' back wall",
        up(CHASE_DOOR, 0.0, 1.6, -1.4),
        Vec3::new(7.5, 3.2, 0.5),
        0.0,
        preset(MaterialPreset::Plaster),
    );
    film_block(
        world,
        editor,
        "Saddlers' back door",
        up(CHASE_DOOR, -1.2, 1.0, -1.12),
        Vec3::new(1.0, 2.0, 0.08),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    film_block(
        world,
        editor,
        "Saddlers' lean-to roof",
        up(CHASE_DOOR, 1.6, 2.45, -0.4),
        Vec3::new(3.0, 0.14, 2.2),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    for (i, x) in [0.25, 2.95].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Lean-to post {}", i + 1),
            up(CHASE_DOOR, x, 1.2, 0.55),
            Vec3::new(0.12, 2.4, 0.12),
            0.0,
            preset(MaterialPreset::Bark),
        );
    }
    film_block(
        world,
        editor,
        "Meat rack bar",
        up(CHASE_DOOR, 1.6, 2.05, -0.5),
        Vec3::new(2.4, 0.07, 0.07),
        0.0,
        StandardMaterial::hex(0x5a4430),
    );
    world.spawn((
        Name::new("Venison hanging"),
        Transform::from_translation(up(CHASE_DOOR, 1.3, 1.45, -0.5)),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.2,
                height: 0.75,
                segments: 0,
            },
            StandardMaterial::hex(0x6a2222).with_roughness(0.35),
        ),
    ));
    world.spawn((
        Name::new("Hide over the rack"),
        Transform::from_translation(up(CHASE_DOOR, 2.2, 1.7, -0.5)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.9, 0.7, 0.04],
            },
            StandardMaterial::hex(0x8a5a36),
        ),
    ));
    for (name, tag, hex, feet, toward) in CHASE_FOLK {
        let face = toward - feet;
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
}

/// What the player's neighbours think of them (SHOT-ONLY): Wenna Kell and Joss Arn know them
/// (they will stand pledge), Tam Kell doesn't.
fn chase_regard(world: &mut World) {
    use engine::world::{Regard, RegardTier};
    let Some(me) = engine_script::quest_world::player(world) else {
        return;
    };
    for (name, tier, value) in [
        ("Wenna Kell", RegardTier::Respected, 34),
        ("Joss Arn", RegardTier::Known, 12),
        ("Ostrow", RegardTier::Known, 10),
    ] {
        if let Some(e) = named_entity(world, name) {
            world.entity_mut(e).insert(Regard {
                of: me,
                value,
                tier,
                fears: false,
            });
        }
    }
}

/// The midsummer sky at `hour` (the chase's long evenings).
fn chase_sky(world: &mut World, hour: f64) {
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(
            world,
            json!({"hour": hour, "day_of_year": 172.0, "hours_per_second": 0.0}),
        );
    }
}

/// On to `due` on the game's clock (hours since its first day), the sky following.
fn chase_pass_until(world: &mut World, due: f64) -> bool {
    let left = due - purge_clock(world);
    if left > 0.01 {
        let _ = call_api(world, "story.rumour", json!({"act": "pass", "hours": left}));
    }
    let h = world
        .get_resource::<engine::world::GameClock>()
        .map_or(10.0, |c| c.hour());
    chase_sky(world, h);
    true
}

/// The next `hour` o'clock on the game's clock, hours since its first day.
fn chase_next(world: &World, hour: f64) -> f64 {
    let now = purge_clock(world);
    let day = (now / 24.0).floor() * 24.0;
    let t = day + hour;
    if t > now + 0.01 { t } else { t + 24.0 }
}

/// `editor --headless --size 2560x1440 --shots <dir> --script chase`: round 58, the reeve's
/// chase, in a wood planted on the editor's courtyard. A deer downed in front of the keeper:
/// taken with the bloody hand, pledges asked, the woodmote under its oak. The keeper's trouble:
/// a poacher at the old stand at dusk, the blood trail to the Saddlers' back door, venison
/// bought there, the keeper told; the gralloch found on the round, the four townships' inquest
/// on it (one sends nobody), the poacher named and amerced at the woodmote; the reeve's leave.
/// `chase_before`: the same wood before this round, where nothing comes of it.
pub fn chase_shots(dir: String, before: bool) -> ShotScript {
    let moments = if before {
        chase_before_moments()
    } else {
        chase_moments()
    };
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            chase_woods(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 7.25;
        chase_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            ..engine::world::GameClock::at(4, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        chase_stand_in_rpg(world);
        chase_regard(world);
        fence_put_player(world, CHASE_KILL + DVec3::new(-1.4, 0.6, 1.0), CHASE_KILL);
        let _ = call_api(world, "story.quests", json!({}));
        for (name, home) in [
            ("Wenna Kell", "tavern"),
            ("Tam Kell", "tavern"),
            ("Joss Arn", "farm"),
            ("Ostrow", "farm"),
            ("Orm Saddler", "westend.saddler"),
            ("Wat Saddler", "westend.saddler"),
        ] {
            let _ = call_api(
                world,
                "story.rumour",
                json!({"act": "home", "who": name, "home": home}),
            );
        }
        let p = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "at", "ring": p(DVec3::ZERO), "radius": 30.0, "court": p(CHASE_OAK)}),
            json!({"act": "at", "id": "reeves_chase.stand", "spot": p(CHASE_STAND)}),
            json!({"act": "at", "id": "westend.saddler", "spot": p(CHASE_DOOR)}),
            json!({"act": "quiet", "quiet": true}),
        ] {
            let _ = call_api(world, "story.chase", args);
        }
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: Some(if before { "conversation" } else { "chase" }),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(
            CHASE_KILL + DVec3::new(-5.5, 2.4, -3.5),
            CHASE_KEEPER + DVec3::new(0.0, 1.0, 0.0),
        ),
        Step::Wait(30),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7000 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            if w.get_resource::<ChaseTrails>()
                .is_some_and(|t| !t.0.is_empty())
            {
                chase_draw_trails(w);
            }
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The story's chase (null before this round).
fn chase_state(world: &mut World) -> Value {
    call_api(world, "story.chase", json!({})).unwrap_or_default()
}

/// Where someone in the wood stands (their feet).
fn chase_at(world: &mut World, who: &str) -> Option<DVec3> {
    if who == "player" {
        return Some(fence_player_at(world).with_y(0.0));
    }
    named_entity(world, who)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation.with_y(0.0)))
}

/// The player's deer: one of NPC AI's deer, spawned at the kill and killed by the player's
/// arrow (it drops and lies), and the chase told of it as the RPG's `poached` tells it
/// (SHOT-ONLY: the editor has no RPG to send it).
fn chase_take_deer(world: &mut World) -> bool {
    let me = engine_script::quest_world::player(world).map(|e| e.to_bits());
    let deer = call_api(
        world,
        "npc.spawn_animal",
        json!({"species": "deer", "position": [CHASE_KILL.x, 0.0, CHASE_KILL.z],
               "male": false, "name": "Hind", "range": 0.5}),
    )
    .ok()
    .and_then(|v| v["id"].as_u64());
    if let Some(id) = deer {
        let _ = call_api(
            world,
            "npc.kill",
            json!({"id": id, "cause": "pierce", "killer": me}),
        );
    }
    if !case_before(world) {
        let _ = call_api(
            world,
            "story.chase",
            json!({"act": "kill", "beast": "deer",
                   "at": [CHASE_KILL.x, 0.0, CHASE_KILL.z]}),
        );
    }
    case_mark(world)
}

/// The keeper's talk with the player begun by the story (taken with the manner), or long
/// enough waited.
fn chase_keeper_talks(world: &mut World) -> bool {
    let talking = call_api(world, "story.state", json!({}))
        .ok()
        .is_some_and(|s| s["current"]["owner"] == "Edda Brand");
    if talking || case_since(world) > 40.0 {
        // The keeper's last steps up to the player skipped (SHOT-ONLY): face to face.
        let me = chase_at(world, "player").unwrap_or(CHASE_KILL);
        if let Some(k) = chase_at(world, "Edda Brand") {
            let toward = DVec3::new(k.x - me.x, 0.0, k.z - me.z)
                .try_normalize()
                .unwrap_or(DVec3::X);
            let spot = me + toward * 1.6;
            if let Some(e) = named_entity(world, "Edda Brand") {
                let d = me - spot;
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    *t = Transform::from_translation(DVec3::new(spot.x, 0.0, spot.z))
                        .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32));
                }
            }
        }
        if !case_before(world) {
            crate::story::open(world, "dialogue/shared/chase.yarn");
        }
        world.resource_mut::<CaseShot>().panel = None;
        return case_mark(world);
    }
    false
}

/// The shared talk with `who` begun afresh, the player put before them (the Story tab on
/// chase.yarn; before this round, talk.yarn).
fn chase_talk(world: &mut World, who: &str) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let Some(at) = chase_at(world, who) else {
        return false;
    };
    let me = chase_at(world, "player").unwrap_or(DVec3::ZERO);
    let toward = DVec3::new(me.x - at.x, 0.0, me.z - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let spot = at + toward * 1.4;
    fence_put_player(world, DVec3::new(spot.x, 0.6, spot.z), at);
    fence_talk(world, who, "dialogue/shared/talk.yarn");
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    if !case_before(world) {
        crate::story::open(world, "dialogue/shared/chase.yarn");
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Those the woodmote calls already under the oak (SHOT-ONLY: their walks across the wood
/// skipped), in an arc on its open side, the lord nearest the trunk.
fn chase_to_court(world: &mut World, who: &[&str]) {
    let open = (CHASE_OAK - CHASE_OAK_TREE).normalize();
    let side = DVec3::new(-open.z, 0.0, open.x);
    let spots: Vec<(&str, DVec3)> = who
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let k = i as f64 - (who.len() as f64 - 1.0) * 0.5;
            (*w, CHASE_OAK + side * (k * 1.5) - open * (0.4 * k.abs()))
        })
        .collect();
    chase_put_folk(world, &spots);
    for (w, at) in spots {
        if let Some(e) = named_entity(world, w) {
            let face = CHASE_OAK + open * 3.0 - at;
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.rotation = Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32);
            }
        }
    }
}

/// The woodmote sits now (SHOT-ONLY: its noon brought forward), the player before the oak.
fn chase_court(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    chase_to_court(world, &["Ostrow", "Aldous Penn", "Edda Brand"]);
    let _ = call_api(world, "story.chase", json!({"act": "court"}));
    let open = (CHASE_OAK - CHASE_OAK_TREE).normalize();
    fence_put_player(world, CHASE_OAK + open * 3.0 + DVec3::Y * 0.6, CHASE_OAK);
    case_show(world, Some("chase"))
}

/// Wat Saddler's woodmote: the court, Wat, the kin who stands pledge, the player as witness.
fn chase_wat_court(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    chase_to_court(
        world,
        &[
            "Ostrow",
            "Aldous Penn",
            "Edda Brand",
            "Wat Saddler",
            "Orm Saddler",
        ],
    );
    let _ = call_api(world, "story.chase", json!({"act": "court"}));
    let open = (CHASE_OAK - CHASE_OAK_TREE).normalize();
    let side = DVec3::new(-open.z, 0.0, open.x);
    fence_put_player(
        world,
        CHASE_OAK + open * 3.2 + side * 1.6 + DVec3::Y * 0.6,
        CHASE_OAK,
    );
    case_show(world, Some("chase"))
}

/// The inquest sits now (SHOT-ONLY: its nine o'clock brought forward), the player by the
/// stand.
fn chase_inquest(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let _ = call_api(world, "story.chase", json!({"act": "inquest"}));
    fence_put_player(
        world,
        CHASE_STAND + DVec3::new(-3.2, 0.6, -1.6),
        CHASE_STAND,
    );
    case_show(world, Some("chase"))
}

/// Dusk: the clock on to 18:55, Wat Saddler sets out for the stand (the chase's own hour, the
/// day's turn of it: `story.chase {act: poach}`), the player among the trees 14 m off.
fn chase_dusk(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let due = chase_next(world, 18.9);
    chase_pass_until(world, due);
    chase_put_folk(world, &chase_dusk_spots());
    fence_put_player(world, CHASE_WATCH + DVec3::Y * 0.6, CHASE_STAND);
    if !case_before(world) {
        let _ = call_api(
            world,
            "story.chase",
            json!({"act": "poach", "who": "Wat Saddler"}),
        );
    } else if let Some(e) = named_entity(world, "Wat Saddler") {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "task": "go_to", "name": "to the stand",
                   "at": [CHASE_STAND.x, 0.0, CHASE_STAND.z - 0.8]}),
        );
    }
    world.resource_mut::<CaseShot>().panel = Some("chase");
    case_mark(world)
}

/// Wat Saddler at the stand, and the clock on to the poacher's hour (19:30).
fn chase_at_stand(world: &mut World) -> bool {
    let there = chase_at(world, "Wat Saddler")
        .is_some_and(|p| DVec3::new(p.x - CHASE_STAND.x, 0.0, p.z - CHASE_STAND.z).length() < 4.0);
    if !there && case_since(world) < 45.0 {
        return false;
    }
    let due = chase_next(world, 19.5);
    chase_pass_until(world, due);
    case_mark(world)
}

/// The player follows the blood to the Saddlers' door (SHOT-ONLY: the walk skipped), a step
/// short of it.
fn chase_follow(world: &mut World) -> bool {
    fence_put_player(world, CHASE_DOOR + DVec3::new(0.4, 0.6, 2.4), CHASE_DOOR);
    case_mark(world)
}

/// The next morning at seven, the player before the keeper.
fn chase_morning(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let due = chase_next(world, 7.0);
    chase_pass_until(world, due);
    chase_put_folk(world, &chase_morning_spots());
    case_mark(world)
}

/// Whether the keeper has found the poacher's kill (the chase's word for it).
fn chase_found(world: &mut World) -> bool {
    let st = chase_state(world);
    st["kills"].as_array().is_some_and(|ks| {
        ks.iter()
            .any(|k| k["who"] == "Wat Saddler" && k["state"] != "fresh" && k["state"] != "seeking")
    }) || case_since(world) > 60.0
}

fn chase_said(world: &mut World, needle: &str, secs: f64) -> bool {
    purge_barked(world, needle) || case_since(world) > secs
}

// The cameras.

/// The player and the deer close, the keeper coming through the trees behind them.
fn chase_kill_view(world: &mut World) -> (DVec3, DVec3) {
    let p = chase_at(world, "player").unwrap_or(CHASE_KILL);
    let k = chase_at(world, "Edda Brand").unwrap_or(CHASE_KEEPER);
    let dir = DVec3::new(p.x - k.x, 0.0, p.z - k.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let side = DVec3::new(-dir.z, 0.0, dir.x);
    let mid = (p + CHASE_KILL) * 0.5;
    (
        mid + dir * 4.2 + side * 2.2 + DVec3::Y * 1.9,
        (mid * 0.65 + k * 0.35) + DVec3::Y * 0.8,
    )
}

/// The player and whoever they talk to, side on, the wood's middle behind them.
fn chase_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .unwrap_or_else(|| "Edda Brand".into());
    chase_pair(world, &who)
}

fn chase_pair(world: &mut World, who: &str) -> (DVec3, DVec3) {
    let p = chase_at(world, "player").unwrap_or(DVec3::ZERO);
    let q = chase_at(world, who).unwrap_or(DVec3::ZERO);
    let (from, at) = side_on(p, q, DVec3::new(30.0, 0.0, 30.0));
    // Further back the further apart they stand, so both are in the frame.
    let gap = DVec3::new(q.x - p.x, 0.0, q.z - p.z).length();
    let back = DVec3::new(from.x - at.x, 0.0, from.z - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let extra = (gap * 0.9 - 3.4).max(0.0);
    (from + back * extra + DVec3::Y * (0.3 + extra * 0.25), at)
}

/// Everyone named, from `back` of their middle, as far off as their spread needs.
fn chase_group(world: &mut World, who: &[&str], back: DVec3) -> (DVec3, DVec3) {
    let at: Vec<DVec3> = who.iter().filter_map(|w| chase_at(world, w)).collect();
    if at.is_empty() {
        return (DVec3::new(0.0, 3.0, 10.0), DVec3::ZERO);
    }
    let mid = at.iter().copied().sum::<DVec3>() / at.len() as f64;
    let spread = at.iter().map(|p| p.distance(mid)).fold(0.0, f64::max);
    let far = (spread * 1.8 + 3.4).max(4.6);
    (
        mid + back.normalize() * far + DVec3::Y * (1.6 + spread * 0.3),
        mid + DVec3::Y * 0.9,
    )
}

/// The woodmote under the oak, from the open side (the trunk behind them).
fn chase_court_view(world: &mut World) -> (DVec3, DVec3) {
    let back = CHASE_OAK - CHASE_OAK_TREE + DVec3::new(0.8, 0.0, 0.0);
    chase_group(
        world,
        &["player", "Aldous Penn", "Ostrow", "Edda Brand"],
        back,
    )
}

/// Wat Saddler before the woodmote: the court, Wat and the witness.
fn chase_wat_court_view(world: &mut World) -> (DVec3, DVec3) {
    let back = CHASE_OAK - CHASE_OAK_TREE + DVec3::new(0.8, 0.0, 0.0);
    chase_group(
        world,
        &["player", "Aldous Penn", "Wat Saddler", "Edda Brand"],
        back,
    )
}

/// From behind the player among the trees at dusk, to the stand and whoever waits at it.
fn chase_stand_view(world: &mut World) -> (DVec3, DVec3) {
    let p = chase_at(world, "player").unwrap_or(CHASE_WATCH);
    let dir = DVec3::new(CHASE_STAND.x - p.x, 0.0, CHASE_STAND.z - p.z).normalize();
    let side = DVec3::new(-dir.z, 0.0, dir.x);
    (
        p - dir * 2.6 + side * 0.9 + DVec3::Y * 1.75,
        CHASE_STAND + DVec3::new(0.0, 1.1, 0.0),
    )
}

/// Low over the blood trail, along it to the wood's edge.
fn chase_trail_view(_: &mut World) -> (DVec3, DVec3) {
    let d = (CHASE_DOOR - CHASE_STAND).normalize();
    let side = DVec3::new(-d.z, 0.0, d.x);
    let start = CHASE_STAND + d * 9.0;
    (
        start - d * 2.5 + side * 1.1 + DVec3::Y * 1.2,
        start + d * 6.0 + DVec3::Y * 0.1,
    )
}

/// The Saddlers' back door, the meat under the lean-to, the player at the trail's end.
fn chase_door_view(world: &mut World) -> (DVec3, DVec3) {
    let p = chase_at(world, "player").unwrap_or(CHASE_DOOR);
    (
        CHASE_DOOR + DVec3::new(4.6, 2.2, 5.0),
        (p + CHASE_DOOR) * 0.5 + DVec3::new(0.6, 1.1, -0.4),
    )
}

/// The keeper at the gralloch by the stand.
fn chase_found_view(world: &mut World) -> (DVec3, DVec3) {
    let k = chase_at(world, "Edda Brand").unwrap_or(CHASE_STAND);
    let g = CHASE_STAND + DVec3::new(0.5, 0.0, 0.35);
    let (from, _) = side_on(k, g, DVec3::new(20.0, 0.0, 20.0));
    (from + DVec3::Y * 0.2, (k + g) * 0.5 + DVec3::Y * 0.6)
}

/// The inquest round the gralloch: the keeper, the reeve and the townships' men.
fn chase_inquest_view(world: &mut World) -> (DVec3, DVec3) {
    chase_group(
        world,
        &[
            "player",
            "Edda Brand",
            "Aldous Penn",
            "Ostrow",
            "Joss Arn",
            "Wenna Kell",
            "Tam Kell",
            "Fenwick Marsh",
            "Orm Saddler",
        ],
        DVec3::new(-0.8, 0.0, -1.0),
    )
}

/// The whole wood from above its middle, the court's oak to the stand.
fn chase_wide_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(17.0, 10.5, -19.0), DVec3::new(-3.0, 0.5, 5.0))
}

fn chase_moments() -> Vec<LiveMoment> {
    vec![
        // A deer downed in the chase, the keeper in sight.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && chase_take_deer(w),
            camera: chase_kill_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_00_hold_there",
            when: |w| {
                (purge_barked(w, "Hold there") || chase_said(w, "You! Stand", 12.0))
                    && case_since(w) > 1.5
            },
            camera: chase_kill_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: chase_keeper_talks,
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_01_blood_to_the_wrists",
            when: |w| {
                (case_said(w, "Blood to the wrists") && case_since(w) > 1.0) || case_since(w) > 12.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_02_find_two_pledges",
            when: |w| (case_said(w, "Find 2") && case_since(w) > 1.0) || case_since(w) > 16.0,
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 1.0 && case_choose(w, "I'll find my pledges", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        // Pledges: the verderer can't, the tavern can.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && chase_talk(w, "Ostrow"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Will you stand pledge", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_03_the_verderer_cant",
            when: |w| (case_said(w, "I'm verderer") && case_since(w) > 1.0) || case_since(w) > 12.0,
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && chase_talk(w, "Wenna Kell"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Will you stand pledge", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_04_ill_stand_for_you",
            when: |w| {
                (case_said(w, "I'll stand for you") && case_since(w) > 1.0) || case_since(w) > 12.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && chase_talk(w, "Joss Arn"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Will you stand pledge", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        // The woodmote under the oak.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && chase_court(w),
            camera: chase_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_05_the_woodmote_sits",
            when: |w| chase_said(w, "The woodmote of the reeve's chase sits", 60.0),
            camera: chase_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_06_attached",
            when: |w| chase_said(w, "Attached:", 70.0),
            camera: chase_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_07_life_or_limb",
            when: |w| chase_said(w, "No one loses life or limb", 80.0),
            camera: chase_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_08_paid",
            when: |w| {
                chase_said(w, "Paid. The woodmote rises", 90.0) && case_show(w, Some("chase"))
            },
            camera: chase_court_view,
            layout: story_layout,
        },
        // The keeper's trouble.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && chase_talk(w, "Edda Brand"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Any trouble in the chase", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_09_trouble_at_dusk",
            when: |w| {
                (case_said(w, "There's an old stand") && case_since(w) > 1.0)
                    || case_since(w) > 14.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        // Dusk at the old stand.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && chase_dusk(w),
            camera: chase_stand_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: chase_at_stand,
            camera: chase_stand_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_10_quiet_you_beauty",
            when: |w| chase_said(w, "...quiet now", 14.0) && case_since(w) > 1.0,
            camera: chase_stand_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_11_the_blood_trail",
            when: |w| case_since(w) > 6.0,
            camera: chase_trail_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && chase_follow(w),
            camera: chase_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_12_the_blood_stops_here",
            when: |w| chase_said(w, "The blood stops at this door", 12.0) && case_since(w) > 1.0,
            camera: chase_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && chase_talk(w, "Wat Saddler"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "You said something about venison", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_13_round_the_back",
            when: |w| {
                (case_said(w, "Round the back") && case_since(w) > 1.0) || case_since(w) > 12.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 1.0 && case_choose(w, "I'll take some", None))
                    || case_since(w) > 20.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        // The next morning: the keeper told, the round, the inquest.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && chase_morning(w),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && chase_talk(w, "Edda Brand"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "It's Wat Saddler", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_14_the_keeper_told",
            when: |w| {
                (case_said(w, "At the stand, at dusk") && case_since(w) > 1.0)
                    || case_since(w) > 12.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 2.0 && {
                    let _ = call_api(w, "story.stop", json!({}));
                    case_mark(w)
                }
            },
            camera: chase_found_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: chase_found,
            camera: chase_found_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_15_shot_and_gutted",
            when: |w| chase_said(w, "Here's a deer", 14.0) && case_since(w) > 0.5,
            camera: chase_found_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 4.0 && chase_inquest(w),
            camera: chase_inquest_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_16_the_inquest",
            when: |w| chase_said(w, "There was a deer of the reeve's found", 70.0),
            camera: chase_inquest_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_17_sent_nobody",
            when: |w| chase_said(w, "Halfbell sent nobody", 90.0),
            camera: chase_inquest_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_18_attached_for_the_woodmote",
            when: |w| chase_said(w, "Then it's Wat Saddler attached", 100.0),
            camera: chase_inquest_view,
            layout: story_layout,
        },
        // Wat Saddler before the woodmote.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 8.0 && chase_wat_court(w),
            camera: chase_wat_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_19_wat_before_the_woodmote",
            when: |w| chase_said(w, "Attached: Wat Saddler", 80.0),
            camera: chase_wat_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_20_amerced",
            when: |w| chase_said(w, "No one loses life or limb", 90.0),
            camera: chase_wat_court_view,
            layout: story_layout,
        },
        // The reeve's leave.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 6.0 && chase_talk(w, "Aldous Penn"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "May I hunt in your chase", None))
                    || case_since(w) > 25.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_21_tell_my_keeper_first",
            when: |w| {
                (case_said(w, "Tell my keeper first") && case_since(w) > 1.0)
                    || case_since(w) > 14.0
            },
            camera: chase_talk_view,
            layout: story_layout,
        },
        // The chase, all of it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && case_show(w, Some("chase")),
            camera: chase_wide_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58_22_the_chase",
            when: |w| case_since(w) > 4.0,
            camera: chase_wide_view,
            layout: story_layout,
        },
    ]
}

fn chase_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && chase_take_deer(w),
            camera: chase_kill_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58b_00_nothing_comes_of_it",
            when: |w| case_since(w) > 12.0,
            camera: chase_kill_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && chase_talk(w, "Edda Brand"),
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58b_01_the_keeper_has_nothing_to_say",
            when: |w| standing_greeted(w) && case_since(w) > 2.0,
            camera: chase_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && chase_dusk(w),
            camera: chase_stand_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r58b_02_dusk_at_the_stand",
            when: |w| {
                chase_at(w, "Wat Saddler").is_some_and(|p| {
                    DVec3::new(p.x - CHASE_STAND.x, 0.0, p.z - CHASE_STAND.z).length() < 4.0
                }) || case_since(w) > 40.0
            },
            camera: chase_stand_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------------- round 59: strangers

/// The strangers shots' people and spots in the law shots' market yard (SHOT-ONLY positions):
/// Corran Pike, Halfbell's watch and keeper of its lockup, before the cell at first light (the
/// yard's lockup stands in for Halfbell's); the farm gate stands in for Halfbell's tiled
/// gateway; Imke Dunmore, Halfbell's caravan master, by it; the reeve's court at the market
/// cross.
const STRANGER_CORRAN: DVec3 = DVec3::new(-3.7, 0.0, -2.4);
const STRANGER_IMKE: DVec3 = DVec3::new(11.0, 0.0, 3.4);
/// The player on the cell's cot.
const STRANGER_IN_CELL: DVec3 = DVec3::new(-5.3, 0.6, -4.2);
/// At the cross: the reeve, the host and the player.
const STRANGER_REEVE: DVec3 = DVec3::new(3.6, 0.0, 0.4);
const STRANGER_HOST: DVec3 = DVec3::new(5.8, 0.0, 0.9);
const STRANGER_BEFORE_COURT: DVec3 = DVec3::new(4.7, 0.6, 2.6);

/// Corran Pike and Imke Dunmore put in the yard (talkers, stand-in bodies).
fn stranger_folk(world: &mut World, editor: &mut Editor) {
    for (name, tag, hex, feet, face) in [
        (
            "Corran Pike",
            "watch",
            0x4a5a6a_u32,
            STRANGER_CORRAN,
            LAW_CELL,
        ),
        (
            "Imke Dunmore",
            "caravan_master",
            0xa07a3a_u32,
            STRANGER_IMKE,
            FAIR_GATE,
        ),
    ] {
        let d = DVec3::new(face.x - feet.x, 0.0, face.z - feet.z);
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
}

/// `editor --headless --size 2560x1440 --shots <dir> --script stranger`: round 59, strangers,
/// in the law shots' market yard. The pattern tiler's arrival: taken for a vagrant and locked
/// in the lockup for the night, at first light its keeper wants to know who answers for them;
/// talked into the work (the check forced to pass, SHOT-ONLY: the editor has no RPG skills) the
/// tiler mends the gate, and the keeper answers for them. At noon the reeve receives them at
/// the cross with the keeper standing by. That night the watch asks who goes there, and the
/// host's name is the answer. The next morning the letter from home (opened through the
/// story's API as the RPG's letter_opened does) goes back south with the caravan. Seen
/// stealing twice (through the API, as the RPG's witnesses would), the keeper turns them out.
/// The talk at first light is started outright: in the game the quest Taken for a Vagrant's
/// morning stage starts it (its cell is Halfbell's, not this yard's). `stranger_before`: the
/// same steps with the story as it was before this round.
pub fn stranger_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            stranger_folk(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 6.3;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64 + 1, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        let _ = call_api(world, "story.quests", json!({}));
        let _ = call_api(world, "story.fair", json!({"act": "quiet"}));
        // A night in the cell: its door shut and locked on them.
        let _ = call_api(
            world,
            "game.door",
            json!({"name": LAW_DOOR, "open": false, "locked": true}),
        );
        fence_put_player(world, STRANGER_IN_CELL, STRANGER_CORRAN);
        let c = FAIR_CROSS;
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "court": [c.x, c.y, c.z]}),
            json!({"act": "arrive", "origin": "pattern_tiler"}),
        ] {
            let _ = call_api(world, "story.stranger", args);
        }
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: Some(if before { "conversation" } else { "stranger" }),
            ..Default::default()
        });
    };
    let moments = if before {
        stranger_before_moments()
    } else {
        stranger_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(-2.2, 3.4, 3.4), DVec3::new(-4.4, 0.8, -2.4)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..4200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Someone put where they stand, facing `toward` (SHOT-ONLY: their walk skipped).
fn stranger_put(world: &mut World, who: &str, at: DVec3, toward: DVec3) {
    let Some(e) = named_entity(world, who) else {
        return;
    };
    let d = DVec3::new(toward.x - at.x, 0.0, toward.z - at.z);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        *t = Transform::from_translation(DVec3::new(at.x, 0.0, at.z))
            .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32));
    }
}

/// A clock jump (or a story act) given a few frames to land before a talk starts.
static STRANGER_SETTLE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn stranger_settle(_: &mut World) {
    STRANGER_SETTLE.store(6, std::sync::atomic::Ordering::SeqCst);
}

/// Counts a frame down; true once the frames set by [`stranger_settle`] have passed.
fn stranger_settled(_: &mut World) -> bool {
    let left = STRANGER_SETTLE.load(std::sync::atomic::Ordering::SeqCst);
    if left > 0 {
        STRANGER_SETTLE.store(left - 1, std::sync::atomic::Ordering::SeqCst);
        return false;
    }
    true
}

/// First light: the keeper before the cell, and their word (started outright, SHOT-ONLY; the
/// quest's morning stage starts it in the game). Before this round: the keeper only stands
/// there.
fn stranger_dawn(world: &mut World) -> bool {
    stranger_put(world, "Corran Pike", STRANGER_CORRAN, LAW_CELL);
    fence_put_player(world, STRANGER_IN_CELL, STRANGER_CORRAN);
    if !case_before(world) {
        let _ = call_api(world, "story.stop", json!({}));
        let _ = call_api(
            world,
            "story.start",
            json!({"path": "dialogue/shared/stranger.yarn", "node": "VagrantMorning",
                   "owner": "Corran Pike"}),
        );
        crate::story::open(world, "dialogue/shared/stranger.yarn");
    }
    // The talk in the side panel (the stranger panel comes at noon).
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The cell's front from the yard: the keeper outside and aside of the barred door, the
/// player within, behind the bars.
fn stranger_cell_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(-1.9, 2.5, 1.4), DVec3::new(-4.7, 1.0, -3.3))
}

/// An hour of work on the gate, then the keeper comes to look (SHOT-ONLY: their walk skipped)
/// and the player tells them, on stranger.yarn's topic.
fn stranger_gate(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass(world, 1.25);
        stranger_settle(world);
    }
    // The clock's jump lands a frame on: the keeper's topics are picked when the talk starts,
    // so start it once the hour of work is behind them.
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(
        world,
        "Corran Pike",
        FAIR_GATE + DVec3::new(-2.6, 0.0, 2.4),
        FAIR_GATE,
    );
    if !standing_talk(world, "Corran Pike") {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, "dialogue/shared/stranger.yarn");
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Noon by the clock and the player at the cross, the reeve and the keeper there (SHOT-ONLY:
/// the keeper's walk to the court, sent an hour before, skipped).
fn stranger_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 12.02);
    }
    stranger_hold_court(world);
    let panel = if case_before(world) {
        "conversation"
    } else {
        "stranger"
    };
    case_show(world, Some(panel))
}

/// The reeve and the host held at the cross with the player before them (SHOT-ONLY).
fn stranger_hold_court(world: &mut World) {
    fence_put_player(world, STRANGER_BEFORE_COURT, FAIR_CROSS);
    stranger_put(world, "Aldous Penn", STRANGER_REEVE, STRANGER_BEFORE_COURT);
    stranger_put(world, "Corran Pike", STRANGER_HOST, STRANGER_BEFORE_COURT);
}

/// The cross from the yard's open side, low enough to have the reeve, the host and the player
/// before them in the frame, the cross behind.
fn stranger_court_view(_: &mut World) -> (DVec3, DVec3) {
    (
        FAIR_CROSS + DVec3::new(1.4, 2.0, 8.6),
        FAIR_CROSS + DVec3::new(0.4, 0.7, 2.6),
    )
}

/// Half past ten at night, the player crossing the yard to the watch's post, and the watch's
/// question (started outright, SHOT-ONLY: in the game NPC AI's watchman asks by itself).
fn stranger_night(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 22.5);
    }
    fence_put_player(world, LAW_NIGHT_STOP, LAW_POST);
    let _ = call_api(world, "story.stop", json!({}));
    let _ = call_api(
        world,
        "story.start",
        json!({"path": "dialogue/shared/law.yarn", "node": "WhoGoesThere",
               "owner": "Watchman Aldo"}),
    );
    crate::story::open(world, "dialogue/shared/law.yarn");
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The next morning: the letter from home opened (SHOT-ONLY: through the story's API, as the
/// RPG's letter_opened does), and the player to the caravan master.
fn stranger_letter(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 8.5);
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "letter", "from": "Tessara"}),
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(world, "Imke Dunmore", STRANGER_IMKE, FAIR_GATE);
    if !standing_talk(world, "Imke Dunmore") {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, "dialogue/shared/stranger.yarn");
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Seen stealing twice while the keeper answers for them (SHOT-ONLY: through the story's API,
/// as the RPG's witnesses would tell it), then the player near the keeper, who says so.
fn stranger_shamed(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        for _ in 0..2 {
            let _ = call_api(
                world,
                "story.stranger",
                json!({"act": "fault", "crime": "theft"}),
            );
        }
        purge_pass(world, 0.5);
    }
    stranger_put(
        world,
        "Corran Pike",
        STRANGER_CORRAN,
        STRANGER_CORRAN + DVec3::new(2.0, 0.0, 2.0),
    );
    fence_put_player(
        world,
        STRANGER_CORRAN + DVec3::new(1.4, 0.6, 1.6),
        STRANGER_CORRAN,
    );
    case_show(world, Some("stranger"))
}

/// The player and the keeper side on, away from the cell.
fn stranger_corran_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = named_entity(world, "Corran Pike")
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(STRANGER_CORRAN);
    let (from, at) = side_on(p, q, LAW_CELL);
    (from + DVec3::Y * 0.3, at)
}

/// The talk's line starting `needle` said a moment ago (or waited `secs`).
fn stranger_said(world: &mut World, needle: &str, secs: f64) -> bool {
    (case_said(world, needle) && case_since(world) > 1.0) || case_since(world) > secs
}

/// The strangers shots' moments (round 59).
fn stranger_moments() -> Vec<LiveMoment> {
    vec![
        // First light in the cell.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && stranger_dawn(w),
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_00_on_your_feet",
            when: |w| {
                (case_said(w, "On your feet") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Nobody yet", None) || case_since(w) > 25.0,
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_01_no_master_no_letter",
            when: |w| {
                (case_said(w, "No master, no letter") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I tile walls", Some(true)) || case_since(w) > 25.0,
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_02_youve_a_good_eye",
            when: |w| stranger_said(w, "You've a good eye", 14.0),
            camera: stranger_cell_view,
            layout: story_layout,
        },
        // The gate mended, an hour on.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && stranger_gate(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Your gate's mended", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_03_the_pattern_runs_true",
            when: |w| stranger_said(w, "Let's see. Straight", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        // The noon court at the cross.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && stranger_noon(w),
            camera: stranger_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_04_whos_this",
            when: |w| {
                stranger_hold_court(w);
                purge_barked(w, "Who's this, then") || case_since(w) > 20.0
            },
            camera: stranger_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_05_i_answer_for_them",
            when: |w| {
                stranger_hold_court(w);
                purge_barked(w, "A stranger come to us") || case_since(w) > 12.0
            },
            camera: stranger_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_06_of_the_valley",
            when: |w| {
                stranger_hold_court(w);
                purge_barked(w, "Then you're of the Valley") || case_since(w) > 12.0
            },
            camera: stranger_court_view,
            layout: story_layout,
        },
        // Night: the watch.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && stranger_night(w),
            camera: law_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_07_who_goes_there",
            when: |w| {
                (case_said(w, "Who goes there") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: law_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Corran Pike answers", None) || case_since(w) > 25.0,
            camera: law_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_08_corran_pikes_guest",
            when: |w| stranger_said(w, "Corran Pike's guest", 14.0),
            camera: law_guard_view,
            layout: story_layout,
        },
        // The next morning: the letter home, south with the caravan.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && stranger_letter(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Can you carry a letter", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_09_a_letter_to_tessara",
            when: |w| {
                (case_said(w, "Tessara? The caravan") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Here. Two chits", None) || case_since(w) > 25.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_10_tomorrows_wagons",
            when: |w| stranger_said(w, "It goes south", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        // Shamed twice: turned out.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && stranger_shamed(w),
            camera: stranger_corran_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59_11_you_shamed_my_house",
            when: |w| purge_barked(w, "I answered for you") || case_since(w) > 20.0,
            camera: stranger_corran_view,
            layout: story_layout,
        },
    ]
}

/// Before this round: the same first light, noon and night, the story as it was (nobody comes
/// to the cell, the court sits for nobody, the watch knows no host).
fn stranger_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && stranger_dawn(w),
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59b_00_first_light_nobody_asks",
            when: |w| case_since(w) > 6.0,
            camera: stranger_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: stranger_noon,
            camera: stranger_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59b_01_noon_at_the_cross",
            when: |w| {
                stranger_hold_court(w);
                case_since(w) > 8.0
            },
            camera: stranger_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && stranger_night(w),
            camera: law_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r59b_02_who_goes_there",
            when: |w| {
                (case_said(w, "Who goes there") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: law_guard_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------- round 60: the toll book

/// The toll book shots' SHOT-ONLY spots in the law shots' market yard: the Coldwater men off
/// the evening boat by the gate (standing in for the Valley's jetty), Mother Agnet by the
/// market cross (standing in for the shrine on the green), Lark Marsh by the lockup's back wall
/// at night (standing in for the reeve's back door), and where those wait out of sight till
/// their moment.
const WARRANT_COLDWATER: DVec3 = DVec3::new(12.8, 0.0, 6.2);
const WARRANT_AGNET: DVec3 = DVec3::new(2.6, 0.0, -2.8);
const WARRANT_LARK: DVec3 = DVec3::new(-1.2, 0.0, -4.4);
const WARRANT_AWAY: DVec3 = DVec3::new(40.0, 0.0, 40.0);
/// Where the player watches the jetty's askers from.
const WARRANT_WATCH: DVec3 = DVec3::new(8.6, 0.6, 9.0);

/// Mother Agnet, Lark Marsh and two of Hask Coldwater's men put in the yard, out of sight till
/// their moment (talkers, stand-in bodies).
fn warrant_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in [
        ("Mother Agnet", "shrine_keeper", 0xd8d0b8_u32),
        ("Lark Marsh", "field_hand", 0x5a6a3a_u32),
        ("Coldwater man 1", "smuggler", 0x2a3a4a_u32),
        ("Coldwater man 2", "smuggler", 0x34444f_u32),
    ]
    .into_iter()
    .enumerate()
    {
        let feet = WARRANT_AWAY + DVec3::new(i as f64 * 2.0, 0.0, 0.0);
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
}

/// The player's pack as the RPG's sheet shows it (SHOT-ONLY: the editor has no RPG): the
/// colony's nest-metal and a chip of hushstone; `rpg.take` takes from it, `rpg.give` counts.
#[derive(Resource, Clone, Default)]
struct WarrantStandIn(Value);

fn warrant_stand_in_rpg(world: &mut World) {
    world.insert_resource(WarrantStandIn(json!({
        "stacks": [
            {"item": "nest_metal", "count": 1, "value_chits": 25},
            {"item": "hushstone_chip", "count": 1, "value_chits": 10}
        ],
        "given": 0
    })));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.describe", "SHOT-ONLY stand-in", "{}", |w, _| {
        let stacks = w.resource::<WarrantStandIn>().0["stacks"].clone();
        Ok(json!({"belongings": {"stacks": stacks}}))
    });
    apis.register("rpg.take", "SHOT-ONLY stand-in", "{}", |w, args| {
        let item = args["item"].clone();
        if let Some(s) = w.resource_mut::<WarrantStandIn>().0["stacks"].as_array_mut() {
            s.retain(|x| x["item"] != item);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<WarrantStandIn>();
        if args["item"] == "chit" {
            let n = s.0["given"].as_u64().unwrap_or(0) + args["count"].as_u64().unwrap_or(1);
            s.0["given"] = json!(n);
        }
        Ok(json!({"ok": true}))
    });
}

/// `editor --headless --size 2560x1440 --shots <dir> --script warrant`: round 60, the toll
/// book, in the law shots' market yard on market day. The colony keeper's hand, a stranger,
/// asks the steward to write the colony's nest-metal in the market's toll book and is refused:
/// nobody warrants it. Merrit Penn, who knows them (SHOT-ONLY: the RPG's regard set, as
/// trading with them would earn), warrants their goods, and the steward writes the sale with
/// its voucher. Tobb Lowe at the gate buys a chip of hushstone at a third, no questions. Then
/// the lapsed porter's beat on the same player (SHOT-ONLY: the quest's linen written and its
/// stage set through the story's API): the steward reads the robbed linen back along the book
/// to Cobb Marsh and holds them for the court, and the toll book panel. At dusk two of Hask
/// Coldwater's men ask after a runner off the boat (through the story's API, as the raft
/// runner's quest does at the jetty), and someone who doesn't know the player tells them. The
/// next morning Mother Agnet gives the wayfarer's dole; that night Lark Marsh, out of the
/// reeve's back door, offers the lamplighter five chits to have seen nothing (its quest's stage
/// set through the story's API). `warrant_before`: the same yard and steps with the story as it
/// was before this round.
pub fn warrant_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            warrant_folk(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.2;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64 + 1, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        warrant_stand_in_rpg(world);
        let _ = call_api(world, "story.quests", json!({}));
        let _ = call_api(world, "story.fair", json!({"act": "quiet"}));
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "arrive", "origin": "colony_keepers_hand"}),
        ] {
            let _ = call_api(world, "story.stranger", args);
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        fence_put_player(
            world,
            FAIR_STEWARD + DVec3::new(1.2, 0.6, 1.8),
            FAIR_STEWARD,
        );
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        warrant_before_moments()
    } else {
        warrant_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(7.4, 3.0, 6.2), DVec3::new(3.4, 0.8, 0.2)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..4800 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The shared talk with `who` (the player before them), the Story tab on `file` once this
/// round's (before it, the shared talk only).
fn warrant_talk(world: &mut World, who: &str, file: &str) -> bool {
    if !standing_talk(world, who) {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, file);
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The steward at the cross (put back by it, SHOT-ONLY), and the player's talk with them.
fn warrant_steward(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(
        world,
        "Aldous Penn",
        FAIR_STEWARD,
        FAIR_CROSS + DVec3::new(0.0, 0.0, 4.0),
    );
    warrant_talk(world, "Aldous Penn", "dialogue/shared/toll.yarn")
}

/// The toll book panel, the talk over, the steward's table in view.
fn warrant_book(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "warrant"
    };
    case_show(world, Some(panel))
}

/// The steward and the player at the cross, from the yard.
fn warrant_table_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let (from, at) = side_on(p, FAIR_STEWARD, FAIR_PILLORY);
    (from + DVec3::new(0.0, 0.6, 0.0), at)
}

/// Merrit Penn knows the player (SHOT-ONLY: the RPG's regard, as trading with them would earn),
/// and the player's talk with them.
fn warrant_merrit(world: &mut World) -> bool {
    use engine::world::{Regard, RegardTier};
    let _ = call_api(world, "story.stop", json!({}));
    if let (Some(me), Some(e)) = (
        engine_script::quest_world::player(world),
        named_entity(world, "Merrit Penn"),
    ) {
        world.entity_mut(e).insert(Regard {
            of: me,
            value: 30,
            tier: RegardTier::Known,
            fears: false,
        });
    }
    warrant_talk(world, "Merrit Penn", "dialogue/shared/toll.yarn")
}

/// Tobb Lowe at the gate, and the player's talk with them.
fn warrant_fence(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    warrant_talk(world, "Tobb Lowe", "dialogue/shared/toll.yarn")
}

/// The lapsed porter's linen in the book (SHOT-ONLY: written through the story's API, as the
/// quest's stage does), the quest at the book (its stage set through the story's API), and the
/// player's talk with the steward once the stage has landed.
fn warrant_linen(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        let _ = call_api(
            world,
            "story.warrant",
            json!({"act": "enter", "item": "cloth", "words": "a bolt of linen",
                   "seller": "Cobb Marsh", "buyer": "Merrit Penn", "voucher": "Tobb Lowe",
                   "stolen_from": "Imke Dunmore", "price": 6, "hours_ago": 1}),
        );
        let _ = call_api(
            world,
            "story.quests",
            json!({"id": "the_last_wagon", "stage": "the_book"}),
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    warrant_steward(world)
}

/// Dusk: the Coldwater men at the gate (SHOT-ONLY: put there, off the evening boat), and their
/// asking after the player (through the story's API, as the raft runner's quest does).
fn warrant_dusk(world: &mut World) -> bool {
    // Once: the clock jumps a frame later, and a second pass read before it would land at 4:00.
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        // Dusk as the raft runner's quest has it (from half past six), while there is light.
        purge_pass_to(world, 18.6);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(
        world,
        "Coldwater man 1",
        WARRANT_COLDWATER,
        DVec3::new(11.6, 0.0, 4.4),
    );
    stranger_put(
        world,
        "Coldwater man 2",
        WARRANT_COLDWATER + DVec3::new(0.9, 0.0, 0.7),
        DVec3::new(11.6, 0.0, 4.4),
    );
    stranger_put(
        world,
        "Orm Saddler",
        DVec3::new(11.6, 0.0, 4.4),
        WARRANT_COLDWATER,
    );
    fence_put_player(world, WARRANT_WATCH, WARRANT_COLDWATER);
    if !ASKED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let at = WARRANT_COLDWATER;
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "ask_after", "askers": ["Coldwater man 1", "Coldwater man 2"],
                   "at": [at.x, at.y, at.z]}),
        );
    }
    case_show(world, None)
}

/// The askers and who answers them, from the yard.
fn warrant_jetty_view(_: &mut World) -> (DVec3, DVec3) {
    (
        WARRANT_COLDWATER + DVec3::new(-5.0, 2.4, 3.6),
        WARRANT_COLDWATER + DVec3::new(-0.6, 1.0, -0.8),
    )
}

/// The next morning: Mother Agnet by the cross (SHOT-ONLY: standing in for the shrine), and the
/// player's talk with them once the clock has landed.
fn warrant_dole(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 8.2);
        for who in ["Coldwater man 1", "Coldwater man 2"] {
            stranger_put(world, who, WARRANT_AWAY, WARRANT_AWAY + DVec3::X);
        }
        // Last night's words are over by morning: the bark bubbles go.
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(
        world,
        "Mother Agnet",
        WARRANT_AGNET,
        FAIR_CROSS + DVec3::new(0.0, 0.0, 4.0),
    );
    warrant_talk(world, "Mother Agnet", "dialogue/shared/stranger.yarn")
}

/// Night: the lamplighter's second round (the quest's stage set through the story's API,
/// SHOT-ONLY), Lark Marsh by the lockup's back wall, and the player's word with them.
fn warrant_lark(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 21.6);
        let _ = call_api(
            world,
            "story.quests",
            json!({"id": "paid_not_to_see", "stage": "seen"}),
        );
        // The stage sends Lark to the Valley's reeve's house: held here instead (SHOT-ONLY).
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "dismiss", "who": "Lark Marsh"}),
        );
        stranger_put(world, "Mother Agnet", WARRANT_AWAY, WARRANT_AWAY + DVec3::X);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(
        world,
        "Lark Marsh",
        WARRANT_LARK,
        WARRANT_LARK + DVec3::new(2.0, 0.0, 3.0),
    );
    warrant_talk(world, "Lark Marsh", "dialogue/shared/stranger.yarn")
}

/// The toll book shots' moments (round 60).
fn warrant_moments() -> Vec<LiveMoment> {
    vec![
        // The nest-metal at the steward's table: refused.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && warrant_steward(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I've the nest-metal", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_00_who_warrants_it",
            when: |w| stranger_said(w, "And who warrants it", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_01_not_a_strangers_goods",
            when: |w| stranger_said(w, "I'll not write a stranger's goods", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && warrant_book(w),
            camera: warrant_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_02_the_book_refuses",
            when: |w| case_since(w) > 2.0,
            camera: warrant_table_view,
            layout: story_layout,
        },
        // Merrit Penn warrants the player's goods.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && warrant_merrit(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "The steward won't write my goods", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_03_i_know_you_well_enough",
            when: |w| stranger_said(w, "I know you well enough", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        // Back to the steward: written, with its voucher.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && warrant_steward(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I've the nest-metal", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_04_merrit_penn_warrants_it",
            when: |w| stranger_said(w, "Merrit Penn warrants it", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_05_who_warranted_it",
            when: |w| stranger_said(w, "Buyer, seller, what", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        // The fence at the gate.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && warrant_fence(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Would you buy", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_06_no_questions",
            when: |w| {
                (case_said(w, "Would I.") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Done.", None) || case_since(w) > 25.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_07_unless_they_ask_nicely",
            when: |w| stranger_said(w, "Unless they ask", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        // The last wagon's linen read back along the book.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && warrant_linen(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Merrit Penn bought a bolt", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_08_whose_sale_was_it",
            when: |w| {
                (case_said(w, "Robbed goods sold") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Hold them for the court", None) || case_since(w) > 25.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_09_to_the_lockup",
            when: |w| stranger_said(w, "Cobb Marsh goes to the lockup", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && warrant_book(w),
            camera: warrant_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_10_the_book_read_back",
            when: |w| case_since(w) > 2.0,
            camera: warrant_table_view,
            layout: story_layout,
        },
        // Dusk: asked after.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && warrant_dusk(w),
            camera: warrant_jetty_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_11_seen_a_runner",
            when: |w| {
                purge_barked(w, "We're looking for a runner")
                    || purge_barked(w, "A runner came in")
                    || case_since(w) > 12.0
            },
            camera: warrant_jetty_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_12_the_one_off_the_boat",
            when: |w| purge_barked(w, "The one off the boat") || case_since(w) > 12.0,
            camera: warrant_jetty_view,
            layout: story_layout,
        },
        // The next morning: the wayfarer's dole.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && warrant_dole(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Is it true the shrine", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_13_the_wayfarers_dole",
            when: |w| stranger_said(w, "Bread and a horn of ale", 14.0),
            camera: standing_view,
            layout: story_layout,
        },
        // Night: paid not to see.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && warrant_lark(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "You came out of the reeve's", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60_14_five_chits_says",
            when: |w| {
                (case_said(w, "You saw a lamplighter") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: standing_view,
            layout: story_layout,
        },
    ]
}

/// Before this round: the same steward, fence, dusk and shrine keeper, the story as it was (no
/// book, nothing to sell through it, nobody asks after anyone, no dole).
fn warrant_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && warrant_steward(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60b_00_at_the_stewards_table",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && warrant_fence(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60b_01_tobb_lowe_at_the_gate",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && warrant_dusk(w),
            camera: warrant_jetty_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60b_02_dusk_nobody_asks",
            when: |w| case_since(w) > 8.0,
            camera: warrant_jetty_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && warrant_dole(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r60b_03_mother_agnet",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: standing_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------------- Round 61: fish days

/// The fish shots' water and spots on the editor's courtyard, cleared and grassed (SHOT-ONLY):
/// the lake (the reeve's water) to the west with its jetty, the river running north to south on
/// the east, a kiddle of stakes across it, and the inn's fish table between the two.
const FISH_LAKE: DVec3 = DVec3::new(-9.0, 0.0, -7.0);
/// The lake's bank, a flattened ring: its middle line, its half width, and how high it stands.
const FISH_BANK_R: f64 = 8.0;
const FISH_BANK_W: f64 = 3.0;
const FISH_BANK_H: f64 = 0.6;
/// Half the square left open in the meadow round the lake.
const FISH_HOLE: f64 = 7.0;
/// The river's middle line (along z) and half the meadow's gap for it.
const FISH_RIVER_X: f64 = 11.0;
const FISH_RIVER_GAP: f64 = 3.0;
const FISH_WATER_Y: f64 = -0.12;
const FISH_KIDDLE: DVec3 = DVec3::new(11.0, 0.0, 4.0);
/// Where the pot-fishers stand below the kiddle (the river bank place).
const FISH_POT: DVec3 = DVec3::new(9.0, 0.0, 12.0);
const FISH_JETTY_END: DVec3 = DVec3::new(-5.7, 0.98, -7.0);
const FISH_JETTY_ROOT: DVec3 = DVec3::new(-0.9, 0.0, -8.1);
const FISH_TABLE: DVec3 = DVec3::new(2.6, 0.0, 6.9);
const FISH_WENNA: DVec3 = DVec3::new(2.6, 0.0, 6.05);
const FISH_AWAY: DVec3 = DVec3::new(-30.0, 0.0, 30.0);

/// The Valley's places the shots move onto the courtyard.
const FISH_PLACES: [(&str, [f64; 3], f64); 3] = [
    ("lake", [-9.0, 0.0, -7.0], 5.0),
    ("river_bank", [9.0, 0.0, 12.0], 3.0),
    ("river_bank.kiddle", [11.0, 0.0, 4.0], 2.0),
];

/// Who stands where at first light (name, tag, stand-in colour, feet, facing).
const FISH_FOLK: [(&str, &str, u32, DVec3, DVec3); 5] = [
    (
        "Perrin Dace",
        "fisher",
        0x3f5a66,
        FISH_JETTY_ROOT,
        FISH_LAKE,
    ),
    (
        "Wenna Kell",
        "innkeeper",
        0xa05a5a,
        FISH_WENNA,
        DVec3::new(2.6, 0.0, 2.0),
    ),
    (
        "Tam Kell",
        "cook",
        0x8a6a4a,
        DVec3::new(4.3, 0.0, 7.2),
        FISH_TABLE,
    ),
    (
        "Orm Saddler",
        "villager",
        0x6a5a3a,
        DVec3::new(7.3, 0.0, 12.4),
        DVec3::new(11.0, 0.0, 12.0),
    ),
    (
        "Aldous Penn",
        "reeve",
        0x6a4a6a,
        FISH_AWAY,
        DVec3::new(0.0, 0.0, 0.0),
    ),
];

/// A water body (SHOT-ONLY): its surface at `at.y`, `extent` round it, nothing under it but
/// its own depth (the meadow is cut away above it).
fn fish_water(
    world: &mut World,
    name: &str,
    at: DVec3,
    extent: engine_water::WaterExtent,
    optics: engine_water::WaterOptics,
    current: [f32; 2],
) {
    let mut body = engine_water::WaterBody {
        extent,
        bed: engine_water::WaterBed::Flat { depth_m: 3.0 },
        optics,
        waves: engine_water::WaveSettings::lake(14.0),
        current,
        ..Default::default()
    };
    body.interactive = false;
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    components.insert(
        "WaterBody".into(),
        serde_json::to_value(&body).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some(name.into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

/// A plain mesh, no body (SHOT-ONLY dressing).
fn fish_mesh(world: &mut World, name: &str, t: Transform, shape: Shape, m: StandardMaterial) {
    world.spawn((Name::new(name.to_string()), t, MeshRenderer::new(shape, m)));
}

/// The courtyard turned waterside (SHOT-ONLY): walls and crates gone, the stone floor's look
/// taken away (its collider kept) and a meadow laid round the lake and the river, each bank a
/// flattened ring or roll of earth half under the water; the jetty, the kiddle, the inn's
/// table, alders and hazel, and the folk.
fn fish_shore(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let gone = [
        "Back wall",
        "Side wall",
        "Crate stack",
        "Barrel",
        "Boulder",
        "Lamp post",
        "Lamp",
        "Marble ball",
        "Stone",
        "Innkeeper",
    ];
    let doomed: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| gone.contains(&n.as_str()))
        .map(|(e, _)| e)
        .collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    let floor: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| n.as_str() == "Courtyard floor")
        .map(|(e, _)| e)
        .collect();
    for e in floor {
        world.entity_mut(e).remove::<MeshRenderer>();
    }
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    // The meadow in five pieces, leaving the lake's square and the river's strip open.
    let l = FISH_LAKE;
    let (h, rx, g) = (FISH_HOLE, FISH_RIVER_X, FISH_RIVER_GAP);
    let west = rx - g;
    let east = rx + g;
    let pieces = [
        // (x0, x1, z0, z1)
        (-40.0, west, l.z + h, 40.0),
        (-40.0, west, -40.0, l.z - h),
        (-40.0, l.x - h, l.z - h, l.z + h),
        (l.x + h, west, l.z - h, l.z + h),
        (east, 40.0, -40.0, 40.0),
    ];
    for (i, (x0, x1, z0, z1)) in pieces.into_iter().enumerate() {
        let (sx, sz) = (x1 - x0, z1 - z0);
        fish_mesh(
            world,
            &format!("Meadow {}", i + 1),
            Transform::from_xyz((x0 + x1) * 0.5, 0.004, (z0 + z1) * 0.5),
            Shape::Plane {
                size: [sx as f32, sz as f32],
                subdivisions: 1,
            },
            preset(MaterialPreset::Grass),
        );
    }
    // The lake's bank: a ring of earth, flattened, its inner edge under the water.
    fish_mesh(
        world,
        "Lake bank",
        Transform::from_xyz(l.x, -0.3, l.z).with_scale(Vec3::new(
            1.0,
            (FISH_BANK_H / FISH_BANK_W) as f32,
            1.0,
        )),
        Shape::Torus {
            radius: FISH_BANK_R as f32,
            tube: FISH_BANK_W as f32,
            segments: 96,
        },
        preset(MaterialPreset::ForestSoil),
    );
    // The river's banks: two long rolls of earth lying along it.
    for (i, x) in [west, east].into_iter().enumerate() {
        fish_mesh(
            world,
            &format!("River bank {}", i + 1),
            Transform::from_xyz(x, -0.2, 0.0)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(1.0, 1.0, 0.25)),
            Shape::Capsule {
                radius: 1.0,
                height: 80.0,
                segments: 0,
            },
            preset(MaterialPreset::ForestSoil),
        );
    }
    // Beds under the water, so the surface has a bottom to show and bend.
    fish_mesh(
        world,
        "Lake bed",
        Transform::from_xyz(l.x, -1.5, l.z),
        Shape::Plane {
            size: [24.0, 24.0],
            subdivisions: 1,
        },
        preset(MaterialPreset::ForestSoil),
    );
    fish_mesh(
        world,
        "River bed",
        Transform::from_xyz(rx, -0.85, 0.0),
        Shape::Plane {
            size: [(2.0 * g + 2.0) as f32, 80.0],
            subdivisions: 1,
        },
        preset(MaterialPreset::Gravel),
    );
    fish_water(
        world,
        "The reeve's water",
        DVec3::new(l.x, FISH_WATER_Y, l.z),
        engine_water::WaterExtent::Circle {
            radius: (FISH_BANK_R + 1.0) as f32,
        },
        engine_water::WaterOptics::clear_lake(),
        [0.0, 0.0],
    );
    fish_water(
        world,
        "The river",
        DVec3::new(rx, FISH_WATER_Y, 0.0),
        engine_water::WaterExtent::Rect {
            half_size: [(g + 0.6) as f32, 40.0],
        },
        engine_water::WaterOptics::stream(),
        [0.0, 0.45],
    );
    let wood = || preset(MaterialPreset::WoodPlanks);
    let bark = || preset(MaterialPreset::Bark);
    // The jetty: a deck out from the east bank on four posts.
    let deck_x0 = FISH_JETTY_END.x - 0.5;
    let deck_x1 = l.x + FISH_BANK_R + 0.7;
    let deck_z = FISH_JETTY_END.z;
    film_block(
        world,
        editor,
        "Jetty deck",
        DVec3::new((deck_x0 + deck_x1) * 0.5, 0.34, deck_z),
        Vec3::new((deck_x1 - deck_x0) as f32, 0.08, 1.3),
        0.0,
        wood(),
    );
    for (i, (x, dz)) in [
        (deck_x0 + 0.15, -0.6),
        (deck_x0 + 0.15, 0.6),
        (deck_x0 + 2.4, -0.6),
        (deck_x0 + 2.4, 0.6),
    ]
    .into_iter()
    .enumerate()
    {
        fish_mesh(
            world,
            &format!("Jetty post {}", i + 1),
            Transform::from_xyz(x, -0.25, deck_z + dz),
            Shape::Cylinder {
                radius: 0.09,
                height: 1.6,
                segments: 0,
            },
            bark(),
        );
    }
    // Perrin's net heaped at the jetty's root, and an eel trap.
    fish_mesh(
        world,
        "Net heap",
        Transform::from_xyz(deck_x1 - 0.6, 0.45, deck_z + 0.35)
            .with_scale(Vec3::new(1.0, 0.35, 0.8)),
        Shape::Sphere {
            radius: 0.4,
            segments: 0,
        },
        StandardMaterial::hex(0x4a4a3a).with_roughness(0.95),
    );
    fish_mesh(
        world,
        "Eel trap",
        Transform::from_xyz(deck_x1 - 1.4, 0.55, deck_z - 0.4)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        Shape::Cone {
            radius: 0.22,
            height: 0.9,
            segments: 0,
        },
        StandardMaterial::hex(0x8a6a3a).with_roughness(0.9),
    );
    // The kiddle: two arms of stakes and wattle across the river, meeting downstream at a net.
    let k = FISH_KIDDLE;
    let tip = k + DVec3::new(0.0, 0.0, 1.6);
    let mut n = 0;
    for side in [-1.0, 1.0] {
        let root = DVec3::new(rx + side * (g - 0.2), 0.0, k.z - 1.2);
        let arm = tip - root;
        let len = DVec3::new(arm.x, 0.0, arm.z).length();
        let yaw = f64::atan2(arm.x, arm.z) as f32;
        let steps = 6;
        for s in 0..=steps {
            n += 1;
            let p = root + arm * (s as f64 / steps as f64);
            fish_mesh(
                world,
                &format!("Kiddle stake {n}"),
                Transform::from_xyz(p.x, 0.1, p.z)
                    .with_rotation(Quat::from_rotation_z(0.05 * side as f32)),
                Shape::Cylinder {
                    radius: 0.05,
                    height: 1.5,
                    segments: 0,
                },
                bark(),
            );
        }
        let mid = root + arm * 0.5;
        fish_mesh(
            world,
            &format!("Kiddle wattle {}", if side < 0.0 { 1 } else { 2 }),
            Transform::from_xyz(mid.x, 0.02, mid.z)
                .with_rotation(Quat::from_rotation_y(yaw + std::f32::consts::FRAC_PI_2)),
            Shape::Cuboid {
                size: [len as f32, 0.6, 0.05],
            },
            StandardMaterial::hex(0x6a5236).with_roughness(0.95),
        );
    }
    fish_mesh(
        world,
        "Kiddle net",
        Transform::from_xyz(tip.x, 0.0, tip.z + 0.5)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        Shape::Cone {
            radius: 0.26,
            height: 0.8,
            segments: 0,
        },
        StandardMaterial::hex(0x5a5a46).with_roughness(0.95),
    );
    // Stones at the water's edge, half in, so the banks don't run ruler-straight.
    let mut stone_seed = 0x57_0e5_u64;
    let mut srnd = || {
        stone_seed = stone_seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((stone_seed >> 33) as f64) / ((1u64 << 31) as f64)
    };
    let mut stones: Vec<DVec3> = Vec::new();
    for i in 0..16 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let z = -17.0 + i as f64 * 2.3 + srnd() * 1.2;
        if (z - k.z).abs() < 2.6 || (z - FISH_POT.z).abs() < 1.6 {
            continue;
        }
        stones.push(DVec3::new(rx + side * (g - 0.75 - srnd() * 0.3), 0.0, z));
    }
    for i in 0..9 {
        let a = i as f64 / 9.0 * std::f64::consts::TAU + srnd() * 0.3;
        let at = DVec3::new(l.x + a.cos() * 5.3, 0.0, l.z + a.sin() * 5.3);
        if (at.z - FISH_JETTY_END.z).abs() < 1.6 && at.x > l.x {
            continue;
        }
        stones.push(at);
    }
    for (i, at) in stones.into_iter().enumerate() {
        let size = 0.35 + srnd() * 0.55;
        fish_mesh(
            world,
            &format!("Bank stone {}", i + 1),
            Transform::from_xyz(at.x, FISH_WATER_Y - 0.05, at.z)
                .with_rotation(Quat::from_rotation_y((srnd() * 6.0) as f32)),
            Shape::Rock {
                size: [size as f32, (size * 0.6) as f32, (size * 0.8) as f32],
                seed: i as u32 + 11,
                detail: 0,
            },
            preset(MaterialPreset::Rock),
        );
    }
    // The inn's fish table: a trestle, a basket, and the morning's fish on a board.
    let t = FISH_TABLE;
    film_block(
        world,
        editor,
        "Fish table",
        t + DVec3::new(0.0, 0.76, 0.0),
        Vec3::new(2.0, 0.07, 0.8),
        0.0,
        wood(),
    );
    for (i, dx) in [-0.85, 0.85].into_iter().enumerate() {
        fish_mesh(
            world,
            &format!("Trestle {}", i + 1),
            Transform::from_translation(t + DVec3::new(dx, 0.37, 0.0)),
            Shape::Cuboid {
                size: [0.08, 0.74, 0.7],
            },
            wood(),
        );
    }
    fish_mesh(
        world,
        "Fish basket",
        Transform::from_translation(t + DVec3::new(-0.55, 0.95, 0.05)),
        Shape::Cylinder {
            radius: 0.24,
            height: 0.32,
            segments: 0,
        },
        StandardMaterial::hex(0x9a7a4a).with_roughness(0.9),
    );
    for (i, (dx, dz, len, hex)) in [
        (0.1, -0.12, 0.42, 0x9aa4a8_u32),
        (0.35, 0.05, 0.36, 0x8a9a8a),
        (0.6, -0.08, 0.7, 0x3a3428),
    ]
    .into_iter()
    .enumerate()
    {
        fish_mesh(
            world,
            &format!("Fish on the board {}", i + 1),
            Transform::from_translation(t + DVec3::new(dx, 0.83, dz))
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(1.0, 1.0, 0.6)),
            Shape::Capsule {
                radius: 0.05,
                height: len,
                segments: 0,
            },
            StandardMaterial::hex(hex).with_roughness(0.3),
        );
    }
    // Orm Saddler's rod over the river.
    fish_mesh(
        world,
        "Orm's rod",
        Transform::from_translation(DVec3::new(8.5, 1.4, 12.3))
            .with_rotation(Quat::from_rotation_z(-1.0)),
        Shape::Cylinder {
            radius: 0.015,
            height: 2.8,
            segments: 0,
        },
        StandardMaterial::hex(0x6a5236),
    );
    // Trees and undergrowth, clear of the water and of where people stand.
    let plant = |w: &mut World, sp: &str, at: DVec3, size: f32| {
        let _ = engine_foliage::api::spawn_plant(w, sp, at, size, None);
    };
    for (sp, at, size) in [
        ("alder", DVec3::new(16.5, 0.0, -3.0), 0.85),
        ("alder", DVec3::new(15.8, 0.0, 8.5), 0.8),
        ("alder", DVec3::new(6.6, 0.0, -10.8), 0.75),
        ("birch", DVec3::new(-19.5, 0.0, -2.0), 0.8),
        ("alder", DVec3::new(-20.0, 0.0, -12.0), 0.9),
        ("oak", DVec3::new(-6.0, 0.0, 9.0), 0.85),
        ("hazel", DVec3::new(1.2, 0.0, 19.4), 0.8),
        ("birch", DVec3::new(-14.0, 0.0, -18.5), 0.8),
    ] {
        plant(world, sp, at, size);
    }
    let mut seed = 0x0f15_4da7_u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f64) / ((1u64 << 31) as f64)
    };
    let wet = |p: DVec3| {
        DVec3::new(p.x - l.x, 0.0, p.z - l.z).length() < FISH_BANK_R + FISH_BANK_W + 0.5
            || (p.x - rx).abs() < g + 1.4
    };
    let species = ["alder", "oak", "beech", "birch", "alder", "beech"];
    for i in 0..30 {
        let a = i as f64 / 30.0 * std::f64::consts::TAU + rnd() * 0.15;
        let r = 23.0 + rnd() * 10.0;
        let at = DVec3::new(a.cos() * r, 0.0, a.sin() * r);
        if wet(at) {
            continue;
        }
        plant(
            world,
            species[i % species.len()],
            at,
            0.75 + rnd() as f32 * 0.25,
        );
    }
    let busy = [
        FISH_JETTY_ROOT,
        FISH_TABLE,
        FISH_WENNA,
        DVec3::new(2.2, 0.0, 4.6),
        DVec3::new(7.3, 0.0, 12.4),
        DVec3::new(7.7, 0.0, 10.4),
        DVec3::new(7.5, 0.0, 3.0),
        DVec3::new(6.0, 0.0, 3.4),
        DVec3::new(-0.4, 0.0, -6.6),
    ];
    // Where the cameras stand: nothing grows there, and no hazel near them or the talk spots.
    let views = [
        DVec3::new(2.6, 0.0, -8.2),
        DVec3::new(4.3, 0.0, -4.4),
        DVec3::new(-0.9, 0.0, 6.3),
        DVec3::new(4.1, 0.0, 13.6),
        DVec3::new(6.4, 0.0, 7.6),
        DVec3::new(2.6, 0.0, 14.8),
        DVec3::new(2.4, 0.0, -2.6),
        DVec3::new(-0.6, 0.0, -4.4),
        DVec3::new(3.2, 0.0, 16.0),
        DVec3::new(6.0, 0.0, 10.4),
        DVec3::new(4.2, 0.0, 19.4),
        DVec3::new(-1.6, 0.0, 2.2),
    ];
    let within = |p: DVec3, spots: &[DVec3], m: f64| {
        spots
            .iter()
            .any(|s| DVec3::new(p.x - s.x, 0.0, p.z - s.z).length() < m)
    };
    let mut put = 0;
    let mut tries = 0;
    while put < 70 && tries < 900 {
        tries += 1;
        let p = DVec3::new(rnd() * 40.0 - 20.0, 0.0, rnd() * 40.0 - 20.0);
        if wet(p) || within(p, &busy, 2.6) || within(p, &views, 3.4) {
            continue;
        }
        let sp = match put % 7 {
            0 if !within(p, &busy, 6.0) && !within(p, &views, 6.0) => "hazel",
            0 | 1 | 4 => "fern",
            2 | 5 => "wildflowers",
            _ => "grass",
        };
        plant(world, sp, p, 0.55 + rnd() as f32 * 0.4);
        put += 1;
    }
    // Tussocks along the banks, just above the water.
    for i in 0..26 {
        let a = i as f64 / 26.0 * std::f64::consts::TAU + rnd() * 0.2;
        let r = FISH_BANK_R - 2.2 + rnd() * 0.5;
        let at = DVec3::new(l.x + a.cos() * r, 0.0, l.z + a.sin() * r);
        if (at.z - FISH_JETTY_END.z).abs() < 1.4 && at.x > l.x {
            continue;
        }
        plant(world, "grass", at, 0.7 + rnd() as f32 * 0.3);
    }
    for i in 0..18 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let z = -18.0 + i as f64 * 2.1 + rnd();
        if (z - FISH_KIDDLE.z).abs() < 2.4 {
            continue;
        }
        let at = DVec3::new(rx + side * (g - 0.9), 0.0, z);
        plant(world, "grass", at, 0.6 + rnd() as f32 * 0.3);
    }
    for (name, tag, hex, feet, toward) in FISH_FOLK {
        let face = toward - feet;
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
    // The player's rod, carried.
    if let Some(me) = engine_script::quest_world::player(world) {
        world.spawn((
            Name::new("Player's rod"),
            Transform::from_xyz(0.28, 0.84, -1.32).with_rotation(Quat::from_rotation_x(-0.96)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.015,
                    height: 2.6,
                    segments: 0,
                },
                StandardMaterial::hex(0x6a5236),
            ),
            ChildOf(me),
        ));
    }
}

/// The player's pack as the RPG's sheet shows it, and their chits (SHOT-ONLY: the editor has
/// no RPG): `rpg.take` takes as many as asked, `rpg.give` and `rpg.pay` count.
#[derive(Resource, Clone, Default)]
struct FishStandIn(Value);

fn fish_stand_in_rpg(world: &mut World) {
    world.insert_resource(FishStandIn(json!({"stacks": [], "given": 0, "paid": 0})));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.describe", "SHOT-ONLY stand-in", "{}", |w, _| {
        let stacks = w.resource::<FishStandIn>().0["stacks"].clone();
        Ok(json!({"belongings": {"stacks": stacks}}))
    });
    apis.register("rpg.take", "SHOT-ONLY stand-in", "{}", |w, args| {
        let n = args["count"].as_u64().unwrap_or(1);
        let mut s = w.resource_mut::<FishStandIn>();
        if let Some(stacks) = s.0["stacks"].as_array_mut() {
            for st in stacks.iter_mut().filter(|x| x["item"] == args["item"]) {
                let c = st["count"].as_u64().unwrap_or(1);
                st["count"] = json!(c.saturating_sub(n));
            }
            stacks.retain(|x| x["count"].as_u64().unwrap_or(1) > 0);
        }
        Ok(json!({"ok": true}))
    });
    for (api, key) in [("rpg.give", "given"), ("rpg.pay", "paid")] {
        apis.register(api, "SHOT-ONLY stand-in", "{}", move |w, args| {
            let mut s = w.resource_mut::<FishStandIn>();
            let n = args["count"]
                .as_u64()
                .or_else(|| args["amount"].as_u64())
                .unwrap_or(1);
            let had = s.0[key].as_u64().unwrap_or(0);
            s.0[key] = json!(had + n);
            Ok(json!({"ok": true}))
        });
    }
}

/// A catch landed as the RPG's fishing lands it (SHOT-ONLY: the editor has no RPG): into the
/// stand-in pack, and its `fish_caught` written for the story to hear where the player stands.
fn fish_land(world: &mut World, item: &str, kg: f64) {
    if let Some(mut s) = world.get_resource_mut::<FishStandIn>()
        && let Some(stacks) = s.0["stacks"].as_array_mut()
    {
        match stacks.iter_mut().find(|x| x["item"] == item) {
            Some(st) => {
                let c = st["count"].as_u64().unwrap_or(1);
                st["count"] = json!(c + 1);
            }
            None => stacks.push(json!({"item": item, "count": 1, "value_chits": 2})),
        }
    }
    let me = engine_script::quest_world::player(world);
    world.write_message(engine::world::StoryEvent {
        kind: "fish_caught".into(),
        actor: me,
        item: format!("item.{item}"),
        amount: kg,
        ..Default::default()
    });
}

/// Whether `who` has a line over their head now.
fn fish_barked(world: &mut World, who: &str) -> bool {
    call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["barks"].as_array().cloned())
        .is_some_and(|b| b.iter().any(|x| x["speaker"] == who))
}

/// Whether the newest conversation has said a line holding `needle` since the step.
fn fish_said(world: &mut World, needle: &str, secs: f64) -> bool {
    let from = world.resource::<CaseShot>().said;
    let said = fence_said(world)
        .iter()
        .skip(from)
        .any(|l| l.contains(needle));
    (said && case_since(world) > 1.0) || case_since(world) > secs
}

/// On to `hour` on the next day whose number in the week (day 0 a Clayday) is `weekday`, or on
/// to `hour` today or tomorrow when `weekday` is None; once, then a few frames to land.
fn fish_pass(world: &mut World, weekday: Option<u64>, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    let now = purge_clock(world);
    let due = match weekday {
        Some(wd) => {
            let today = (now / 24.0).floor() as u64;
            let mut d = today + 1;
            while d % 7 != wd {
                d += 1;
            }
            d as f64 * 24.0 + hour
        }
        None => chase_next(world, hour),
    };
    chase_pass_until(world, due);
    chase_sky(world, hour);
    // The last scene's words are over: the bark bubbles go.
    if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
        for l in &mut barks.lines {
            l.age = l.secs;
        }
    }
    stranger_settle(world);
}

/// First light at the lake: Perrin Dace mending at the jetty's root, the player at its end with
/// a rod, and a trout landed from the reeve's water without leave.
fn fish_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    stranger_put(world, "Perrin Dace", FISH_JETTY_ROOT, FISH_JETTY_END);
    fence_put_player(world, FISH_JETTY_END, FISH_LAKE);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fish_land(world, "brown_trout", 0.9);
    }
    case_show(world, None)
}

/// The jetty from the shore: the keeper at its root, the player at its end, the lake beyond.
fn fish_lake_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(2.4, 2.5, -2.6), DVec3::new(-4.6, 0.5, -7.8))
}

/// Closer along the jetty.
fn fish_jetty_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(-0.6, 1.9, -4.4), DVec3::new(-5.2, 0.8, -7.3))
}

/// The player and whoever they talk to, side on, the nearer water behind them.
fn fish_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .unwrap_or_default();
    let q = named_entity(world, &who)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(FISH_WENNA);
    let mid = (p + q) * 0.5;
    let water = if (mid.x - FISH_RIVER_X).abs()
        < DVec3::new(mid.x - FISH_LAKE.x, 0.0, mid.z - FISH_LAKE.z).length()
    {
        DVec3::new(FISH_RIVER_X, 0.0, mid.z)
    } else {
        FISH_LAKE
    };
    // side_on puts the camera on the side away from the point given: the land side, so the
    // water shows behind the two.
    let (from, at) = side_on(p, q, water);
    (from + DVec3::Y * 0.3, at)
}

/// The reeve on the lake path (SHOT-ONLY: put there), and the player's talk with them.
fn fish_reeve(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(
        world,
        "Aldous Penn",
        DVec3::new(0.8, 0.0, -4.6),
        FISH_JETTY_ROOT,
    );
    warrant_talk(world, "Aldous Penn", "dialogue/shared/fish.yarn")
}

/// By leave: back on the jetty, a perch and a pike, and the fish days panel.
fn fish_by_leave(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Aldous Penn", FISH_AWAY, FISH_LAKE);
    stranger_put(world, "Perrin Dace", FISH_JETTY_ROOT, FISH_LAKE);
    fence_put_player(world, FISH_JETTY_END, FISH_LAKE);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fish_land(world, "perch", 0.4);
        fish_land(world, "pike", 2.3);
    }
    let panel = if case_before(world) {
        "conversation"
    } else {
        "fish"
    };
    case_show(world, Some(panel))
}

/// Noon at the inn's table (a meat day), and the player's talk with Wenna Kell.
fn fish_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fish_pass(world, None, 12.2);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(world, "Wenna Kell", FISH_WENNA, DVec3::new(2.4, 0.0, 2.0));
    warrant_talk(world, "Wenna Kell", "dialogue/shared/fish.yarn")
}

/// The table from the meadow, the river beyond.
fn fish_table_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(-1.6, 2.2, 2.2), DVec3::new(3.0, 0.8, 6.2))
}

/// The afternoon: Orm Saddler at the pot-fishers' bank below the kiddle, the player beside them
/// losing a fish off the line (the RPG's fish_lost, written for the story, SHOT-ONLY).
fn fish_river(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static LOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fish_pass(world, None, 15.4);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(
        world,
        "Orm Saddler",
        DVec3::new(7.3, 0.0, 12.4),
        DVec3::new(11.0, 0.0, 12.0),
    );
    fence_put_player(
        world,
        DVec3::new(7.6, 0.6, 10.3),
        DVec3::new(11.0, 0.0, 9.6),
    );
    if !LOST.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let me = engine_script::quest_world::player(world);
        world.write_message(engine::world::StoryEvent {
            kind: "fish_lost".into(),
            actor: me,
            ..Default::default()
        });
    }
    case_show(world, None)
}

/// The pot-fishers' bank, the river, and the kiddle upstream.
fn fish_river_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(3.2, 2.3, 16.0), DVec3::new(9.4, 0.5, 8.6))
}

/// Down the bank to the stakes: found.
fn fish_stakes(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Orm Saddler", DVec3::new(7.3, 0.0, 12.4), FISH_POT);
    fence_put_player(world, DVec3::new(7.4, 0.6, 2.6), FISH_KIDDLE);
    let panel = if case_before(world) {
        "conversation"
    } else {
        "fish"
    };
    case_show(world, Some(panel))
}

/// The kiddle from downstream, across the river.
fn fish_kiddle_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(6.0, 2.5, 10.4), DVec3::new(10.6, 0.1, 3.4))
}

/// Perrin Dace come down to their stakes (SHOT-ONLY: put there), and the player's talk.
fn fish_builder(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Perrin Dace", DVec3::new(7.2, 0.0, 4.2), FISH_KIDDLE);
    warrant_talk(world, "Perrin Dace", "dialogue/shared/fish.yarn")
}

/// Night by the river: eels on the line (six landed, SHOT-ONLY as the RPG would land them).
fn fish_eels(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static LANDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fish_pass(world, None, 21.7);
    }
    if !stranger_settled(world) {
        return false;
    }
    for who in ["Orm Saddler", "Perrin Dace"] {
        stranger_put(world, who, FISH_AWAY, FISH_LAKE);
    }
    fence_put_player(
        world,
        DVec3::new(7.6, 0.6, 15.2),
        DVec3::new(11.0, 0.0, 15.0),
    );
    if !LANDED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        for kg in [0.6, 0.8, 0.5, 1.1, 0.7, 0.9] {
            fish_land(world, "eel", kg);
        }
    }
    let panel = if case_before(world) {
        "conversation"
    } else {
        "fish"
    };
    case_show(world, Some(panel))
}

/// Night on the bank, the river going by.
fn fish_night_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(4.2, 1.9, 19.4), DVec3::new(9.0, 0.5, 14.0))
}

/// Perrin Dace come for the eels (SHOT-ONLY: put by the player), and the talk.
fn fish_eels_brought(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Perrin Dace", DVec3::new(6.0, 0.0, 14.2), FISH_POT);
    warrant_talk(world, "Perrin Dace", "dialogue/shared/fish.yarn")
}

/// The next morning: once the story has the kiddle out, its stakes come away (the shot takes the
/// meshes, SHOT-ONLY); Orm Saddler back at the bank, the player where they found the stakes.
fn fish_free(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fish_pass(world, None, 7.6);
    }
    if !stranger_settled(world) {
        return false;
    }
    let out = call_api(world, "story.fish", json!({}))
        .ok()
        .and_then(|s| s["kiddles"][0]["standing"].as_bool())
        == Some(false);
    if out {
        let stakes: Vec<Entity> = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .filter(|(_, n)| n.as_str().starts_with("Kiddle "))
            .map(|(e, _)| e)
            .collect();
        for e in stakes {
            world.entity_mut(e).despawn();
        }
    }
    stranger_put(world, "Perrin Dace", FISH_JETTY_ROOT, FISH_LAKE);
    stranger_put(
        world,
        "Orm Saddler",
        DVec3::new(7.3, 0.0, 12.4),
        DVec3::new(11.0, 0.0, 12.0),
    );
    fence_put_player(world, DVec3::new(7.4, 0.6, 2.6), FISH_KIDDLE);
    let panel = if case_before(world) {
        "conversation"
    } else {
        "fish"
    };
    case_show(world, Some(panel))
}

/// The perch from yesterday morning, offered at the table: a day out of the water.
fn fish_stale(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Wenna Kell", FISH_WENNA, DVec3::new(2.4, 0.0, 2.0));
    warrant_talk(world, "Wenna Kell", "dialogue/shared/fish.yarn")
}

/// Market day: four fresh from the reeve's water by leave at first light, and the table at nine.
fn fish_market(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static LANDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        // Market day is the sixth of the merchants' week (day 0 a Clayday).
        fish_pass(world, Some(5), 9.0);
    }
    if !stranger_settled(world) {
        return false;
    }
    if !LANDED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fence_put_player(world, FISH_JETTY_END, FISH_LAKE);
        for (item, kg) in [
            ("brown_trout", 0.8),
            ("brown_trout", 1.1),
            ("perch", 0.5),
            ("pike", 2.6),
        ] {
            fish_land(world, item, kg);
        }
        return false;
    }
    stranger_put(world, "Wenna Kell", FISH_WENNA, DVec3::new(2.4, 0.0, 2.0));
    warrant_talk(world, "Wenna Kell", "dialogue/shared/fish.yarn")
}

/// The fish days panel at the table.
fn fish_panel_shot(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "fish"
    };
    case_show(world, Some(panel))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script fish`: round 61, fish days, on the
/// editor's courtyard turned waterside (SHOT-ONLY: a lake and a river with their banks, the
/// jetty, a kiddle of stakes, the inn's table). A Copperday morning: the player lands a trout
/// from the reeve's lake with its keeper Perrin Dace looking on, gives it back, and asks the
/// reeve's leave for the week; by leave a perch and a pike. Noon at the inn's table: a meat
/// day, one fish for the pot. The afternoon at the pot-fishers' bank: a fish lost, Orm Saddler
/// grumbles that the river's empty since the stakes went in; down the bank, the kiddle; Perrin
/// Dace at their stakes, a stick of eels short for the reeve's rent. At night six eels; the
/// stick made up, and in the morning the stakes are out. A day-old perch refused at the table,
/// and on Market day the table takes all four fresh, at double. Catches are the RPG's
/// fish_caught written for the story (the editor has no RPG). `fish_before`: the same shore and
/// steps with the story as it was before this round.
pub fn fish_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &FISH_PLACES);
            fish_shore(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 7.3;
        chase_sky(world, hour);
        // A Copperday (day 1 of the merchants' week, day 0 a Clayday).
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            ..engine::world::GameClock::at(1, hour)
        });
        standing_stand_in_rpg(world);
        fish_stand_in_rpg(world);
        let _ = call_api(world, "story.quests", json!({}));
        let _ = call_api(world, "story.fair", json!({"act": "quiet"}));
        let _ = call_api(world, "story.chase", json!({"act": "quiet"}));
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "quiet", "quiet": true}),
        );
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        fence_put_player(world, FISH_JETTY_END, FISH_LAKE);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        fish_before_moments()
    } else {
        fish_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(2.4, 2.5, -2.6), DVec3::new(-4.6, 0.5, -7.8)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..5200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The talk with whoever is before the player, once greeted, its topic starting `topic` picked.
fn fish_topic(world: &mut World, topic: &str) -> bool {
    (standing_greeted(world) && case_choose(world, topic, None)) || case_since(world) > 25.0
}

/// The talk is back at its topics after the last line (or waited long enough).
fn fish_options_after(world: &mut World, needle: &str) -> bool {
    (case_said(world, needle) && law_options(world) && case_since(world) > 1.0)
        || case_since(world) > 16.0
}

fn fish_moments() -> Vec<LiveMoment> {
    vec![
        // First light at the lake: a trout from the reeve's water, the keeper looking on.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && fish_morning(w),
            camera: fish_lake_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_00_the_reeves_water",
            when: |w| {
                (fish_barked(w, "Perrin Dace") && case_since(w) > 1.2) || case_since(w) > 14.0
            },
            camera: fish_lake_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 1.0 && warrant_talk(w, "Perrin Dace", "dialogue/shared/fish.yarn")
            },
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "About the fish you saw me take"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_01_give_it_here",
            when: |w| fish_options_after(w, "Give it here"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Here. Take it back", None) || case_since(w) > 25.0,
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_02_the_end_of_it",
            when: |w| stranger_said(w, "That's the end of it", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // The reeve's leave.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_reeve(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "May I fish your water"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_03_yours_for_the_week",
            when: |w| fish_options_after(w, "The lake?"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Done.", None) || case_since(w) > 25.0,
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_04_a_week_then",
            when: |w| stranger_said(w, "A week, then", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // By leave: a perch and a pike, and the panel.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_by_leave(w),
            camera: fish_jetty_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_05_by_leave",
            when: |w| case_since(w) > 3.0,
            camera: fish_jetty_view,
            layout: story_layout,
        },
        // Noon at the inn's table: a meat day.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fish_noon(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "I've fish to sell"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_06_folk_want_meat_today",
            when: |w| fish_said(w, "Bring me more on a fish day", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // The afternoon at the pot-fishers' bank.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_river(w),
            camera: fish_river_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_07_not_a_fin_in_the_river",
            when: |w| {
                (fish_barked(w, "Orm Saddler") && case_since(w) > 1.2) || case_since(w) > 14.0
            },
            camera: fish_river_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 1.0 && warrant_talk(w, "Orm Saddler", "dialogue/shared/fish.yarn")
            },
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "How's the fishing"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_08_somebody_staked_the_river",
            when: |w| stranger_said(w, "The river's everybody's", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // Down the bank: the kiddle.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_stakes(w),
            camera: fish_kiddle_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_09_a_kiddle_across_the_river",
            when: |w| case_since(w) > 3.0,
            camera: fish_kiddle_view,
            layout: story_layout,
        },
        // Perrin Dace at their stakes: the stick of eels.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fish_builder(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "You look worried"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_10_nineteen_eels_in_the_barrel",
            when: |w| stranger_said(w, "They bite at night", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (law_options(w)
                    && case_since(w) > 1.0
                    && case_choose(w, "Those are your stakes", None))
                    || case_since(w) > 25.0
            },
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_11_say_nothing",
            when: |w| fish_options_after(w, "They are."),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Make up the stick", None) || case_since(w) > 25.0,
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_12_bring_me_six_eels",
            when: |w| stranger_said(w, "Bring me", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // Night: eels.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_eels(w),
            camera: fish_night_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_13_eels_by_night",
            when: |w| case_since(w) > 3.0,
            camera: fish_night_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fish_eels_brought(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "I've eels for you"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_14_a_full_stick",
            when: |w| stranger_said(w, "And I'll have my stakes out", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // The morning: the river runs free.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_free(w),
            camera: fish_kiddle_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_15_the_stakes_are_out",
            when: |w| case_since(w) > 3.0,
            camera: fish_kiddle_view,
            layout: story_layout,
        },
        // Yesterday's perch at the table.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fish_stale(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "I've fish to sell"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_16_out_of_the_water_since_yesterday",
            when: |w| stranger_said(w, "Phew", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        // Market day: all four, at double.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_market(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| fish_topic(w, "I've fish to sell"),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_17_market_day_the_butchers_shut",
            when: |w| fish_said(w, "Bring me more on a fish day", 14.0),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_panel_shot(w),
            camera: fish_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61_18_fish_days_panel",
            when: |w| case_since(w) > 3.0,
            camera: fish_table_view,
            layout: story_layout,
        },
    ]
}

fn fish_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && fish_morning(w),
            camera: fish_lake_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61b_00_a_trout_from_the_lake",
            when: |w| case_since(w) > 8.0,
            camera: fish_lake_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 1.0 && warrant_talk(w, "Perrin Dace", "dialogue/shared/fish.yarn")
            },
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61b_01_perrin_dace",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fish_noon(w),
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61b_02_wenna_kell",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: fish_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && fish_river(w),
            camera: fish_river_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61b_03_the_river",
            when: |w| case_since(w) > 8.0,
            camera: fish_river_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && fish_stakes(w),
            camera: fish_kiddle_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r61b_04_the_stakes",
            when: |w| case_since(w) > 3.0,
            camera: fish_kiddle_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------- Round 62: bones at the tables

/// The bones shots' SHOT-ONLY spots in the law shots' market yard: a corner of Halfbell's
/// common room against the yard's brick back wall (a trestle table, its benches, a candle, the
/// cook's leather tray, cup and six bone dice; a shelf of house dice, a lantern on the wall),
/// where the folk at the table stand, and where those wait out of sight till their moment.
const BONES_TABLE: DVec3 = DVec3::new(0.4, 0.0, -4.1);
const BONES_TABLE_H: f64 = 0.7;
const BONES_MADDY: DVec3 = DVec3::new(0.4, 0.0, -5.05);
const BONES_HARL: DVec3 = DVec3::new(-0.75, 0.0, -3.7);
const BONES_EWAN: DVec3 = DVec3::new(-0.5, 0.0, -4.95);
const BONES_IMKE: DVec3 = DVec3::new(-1.75, 0.0, -5.05);
const BONES_CORRAN: DVec3 = DVec3::new(-2.6, 0.0, -2.9);
/// Where the player stands at the table, across from the cook.
const BONES_SEAT: DVec3 = DVec3::new(0.4, 0.6, -3.15);
/// The carter by the cross at evening, and where the player comes up to them (off the yard's
/// gate side, clear of the bread board).
const BONES_EWAN_CROSS: DVec3 = DVec3::new(5.9, 0.0, 0.9);
const BONES_MEET: DVec3 = DVec3::new(7.3, 0.6, 0.1);
/// Where the player watches the noon court from.
const BONES_AT_COURT: DVec3 = DVec3::new(6.4, 0.6, 1.6);
const BONES_AWAY: DVec3 = DVec3::new(40.0, 0.0, -40.0);
const BONES_YARN: &str = "dialogue/shared/bones.yarn";
/// Bone: the dice's colour.
const BONES_BONE: u32 = 0xe6dac0;

/// A prop with no collider (the folk round the table stand close to it).
fn bones_prop(
    world: &mut World,
    editor: &mut Editor,
    name: &str,
    at: DVec3,
    shape: Shape,
    material: StandardMaterial,
) {
    editor::spawn_with(
        world,
        editor,
        name.into(),
        vec![(
            "MeshRenderer",
            serde_json::to_value(MeshRenderer::new(shape, material)).unwrap_or_default(),
        )],
        Transform::from_translation(at),
    );
}

/// Halfbell's corner (SHOT-ONLY): the table, benches, candle, the cook's tray, cup and dice,
/// the house dice on their shelf, a barrel, the lantern on the wall.
fn bones_corner(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let wood = || StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let t = BONES_TABLE;
    let h = BONES_TABLE_H;
    let cube = |s: f64| Shape::Cuboid {
        size: [s as f32, s as f32, s as f32],
    };
    let block = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    bones_prop(
        world,
        editor,
        "Halfbell's table",
        t + DVec3::new(0.0, h - 0.03, 0.0),
        block(1.3, 0.06, 0.75),
        wood(),
    );
    for (i, x) in [-0.55f64, 0.55].into_iter().enumerate() {
        bones_prop(
            world,
            editor,
            &format!("Halfbell's trestle {}", i + 1),
            t + DVec3::new(x, (h - 0.06) * 0.5, 0.0),
            block(0.07, h - 0.06, 0.62),
            wood(),
        );
    }
    for (i, z) in [-0.62f64, 0.62].into_iter().enumerate() {
        bones_prop(
            world,
            editor,
            &format!("Halfbell's bench {}", i + 1),
            t + DVec3::new(0.0, 0.38, z),
            block(1.2, 0.05, 0.24),
            wood(),
        );
        for (k, x) in [-0.5f64, 0.5].into_iter().enumerate() {
            bones_prop(
                world,
                editor,
                &format!("Halfbell's bench {} leg {}", i + 1, k + 1),
                t + DVec3::new(x, 0.18, z),
                block(0.05, 0.36, 0.18),
                wood(),
            );
        }
    }
    let top = t.y + h;
    // The cook's leather tray at their end, the cup, and six bone dice (a little large, to
    // read at this distance).
    let tray = t + DVec3::new(-0.05, 0.0, -0.12);
    bones_prop(
        world,
        editor,
        "Leather dice tray",
        DVec3::new(tray.x, top + 0.012, tray.z),
        block(0.42, 0.024, 0.3),
        StandardMaterial::hex(0x4a2f1c),
    );
    for k in 0..6 {
        let (x, z) = (
            -0.13 + 0.052 * k as f64,
            if k % 2 == 0 { -0.04 } else { 0.05 },
        );
        bones_prop(
            world,
            editor,
            &format!("Cook's die {}", k + 1),
            DVec3::new(tray.x + x, top + 0.024 + 0.015, tray.z + z),
            cube(0.03),
            StandardMaterial::hex(BONES_BONE),
        );
    }
    bones_prop(
        world,
        editor,
        "Dice cup",
        DVec3::new(tray.x + 0.17, top + 0.05, tray.z - 0.05),
        Shape::Cylinder {
            radius: 0.04,
            height: 0.1,
            segments: 0,
        },
        StandardMaterial::hex(0x5a3a22),
    );
    // Stakes: a few chits by each place; two ale mugs.
    for (k, (x, z)) in [(0.12, 0.22), (0.17, 0.25), (-0.3, -0.24), (-0.26, -0.27)]
        .into_iter()
        .enumerate()
    {
        bones_prop(
            world,
            editor,
            &format!("Stake chit {}", k + 1),
            DVec3::new(t.x + x, top + 0.006, t.z + z),
            Shape::Cylinder {
                radius: 0.018,
                height: 0.008,
                segments: 0,
            },
            StandardMaterial::hex(0xb08a3a),
        );
    }
    for (k, x) in [0.42f64, -0.45].into_iter().enumerate() {
        bones_prop(
            world,
            editor,
            &format!("Ale mug {}", k + 1),
            DVec3::new(t.x + x, top + 0.06, t.z + if k == 0 { 0.2 } else { -0.18 }),
            Shape::Cylinder {
                radius: 0.04,
                height: 0.12,
                segments: 0,
            },
            StandardMaterial::hex(0x6a5a48),
        );
    }
    // A tallow candle on the table, and its light.
    let candle = DVec3::new(t.x + 0.3, top, t.z - 0.05);
    bones_prop(
        world,
        editor,
        "Tallow candle",
        candle + DVec3::new(0.0, 0.06, 0.0),
        Shape::Cylinder {
            radius: 0.016,
            height: 0.12,
            segments: 0,
        },
        StandardMaterial::hex(0xe8dcb0),
    );
    bones_prop(
        world,
        editor,
        "Candle flame",
        candle + DVec3::new(0.0, 0.135, 0.0),
        Shape::Sphere {
            radius: 0.012,
            segments: 0,
        },
        StandardMaterial::hex(0xffc060).with_emissive([1.0, 0.7, 0.3], 400.0),
    );
    editor::spawn_with(
        world,
        editor,
        "Candle light".into(),
        vec![(
            "PointLight",
            json!({"color": [1.0, 0.68, 0.36], "intensity_lm": 280.0, "range": 4.5,
                   "radius": 0.02}),
        )],
        Transform::from_translation(candle + DVec3::new(0.0, 0.18, 0.0)),
    );
    // The lantern on the wall over the table.
    let wall_z = -5.6;
    let lantern = DVec3::new(t.x - 0.2, 2.1, wall_z + 0.14);
    bones_prop(
        world,
        editor,
        "Halfbell's lantern",
        lantern,
        block(0.16, 0.24, 0.16),
        StandardMaterial::hex(0xffc070).with_emissive([1.0, 0.66, 0.3], 60.0),
    );
    editor::spawn_with(
        world,
        editor,
        "Halfbell's lantern light".into(),
        vec![(
            "PointLight",
            json!({"color": [1.0, 0.66, 0.34], "intensity_lm": 650.0, "range": 7.0,
                   "radius": 0.06}),
        )],
        Transform::from_translation(lantern + DVec3::new(0.0, -0.1, 0.25)),
    );
    // The house dice on their shelf ("on the shelf, but they won't touch them"), mugs by them.
    let shelf = DVec3::new(-1.5, 1.45, wall_z + 0.12);
    bones_prop(
        world,
        editor,
        "House dice shelf",
        shelf,
        block(1.0, 0.04, 0.22),
        wood(),
    );
    for k in 0..6 {
        bones_prop(
            world,
            editor,
            &format!("House die {}", k + 1),
            shelf + DVec3::new(-0.38 + 0.05 * k as f64, 0.035, 0.0),
            cube(0.03),
            StandardMaterial::hex(0xd8ccb0),
        );
    }
    for k in 0..3 {
        bones_prop(
            world,
            editor,
            &format!("Shelf mug {}", k + 1),
            shelf + DVec3::new(0.05 + 0.13 * k as f64, 0.08, 0.0),
            Shape::Cylinder {
                radius: 0.04,
                height: 0.12,
                segments: 0,
            },
            StandardMaterial::hex(0x6a5a48),
        );
    }
    bones_prop(
        world,
        editor,
        "Ale barrel",
        DVec3::new(-2.75, 0.4, -5.1),
        Shape::Cylinder {
            radius: 0.32,
            height: 0.8,
            segments: 0,
        },
        wood(),
    );
}

/// The crooked pair, the honest player and the reeve's master of the farm put in the yard:
/// Maddy Croft at the cook's end of the table, Ewan Dray out of sight till the evening, Harl
/// Brand at the table's end (talkers, stand-in bodies). Corran Pike and Imke Dunmore are
/// stranger_folk's; Harl and Aldous Penn word_folk's (moved here).
fn bones_folk(world: &mut World, editor: &mut Editor) {
    for (name, tag, hex, feet, face) in [
        (
            "Maddy Croft",
            "cook",
            0x8a4a3a_u32,
            BONES_MADDY,
            BONES_TABLE,
        ),
        ("Ewan Dray", "carter", 0x7a5a3a_u32, BONES_AWAY, BONES_TABLE),
    ] {
        let d = DVec3::new(face.x - feet.x, 0.0, face.z - feet.z);
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
}

/// Everyone where the evening has them: the carter at the cross, the cook at the table, the
/// rest away from it.
fn bones_places(world: &mut World) {
    stranger_put(world, "Maddy Croft", BONES_MADDY, BONES_TABLE);
    stranger_put(world, "Harl Brand", BONES_HARL, BONES_TABLE);
    stranger_put(world, "Imke Dunmore", BONES_IMKE, BONES_TABLE);
    stranger_put(world, "Corran Pike", STRANGER_CORRAN, LAW_CELL);
    stranger_put(
        world,
        "Aldous Penn",
        BONES_AWAY + DVec3::X * 2.0,
        BONES_AWAY,
    );
}

/// The player's pack as the RPG's sheet shows it (SHOT-ONLY): `rpg.give` counts the chits the
/// story gives back.
#[derive(Resource, Clone, Default)]
struct BonesStandIn {
    given: u64,
}

fn bones_stand_in_rpg(world: &mut World) {
    world.insert_resource(BonesStandIn::default());
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        if args["item"] == "chit" {
            w.resource_mut::<BonesStandIn>().given += args["count"].as_u64().unwrap_or(1);
        }
        Ok(json!({"ok": true}))
    });
}

/// `editor --headless --size 2560x1440 --shots <dir> --script bones`: round 62, bones at the
/// inns' tables, in the law shots' market yard with a corner of Halfbell's common room against
/// its back wall (SHOT-ONLY). A stranger off the road meets Ewan Dray at the cross at evening,
/// who stands them a first stake and brings them to the cook Maddy Croft's table. That night
/// (the games are the RPG's dice_won / dice_lost written for the story through its API: the
/// editor has no RPG) the player beats Harl Brand once, asks to see Harl's dice and throws
/// them (fair), then loses three straight to the cook, and the keeper says so. The cook won't
/// show their dice; the watch has them off the table and throws each thirty times, and one
/// die comes up one far too often. At the next noon court at the cross the reeve pays the
/// stranger back, sends the cook to the pillory with the dice round their neck, and names the
/// carter. Then the book of games. `bones_before`: the same yard and steps with the story as
/// it was before this round.
pub fn bones_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            stranger_folk(world, editor);
            bones_corner(world, editor);
            bones_folk(world, editor);
            bones_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 18.0;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64 + 1, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        warrant_stand_in_rpg(world);
        bones_stand_in_rpg(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "arrive", "origin": "colony_keepers_hand"}),
        ] {
            let _ = call_api(world, "story.stranger", args);
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(
            world,
            "story.bones",
            json!({"act": "at", "court": [c.x, c.y, c.z]}),
        );
        fence_put_player(world, BONES_MEET + DVec3::new(4.0, 0.0, 4.0), BONES_MEET);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        bones_before_moments()
    } else {
        bones_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(7.4, 3.0, 6.2), DVec3::new(3.4, 0.8, 0.2)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..4800 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

fn bones_at(world: &mut World, who: &str) -> Option<DVec3> {
    named_entity(world, who).and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
}

/// The shared talk with `who`, the player put at `me` before them; the Story tab on
/// bones.yarn once this round's (before it, the shared talk).
fn bones_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    fence_put_player(world, me, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        BONES_YARN
    };
    fence_talk(world, who, file);
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The player and `q` side on, a little behind the player and high enough to clear the
/// benches and the folk at the table, from the yard's side (east or south).
fn bones_pair(p: DVec3, q: DVec3) -> (DVec3, DVec3) {
    let p = DVec3::new(p.x, 0.0, p.z);
    let q = DVec3::new(q.x, 0.0, q.z);
    let back = (p - q).try_normalize().unwrap_or(DVec3::Z);
    let mut side = DVec3::new(back.z, 0.0, -back.x);
    if side.x + side.z < 0.0 {
        side = -side;
    }
    let mid = (p + q) * 0.5;
    (
        mid + side * 2.7 + back * 0.9 + DVec3::Y * 2.1,
        mid + DVec3::Y * 0.75,
    )
}

/// The player and whoever they are talking to (else the carter), side on.
fn bones_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "Ewan Dray".into());
    let q = bones_at(world, &who).unwrap_or(BONES_TABLE);
    bones_pair(p, q)
}

/// Halfbell's table from the room, the lantern and the shelf behind.
fn bones_table_view(_: &mut World) -> (DVec3, DVec3) {
    (
        BONES_TABLE + DVec3::new(2.1, 2.3, 1.9),
        BONES_TABLE + DVec3::new(-0.25, 0.55, -0.3),
    )
}

/// Evening: the carter at the cross, the player coming up to them.
fn bones_evening(world: &mut World) -> bool {
    stranger_put(world, "Ewan Dray", BONES_EWAN_CROSS, BONES_MEET);
    fence_put_player(world, BONES_MEET, BONES_EWAN_CROSS);
    case_show(world, None)
}

/// Night at Halfbell's (once: the clock jumps a frame later), everyone at the table.
fn bones_night(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 21.0);
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    bones_places(world);
    stranger_put(world, "Ewan Dray", BONES_EWAN, BONES_TABLE);
    fence_put_player(world, BONES_SEAT, BONES_MADDY);
    case_show(world, None)
}

/// A game, as the RPG's dice_won / dice_lost would tell it (SHOT-ONLY: written through the
/// story's API).
fn bones_game(world: &mut World, with: &str, record: &str, stake: u64, won: bool) {
    let _ = call_api(
        world,
        "story.bones",
        json!({"act": "played", "with": with, "record": record, "room": "halfbell.common",
               "stake": stake, "won": won}),
    );
}

/// One game won off Harl Brand (once), and the player's talk with them.
fn bones_harl(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        bones_game(world, "Harl Brand", "harl", 3, true);
    }
    bones_talk(world, "Harl Brand", BONES_HARL + DVec3::new(0.15, 0.6, 1.2))
}

/// Three games straight lost to the cook (once), the stakes 5, 4 and 6.
fn bones_three(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let _ = call_api(world, "story.stop", json!({}));
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        for stake in [5, 4, 6] {
            bones_game(world, "Maddy Croft", "maddy", stake, false);
        }
    }
    fence_put_player(world, BONES_SEAT, BONES_MADDY);
    case_show(world, None)
}

/// The watch at the guard room, and the player's word with them.
fn bones_corran(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Corran Pike", BONES_CORRAN, BONES_TABLE);
    bones_talk(world, "Corran Pike", DVec3::new(-1.3, 0.6, -2.3))
}

/// The book of games, the talk over.
fn bones_book(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "bones"
    };
    case_show(world, Some(panel))
}

/// The next morning's summons (once): the clock to a little after eleven, the reeve by the
/// cross, the player near it; the summoned walk there.
fn bones_summons(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 11.4);
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    stranger_put(world, "Aldous Penn", STRANGER_REEVE, FAIR_CROSS);
    stranger_put(
        world,
        "Imke Dunmore",
        FAIR_PILLORY + DVec3::new(-2.0, 0.0, 2.2),
        FAIR_PILLORY,
    );
    fence_put_player(world, BONES_AT_COURT, FAIR_CROSS);
    case_show(world, None)
}

/// Noon (once): the court sits.
fn bones_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        purge_pass_to(world, 12.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    fence_put_player(world, BONES_AT_COURT, FAIR_CROSS);
    case_show(world, None)
}

/// The cook in the pillory, and their dice hung round their neck on a cord (SHOT-ONLY: a prop
/// put on them once they are in it).
fn bones_pilloried(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let there = bones_at(world, "Maddy Croft").is_some_and(|at| {
        DVec3::new(at.x - FAIR_PILLORY.x, 0.0, at.z - FAIR_PILLORY.z).length() < 0.6
    });
    if !(engine_script::fair::in_pillory(world, "Maddy Croft") && there) {
        return false;
    }
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let neck = FAIR_PILLORY + DVec3::new(0.0, 0.0, 0.31);
        let mut parts = vec![(
            "Cord of the dice".to_string(),
            neck + DVec3::new(0.0, 0.82, 0.0),
            [0.36f32, 0.01, 0.01],
            0x2a1e14_u32,
        )];
        for k in 0..6 {
            let x = -0.15 + 0.06 * k as f64;
            parts.push((
                format!("Cord to die {}", k + 1),
                neck + DVec3::new(x, 0.79, 0.0),
                [0.006, 0.05, 0.006],
                0x2a1e14,
            ));
            parts.push((
                format!("False die {} round the neck", k + 1),
                neck + DVec3::new(x, 0.75, 0.01),
                [0.034, 0.034, 0.034],
                BONES_BONE,
            ));
        }
        for (name, at, size, hex) in parts {
            world.spawn((
                Name::new(name),
                Transform::from_translation(at),
                MeshRenderer::new(Shape::Cuboid { size }, StandardMaterial::hex(hex)),
            ));
        }
    }
    case_show(world, None)
}

/// The cook in the pillory, close.
fn bones_pillory_view(_: &mut World) -> (DVec3, DVec3) {
    (
        FAIR_PILLORY + DVec3::new(-1.0, 1.35, 2.9),
        FAIR_PILLORY + DVec3::new(0.0, 0.85, 0.0),
    )
}

/// The bones shots' moments (round 62).
fn bones_moments() -> Vec<LiveMoment> {
    vec![
        // Evening at the cross: the carter greets the stranger.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && bones_evening(w),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_00_first_night_in_the_valley",
            when: |w| {
                (purge_barked(w, "First night") || purge_barked(w, "New face"))
                    && case_since(w) > 1.0
                    || case_since(w) > 12.0
            },
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && bones_talk(w, "Ewan Dray", BONES_MEET),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Where does a body", None))
                    || case_since(w) > 25.0
            },
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_01_sit_in_with_us",
            when: |w| {
                (case_said(w, "Sit in with us") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 16.0
            },
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Lead on.", None) || case_since(w) > 25.0,
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_02_your_first_stake",
            when: |w| stranger_said(w, "5 chits", 14.0),
            camera: bones_talk_view,
            layout: story_layout,
        },
        // Night at Halfbell's: a game won off Harl, and Harl's dice thrown.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && bones_night(w),
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_03_halfbells_table",
            when: |w| case_since(w) > 2.0,
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| bones_harl(w),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Let me see your dice", None))
                    || case_since(w) > 25.0
            },
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_04_bone_same_as_anyones",
            when: |w| stranger_said(w, "30 throws each, and nothing", 14.0),
            camera: bones_talk_view,
            layout: story_layout,
        },
        // Three straight to the cook; the keeper says so.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && bones_three(w),
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_05_three_straight_to_the_cook",
            when: |w| {
                (purge_barked(w, "That's 3 straight") || purge_barked(w, "Maddy Croft's luck"))
                    && case_since(w) > 0.8
                    || case_since(w) > 12.0
            },
            camera: bones_table_view,
            layout: story_layout,
        },
        // The cook won't show their dice.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && bones_talk(w, "Maddy Croft", BONES_SEAT),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Let me see your dice", None))
                    || case_since(w) > 25.0
            },
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_06_touch_my_dice",
            when: |w| stranger_said(w, "Touch my dice", 14.0),
            camera: bones_talk_view,
            layout: story_layout,
        },
        // The watch has them off the table and throws them.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && bones_corran(w),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Maddy Croft's dice", None))
                    || case_since(w) > 25.0
            },
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_07_three_straight_to_them",
            when: |w| stranger_said(w, "3 straight to them", 14.0),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_08_thirty_throws_each",
            when: |w| stranger_said(w, "30 throws each, on the keeper", 14.0),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_09_answer_at_the_cross",
            when: |w| stranger_said(w, "They'll answer for it", 14.0),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && bones_book(w),
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_10_the_dice_tried",
            when: |w| case_since(w) > 2.0,
            camera: bones_table_view,
            layout: story_layout,
        },
        // The next noon at the cross.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && bones_summons(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 9.0 && bones_noon(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_11_charged_at_the_cross",
            when: |w| purge_barked(w, "Maddy Croft, you're charged") || case_since(w) > 10.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_12_i_threw_them_myself",
            when: |w| purge_barked(w, "I threw them myself") || case_since(w) > 14.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_13_pay_back_every_chit",
            when: |w| purge_barked(w, "Then pay back") || case_since(w) > 20.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_14_the_carter_named",
            when: |w| {
                purge_barked(w, "I only bought")
                    || purge_barked(w, "I never touched")
                    || case_since(w) > 26.0
            },
            camera: fair_cross_view,
            layout: story_layout,
        },
        // The pillory, the dice round the cook's neck.
        LiveMoment {
            name: "",
            when: |w| bones_pilloried(w) || case_since(w) > 40.0,
            camera: bones_pillory_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_15_dice_round_their_neck",
            when: |w| case_since(w) > 1.5,
            camera: bones_pillory_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| bones_book(w),
            camera: fair_pillory_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62_16_the_book_of_games",
            when: |w| case_since(w) > 2.0,
            camera: fair_pillory_view,
            layout: story_layout,
        },
    ]
}

/// Before this round: the same carter, table, cook, watch and noon, the story as it was (no
/// book of games, nobody brings anyone, nothing to ask of anyone's dice, no court).
fn bones_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && bones_evening(w),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 4.0 && bones_talk(w, "Ewan Dray", BONES_MEET),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62b_00_the_carter_at_the_cross",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && bones_night(w),
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && bones_three(w),
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62b_01_halfbells_table_nobody_keeps_count",
            when: |w| case_since(w) > 4.0,
            camera: bones_table_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && bones_talk(w, "Maddy Croft", BONES_SEAT),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62b_02_the_cook",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && bones_corran(w),
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62b_03_the_watch",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: bones_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && bones_summons(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 6.0 && bones_noon(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r62b_04_noon_no_court",
            when: |w| case_since(w) > 8.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------- Round 63: the healer and the beast

/// The sickness shots' SHOT-ONLY spots in the law shots' market yard: Una Vell's room against
/// the yard's brick back wall where Halfbell's corner stood in round 62 (a work table, a stool,
/// jars and a mortar, herbs hung from a rail, a shelf of jars, a cot), and on the green the
/// beast and those who see it.
const SICK_TABLE: DVec3 = DVec3::new(0.4, 0.0, -4.1);
const SICK_TABLE_H: f64 = 0.74;
const SICK_UNA: DVec3 = DVec3::new(0.4, 0.0, -5.0);
const SICK_SEAT: DVec3 = DVec3::new(0.4, 0.6, -3.2);
/// Where the bitten stand at the healer's in the morning.
const SICK_BITTEN: DVec3 = DVec3::new(-0.9, 0.0, -3.5);
/// The beast on the green at night, the one beside it, and two further off.
const SICK_BEAST: DVec3 = DVec3::new(-3.6, 0.0, 4.2);
const SICK_GERDA: DVec3 = DVec3::new(-2.5, 0.0, 3.3);
const SICK_HILD: DVec3 = DVec3::new(6.6, 0.0, 4.6);
const SICK_MERRIT: DVec3 = DVec3::new(8.9, 0.0, 1.4);
/// The morning: where the player watches the cross from, and where they meet the one who saw.
const SICK_AT_CROSS: DVec3 = DVec3::new(7.0, 0.6, 1.8);
const SICK_GERDA_DAY: DVec3 = DVec3::new(-0.5, 0.0, 2.6);
const SICK_BY_GERDA: DVec3 = DVec3::new(1.1, 0.6, 3.7);
const SICK_YARN: &str = "dialogue/shared/sick.yarn";

/// Una Vell's room (SHOT-ONLY): the work table, a stool, the mortar, jars, a cup of the cure, a
/// candle; herbs hung from a rail on the wall, a shelf of jars, a cot with a blanket, a basket,
/// a lantern on the wall.
fn sick_corner(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let wood = || StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let t = SICK_TABLE;
    let h = SICK_TABLE_H;
    let block = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    let jar = |r: f64, hh: f64| Shape::Cylinder {
        radius: r as f32,
        height: hh as f32,
        segments: 0,
    };
    bones_prop(
        world,
        editor,
        "Una's work table",
        t + DVec3::new(0.0, h - 0.03, 0.0),
        block(1.4, 0.06, 0.8),
        wood(),
    );
    for (i, x) in [-0.6f64, 0.6].into_iter().enumerate() {
        bones_prop(
            world,
            editor,
            &format!("Una's table leg {}", i + 1),
            t + DVec3::new(x, (h - 0.06) * 0.5, 0.0),
            block(0.07, h - 0.06, 0.66),
            wood(),
        );
    }
    bones_prop(
        world,
        editor,
        "Patient's stool",
        t + DVec3::new(0.0, 0.42, 0.72),
        jar(0.2, 0.05),
        wood(),
    );
    for k in 0..3 {
        let a = std::f64::consts::TAU * k as f64 / 3.0;
        bones_prop(
            world,
            editor,
            &format!("Stool leg {}", k + 1),
            t + DVec3::new(a.cos() * 0.13, 0.2, 0.72 + a.sin() * 0.13),
            block(0.04, 0.4, 0.04),
            wood(),
        );
    }
    let top = t.y + h;
    // The mortar and pestle, a bundle of herbs being cut, the cup of the cure.
    let mortar = DVec3::new(t.x - 0.25, top, t.z - 0.1);
    bones_prop(
        world,
        editor,
        "Mortar",
        mortar + DVec3::new(0.0, 0.05, 0.0),
        jar(0.075, 0.1),
        StandardMaterial::hex(0x8a8478),
    );
    bones_prop(
        world,
        editor,
        "Pestle",
        mortar + DVec3::new(0.03, 0.14, 0.0),
        block(0.025, 0.18, 0.025),
        StandardMaterial::hex(0x9a9488),
    );
    for k in 0..5 {
        bones_prop(
            world,
            editor,
            &format!("Cut herb {}", k + 1),
            DVec3::new(
                t.x + 0.05 + 0.03 * k as f64,
                top + 0.012,
                t.z + 0.05 - 0.02 * k as f64,
            ),
            block(0.18, 0.02, 0.02),
            StandardMaterial::hex(if k % 2 == 0 { 0x5a7a3a } else { 0x6a8a44 }),
        );
    }
    bones_prop(
        world,
        editor,
        "Cup of the cure",
        DVec3::new(t.x + 0.12, top + 0.05, t.z + 0.26),
        jar(0.04, 0.1),
        StandardMaterial::hex(0x6a5a48),
    );
    // Jars along the back of the table.
    for (k, (hex, r, hh)) in [
        (0x4a6a4a_u32, 0.05, 0.16),
        (0x6a4a2a, 0.045, 0.12),
        (0xa86a4a, 0.06, 0.14),
        (0x5a6a7a, 0.04, 0.18),
        (0x8a7a5a, 0.05, 0.1),
    ]
    .into_iter()
    .enumerate()
    {
        let at = DVec3::new(t.x + 0.12 + 0.11 * k as f64, top + hh * 0.5, t.z - 0.25);
        bones_prop(
            world,
            editor,
            &format!("Una's jar {}", k + 1),
            at,
            jar(r, hh),
            StandardMaterial::hex(hex),
        );
        bones_prop(
            world,
            editor,
            &format!("Una's jar {} cork", k + 1),
            at + DVec3::new(0.0, hh * 0.5 + 0.012, 0.0),
            jar(r * 0.6, 0.024),
            StandardMaterial::hex(0xb08a5a),
        );
    }
    // A tallow candle and its light.
    let candle = DVec3::new(t.x - 0.5, top, t.z + 0.15);
    bones_prop(
        world,
        editor,
        "Una's candle",
        candle + DVec3::new(0.0, 0.06, 0.0),
        jar(0.016, 0.12),
        StandardMaterial::hex(0xe8dcb0),
    );
    bones_prop(
        world,
        editor,
        "Una's candle flame",
        candle + DVec3::new(0.0, 0.135, 0.0),
        Shape::Sphere {
            radius: 0.012,
            segments: 0,
        },
        StandardMaterial::hex(0xffc060).with_emissive([1.0, 0.7, 0.3], 400.0),
    );
    editor::spawn_with(
        world,
        editor,
        "Una's candle light".into(),
        vec![(
            "PointLight",
            json!({"color": [1.0, 0.68, 0.36], "intensity_lm": 240.0, "range": 4.0,
                   "radius": 0.02}),
        )],
        Transform::from_translation(candle + DVec3::new(0.0, 0.18, 0.0)),
    );
    // Herbs hung to dry from a rail on the wall.
    let wall_z = -5.6;
    let rail = DVec3::new(t.x + 0.1, 2.05, wall_z + 0.1);
    bones_prop(
        world,
        editor,
        "Drying rail",
        rail,
        block(1.8, 0.05, 0.05),
        wood(),
    );
    for k in 0..8 {
        let x = -0.8 + 0.23 * k as f64;
        let len = 0.26 + 0.05 * ((k * 7) % 3) as f64;
        let hex = [0x6a7a3a_u32, 0x8a7a4a, 0x5a6a34, 0x9a8a5a][k % 4];
        bones_prop(
            world,
            editor,
            &format!("Drying herbs {}", k + 1),
            rail + DVec3::new(x, -0.04 - len * 0.5, 0.0),
            block(0.09, len, 0.07),
            StandardMaterial::hex(hex),
        );
    }
    // The shelf of jars.
    let shelf = DVec3::new(-1.55, 1.45, wall_z + 0.12);
    bones_prop(
        world,
        editor,
        "Una's shelf",
        shelf,
        block(1.1, 0.04, 0.22),
        wood(),
    );
    for k in 0..7 {
        let hex = [0x4a6a4a_u32, 0xa86a4a, 0x6a4a2a, 0x5a6a7a][k % 4];
        bones_prop(
            world,
            editor,
            &format!("Shelf jar {}", k + 1),
            shelf + DVec3::new(-0.45 + 0.15 * k as f64, 0.09, 0.0),
            jar(0.045, 0.14),
            StandardMaterial::hex(hex),
        );
    }
    // The cot along the wall, a blanket and a pillow.
    let cot = DVec3::new(-2.0, 0.0, -4.55);
    bones_prop(
        world,
        editor,
        "Una's cot",
        cot + DVec3::new(0.0, 0.17, 0.0),
        block(1.85, 0.12, 0.78),
        wood(),
    );
    for (k, (x, z)) in [(-0.85, -0.33), (0.85, -0.33), (-0.85, 0.33), (0.85, 0.33)]
        .into_iter()
        .enumerate()
    {
        bones_prop(
            world,
            editor,
            &format!("Cot leg {}", k + 1),
            cot + DVec3::new(x, 0.06, z),
            block(0.06, 0.12, 0.06),
            wood(),
        );
    }
    bones_prop(
        world,
        editor,
        "Cot blanket",
        cot + DVec3::new(0.1, 0.26, 0.0),
        block(1.6, 0.06, 0.74),
        StandardMaterial::hex(0xa89878),
    );
    bones_prop(
        world,
        editor,
        "Cot pillow",
        cot + DVec3::new(-0.75, 0.3, 0.0),
        block(0.3, 0.1, 0.5),
        StandardMaterial::hex(0xd8d0bc),
    );
    bones_prop(
        world,
        editor,
        "Herb basket",
        DVec3::new(1.6, 0.14, -5.0),
        jar(0.24, 0.28),
        StandardMaterial::hex(0x8a6a3a),
    );
    for k in 0..4 {
        bones_prop(
            world,
            editor,
            &format!("Basket herbs {}", k + 1),
            DVec3::new(1.52 + 0.06 * k as f64, 0.31, -5.02 + 0.03 * (k % 2) as f64),
            block(0.05, 0.14, 0.05),
            StandardMaterial::hex(0x5a7a3a),
        );
    }
    let lantern = DVec3::new(t.x + 1.0, 2.1, wall_z + 0.14);
    bones_prop(
        world,
        editor,
        "Una's lantern",
        lantern,
        block(0.16, 0.24, 0.16),
        StandardMaterial::hex(0xffc070).with_emissive([1.0, 0.66, 0.3], 60.0),
    );
    editor::spawn_with(
        world,
        editor,
        "Una's lantern light".into(),
        vec![(
            "PointLight",
            json!({"color": [1.0, 0.66, 0.34], "intensity_lm": 600.0, "range": 7.0,
                   "radius": 0.06}),
        )],
        Transform::from_translation(lantern + DVec3::new(0.0, -0.1, 0.25)),
    );
}

/// Fenwick Marsh, the Valley's crier (talker, stand-in body), by the cross.
fn sick_folk(world: &mut World, editor: &mut Editor) {
    let feet = FAIR_CROSS + DVec3::new(1.4, 0.0, 1.2);
    let d = DVec3::new(FAIR_CROSS.x - feet.x, 0.0, FAIR_CROSS.z - feet.z);
    let e = editor::spawn_with(
        world,
        editor,
        "Fenwick Marsh".into(),
        vec![("Talk", json!({"tags": ["elder"]}))],
        Transform::from_translation(feet)
            .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32)),
    );
    world.spawn((
        Name::new("Fenwick Marsh (stand-in body)"),
        Transform::from_xyz(0.0, 0.6, 0.0),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x6a6a5a),
        ),
        ChildOf(e),
    ));
}

/// Morning at the healer's: Una at her table.
fn sick_places(world: &mut World) {
    stranger_put(world, "Una Vell", SICK_UNA, SICK_TABLE + DVec3::Z);
    stranger_put(
        world,
        "Aldous Penn",
        BONES_AWAY + DVec3::X * 2.0,
        BONES_AWAY,
    );
}

/// What ails the player and their chits, as the RPG's sheet would (SHOT-ONLY): rot lung that
/// shows and wolf fever that doesn't yet, fifty chits; `rpg.cure` and `rpg.afflictions` as
/// engine_rpg answers them, `rpg.pay` and `rpg.give` counted.
#[derive(Resource, Clone)]
struct SickStandIn(Value);

fn sick_stand_in_rpg(world: &mut World) {
    world.insert_resource(SickStandIn(json!({
        "chits": 50,
        "held": [
            {"id": "rot_lung", "name": "Rot lung", "class": "disease", "shown": true, "chits": 30},
            {"id": "wolf_fever", "name": "Wolf fever", "class": "disease", "shown": false, "chits": 60}
        ]
    })));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.afflictions", "SHOT-ONLY stand-in", "{}", |w, _| {
        Ok(json!({"held": w.resource::<SickStandIn>().0["held"].clone()}))
    });
    apis.register("rpg.cure", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<SickStandIn>();
        if args["force"] == true {
            let id = args["id"].clone();
            if let Some(h) = s.0["held"].as_array_mut() {
                h.retain(|x| x["id"] != id);
            }
            return Ok(json!({"ok": true}));
        }
        let held = s.0["held"].as_array().cloned().unwrap_or_default();
        let (mut can, mut price) = (Vec::new(), 0u64);
        for h in &held {
            let c = h["chits"].as_u64().unwrap_or(0);
            if c > 0 && h["class"] != "affliction" {
                price += c;
                can.push(
                    json!({"id": h["id"], "name": h["name"], "chits": c, "shown": h["shown"]}),
                );
            }
        }
        let have = s.0["chits"].as_u64().unwrap_or(0);
        if args["ask"] == true {
            return Ok(json!({"ok": true, "asked": true, "can": can, "cannot": [],
                             "price": price, "have": have}));
        }
        if have < price {
            return Ok(json!({"ok": false, "why": format!("{price} chits, and you have {have}")}));
        }
        s.0["chits"] = json!(have - price);
        s.0["held"] = json!([]);
        Ok(json!({"ok": true, "price": price}))
    });
    apis.register("rpg.pay", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<SickStandIn>();
        let have = s.0["chits"].as_u64().unwrap_or(0);
        let want = args["amount"].as_u64().unwrap_or(0);
        if want > have {
            return Ok(json!({"ok": false, "why": "You haven't the chits."}));
        }
        s.0["chits"] = json!(have - want);
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<SickStandIn>();
        if args["item"] == "chit" {
            let n = s.0["chits"].as_u64().unwrap_or(0) + args["count"].as_u64().unwrap_or(1);
            s.0["chits"] = json!(n);
        }
        Ok(json!({"ok": true}))
    });
}

/// `editor --headless --size 2560x1440 --shots <dir> --script sick`: round 63, the healer's
/// hands and the beast in the lanes, in the law shots' market yard with Una Vell's room against
/// its back wall (SHOT-ONLY). The player comes to the healer with a cough: Una names the rot
/// lung, finds the wolf fever that hasn't shown yet, and asks 90 chits; the player has 50, so
/// it is half now and the rest in three days (Bologna, 1326). That night the beast comes on the
/// green (SHOT-ONLY: a stand-in beast over the player, and the RPG's change, beast_seen and
/// change_end written as it writes them): Gerda Lowe is beside it and sees whose face it had,
/// Hild Saddler and Merrit Penn see a beast. At the morning bell the two tell it at the cross,
/// Fenwick Marsh cries a chit a house for its head and the reeve puts the watch out; Gerda,
/// who thinks well of the player (SHOT-ONLY: the RPG's regard set), keeps it and comes to say
/// so. Ama Brisk, fed on in her sleep (the RPG's fed written), comes to Una with two marks at
/// the throat. Then the panel. `sick_before`: the same yard and steps, the story as it was.
pub fn sick_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            fair_props(world, editor);
            stranger_folk(world, editor);
            sick_corner(world, editor);
            sick_folk(world, editor);
            sick_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.5;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64 + 2, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        warrant_stand_in_rpg(world);
        sick_stand_in_rpg(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "quiet", "quiet": true}),
        );
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.bones", json!({"act": "quiet", "quiet": true}));
        let healer = SICK_TABLE + DVec3::new(-1.3, 0.0, 0.6);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "court": [c.x, c.y, c.z], "healer": [healer.x, healer.y, healer.z]}),
        ] {
            let _ = call_api(world, "story.sick", args);
        }
        fence_put_player(world, SICK_SEAT + DVec3::new(2.5, 0.0, 3.0), SICK_UNA);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        sick_before_moments()
    } else {
        sick_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(2.5, 2.8, -1.0), SICK_TABLE),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..4800 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The shared talk with `who`, the player put at `me` before them; the Story tab on sick.yarn
/// once this round's (before it, the shared talk).
fn sick_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    fence_put_player(world, me, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        SICK_YARN
    };
    fence_talk(world, who, file);
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The player and whoever they are talking to (else the healer), side on.
fn sick_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "Una Vell".into());
    let q = bones_at(world, &who).unwrap_or(SICK_UNA);
    bones_pair(p, q)
}

/// Una's room from the yard, the herbs on the wall, the cot and the shelf.
fn sick_room_view(_: &mut World) -> (DVec3, DVec3) {
    (
        SICK_TABLE + DVec3::new(2.3, 2.2, 2.4),
        SICK_TABLE + DVec3::new(-0.6, 0.75, -0.5),
    )
}

/// The green at night: the beast, the one beside it, and the two further off.
fn sick_green_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(2.4, 4.2, 12.6), DVec3::new(1.6, 0.6, 3.4))
}

/// The beast close, three-quarters from the front, Gerda beyond it and the lit wall behind.
fn sick_beast_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(0.3, 1.75, 8.7), DVec3::new(-2.9, 1.15, 4.0))
}

/// The one who saw and the player on the green, side on.
fn sick_gerda_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Gerda Lowe").unwrap_or(SICK_GERDA_DAY);
    bones_pair(p, q)
}

/// Morning: the player comes to the healer's door.
fn sick_morning(world: &mut World) -> bool {
    sick_places(world);
    fence_put_player(world, SICK_SEAT + DVec3::new(1.6, 0.0, 1.4), SICK_UNA);
    case_show(world, None)
}

/// The healer's book, the talk over.
fn sick_book(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "sick"
    };
    case_show(world, Some(panel))
}

/// Everyone with a talk but `keep` sent far off (out of sight and out of the beast's reach).
fn sick_clear(world: &mut World, keep: &[&str]) {
    let names: Vec<String> = world
        .query::<(&Name, &engine_script::quest_world::Talk)>()
        .iter(world)
        .map(|(n, _)| n.as_str().to_string())
        .filter(|n| !keep.contains(&n.as_str()))
        .collect();
    for (i, n) in names.iter().enumerate() {
        let at = DVec3::new(70.0 + 2.0 * i as f64, 0.0, -70.0);
        stranger_put(world, n, at, at + DVec3::Z);
    }
}

/// The beast (SHOT-ONLY): a hunched dark body over the player, two red eyes, a red light.
fn sick_beast_props(world: &mut World, at: DVec3, toward: DVec3) {
    let d = DVec3::new(toward.x - at.x, 0.0, toward.z - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let yaw = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
    let lean = Quat::from_rotation_x(-0.32);
    let base = DVec3::new(at.x, 0.0, at.z);
    world.spawn((
        Name::new("The beast (stand-in body)"),
        Transform::from_translation(base + DVec3::new(0.0, 1.0, 0.0) + d * 0.12)
            .with_rotation(yaw * lean),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.46,
                height: 2.0,
                segments: 0,
            },
            StandardMaterial::hex(0x463c32),
        ),
    ));
    world.spawn((
        Name::new("The beast's shoulders"),
        Transform::from_translation(base + DVec3::new(0.0, 1.55, 0.0) + d * 0.32)
            .with_rotation(yaw),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [1.15, 0.42, 0.62],
            },
            StandardMaterial::hex(0x3c332b),
        ),
    ));
    let side = DVec3::new(d.z, 0.0, -d.x);
    for (k, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        world.spawn((
            Name::new(format!("The beast's eye {}", k + 1)),
            Transform::from_translation(
                base + DVec3::new(0.0, 1.86, 0.0) + d * 0.62 + side * s * 0.11,
            ),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.035,
                    segments: 0,
                },
                StandardMaterial::hex(0xff3020).with_emissive([1.0, 0.15, 0.08], 900.0),
            ),
        ));
    }
    world.spawn((
        Name::new("The beast's light"),
        Transform::from_translation(base + DVec3::new(0.0, 1.9, 0.0) + d * 0.9),
        engine::render::PointLight {
            color: [1.0, 0.18, 0.1],
            intensity_lm: 900.0,
            range: 7.0,
            radius: 0.1,
        },
    ));
}

/// Lanterns on the green at night (SHOT-ONLY): one at the laundress's door, one by the stall.
fn sick_night_lights(world: &mut World) {
    for (name, at) in [
        (
            "Lantern at the laundress's door",
            DVec3::new(-2.3, 2.1, 2.5),
        ),
        ("Lantern by the stall", DVec3::new(7.4, 2.1, 3.2)),
    ] {
        world.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.16, 0.24, 0.16],
                },
                StandardMaterial::hex(0xffc070).with_emissive([1.0, 0.66, 0.3], 60.0),
            ),
        ));
        world.spawn((
            Name::new(format!("{name} light")),
            Transform::from_translation(at + DVec3::new(0.0, -0.1, 0.2)),
            engine::render::PointLight {
                color: [1.0, 0.66, 0.34],
                intensity_lm: 700.0,
                range: 8.0,
                radius: 0.06,
            },
        ));
    }
}

fn sick_event(world: &mut World, kind: &str, target: Option<Entity>, amount: f64) {
    let me = engine_script::quest_world::player(world);
    world.write_message(engine::world::StoryEvent {
        kind: kind.into(),
        actor: me,
        target,
        item: if kind == "fed" {
            "vampirism".into()
        } else {
            "lycanthropy".into()
        },
        place: String::new(),
        amount,
    });
}

/// Night on the green (once: the clock jumps, then the beast comes): Gerda by the beast,
/// Hild and Merrit further off, everyone else away; the RPG's change and beast_seen written.
fn sick_night(world: &mut World) -> bool {
    use engine::world::{Regard, RegardTier};
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static CAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 22.0);
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    if !CAME.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sick_clear(world, &["Gerda Lowe", "Hild Saddler", "Merrit Penn"]);
        stranger_put(world, "Gerda Lowe", SICK_GERDA, SICK_BEAST);
        stranger_put(world, "Hild Saddler", SICK_HILD, SICK_BEAST);
        stranger_put(world, "Merrit Penn", SICK_MERRIT, SICK_BEAST);
        fence_put_player(world, SICK_BEAST + DVec3::Y * 0.6, SICK_GERDA);
        // Gerda thinks well of the player (SHOT-ONLY: as the RPG's reputation would have it).
        if let (Some(me), Some(e)) = (
            engine_script::quest_world::player(world),
            named_entity(world, "Gerda Lowe"),
        ) {
            world.entity_mut(e).insert(Regard {
                of: me,
                value: 40,
                tier: RegardTier::Respected,
                fears: false,
            });
        }
        sick_beast_props(world, SICK_BEAST, SICK_HILD);
        sick_night_lights(world);
        sick_event(world, "change", None, 1.0);
        sick_event(world, "beast_seen", None, 3.0);
    }
    case_show(world, None)
}

/// An hour on, the beast gone back (the RPG's change_end), the panel on the night.
fn sick_night_ends(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sick_event(world, "change_end", None, 0.0);
    }
    let panel = if case_before(world) {
        "conversation"
    } else {
        "sick"
    };
    case_show(world, Some(panel))
}

/// The morning bell (once: the clock jumps, the beast's props go): those who saw at the cross,
/// the crier and the reeve by it, the player near; the night told.
fn sick_bell(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 8.05);
        let gone: Vec<Entity> = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .filter(|(_, n)| {
                n.as_str().starts_with("The beast") || n.as_str().starts_with("Lantern ")
            })
            .map(|(e, _)| e)
            .collect();
        for e in gone {
            if let Ok(ent) = world.get_entity_mut(e) {
                ent.despawn();
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    if !TOLD.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let c = FAIR_CROSS;
        stranger_put(world, "Hild Saddler", c + DVec3::new(-1.2, 0.0, 1.6), c);
        stranger_put(world, "Merrit Penn", c + DVec3::new(0.2, 0.0, 2.1), c);
        stranger_put(world, "Fenwick Marsh", c + DVec3::new(1.5, 0.0, 1.1), c);
        // The watchman who saw it from the stall tells it first: in sight of the camera.
        stranger_put(world, "Watchman Aldo", c + DVec3::new(-2.0, 0.0, 0.6), c);
        stranger_put(world, "Aldous Penn", STRANGER_REEVE, c);
        stranger_put(world, "Gerda Lowe", SICK_GERDA_DAY, c);
        stranger_put(world, "Una Vell", SICK_UNA, SICK_TABLE + DVec3::Z);
        stranger_put(world, "Ama Brisk", SICK_BITTEN, SICK_UNA);
        fence_put_player(world, SICK_AT_CROSS, c);
        let _ = call_api(world, "story.sick", json!({"act": "tell"}));
    }
    case_show(world, None)
}

/// The player crosses the green by the one who saw, who has their word.
fn sick_by_gerda(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Gerda Lowe", SICK_GERDA_DAY, SICK_BY_GERDA);
    fence_put_player(world, SICK_BY_GERDA, SICK_GERDA_DAY);
    case_show(world, None)
}

/// Ama Brisk fed on in her sleep last night (once: the RPG's fed written), at the healer's
/// with the marks.
fn sick_marks(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Una Vell", SICK_UNA, SICK_BITTEN);
    stranger_put(world, "Ama Brisk", SICK_BITTEN, SICK_UNA);
    fence_put_player(world, SICK_SEAT + DVec3::new(1.6, 0.0, 1.4), SICK_UNA);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sick_clear(world, &["Una Vell", "Ama Brisk"]);
        let ama = named_entity(world, "Ama Brisk");
        sick_event(world, "fed", ama, 9.0);
        stranger_settle(world);
        return false;
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.sick", json!({"act": "bites"}));
    case_show(world, None)
}

/// True once one of `needles` has stood barked for `frames` frames (its bubble drawn by then).
fn sick_barked_frames(world: &mut World, needles: &[&str], frames: u32) -> bool {
    static SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !needles.iter().any(|n| purge_barked(world, n)) {
        return false;
    }
    SEEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 >= frames
}

/// The sickness shots' moments (round 63).
fn sick_moments() -> Vec<LiveMoment> {
    vec![
        // Morning at the healer's.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && sick_morning(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_00_the_healers_room",
            when: |w| case_since(w) > 2.0,
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| sick_talk(w, "Una Vell", SICK_SEAT),
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_01_somethings_wrong_with_me",
            when: |w| standing_greeted(w) && case_since(w) > 3.0,
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Something's wrong with me.", None) || case_since(w) > 25.0,
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_02_what_shows_and_what_hasnt",
            when: |w| {
                (case_said(w, "90 chits") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 18.0
            },
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Half now", None) || case_since(w) > 25.0,
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_03_half_now_the_rest_when_well",
            when: |w| stranger_said(w, "Half now, then", 14.0),
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && sick_book(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_04_the_healers_book",
            when: |w| case_since(w) > 2.0,
            camera: sick_room_view,
            layout: story_layout,
        },
        // Night on the green: the beast.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && sick_night(w),
            camera: sick_beast_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_05_the_beast_on_the_green",
            when: |w| case_since(w) > 2.5,
            camera: sick_beast_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_night_ends(w),
            camera: sick_green_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_06_who_saw_what",
            when: |w| case_since(w) > 2.0,
            camera: sick_green_view,
            layout: story_layout,
        },
        // The morning bell at the cross.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_bell(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_07_seen_in_the_lanes",
            when: |w| {
                sick_barked_frames(w, &["It was ", "Big as a pony", "I heard it"], 3)
                    || case_since(w) > 14.0
            },
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_08_a_chit_from_every_house",
            when: |w| purge_barked(w, "Hear the reeve! A beast") || case_since(w) > 20.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_09_doors_barred_at_dark",
            when: |w| purge_barked(w, "Doors barred at dark") || case_since(w) > 26.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        // The one who saw.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && sick_by_gerda(w),
            camera: sick_gerda_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_10_a_word_somewhere_quiet",
            when: |w| {
                (purge_barked(w, "A word, when") && case_since(w) > 0.8) || case_since(w) > 12.0
            },
            camera: sick_gerda_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && sick_talk(w, "Gerda Lowe", SICK_BY_GERDA),
            camera: sick_gerda_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "You wanted a word?", None))
                    || case_since(w) > 25.0
            },
            camera: sick_gerda_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_11_ive_told_nobody",
            when: |w| {
                (case_said(w, "But be far from here") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 18.0
            },
            camera: sick_gerda_view,
            layout: story_layout,
        },
        // The bitten at the healer's.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_marks(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_12_two_marks_at_the_throat",
            when: |w| {
                (purge_barked(w, "Two marks, close together") && case_since(w) > 0.8)
                    || case_since(w) > 14.0
            },
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && sick_book(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63_13_the_beast_and_the_bitten",
            when: |w| case_since(w) > 2.0,
            camera: sick_room_view,
            layout: story_layout,
        },
    ]
}

/// Before this round: the same room, beast, cross and bitten, the story as it was (no healer's
/// look, nobody tells of the beast, nothing cried, nobody comes with marks).
fn sick_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && sick_morning(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && sick_talk(w, "Una Vell", SICK_SEAT),
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63b_00_the_healer",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: sick_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_night(w),
            camera: sick_beast_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63b_01_the_beast_nobody_minds",
            when: |w| case_since(w) > 3.0,
            camera: sick_beast_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_night_ends(w),
            camera: sick_green_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_bell(w),
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63b_02_morning_nothing_cried",
            when: |w| case_since(w) > 8.0,
            camera: fair_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && sick_marks(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r63b_03_nobody_comes_with_marks",
            when: |w| case_since(w) > 6.0,
            camera: sick_room_view,
            layout: story_layout,
        },
    ]
}
