//! The Records tab: the game's data (items, people, loot lists, origins, quests and every other
//! record kind) edited without code, over engine_world's records (E1) and the quest files.
//!
//! Left, the kinds with their counts, the load order (each file Master or Plugin, the active
//! one starred: the Creation Kit's Data window) and Problems. In the middle, the chosen kind as a
//! table (Unreal's Data Table: a row per record, its common fields as columns, sorted by any of
//! them), with how many things use each record (the Creation Kit's "Users") and the file that
//! last changed it. Right, the record: its fields to edit, a reference as a list of the records
//! of its kind with a jump to the one it names and a red mark when it names none, the file that
//! set each field, and when plugins change it, every file's value side by side, the winner green
//! and a conflict red (xEdit's view). Below, Used by (the Creation Kit's Use Info, also scenes
//! and scripts), what it links to, its loot rolled at a level, and ⏵ Play from here.
//!
//! Edits are drafts (marked ⏺) until Save writes them into the active file: a plugin gets only
//! the fields that changed, a master file only that line (see [`crate::records`]). New, Copy and
//! Delete write at once. Files changed outside the editor are read again within a second.
//!
//! The table is also a spreadsheet ([`crate::sheet_ui`]): double-click a cell to type into it,
//! pick rows with Ctrl/Shift+click to change a field on all of them, send a kind out as CSV and
//! read it back, and see every unsaved change in one view.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, vec2};
use engine::prelude::*;
use engine::world::records::Records;
use serde_json::{Map, Value};

use crate::editor::{self, Editor, Tab};
use crate::records::{self, Catalog, Change, EDITOR_PLUGIN, Link, Rec};
use crate::sheet;
use crate::sheet_ui::{self, Bulk, CellEdit, Conflict, Key, Sheets};
use crate::theme;

/// Kinds listed even before any record of them exists (the brief's five).
const WANTED: [&str; 5] = ["person", "item", "loot", "origin", "quest"];

const ROW_H: f32 = 22.0;
/// Columns a kind's table shows beside id, name, users and file.
const MAX_COLUMNS: usize = 6;

/// xEdit's colors: an override that wins (green on yellow), a value a later file replaced
/// (dim), a conflict (red).
const OVERRIDE_BG: Color32 = Color32::from_rgb(0x3a, 0x36, 0x16);
pub(crate) const WINNER: Color32 = Color32::from_rgb(0x7c, 0xd9, 0x7a);
pub(crate) const CONFLICT: Color32 = Color32::from_rgb(0xf0, 0x5a, 0x5a);
const CONFLICT_BG: Color32 = Color32::from_rgb(0x46, 0x1c, 0x1c);
pub(crate) const DRAFT: Color32 = Color32::from_rgb(0xf5, 0xc5, 0x4a);

/// What the table shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Kind(String),
    /// The records one file adds or changes.
    File(String),
    Problems,
    /// Every unsaved edit, new record and sheet conflict.
    Changes,
    /// Items charted, loot rolled, origins compared.
    Balance,
    /// The story's places on the Valley map.
    Places,
    /// What the records, quests and dialogue still fake.
    StandIns,
    /// Who fights whom: the people's factions and the quests' fights.
    Factions,
    /// The great continent: regions, their ground and levels, over the painted map.
    World,
    /// The plugins in load order: what each adds, changes and deletes, and who wins.
    Mods,
}

/// A record's fields in each file that names it (None: the file says nothing of it).
type PerFile = Vec<(String, Option<Map<String, Value>>)>;

#[derive(Resource)]
pub struct RecordsTab {
    pub(crate) catalog: Option<Catalog>,
    /// What the catalog was built from (records' files and count) and the files' times.
    built_from: (usize, usize, usize),
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
    next_poll: f64,
    pub view: View,
    pub search: String,
    pub selected: Option<(String, String)>,
    sort: Option<(String, bool)>,
    /// Edited, unsaved fields by record.
    pub drafts: BTreeMap<(String, String), Map<String, Value>>,
    /// The file edits are saved into.
    pub active: String,
    /// The selected record's fields in each file that names it.
    per_file: Option<((String, String), PerFile)>,
    pub loot_level: u32,
    /// The skill editor's climb choices and picked perk.
    pub skill: crate::skills_ui::SkillState,
    /// Loot lists and skills shown as plain fields instead of their own editors.
    pub raw_fields: bool,
    /// The id typed for ➕ New, and for 📋 Copy.
    new_id: Option<String>,
    copy_id: Option<String>,
    /// A message and until when it shows, and whether it is an error.
    status: Option<(String, f64, bool)>,
    back: Vec<(String, String)>,
    /// Play from here only says what it would run (shot scripts).
    pub dry_run: bool,
    /// A new field's name, typed under the fields.
    new_field: String,
    /// Things to do at the next frame (shot scripts ask here).
    pub pending: Vec<Act>,
    /// People: everyone's day on one chart instead of the table, at this hour.
    pub people_days: bool,
    pub hour: f32,
    /// The block chosen in the person's day.
    pub block: Option<usize>,
    /// Place ids people can be at.
    places: Vec<String>,
    /// Rows picked for a bulk change or a copy (Ctrl/Shift+click), and where Shift starts.
    pub picked: BTreeSet<Key>,
    anchor: Option<Key>,
    /// The table cell being typed into.
    pub cell: Option<CellEdit>,
    /// The change the bulk bar previews.
    pub bulk: Option<Bulk>,
    /// Cells a sheet and the editor both changed, to decide.
    pub conflicts: Vec<Conflict>,
    /// Records a sheet brought that don't exist yet; Save makes them.
    pub new_rows: BTreeMap<Key, Map<String, Value>>,
    /// Cells of the last sheet read back that couldn't be read.
    pub import_errors: Vec<String>,
    /// The columns chosen for each kind's table (default: its commonest fields).
    pub columns: BTreeMap<String, Vec<String>>,
    pub sheets: Sheets,
    /// The rows last copied, which a paste of them is weighed against.
    pub clip_base: Option<(String, sheet::Rows)>,
    /// Text for the clipboard at the end of the frame.
    clipboard: Option<String>,
    pub balance: crate::balance_ui::BalanceState,
    pub places_map: crate::places_ui::PlacesState,
    pub world_map: crate::continent_ui::WorldState,
    pub mods: crate::mods_ui::ModsState,
    pub standins: crate::standins_ui::StandinsState,
    /// The origin editor's "Try it" picks, and the origin the keepsake editor tries.
    pub try_state: crate::creation_ui::TryState,
    pub try_origin: String,
    /// Counts the catalog's rebuilds, so cached sums know when records changed.
    pub generation: u64,
}

impl Default for RecordsTab {
    fn default() -> Self {
        Self {
            catalog: None,
            built_from: (0, 0, 0),
            stamps: Vec::new(),
            next_poll: 0.0,
            view: View::Kind("item".into()),
            search: String::new(),
            selected: None,
            sort: None,
            drafts: BTreeMap::new(),
            active: EDITOR_PLUGIN.into(),
            per_file: None,
            loot_level: 5,
            skill: Default::default(),
            raw_fields: false,
            new_id: None,
            copy_id: None,
            status: None,
            back: Vec::new(),
            dry_run: false,
            new_field: String::new(),
            pending: Vec::new(),
            people_days: false,
            hour: 19.0,
            block: None,
            places: Vec::new(),
            picked: BTreeSet::new(),
            anchor: None,
            cell: None,
            bulk: None,
            conflicts: Vec::new(),
            new_rows: BTreeMap::new(),
            import_errors: Vec::new(),
            columns: BTreeMap::new(),
            sheets: Sheets::default(),
            clip_base: None,
            clipboard: None,
            balance: Default::default(),
            places_map: Default::default(),
            world_map: Default::default(),
            mods: Default::default(),
            standins: Default::default(),
            try_state: Default::default(),
            try_origin: String::new(),
            generation: 0,
        }
    }
}

impl RecordsTab {
    /// A record as loaded (not the draft).
    pub fn record(&self, kind: &str, id: &str) -> Option<&Rec> {
        self.catalog.as_ref()?.get(kind, id)
    }
}

pub(crate) fn kind_title(kind: &str) -> String {
    match kind {
        "person" => "People".into(),
        "item" => "Items".into(),
        "loot" => "Loot lists".into(),
        "origin" => "Origins".into(),
        "quest" => "Quests".into(),
        "skill" => "Skills".into(),
        "keepsake" => "Keepsakes".into(),
        k => {
            let p = crate::inspector::pretty(k);
            if p.ends_with('s') {
                p
            } else if let Some(stem) = p.strip_suffix('y')
                && !stem.ends_with(['a', 'e', 'o', 'u'])
            {
                format!("{stem}ies")
            } else {
                format!("{p}s")
            }
        }
    }
}

pub(crate) fn kind_icon(kind: &str) -> &'static str {
    match kind {
        k if records::PEOPLE_KINDS.contains(&k) => "👤",
        "item" => "🗡",
        "loot" => "🎲",
        "origin" => "🏠",
        "quest" => "📜",
        "skill" => "📈",
        "keepsake" => "💍",
        "notice" => "📌",
        _ => "📄",
    }
}

fn now(world: &World) -> f64 {
    editor::now(world)
}

/// Read every record and quest again (after the engine reloaded the records).
pub fn rebuild(world: &mut World, tab: &mut RecordsTab) {
    tab.generation += 1;
    let root = records::records_root(world);
    if world.get_resource::<Records>().is_none() {
        world.insert_resource(Records::default());
    }
    let (quests, quest_errors) = records::load_quests(&root);
    let texts = records::load_texts(&root, Path::new("scenes"));
    let recs = world.resource::<Records>();
    let mut catalog = Catalog::build(recs, quests, &texts);
    catalog.errors.extend(quest_errors);
    // The game's own reading of them: a field of the wrong type is a problem the engine finds
    // only when it builds its typed view.
    if engine_rpg::RpgRecords::present_in(recs) {
        for p in engine_rpg::RpgRecords::from_records(recs).problems {
            if let Some((head, why)) = p.split_once(": ")
                && let Some((kind, id)) = head.split_once('.')
                && catalog.get(kind, id).is_some()
            {
                catalog
                    .type_problems
                    .entry(format!("{kind}.{id}"))
                    .or_default()
                    .push(why.to_string());
            }
        }
    }
    for kind in records::PEOPLE_KINDS {
        let found: Vec<(String, Vec<String>)> = catalog
            .of_kind(kind)
            .filter_map(|r| {
                Some((
                    r.reference(),
                    crate::people_ui::day_problems(r.data.get("day")?),
                ))
            })
            .filter(|(_, p)| !p.is_empty())
            .collect();
        catalog.day_problems.extend(found);
    }
    tab.places = crate::people_ui::known_places(&root, &catalog);
    tab.built_from = (recs.files.len(), recs.len(), recs.errors.len());
    let mut watched: Vec<PathBuf> = recs.files.iter().map(|f| root.join(f)).collect();
    watched.extend(
        catalog
            .recs
            .values()
            .filter_map(|r| r.quest_file.as_ref().map(|f| root.join(f))),
    );
    watched.push(root.join("plugins").join("load_order.txt"));
    watched.push(root.join(&tab.active));
    tab.stamps = watched
        .into_iter()
        .map(|p| {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            (p, t)
        })
        .collect();
    tab.per_file = None;
    // Drafts of records that are gone go with them.
    tab.drafts.retain(|(k, id), _| catalog.get(k, id).is_some());
    tab.catalog = Some(catalog);
}

/// Load every record from disk again (the engine's records too), then rebuild.
pub fn reload(world: &mut World, tab: &mut RecordsTab) {
    engine::world::records::reload(world);
    rebuild(world, tab);
}

fn poll(world: &mut World, tab: &mut RecordsTab) {
    let t = now(world);
    let records_now = world
        .get_resource::<Records>()
        .map(|r| (r.files.len(), r.len(), r.errors.len()));
    if tab.catalog.is_none() || records_now.is_some_and(|n| n != tab.built_from) {
        rebuild(world, tab);
        return;
    }
    if t < tab.next_poll {
        return;
    }
    tab.next_poll = t + 1.0;
    let changed = tab
        .stamps
        .iter()
        .any(|(p, was)| std::fs::metadata(p).and_then(|m| m.modified()).ok() != *was);
    if changed {
        reload(world, tab);
        say(tab, t, "Records changed on disk: read again", false);
    }
}

fn say(tab: &mut RecordsTab, now: f64, text: impl Into<String>, error: bool) {
    tab.status = Some((text.into(), now + if error { 8.0 } else { 4.0 }, error));
}

pub fn panel(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let mut tab = world.remove_resource::<RecordsTab>().unwrap_or_default();
    poll(world, &mut tab);
    let catalog = tab.catalog.take().unwrap_or_default();
    let mut acts = std::mem::take(&mut tab.pending);

    egui::Panel::top("records bar")
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(8, 5)),
        )
        .show(ui, |ui| tool_bar(ui, &catalog, &mut tab, &mut acts));
    egui::Panel::left("records kinds")
        .resizable(true)
        .default_size(250.0)
        .size_range(190.0..=420.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("records kinds scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| sidebar(ui, &catalog, &mut tab, &mut acts));
        });
    if let Some(key) = tab.selected.clone()
        && catalog.get(&key.0, &key.1).is_some()
    {
        egui::Panel::right("records details")
            .resizable(true)
            .default_size((ui.available_width() * 0.42).max(420.0))
            .size_range(360.0..=1100.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("records details scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        details(ui, world, &catalog, &mut tab, &key, &mut acts)
                    });
            });
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(4)))
        .show(ui, |ui| match tab.view.clone() {
            View::Problems => problems(ui, &catalog, &tab, &mut acts),
            View::Changes => sheet_ui::changes(ui, &catalog, &mut tab, &mut acts),
            View::Balance => crate::balance_ui::panel(ui, world, &catalog, &mut tab, &mut acts),
            View::Places => crate::places_ui::panel(ui, world, &catalog, &mut tab, &mut acts),
            View::StandIns => crate::standins_ui::panel(ui, world, &catalog, &mut tab, &mut acts),
            View::Factions => crate::factions_ui::panel(ui, &catalog, &mut tab, &mut acts),
            View::World => crate::continent_ui::panel(ui, world, &mut tab),
            View::Mods => crate::mods_ui::panel(ui, world, &catalog, &mut tab, &mut acts),
            view => table(ui, &catalog, &mut tab, &view, &mut acts),
        });

    tab.catalog = Some(catalog);
    for act in acts {
        run(world, editor, &mut tab, act);
    }
    if let Some(text) = tab.clipboard.take() {
        ui.ctx().copy_text(text);
    }
    let t = now(world);
    if let Some((text, until, error)) = &tab.status {
        if t < *until {
            status_toast(ui, text, *error);
        } else {
            tab.status = None;
        }
    }
    world.insert_resource(tab);
}

fn status_toast(ui: &egui::Ui, text: &str, error: bool) {
    let rect = ui.max_rect();
    egui::Area::new(egui::Id::new("records toast"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.center_bottom() + vec2(-260.0, -64.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(if error { CONFLICT_BG } else { theme::WIDGET })
                .stroke(Stroke::new(
                    1.0,
                    if error { CONFLICT } else { theme::ACCENT },
                ))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_max_width(520.0);
                    ui.label(RichText::new(text).color(theme::TEXT));
                });
        });
}

/// Things the panels ask for, done after drawing.
pub enum Act {
    Select(String, String),
    Back,
    Show(View),
    Save,
    Revert(Option<(String, String)>),
    Reload,
    New(String, String),
    Copy(String, String, String),
    Delete(String, String),
    SetActive(String),
    Play(String, String),
    /// Start the game at a story place, optionally at a quest's stage (`--at`, `--quest`,
    /// `--stage`).
    PlayAt(String, Option<(String, String)>),
    OpenQuest(String),
    /// A kind out to `sheets/<kind>.csv`.
    Export(String),
    /// A sheet read back into a kind.
    Import(String, PathBuf),
    /// Rows pasted into a kind (TSV or CSV text).
    Paste(String, String),
    /// The picked rows of a kind to the clipboard.
    CopyRows(String),
    ApplyBulk,
    /// A conflict decided: true takes the sheet's value.
    Resolve(usize, bool),
    ResolveAll(bool),
    DiscardNew(Key),
    RevertField(Key, String),
    /// A fix from the Problems list: one top-level field of a record set, as a draft.
    SetField(Key, String, Value),
    /// One top-level field set (or removed) as a draft, staying where you are.
    Draft(Key, String, Option<Value>),
}

// ------------------------------------------------------------------------- bars

fn tool_bar(ui: &mut egui::Ui, catalog: &Catalog, tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!tab.back.is_empty(), |ui| {
            if ui
                .button("⏴")
                .on_hover_text("Back to the record before")
                .clicked()
            {
                acts.push(Act::Back);
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut tab.search)
                .hint_text("🔍 Search ids, names and fields")
                .desired_width(260.0),
        );
        ui.separator();
        let n = tab.drafts.len() + tab.new_rows.len();
        let save = egui::Button::new(
            RichText::new(format!(
                "💾 Save {}",
                if n > 0 {
                    format!("({n})")
                } else {
                    String::new()
                }
            ))
            .color(if n > 0 { DRAFT } else { theme::TEXT_DIM }),
        );
        if ui
            .add_enabled(n > 0, save)
            .on_hover_text(format!("Write the edited records into {}", tab.active))
            .clicked()
        {
            acts.push(Act::Save);
        }
        if ui
            .add_enabled(n > 0, egui::Button::new("↺ Revert all"))
            .clicked()
        {
            acts.push(Act::Revert(None));
        }
        if ui
            .button("⟳ Reload")
            .on_hover_text("Read records/, the plugins and the quest files again")
            .clicked()
        {
            acts.push(Act::Reload);
        }
        ui.separator();
        ui.label(theme::dim("Saving into"));
        let mut files: Vec<String> = catalog
            .files
            .iter()
            .filter(|f| f.starts_with("records/") || f.starts_with("plugins/"))
            .cloned()
            .collect();
        if !files.iter().any(|f| f == EDITOR_PLUGIN) {
            files.push(EDITOR_PLUGIN.into());
        }
        egui::ComboBox::from_id_salt("records active file")
            .selected_text(RichText::new(format!("★ {}", tab.active)).color(DRAFT))
            .width(260.0)
            .show_ui(ui, |ui| {
                for f in files {
                    let tag = if f.starts_with("plugins/") {
                        "Plugin"
                    } else {
                        "Master"
                    };
                    let new = !catalog.files.contains(&f);
                    let text = format!("{f}  · {tag}{}", if new { " (new)" } else { "" });
                    if ui.selectable_label(tab.active == f, text).clicked() {
                        acts.push(Act::SetActive(f));
                    }
                }
            })
            .response
            .on_hover_text(
                "The active file, as in the Creation Kit: edits, new records and deletes go \
                 here. A plugin keeps only what changed, so the records the wiki makes stay as \
                 made; a master file changes in place.",
            );
        if tab.active.starts_with("records/") {
            ui.label(RichText::new("⚠ a master file").color(theme::WARN))
                .on_hover_text(
                    "Files under records/ may be made by a tool (records/rpg by \
                     crates/rpg/data/from_wiki.py), which would write over these edits.",
                );
        }
    });
}

fn sidebar(ui: &mut egui::Ui, catalog: &Catalog, tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    ui.add_space(4.0);
    ui.label(RichText::new("RECORDS").small().color(theme::TEXT_DIM));
    let counts = catalog.kinds();
    let mut kinds: Vec<String> = WANTED.iter().map(|k| k.to_string()).collect();
    kinds.extend(
        counts
            .keys()
            .filter(|k| !WANTED.contains(&k.as_str()))
            .cloned(),
    );
    // A people kind other than "person" stands in for it.
    if records::PEOPLE_KINDS[1..]
        .iter()
        .any(|k| counts.contains_key(*k))
        && !counts.contains_key("person")
    {
        kinds.retain(|k| k != "person");
    }
    for kind in kinds {
        let n = counts.get(&kind).copied().unwrap_or(0);
        let broken = catalog
            .broken()
            .filter(|l| l.from.split_once('.').is_some_and(|(k, _)| k == kind))
            .count();
        let selected = tab.view == View::Kind(kind.clone());
        let r = ui.horizontal(|ui| {
            let resp = ui.selectable_label(
                selected,
                RichText::new(format!("{}  {}", kind_icon(&kind), kind_title(&kind))).size(14.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if broken > 0 {
                    ui.label(RichText::new(format!("⚠{broken}")).color(CONFLICT));
                }
                ui.label(theme::dim(if n == 0 {
                    "none yet".to_string()
                } else {
                    n.to_string()
                }));
            });
            resp
        });
        if r.inner.clicked() {
            acts.push(Act::Show(View::Kind(kind)));
        }
    }
    let problems = catalog.broken().count()
        + catalog.errors.len()
        + catalog.conflicts.len()
        + catalog.type_problems.values().map(Vec::len).sum::<usize>()
        + catalog.day_problems.values().map(Vec::len).sum::<usize>();
    ui.add_space(2.0);
    let text = RichText::new(format!("⚠  Problems  {problems}"))
        .size(14.0)
        .color(if problems > 0 {
            CONFLICT
        } else {
            theme::TEXT_DIM
        });
    if ui
        .selectable_label(tab.view == View::Problems, text)
        .clicked()
    {
        acts.push(Act::Show(View::Problems));
    }
    sheet_ui::sidebar_line(ui, tab, acts);
    if ui
        .selectable_label(
            tab.view == View::Balance,
            RichText::new("📈  Balance").size(14.0),
        )
        .on_hover_text("Items charted against each other, loot lists rolled, origins' starts")
        .clicked()
    {
        acts.push(Act::Show(View::Balance));
    }
    let unsaved = tab.places_map.unsaved();
    let text = if unsaved > 0 {
        RichText::new(format!("⛺  Places  ⏺ {unsaved}"))
            .size(14.0)
            .color(DRAFT)
    } else {
        RichText::new("⛺  Places").size(14.0)
    };
    if ui
        .selectable_label(tab.view == View::Places, text)
        .on_hover_text("The story's places on the Valley map, with who uses each")
        .clicked()
    {
        acts.push(Act::Show(View::Places));
    }
    if ui
        .selectable_label(
            tab.view == View::StandIns,
            RichText::new("📝  Stand-ins").size(14.0),
        )
        .on_hover_text("What the records, quests and dialogue still fake, for whoever writes it")
        .clicked()
    {
        acts.push(Act::Show(View::StandIns));
    }
    if ui
        .selectable_label(
            tab.view == View::Factions,
            RichText::new("⚔  Factions").size(14.0),
        )
        .on_hover_text("Who fights whom: the people's factions and the fights quests set up")
        .clicked()
    {
        acts.push(Act::Show(View::Factions));
    }
    let unsaved = tab.world_map.unsaved();
    let text = if unsaved > 0 {
        RichText::new(format!("🗺  World map  ⏺ {unsaved}"))
            .size(14.0)
            .color(DRAFT)
    } else {
        RichText::new("🗺  World map").size(14.0)
    };
    if ui
        .selectable_label(tab.view == View::World, text)
        .on_hover_text(
            "The great continent: its regions, their ground and levels, roads and places",
        )
        .clicked()
    {
        acts.push(Act::Show(View::World));
    }
    if ui
        .selectable_label(tab.view == View::Mods, RichText::new("🔌  Mods").size(14.0))
        .on_hover_text(
            "The plugins in load order: what each adds, changes and deletes, which edits \
             change nothing, and where two plugins disagree",
        )
        .clicked()
    {
        acts.push(Act::Show(View::Mods));
    }

    ui.add_space(14.0);
    ui.label(RichText::new("LOAD ORDER").small().color(theme::TEXT_DIM))
        .on_hover_text(
            "records/**/*.json in path order, then plugins/load_order.txt; a later file wins, \
             field by field. Click a file to see what it adds or changes.",
        );
    let mut per_file: HashMap<&str, usize> = HashMap::new();
    for r in catalog.recs.values() {
        for s in &r.sources {
            *per_file.entry(s.as_str()).or_default() += 1;
        }
    }
    for (i, f) in catalog.files.iter().enumerate() {
        let plugin = f.starts_with("plugins/");
        let active = *f == tab.active;
        let selected = tab.view == View::File(f.clone());
        ui.horizontal(|ui| {
            ui.label(theme::dim(format!("{i:>2}")));
            let name = f.rsplit('/').next().unwrap_or(f);
            let mut text = RichText::new(name);
            if active {
                text = text.color(DRAFT);
            }
            let resp = ui
                .selectable_label(selected, text)
                .on_hover_text(f.as_str());
            if resp.clicked() {
                acts.push(Act::Show(View::File(f.clone())));
            }
            resp.context_menu(|ui| {
                if ui.button("★ Set as active file").clicked() {
                    acts.push(Act::SetActive(f.clone()));
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(theme::dim(
                    per_file.get(f.as_str()).copied().unwrap_or(0).to_string(),
                ));
                let tag = match (active, plugin) {
                    (true, _) => RichText::new("★ Active").color(DRAFT),
                    (false, true) => RichText::new("Plugin").color(theme::ACCENT),
                    (false, false) => theme::dim("Master"),
                };
                ui.label(tag.small());
            });
        });
    }
    if !catalog.files.contains(&tab.active) {
        ui.horizontal(|ui| {
            ui.label(theme::dim(" +"));
            ui.label(RichText::new(tab.active.rsplit('/').next().unwrap_or("")).color(DRAFT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("★ new on Save").small().color(DRAFT));
            });
        });
    }
}

// ------------------------------------------------------------------------- table

/// Words match the id, name and text fields; `damage>=10`, `rarity=rare`, `has:effect` test a
/// field ([`sheet::matches`]).
fn matches_search(r: &Rec, search: &str) -> bool {
    search.trim().is_empty() || sheet::matches(&r.id, &r.data, search)
}

/// The records a view lists.
fn rows<'a>(catalog: &'a Catalog, view: &View, search: &str) -> Vec<&'a Rec> {
    let mut out: Vec<&Rec> = match view {
        View::Kind(k) => catalog.of_kind(k).collect(),
        View::File(f) => catalog
            .recs
            .values()
            .filter(|r| r.sources.contains(f))
            .collect(),
        View::Problems
        | View::Changes
        | View::Balance
        | View::Places
        | View::StandIns
        | View::Factions
        | View::World
        | View::Mods => Vec::new(),
    };
    out.retain(|r| matches_search(r, search));
    out
}

fn sort_key(v: Option<&Value>) -> (f64, String) {
    match v {
        Some(Value::Number(n)) => (n.as_f64().unwrap_or(0.0), String::new()),
        Some(Value::Bool(b)) => (f64::from(u8::from(*b)), String::new()),
        other => (f64::INFINITY, records::cell_text(other).to_lowercase()),
    }
}

fn table(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    view: &View,
    acts: &mut Vec<Act>,
) {
    let mut list = rows(catalog, view, &tab.search);
    let (title, kind) = match view {
        View::Kind(k) => (
            format!("{}  {}", kind_icon(k), kind_title(k)),
            Some(k.clone()),
        ),
        View::File(f) => (format!("📄  {f}"), None),
        View::Problems
        | View::Changes
        | View::Balance
        | View::Places
        | View::StandIns
        | View::Factions
        | View::World
        | View::Mods => (String::new(), None),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(17.0).strong());
        ui.label(theme::dim(format!("{} records", list.len())));
        if let Some(kind) = &kind {
            if records::PEOPLE_KINDS.contains(&kind.as_str()) {
                ui.add_space(12.0);
                if ui.selectable_label(!tab.people_days, "☰ Table").clicked() {
                    tab.people_days = false;
                }
                if ui
                    .selectable_label(tab.people_days, "🕐 Days")
                    .on_hover_text("Everyone's day on one chart")
                    .clicked()
                {
                    tab.people_days = true;
                }
            }
            ui.add_space(12.0);
            sheet_ui::sheet_menu(ui, tab, kind, acts);
            if !tab.people_days || !records::PEOPLE_KINDS.contains(&kind.as_str()) {
                columns_menu(ui, tab, catalog, kind);
            }
            let words: Vec<&str> = tab
                .search
                .split_whitespace()
                .filter(|w| sheet::is_query(w))
                .collect();
            if !words.is_empty() {
                ui.label(RichText::new(format!("🔍 {}", words.join("  "))).color(theme::ACCENT))
                    .on_hover_text(
                        "Field tests in the search: >=, <=, >, <, = (contains), !=, has:field and no:field",
                    );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                new_record_ui(ui, catalog, tab, kind, acts);
            });
        }
    });
    if let View::File(f) = view {
        ui.label(theme::dim(format!(
            "What {f} adds or changes: green where it wins, red where a later file wins with \
             another value."
        )));
    }
    ui.add_space(4.0);
    if list.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            let what = kind.as_deref().map_or("records".into(), kind_title);
            ui.label(RichText::new(format!("No {} yet", what.to_lowercase())).size(16.0));
            ui.add_space(6.0);
            ui.label(theme::dim(format!(
                "A record is a kind, an id and fields, in records/**/*.json or a plugin. \
                 ➕ New makes one in {}.",
                tab.active
            )));
        });
        return;
    }
    if tab.people_days
        && kind
            .as_deref()
            .is_some_and(|k| records::PEOPLE_KINDS.contains(&k))
    {
        let people: Vec<(String, String, Map<String, Value>)> = list
            .iter()
            .map(|r| {
                let key = (r.kind.clone(), r.id.clone());
                let data = tab
                    .drafts
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| r.data.clone());
                (r.kind.clone(), r.id.clone(), data)
            })
            .collect();
        if let Some((k, id)) = crate::people_ui::days_chart(ui, &people, &mut tab.hour) {
            acts.push(Act::Select(k, id));
        }
        return;
    }
    let mut cols = match &kind {
        Some(k) => visible_columns(tab, catalog, k),
        None => Vec::new(),
    };
    if tab.picked.len() > 1
        && let Some(k) = &kind
    {
        sheet_ui::bulk_bar(ui, tab, catalog, k, &cols, acts);
        ui.add_space(4.0);
        if let Some(b) = &tab.bulk
            && !b.field.is_empty()
            && b.field != "name"
            && b.field != "title"
            && !cols.contains(&b.field)
        {
            cols.insert(0, b.field.clone());
        }
    }
    if let Some((col, up)) = &tab.sort {
        list.sort_by(|a, b| {
            let (ka, kb) = match col.as_str() {
                "#id" => (sort_key(None), sort_key(None)),
                "#users" => (
                    (catalog.users(&a.reference()).len() as f64, String::new()),
                    (catalog.users(&b.reference()).len() as f64, String::new()),
                ),
                "#name" => (
                    (f64::INFINITY, a.label().to_lowercase()),
                    (f64::INFINITY, b.label().to_lowercase()),
                ),
                c => (sort_key(a.data.get(c)), sort_key(b.data.get(c))),
            };
            let o =
                ka.0.total_cmp(&kb.0)
                    .then_with(|| ka.1.cmp(&kb.1))
                    .then_with(|| a.reference().cmp(&b.reference()));
            if *up { o } else { o.reverse() }
        });
    }

    // Column widths: status, id, name, the fields, users, file.
    let w = ui.available_width();
    let mut widths = vec![22.0, 190.0, 180.0];
    let rest = (w - 22.0 - 190.0 - 180.0 - 60.0 - 170.0).max(0.0);
    let each = if cols.is_empty() {
        0.0
    } else {
        (rest / cols.len() as f32).clamp(64.0, 160.0)
    };
    widths.extend(cols.iter().map(|_| each));
    widths.push(60.0);
    widths.push(170.0);
    let mut heads: Vec<(String, String)> = vec![
        (String::new(), String::new()),
        ("#id".into(), "Id".into()),
        ("#name".into(), "Name".into()),
    ];
    heads.extend(
        cols.iter()
            .map(|c| (c.clone(), crate::inspector::pretty(c))),
    );
    heads.push(("#users".into(), "Users".into()));
    heads.push(("#file".into(), "Last file".into()));

    // Header.
    let (head_rect, _) = ui.allocate_exact_size(vec2(w, ROW_H + 2.0), Sense::hover());
    ui.painter().rect_filled(head_rect, 0.0, theme::WIDGET);
    let mut x = head_rect.left();
    for ((key, name), cw) in heads.iter().zip(&widths) {
        let cell = egui::Rect::from_min_size(
            egui::pos2(x, head_rect.top()),
            vec2(*cw, head_rect.height()),
        );
        x += cw;
        if key.is_empty() || key == "#file" {
            paint_cell(ui, cell, name, theme::TEXT_DIM, true);
            continue;
        }
        let arrow = match &tab.sort {
            Some((c, true)) if c == key => " ⏶",
            Some((c, false)) if c == key => " ⏷",
            _ => "",
        };
        let resp = ui
            .interact(cell, ui.id().with(("records head", key)), Sense::click())
            .on_hover_text("Click to sort");
        paint_cell(
            ui,
            cell,
            &format!("{name}{arrow}"),
            if resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_DIM
            },
            true,
        );
        if resp.clicked() {
            tab.sort = match &tab.sort {
                Some((c, true)) if c == key => Some((key.clone(), false)),
                Some((c, false)) if c == key => None,
                _ => Some((key.clone(), true)),
            };
        }
    }

    // The field each column edits (None: not a field).
    let col_fields: Vec<Option<String>> = heads
        .iter()
        .map(|(k, _)| match k.as_str() {
            "#name" => Some("name".to_string()),
            "" | "#id" | "#users" | "#file" => None,
            c => Some(c.to_string()),
        })
        .collect();
    let order: Vec<Key> = list
        .iter()
        .map(|r| (r.kind.clone(), r.id.clone()))
        .collect();
    table_keys(ui, tab, &order, kind.as_deref(), acts);
    let mods = ui.input(|i| i.modifiers);
    let mut done: Option<(bool, bool, bool, bool)> = None;

    egui::ScrollArea::vertical()
        .id_salt(("records table", format!("{view:?}")))
        .auto_shrink([false, false])
        .show_rows(ui, ROW_H, list.len(), |ui, range| {
            for (n, r) in list[range.clone()].iter().enumerate() {
                let key = (r.kind.clone(), r.id.clone());
                let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
                let selected = tab.selected.as_ref() == Some(&key);
                let picked = tab.picked.len() > 1 && tab.picked.contains(&key);
                let fill = if selected {
                    theme::ACCENT_DIM
                } else if picked {
                    Color32::from_rgb(0x24, 0x34, 0x4e)
                } else if resp.hovered() {
                    theme::HOVER
                } else if (range.start + n) % 2 == 1 {
                    Color32::from_rgb(0x21, 0x22, 0x26)
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect, 0.0, fill);
                if resp.clicked() {
                    pick(tab, &order, &key, mods);
                    acts.push(Act::Select(r.kind.clone(), r.id.clone()));
                }
                if resp.double_clicked()
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let mut x = rect.left();
                    for (i, cw) in widths.iter().enumerate() {
                        if pos.x >= x && pos.x < x + cw {
                            if let Some(Some(f)) = col_fields.get(i) {
                                start_cell(tab, catalog, &key, f);
                            }
                            break;
                        }
                        x += cw;
                    }
                }
                let reference = r.reference();
                let draft = tab.drafts.get(&key);
                let data = draft.unwrap_or(&r.data);
                let broken = catalog.uses_of(&reference).iter().any(|l| !l.found)
                    || catalog.type_problems.contains_key(&reference)
                    || catalog.day_problems.contains_key(&reference);
                let conflict = !catalog.conflicts_of(&r.kind, &r.id).is_empty();
                let (mark, color) = if draft.is_some() {
                    ("⏺", DRAFT)
                } else if broken {
                    ("⚠", CONFLICT)
                } else if conflict {
                    ("⚡", CONFLICT)
                } else {
                    ("", theme::TEXT)
                };
                let mut x = rect.left();
                let mut cells: Vec<(String, Color32)> = vec![
                    (mark.into(), color),
                    (
                        if matches!(view, View::File(_)) {
                            reference.clone()
                        } else {
                            r.id.clone()
                        },
                        theme::TEXT,
                    ),
                    (
                        data.get("name")
                            .or(data.get("title"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .into(),
                        if draft.is_some()
                            && (data.get("name") != r.data.get("name")
                                || data.get("title") != r.data.get("title"))
                        {
                            DRAFT
                        } else {
                            theme::TEXT
                        },
                    ),
                ];
                for c in &cols {
                    let v = data.get(c);
                    match sheet_ui::preview(tab, &key, c, v) {
                        Some(after) => cells.push((
                            format!(
                                "{} ➡ {}",
                                records::cell_text(v),
                                after
                                    .as_ref()
                                    .map_or("(none)".into(), |a| records::cell_text(Some(a)))
                            ),
                            if after.is_some() { WINNER } else { CONFLICT },
                        )),
                        None => {
                            let edited = draft.is_some() && r.data.get(c) != v;
                            cells.push((
                                records::cell_text(v),
                                if edited { DRAFT } else { theme::TEXT },
                            ));
                        }
                    }
                }
                let users = catalog.users(&reference).len();
                cells.push((
                    if users == 0 {
                        "·".into()
                    } else {
                        users.to_string()
                    },
                    if users == 0 {
                        theme::TEXT_DIM
                    } else {
                        theme::TEXT
                    },
                ));
                let last = r.sources.last().map_or("", String::as_str);
                let last_color = if conflict {
                    CONFLICT
                } else if r.sources.len() > 1 {
                    WINNER
                } else {
                    theme::TEXT_DIM
                };
                cells.push((
                    last.rsplit('/').next().unwrap_or(last).to_string(),
                    last_color,
                ));
                if let View::File(f) = view {
                    // Who wins this record's fields that the file sets.
                    let loses =
                        r.field_sources.values().any(|s| s != f) && r.sources.last() != Some(f);
                    let i = cells.len() - 1;
                    cells[i].1 = if loses { CONFLICT } else { WINNER };
                }
                let editing = tab
                    .cell
                    .as_ref()
                    .filter(|c| c.key == key)
                    .map(|c| c.field.clone());
                for (i, ((text, color), cw)) in cells.iter().zip(&widths).enumerate() {
                    let cell =
                        egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(*cw, ROW_H));
                    x += cw;
                    let here = editing.is_some()
                        && col_fields.get(i).and_then(|f| f.as_deref()) == editing.as_deref();
                    if here && let Some(edit) = tab.cell.as_mut() {
                        if let Some(d) = cell_editor(ui, cell, edit) {
                            done = Some(d);
                        }
                    } else {
                        paint_cell(ui, cell, text, *color, false);
                    }
                }
            }
        });
    if let Some((enter, tabbed, back, esc)) = done {
        finish_cell(tab, catalog, &order, &col_fields, enter, tabbed, back, esc);
    }
}

/// The columns a kind's table shows: chosen in ☰ Columns, else its commonest fields.
pub(crate) fn visible_columns(tab: &RecordsTab, catalog: &Catalog, kind: &str) -> Vec<String> {
    tab.columns
        .get(kind)
        .cloned()
        .unwrap_or_else(|| records::table_columns(catalog.of_kind(kind), MAX_COLUMNS))
}

fn columns_menu(ui: &mut egui::Ui, tab: &mut RecordsTab, catalog: &Catalog, kind: &str) {
    ui.menu_button("☰ Columns", |ui| {
        let all: BTreeSet<String> = catalog
            .of_kind(kind)
            .flat_map(|r| r.data.keys().cloned())
            .filter(|f| f != "name" && f != "title")
            .collect();
        let mut cols = visible_columns(tab, catalog, kind);
        egui::ScrollArea::vertical()
            .max_height(420.0)
            .show(ui, |ui| {
                for f in all {
                    let mut on = cols.contains(&f);
                    if ui.checkbox(&mut on, crate::inspector::pretty(&f)).changed() {
                        if on {
                            cols.push(f.clone());
                        } else {
                            cols.retain(|c| *c != f);
                        }
                        tab.columns.insert(kind.to_string(), cols.clone());
                    }
                }
            });
        ui.separator();
        if ui.button("↺ The commonest fields").clicked() {
            tab.columns.remove(kind);
            ui.close();
        }
    });
}

/// A click on a row: Ctrl adds or takes it away, Shift picks the run from the last click.
fn pick(tab: &mut RecordsTab, order: &[Key], key: &Key, mods: egui::Modifiers) {
    let anchor = tab
        .anchor
        .as_ref()
        .and_then(|a| order.iter().position(|k| k == a));
    if mods.shift
        && let Some(a) = anchor
        && let Some(i) = order.iter().position(|k| k == key)
    {
        tab.picked = order[a.min(i)..=a.max(i)].iter().cloned().collect();
        return;
    }
    if mods.command {
        if tab.picked.is_empty()
            && let Some(sel) = tab.selected.clone()
        {
            tab.picked.insert(sel);
        }
        if !tab.picked.remove(key) {
            tab.picked.insert(key.clone());
        }
    } else {
        tab.picked = BTreeSet::from([key.clone()]);
    }
    tab.anchor = Some(key.clone());
}

/// Ctrl+A, Ctrl+C, Ctrl+V and Esc over the table, when nothing is being typed.
fn table_keys(
    ui: &egui::Ui,
    tab: &mut RecordsTab,
    order: &[Key],
    kind: Option<&str>,
    acts: &mut Vec<Act>,
) {
    if tab.cell.is_some()
        || ui.memory(|m| m.focused().is_some())
        || !ui.rect_contains_pointer(ui.max_rect())
    {
        return;
    }
    let (all, copy, paste, esc) = ui.input(|i| {
        (
            i.modifiers.command && i.key_pressed(egui::Key::A),
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(t) => Some(t.clone()),
                _ => None,
            }),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if all {
        tab.picked = order.iter().cloned().collect();
    }
    if esc {
        tab.picked.clear();
    }
    if let Some(kind) = kind {
        if copy {
            acts.push(Act::CopyRows(kind.to_string()));
        }
        if let Some(text) = paste {
            acts.push(Act::Paste(kind.to_string(), text));
        }
    }
}

/// Starts typing into a record's field in the table.
pub(crate) fn start_cell(tab: &mut RecordsTab, catalog: &Catalog, key: &Key, field: &str) {
    let data = sheet_ui::data_of(tab, catalog, key);
    let field = if field == "name"
        && data.is_some_and(|d| !d.contains_key("name") && d.contains_key("title"))
    {
        "title"
    } else {
        field
    };
    tab.cell = Some(CellEdit {
        key: key.clone(),
        field: field.to_string(),
        text: sheet::cell_of(data.and_then(|d| d.get(field))),
        focused: false,
        error: None,
    });
}

/// The text box over a cell being typed into; when it is left, whether by Enter, Tab,
/// Shift+Tab or Esc.
fn cell_editor(
    ui: &mut egui::Ui,
    cell: egui::Rect,
    edit: &mut CellEdit,
) -> Option<(bool, bool, bool, bool)> {
    ui.painter().rect_filled(cell, 0.0, theme::BG);
    let r = ui.put(
        cell.shrink(1.0),
        egui::TextEdit::singleline(&mut edit.text)
            .font(FontId::proportional(13.0))
            .margin(vec2(4.0, 1.0))
            .text_color(DRAFT),
    );
    let stroke = if edit.error.is_some() {
        CONFLICT
    } else {
        theme::ACCENT
    };
    ui.painter().rect_stroke(
        cell,
        0.0,
        Stroke::new(1.5, stroke),
        egui::StrokeKind::Inside,
    );
    if !edit.focused {
        r.request_focus();
        edit.focused = true;
    }
    let lost = r.lost_focus();
    if let Some(e) = &edit.error {
        r.on_hover_text(e.as_str());
    }
    lost.then(|| {
        ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Tab),
                i.modifiers.shift,
                i.key_pressed(egui::Key::Escape),
            )
        })
    })
}

/// Ends typing into a cell: keeps the value (Esc drops it) and moves down (Enter) or along (Tab).
#[allow(clippy::too_many_arguments)]
fn finish_cell(
    tab: &mut RecordsTab,
    catalog: &Catalog,
    order: &[Key],
    col_fields: &[Option<String>],
    enter: bool,
    tabbed: bool,
    back: bool,
    esc: bool,
) {
    let Some(edit) = tab.cell.take() else {
        return;
    };
    if esc {
        return;
    }
    let now = sheet_ui::data_of(tab, catalog, &edit.key)
        .and_then(|d| d.get(&edit.field))
        .cloned();
    match sheet::value_of(&edit.text, now.as_ref()) {
        Err(e) => {
            tab.cell = Some(CellEdit {
                error: Some(e),
                focused: false,
                ..edit
            });
            return;
        }
        Ok(v) => {
            if !sheet::same(v.as_ref(), now.as_ref()) {
                sheet_ui::set_field(tab, catalog, &edit.key, &edit.field, v);
            }
        }
    }
    let field = if edit.field == "title" {
        "name".to_string()
    } else {
        edit.field.clone()
    };
    if enter {
        if let Some(i) = order.iter().position(|k| *k == edit.key)
            && let Some(next) = order.get(i + 1)
        {
            start_cell(tab, catalog, next, &field);
        }
    } else if tabbed {
        let fields: Vec<&String> = col_fields.iter().flatten().collect();
        if let Some(i) = fields.iter().position(|f| **f == field) {
            let j = if back { i.checked_sub(1) } else { Some(i + 1) };
            if let Some(f) = j.and_then(|j| fields.get(j)) {
                start_cell(tab, catalog, &edit.key, f);
            }
        }
    }
}

fn paint_cell(ui: &egui::Ui, cell: egui::Rect, text: &str, color: Color32, strong: bool) {
    let painter = ui.painter().with_clip_rect(cell.shrink2(vec2(3.0, 0.0)));
    let font = if strong {
        FontId::proportional(13.5)
    } else {
        FontId::proportional(13.0)
    };
    let mut t = text.replace('\n', " ");
    if t.chars().count() > 80 {
        t = t.chars().take(80).collect::<String>() + "…";
    }
    painter.text(
        cell.left_center() + vec2(5.0, 0.0),
        Align2::LEFT_CENTER,
        t,
        font,
        color,
    );
}

fn new_record_ui(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    kind: &str,
    acts: &mut Vec<Act>,
) {
    match tab.new_id.as_mut() {
        None => {
            if ui
                .button(format!(
                    "➕ New {}",
                    crate::inspector::pretty(kind).to_lowercase()
                ))
                .on_hover_text(format!("A new {kind} record in {}", tab.active))
                .clicked()
            {
                tab.new_id = Some(String::new());
            }
        }
        Some(id) => {
            if ui.button("✖").clicked() {
                tab.new_id = None;
                return;
            }
            let taken = catalog.get(kind, id).is_some();
            let ok = !id.is_empty() && !taken && !id.contains(char::is_whitespace);
            if ui.add_enabled(ok, egui::Button::new("Make")).clicked() {
                acts.push(Act::New(kind.to_string(), id.clone()));
                tab.new_id = None;
                return;
            }
            let r = ui.add(
                egui::TextEdit::singleline(id)
                    .hint_text("new_id")
                    .desired_width(160.0),
            );
            r.request_focus();
            if taken {
                ui.label(RichText::new("taken").color(CONFLICT));
            }
        }
    }
}

// ------------------------------------------------------------------------- problems

fn problems(ui: &mut egui::Ui, catalog: &Catalog, tab: &RecordsTab, acts: &mut Vec<Act>) {
    ui.label(RichText::new("⚠  Problems").size(17.0).strong());
    ui.label(theme::dim(
        "What the game would trip on, read the way it reads the records. A fix makes a draft: \
         Save writes it.",
    ));
    ui.add_space(4.0);
    let broken: Vec<&Link> = catalog.broken().collect();
    let days: usize = catalog.day_problems.values().map(Vec::len).sum();
    let typed: usize = catalog.type_problems.values().map(Vec::len).sum();
    if broken.is_empty()
        && days == 0
        && typed == 0
        && catalog.conflicts.is_empty()
        && catalog.errors.is_empty()
    {
        ui.add_space(12.0);
        ui.label(
            RichText::new("✔  Nothing to fix: the game reads every record, link and day.")
                .size(15.0)
                .color(WINNER),
        );
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("records problems")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if !broken.is_empty() {
                group(
                    ui,
                    &format!("Links that point nowhere ({})", broken.len()),
                    "The game looks these up by id and finds nothing: the item is never given, \
                     the person never comes. Slots like {giver} or @recipient, and places to \
                     reach, are filled in by the game and are not counted.",
                    |ui| {
                        for l in broken {
                            ui.horizontal(|ui| {
                                link_from(ui, catalog, l, acts);
                                ui.label(theme::dim(&l.at));
                                ui.label(
                                    RichText::new(format!("➡ no {} '{}'", l.kind, l.id))
                                        .color(CONFLICT),
                                );
                                link_fix(ui, catalog, tab, l, acts);
                            });
                        }
                    },
                );
            }
            if days > 0 {
                group(
                    ui,
                    &format!("Days with hours nobody lives ({days})"),
                    "At any hour a person does the first listed block that runs then, so a \
                     block listed under one that covers all its hours never happens. Moving it \
                     up makes it the one that wins its hours.",
                    |ui| {
                        for (r, list) in &catalog.day_problems {
                            for why in list {
                                ui.horizontal(|ui| {
                                    ref_button(ui, catalog, r, acts);
                                    ui.label(RichText::new(why).color(CONFLICT));
                                });
                            }
                            if let Some((kind, id)) = r.split_once('.') {
                                day_fixes(ui, catalog, tab, kind, id, acts);
                            }
                        }
                    },
                );
            }
            if typed > 0 {
                group(
                    ui,
                    &format!("Fields the game can't read ({typed})"),
                    "The game skips these values when it builds its view of the record: a \
                     number written as text, a name it doesn't know.",
                    |ui| {
                        for (r, list) in &catalog.type_problems {
                            for why in list {
                                ui.horizontal(|ui| {
                                    ref_button(ui, catalog, r, acts);
                                    ui.label(RichText::new(why).color(CONFLICT));
                                });
                            }
                        }
                    },
                );
            }
            if !catalog.conflicts.is_empty() {
                group(
                    ui,
                    &format!(
                        "Two plugins set a field differently ({})",
                        catalog.conflicts.len()
                    ),
                    "Not wrong in itself: the later file in the load order wins. Check the \
                     winner is the one you meant.",
                    |ui| {
                        for c in &catalog.conflicts {
                            ui.horizontal(|ui| {
                                ref_button(ui, catalog, &format!("{}.{}", c.kind, c.id), acts);
                                ui.label(RichText::new(&c.field).strong());
                                ui.label(RichText::new(format!("{} wins", c.winner)).color(WINNER));
                                ui.label(
                                    RichText::new(format!("over {}", c.overridden.join(", ")))
                                        .color(CONFLICT),
                                );
                            });
                        }
                    },
                );
            }
            if !catalog.errors.is_empty() {
                group(
                    ui,
                    &format!("Files that didn't load ({})", catalog.errors.len()),
                    "Nothing in these files reaches the game until they read again.",
                    |ui| {
                        for e in &catalog.errors {
                            ui.label(RichText::new(e).color(CONFLICT));
                        }
                    },
                );
            }
        });
}

/// A Problems group: its heading, what it means for the game, and the rows.
pub(crate) fn group(ui: &mut egui::Ui, title: &str, why: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(theme::WIDGET)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().size(15.0));
            ui.label(theme::dim(why));
            ui.add_space(6.0);
            body(ui);
        });
}

/// The record's data as it is now: its draft when it has one.
fn current<'a>(
    catalog: &'a Catalog,
    tab: &'a RecordsTab,
    kind: &str,
    id: &str,
) -> Option<&'a Map<String, Value>> {
    tab.drafts
        .get(&(kind.to_string(), id.to_string()))
        .or_else(|| catalog.get(kind, id).map(|r| &r.data))
}

/// The draft change that points a broken link at the id it most likely meant: the record, its
/// top-level field and that field's new value. None for quests and scripts (their own files:
/// the suggestion is shown, the fix is theirs to make) and when there's nothing to suggest.
pub(crate) fn link_repair(
    catalog: &Catalog,
    tab: &RecordsTab,
    l: &Link,
) -> Option<(Key, String, Value)> {
    let want = catalog.suggest(&l.kind, &l.id)?;
    let (kind, id) = l.from.split_once('.')?;
    let rec = catalog.get(kind, id)?;
    if rec.quest_file.is_some() || !l.at.starts_with('/') {
        return None;
    }
    let field = l.at[1..].split('/').next()?.to_string();
    let mut whole = Value::Object(current(catalog, tab, kind, id)?.clone());
    let at = whole.pointer_mut(&l.at)?;
    let text = at.as_str()?.to_string();
    let fixed = if text == l.id {
        want
    } else {
        text.replace(
            &format!("{}.{}", l.kind, l.id),
            &format!("{}.{want}", l.kind),
        )
    };
    if fixed == text {
        return None;
    }
    *at = Value::String(fixed);
    let v = whole.get(&field)?.clone();
    Some(((kind.to_string(), id.to_string()), field, v))
}

/// "Did you mean" beside a broken link, and its one-click fix.
fn link_fix(ui: &mut egui::Ui, catalog: &Catalog, tab: &RecordsTab, l: &Link, acts: &mut Vec<Act>) {
    let Some(want) = catalog.suggest(&l.kind, &l.id) else {
        return;
    };
    let already = (|| {
        let (kind, id) = l.from.split_once('.')?;
        let draft = tab.drafts.get(&(kind.to_string(), id.to_string()))?;
        let v = Value::Object(draft.clone());
        let now = v.pointer(&l.at)?.as_str()?;
        Some(now == want || now.ends_with(&format!(".{want}")) || !now.contains(&l.id))
    })()
    .unwrap_or(false);
    if already {
        ui.label(RichText::new("✔ fixed in a draft").color(WINNER));
    } else if let Some((key, field, v)) = link_repair(catalog, tab, l) {
        if ui
            .button(format!("🔧 Did you mean '{want}'?"))
            .on_hover_text(format!("Write '{want}' there (a draft until Save)"))
            .clicked()
        {
            acts.push(Act::SetField(key, field, v));
        }
    } else {
        ui.label(theme::dim(format!("did you mean '{want}'?")));
    }
}

/// One button per block of a person's day that never runs: move it up above the block that
/// hides it.
fn day_fixes(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    tab: &RecordsTab,
    kind: &str,
    id: &str,
    acts: &mut Vec<Act>,
) {
    let Some(saved) = catalog.get(kind, id).and_then(|r| r.data.get("day")) else {
        return;
    };
    let Some(day) = current(catalog, tab, kind, id).and_then(|d| d.get("day")) else {
        return;
    };
    let dead = crate::people_ui::dead_blocks(day);
    if day != saved && dead.len() < crate::people_ui::dead_blocks(saved).len() {
        ui.label(
            RichText::new("    ✔ fixed in a draft: Save writes it into the active file")
                .color(WINNER),
        );
    }
    for b in dead {
        let Some((_, above, fixed)) = crate::people_ui::dead_block_fix(day, b) else {
            continue;
        };
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            if ui
                .button(format!(
                    "🔧 Move {} above {above}",
                    crate::people_ui::block_text(day, b)
                ))
                .on_hover_text(
                    "Earlier in the list wins: it then has its hours (a draft until Save)",
                )
                .clicked()
            {
                acts.push(Act::SetField(
                    (kind.to_string(), id.to_string()),
                    "day".into(),
                    fixed,
                ));
            }
        });
    }
}

pub(crate) fn ref_button(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    reference: &str,
    acts: &mut Vec<Act>,
) {
    let kind = reference.split('.').next().unwrap_or("");
    let label = catalog
        .by_ref(reference)
        .map_or(reference.to_string(), |r| {
            format!("{}  {}", r.label(), theme_ref(reference))
        });
    if ui
        .link(format!("{} {label}", kind_icon(kind)))
        .on_hover_text(reference)
        .clicked()
        && let Some((k, id)) = reference.split_once('.')
    {
        acts.push(Act::Select(k.to_string(), id.to_string()));
    }
}

fn theme_ref(reference: &str) -> String {
    format!("({reference})")
}

fn link_from(ui: &mut egui::Ui, catalog: &Catalog, l: &Link, acts: &mut Vec<Act>) {
    if catalog.by_ref(&l.from).is_some() {
        ref_button(ui, catalog, &l.from, acts);
    } else {
        ui.label(format!("📄 {}", l.from));
    }
}

// ------------------------------------------------------------------------- details

/// The game's typed view of the records with the unsaved edits, brought up to date in
/// `tab.balance.rpg`; false when the RPG's records aren't loaded.
fn rpg_view(world: &World, tab: &mut RecordsTab) -> bool {
    let Some(records) = world.get_resource::<Records>() else {
        return false;
    };
    if !engine_rpg::RpgRecords::present_in(records) {
        return false;
    }
    crate::balance_ui::refresh_rpg(records, tab);
    true
}

fn details(
    ui: &mut egui::Ui,
    world: &mut World,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    key: &(String, String),
    acts: &mut Vec<Act>,
) {
    let Some(rec) = catalog.get(&key.0, &key.1) else {
        return;
    };
    let reference = rec.reference();
    let draft = tab.drafts.get(key).cloned();
    let edited = draft.is_some();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(kind_icon(&rec.kind)).size(22.0));
        let name = draft
            .as_ref()
            .and_then(|d| {
                d.get("name")
                    .or(d.get("title"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| rec.label());
        ui.label(RichText::new(name).size(20.0).strong());
        if edited {
            ui.label(RichText::new("⏺ edited").color(DRAFT));
        }
        if rec.data.get("stand_in").and_then(Value::as_bool) == Some(true) {
            ui.label(RichText::new("stand-in name").color(DRAFT).small())
                .on_hover_text("stand_in: true, a placeholder until the story names them");
        }
        if rec.data.get("spawn").and_then(Value::as_str) == Some("story") {
            ui.label(theme::dim("brought in by the quests"));
        }
    });
    ui.label(RichText::new(&reference).monospace().color(theme::TEXT_DIM));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if let Some(args) = records::play_args(rec) {
            let b = egui::Button::new(RichText::new("⏵ Play from here").color(theme::BG).strong())
                .fill(theme::PLAY);
            if ui
                .add(b)
                .on_hover_text(format!("Save, then start the game: rpg {}", args.join(" ")))
                .clicked()
            {
                acts.push(Act::Play(rec.kind.clone(), rec.id.clone()));
            }
        }
        if let Some(file) = &rec.quest_file {
            if ui
                .button("📖 Open in Story")
                .on_hover_text("The quest's stages as a map")
                .clicked()
            {
                acts.push(Act::OpenQuest(file.clone()));
            }
        } else {
            if ui
                .button("📋 Copy")
                .on_hover_text(format!("A copy under a new id, in {}", tab.active))
                .clicked()
            {
                tab.copy_id = Some(format!("{}_copy", rec.id));
            }
            let users = catalog.users(&reference).len();
            if ui
                .button("🗑 Delete")
                .on_hover_text(if users > 0 {
                    format!("{users} things use it: their links will point nowhere")
                } else {
                    "Delete it in the active file".to_string()
                })
                .clicked()
            {
                acts.push(Act::Delete(rec.kind.clone(), rec.id.clone()));
            }
        }
        if edited && ui.button("↺ Revert").clicked() {
            acts.push(Act::Revert(Some(key.clone())));
        }
    });
    if rec.quest_file.is_none()
        && let Some(id) = tab.copy_id.clone()
    {
        ui.horizontal(|ui| {
            ui.label("Copy as");
            let mut id2 = id.clone();
            ui.add(egui::TextEdit::singleline(&mut id2).desired_width(180.0));
            let ok = catalog.get(&rec.kind, &id2).is_none() && !id2.is_empty();
            if ui.add_enabled(ok, egui::Button::new("Make copy")).clicked() {
                acts.push(Act::Copy(rec.kind.clone(), rec.id.clone(), id2.clone()));
                tab.copy_id = None;
            } else {
                tab.copy_id = Some(id2);
            }
            if ui.button("✖").clicked() {
                tab.copy_id = None;
            }
        });
    }

    // Where it comes from.
    ui.add_space(6.0);
    provenance_line(ui, rec, catalog, tab);

    // Problems with this record.
    let broken: Vec<&Link> = catalog
        .uses_of(&reference)
        .into_iter()
        .filter(|l| !l.found)
        .collect();
    let typed = catalog.type_problems.get(&reference);
    let days = catalog.day_problems.get(&reference);
    if !broken.is_empty() || typed.is_some() || days.is_some() {
        egui::Frame::new()
            .fill(CONFLICT_BG)
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for l in &broken {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "⚠ {} names {} '{}', which doesn't exist",
                                l.at, l.kind, l.id
                            ))
                            .color(CONFLICT),
                        );
                        link_fix(ui, catalog, tab, l, acts);
                    });
                }
                for why in typed.into_iter().flatten() {
                    ui.label(
                        RichText::new(format!("⚠ the game can't read it: {why}")).color(CONFLICT),
                    );
                }
                for why in days.into_iter().flatten() {
                    ui.label(RichText::new(format!("⚠ {why}")).color(CONFLICT));
                }
                if days.is_some() {
                    day_fixes(ui, catalog, tab, &key.0, &key.1, acts);
                }
            });
    }

    let mut data = draft.clone().unwrap_or_else(|| rec.data.clone());
    let person = records::PEOPLE_KINDS.contains(&rec.kind.as_str());
    if person {
        ui.add_space(8.0);
        ui.label(RichText::new("DAY").small().color(theme::TEXT_DIM));
        let mut day = data.get("day").cloned().unwrap_or(Value::Null);
        if let Some((trade_day, trade)) = crate::people_ui::trade_day(&data) {
            ui.label(theme::dim(format!(
                "No day of their own: the game gives them {trade}'s day from their role, home \
                 and work (staggered up to 20 minutes from day to day). Shown faded below."
            )));
            let mut blocks: Vec<Value> = trade_day
                .get("blocks")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            ui.scope(|ui| {
                ui.multiply_opacity(0.45);
                crate::people_ui::timeline(ui, &rec.id, &mut blocks, &mut None, false, 30.0);
            });
            if ui
                .button("✏ Write it into the record to change it")
                .on_hover_text("Copies the trade day into this record's day, as a draft")
                .clicked()
            {
                day = trade_day;
            }
        }
        crate::people_ui::day_editor(ui, &rec.id, &mut day, &tab.places, &mut tab.block);
        if data.get("day") != Some(&day)
            && !(day
                .get("blocks")
                .is_some_and(|b| b.as_array().is_some_and(Vec::is_empty))
                && !data.contains_key("day"))
        {
            data.insert("day".into(), day);
        }
        ui.add_space(8.0);
        egui::CollapsingHeader::new(RichText::new("LOOK").small().color(theme::TEXT_DIM))
            .id_salt(("look", &reference))
            .default_open(true)
            .show(ui, |ui| {
                let mut look = data.get("look").cloned().unwrap_or(Value::Null);
                crate::people_ui::look_editor(ui, &rec.id, &mut look);
                if data.get("look") != Some(&look)
                    && (data.contains_key("look") || look.as_object().is_some_and(|o| o.len() > 2))
                {
                    data.insert("look".into(), look);
                }
            });
    }

    if ["loot", "skill", "origin", "item", "notice", "keepsake"].contains(&rec.kind.as_str()) {
        ui.add_space(4.0);
        ui.checkbox(&mut tab.raw_fields, "Show as plain fields")
            .on_hover_text("The record's fields as they are in the file, without its own editor");
    }
    let loot = rec.kind == "loot" && !tab.raw_fields;
    if loot {
        crate::loot_ui::editor(
            ui,
            catalog,
            &reference,
            &mut data,
            &rec.data,
            &mut tab.loot_level,
        );
    }
    let skill = rec.kind == "skill" && !tab.raw_fields;
    if skill {
        crate::skills_ui::editor(ui, catalog, &rec.id, &mut data, &rec.data, &mut tab.skill);
    }
    if rec.kind == "item" && !tab.raw_fields {
        crate::items_ui::editor(ui, catalog, &rec.id, &mut data, &rec.data);
    }
    let origin = rec.kind == "origin" && !tab.raw_fields;
    let notice = rec.kind == "notice" && !tab.raw_fields;
    if origin || notice {
        let st = &mut tab.places_map;
        st.read(&records::records_root(world), tab.generation);
        let places: Vec<(String, String)> = st
            .all()
            .into_iter()
            .map(|(id, d)| {
                let name = crate::places::name_of(&d);
                (id, name)
            })
            .collect();
        if origin {
            // The character it makes first: what an edit below changes shows here at once.
            let rpg = rpg_view(world, tab);
            let rpg = rpg
                .then(|| tab.balance.rpg.as_ref().map(|r| &r.1))
                .flatten();
            crate::creation_ui::try_panel(ui, rpg, &rec.id, &mut tab.try_state, None);
            crate::origins_ui::editor(ui, catalog, &rec.id, &mut data, &rec.data, &places, acts);
        } else {
            crate::notices_ui::editor(ui, catalog, &rec.id, &mut data, &rec.data, &places, acts);
        }
    }

    if rec.kind == "keepsake" && !tab.raw_fields {
        let rpg = rpg_view(world, tab);
        let rpg = rpg
            .then(|| tab.balance.rpg.as_ref().map(|r| &r.1))
            .flatten();
        crate::creation_ui::keepsake_editor(
            ui,
            catalog,
            rpg,
            &rec.id,
            &data,
            &mut tab.try_state,
            &mut tab.try_origin,
            acts,
        );
    }

    // The fields.
    ui.add_space(8.0);
    ui.label(RichText::new("FIELDS").small().color(theme::TEXT_DIM));
    let conflicts = catalog.conflicts_of(&rec.kind, &rec.id);
    let kinds: BTreeSet<String> = catalog.kinds().into_keys().collect();
    let later_than_active = |file: &str| -> bool {
        let pos = |f: &str| catalog.files.iter().position(|x| x == f);
        match (pos(file), pos(&tab.active)) {
            (Some(a), Some(b)) => a > b,
            (Some(_), None) => false,
            _ => false,
        }
    };
    let mut remove: Option<String> = None;
    egui::Grid::new(("record fields", &reference))
        .num_columns(3)
        .spacing([10.0, 6.0])
        .striped(true)
        .min_col_width(60.0)
        .show(ui, |ui| {
            // Name and title first, then the rest in order.
            let mut keys: Vec<String> = data.keys().cloned().collect();
            keys.sort_by_key(|k| match k.as_str() {
                "name" => 0,
                "title" => 1,
                _ => 2,
            });
            for k in keys {
                if person && (k == "day" || k == "look") {
                    continue;
                }
                if loot && crate::loot_ui::FIELDS.contains(&k.as_str()) {
                    continue;
                }
                if skill && crate::skills_ui::FIELDS.contains(&k.as_str()) {
                    continue;
                }
                if origin && crate::origins_ui::FIELDS.contains(&k.as_str()) {
                    continue;
                }
                if notice && crate::notices_ui::FIELDS.contains(&k.as_str()) {
                    continue;
                }
                let source = rec.field_sources.get(&k).cloned().unwrap_or_default();
                let changed = rec.data.get(&k) != data.get(&k);
                let label = RichText::new(crate::inspector::pretty(&k));
                let resp = ui
                    .label(if changed { label.color(DRAFT) } else { label })
                    .on_hover_text(&k);
                resp.context_menu(|ui| {
                    let can = rec.quest_file.is_some()
                        || rec.defined_in() == tab.active
                        || !rec.data.contains_key(&k);
                    if ui
                        .add_enabled(can, egui::Button::new("✖ Remove field"))
                        .on_disabled_hover_text(
                            "Only the file that made the record can remove a field",
                        )
                        .clicked()
                    {
                        remove = Some(k.clone());
                        ui.close();
                    }
                });
                let v = data.get_mut(&k).expect("key listed");
                ui.vertical(|ui| {
                    ui.set_min_width(320.0);
                    match v {
                        Value::String(place)
                            if person && crate::people_ui::PLACE_FIELDS.contains(&k.as_str()) =>
                        {
                            crate::people_ui::place_picker(
                                ui,
                                (&reference, &k),
                                place,
                                &tab.places,
                            );
                        }
                        Value::String(spawn) if person && k == "spawn" => {
                            ui.horizontal(|ui| {
                                ui.selectable_value(spawn, "start".to_string(), "At the start")
                                    .on_hover_text("In the world when a game begins");
                                ui.selectable_value(
                                    spawn,
                                    "story".to_string(),
                                    "When a quest brings them",
                                )
                                .on_hover_text("Only the quests put them in the world");
                            });
                        }
                        v => edit_json(ui, catalog, &kinds, &format!("/{k}"), &k, v, acts),
                    }
                });
                // The file this field's value comes from.
                let conflict = conflicts.iter().any(|c| c.field == k);
                let (text, color) = if changed {
                    (format!("⏺ ➡ {}", short(&tab.active)), DRAFT)
                } else if conflict {
                    (format!("⚡ {}", short(&source)), CONFLICT)
                } else if source != rec.defined_in() {
                    (short(&source), WINNER)
                } else {
                    (short(&source), theme::TEXT_DIM)
                };
                let chip = ui.label(RichText::new(text).small().color(color));
                let mut hover = format!("Set by {source}");
                if changed && later_than_active(&source) {
                    hover = format!(
                        "{source} loads after {} and sets this field too: it will still win",
                        tab.active
                    );
                    ui.label(RichText::new("⚠").color(theme::WARN))
                        .on_hover_text(&hover);
                }
                chip.on_hover_text(hover);
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        data.remove(&k);
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut tab.new_field)
                .hint_text("new_field")
                .desired_width(150.0),
        );
        let name = tab.new_field.trim().to_string();
        if ui
            .add_enabled(
                !name.is_empty() && !data.contains_key(&name),
                egui::Button::new("➕ Field"),
            )
            .clicked()
        {
            data.insert(name, Value::String(String::new()));
            tab.new_field.clear();
        }
    });
    if data != rec.data {
        tab.drafts.insert(key.clone(), data);
    } else {
        tab.drafts.remove(key);
    }

    // Every file's values side by side.
    if rec.sources.len() > 1 {
        load_order_view(ui, world, rec, catalog, tab);
    }

    // Loot rolled at a level.
    if rec.kind == "loot" {
        loot_preview(ui, world, rec, tab);
    }

    // Used by, and what it uses.
    let users = catalog.users(&reference);
    ui.add_space(10.0);
    egui::CollapsingHeader::new(RichText::new(format!("Used by ({})", users.len())).strong())
        .id_salt(("used by", &reference))
        .default_open(true)
        .show(ui, |ui| {
            if users.is_empty() {
                ui.label(theme::dim(
                    "Nothing names it: no record, quest, scene or script",
                ));
            }
            for l in users.iter().take(200) {
                ui.horizontal(|ui| {
                    link_from(ui, catalog, l, acts);
                    ui.label(theme::dim(&l.at));
                });
            }
        });
    let uses = catalog.uses_of(&reference);
    egui::CollapsingHeader::new(RichText::new(format!("Links to ({})", uses.len())).strong())
        .id_salt(("links to", &reference))
        .default_open(true)
        .show(ui, |ui| {
            if uses.is_empty() {
                ui.label(theme::dim("It names no other record"));
            }
            for l in uses {
                ui.horizontal(|ui| {
                    if l.found {
                        ref_button(ui, catalog, &l.target(), acts);
                    } else {
                        ui.label(
                            RichText::new(format!("⚠ {} (missing)", l.target())).color(CONFLICT),
                        );
                    }
                    ui.label(theme::dim(&l.at));
                });
            }
        });
}

fn short(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).to_string()
}

fn provenance_line(ui: &mut egui::Ui, rec: &Rec, catalog: &Catalog, tab: &RecordsTab) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if let Some(f) = &rec.quest_file {
            ui.label(theme::dim("Its own file"));
            ui.label(RichText::new(f).monospace());
            return;
        }
        ui.label(theme::dim("Made in"));
        ui.label(RichText::new(rec.defined_in()).monospace());
        if rec.sources.len() > 1 {
            ui.label(theme::dim("· changed by"));
            let conflicted: BTreeSet<&str> = catalog
                .conflicts_of(&rec.kind, &rec.id)
                .iter()
                .flat_map(|c| c.overridden.iter().map(String::as_str))
                .collect();
            for (i, s) in rec.sources[1..].iter().enumerate() {
                let last = i + 2 == rec.sources.len();
                let color = if conflicted.contains(s.as_str()) {
                    CONFLICT
                } else if last {
                    WINNER
                } else {
                    theme::TEXT
                };
                ui.label(RichText::new(s).monospace().color(color));
            }
        }
        if !rec.sources.contains(&tab.active) {
            ui.label(theme::dim(format!("· edits go to {}", tab.active)));
        }
    });
}

fn load_order_view(
    ui: &mut egui::Ui,
    world: &World,
    rec: &Rec,
    catalog: &Catalog,
    tab: &mut RecordsTab,
) {
    let key = (rec.kind.clone(), rec.id.clone());
    if tab.per_file.as_ref().is_none_or(|(k, _)| *k != key) {
        let root = records::records_root(world);
        let per: PerFile = rec
            .sources
            .iter()
            .map(|f| {
                (
                    f.clone(),
                    records::fields_in_file(&root, f, &rec.kind, &rec.id),
                )
            })
            .collect();
        tab.per_file = Some((key.clone(), per));
    }
    let Some((_, per)) = &tab.per_file else {
        return;
    };
    let conflicts = catalog.conflicts_of(&rec.kind, &rec.id);
    ui.add_space(10.0);
    egui::CollapsingHeader::new(
        RichText::new(format!("Load order ({} files)", per.len())).strong(),
    )
    .id_salt(("load order", rec.reference()))
    .default_open(true)
    .show(ui, |ui| {
        ui.label(theme::dim(
            "Each file's value, first loaded on the left; the one that stands is green, a \
                 value a later plugin replaced with another is red.",
        ));
        // Only the fields some later file sets.
        let fields: Vec<&String> = rec
            .data
            .keys()
            .filter(|k| {
                per.iter()
                    .skip(1)
                    .any(|(_, m)| m.as_ref().is_some_and(|m| m.contains_key(*k)))
            })
            .collect();
        egui::ScrollArea::horizontal()
            .id_salt(("load order scroll", rec.reference()))
            .show(ui, |ui| {
                egui::Grid::new(("load order grid", rec.reference()))
                    .num_columns(per.len() + 1)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        for (f, _) in per {
                            ui.label(RichText::new(short(f)).small().strong())
                                .on_hover_text(f);
                        }
                        ui.end_row();
                        for k in fields {
                            ui.label(crate::inspector::pretty(k));
                            let winner = rec.field_sources.get(k).cloned().unwrap_or_default();
                            let conflict = conflicts.iter().find(|c| &c.field == k);
                            for (f, m) in per {
                                let v = m.as_ref().and_then(|m| m.get(k));
                                let text = v.map_or(String::new(), |v| records::cell_text(Some(v)));
                                let (fg, bg) = if v.is_none() {
                                    (theme::TEXT_DIM, Color32::TRANSPARENT)
                                } else if *f == winner {
                                    (
                                        WINNER,
                                        if f == rec.defined_in() {
                                            Color32::TRANSPARENT
                                        } else {
                                            OVERRIDE_BG
                                        },
                                    )
                                } else if conflict.is_some_and(|c| c.overridden.contains(f)) {
                                    (CONFLICT, CONFLICT_BG)
                                } else {
                                    (theme::TEXT_DIM, Color32::TRANSPARENT)
                                };
                                egui::Frame::new()
                                    .fill(bg)
                                    .inner_margin(egui::Margin::symmetric(5, 2))
                                    .corner_radius(3.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(if text.is_empty() {
                                                "·".into()
                                            } else {
                                                text
                                            })
                                            .color(fg),
                                        );
                                    });
                            }
                            ui.end_row();
                        }
                    });
            });
    });
}

fn loot_preview(ui: &mut egui::Ui, world: &World, rec: &Rec, tab: &mut RecordsTab) {
    ui.add_space(10.0);
    egui::CollapsingHeader::new(RichText::new("Rolled").strong())
        .id_salt(("loot roll", rec.reference()))
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("For a player of level");
                ui.add(egui::Slider::new(&mut tab.loot_level, 1..=40));
            });
            let Some(records) = world.get_resource::<Records>() else {
                return;
            };
            if !engine_rpg::RpgRecords::present_in(records) {
                ui.label(theme::dim("Rolls need the RPG's items and skills loaded"));
                return;
            }
            let rpg = engine_rpg::RpgRecords::from_records(records);
            ui.label(theme::dim(
                "Five rolls, as a container of this list would fill (saved records):",
            ));
            for seed in 1..=5u64 {
                let got = engine_rpg::loot::roll(&rpg, &rec.id, tab.loot_level, seed);
                let text = if got.is_empty() {
                    "nothing".to_string()
                } else {
                    got.iter()
                        .map(|(item, n)| {
                            let name = rpg
                                .items
                                .get(item)
                                .map_or(item.as_str(), |i| i.name.as_str());
                            if *n > 1 {
                                format!("{n} × {name}")
                            } else {
                                name.to_string()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                ui.label(format!("🎲 {text}"));
            }
        });
}

/// A JSON value's editor; a field named after a kind (or a `"kind.id"` text) is a reference.
fn edit_json(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    kinds: &BTreeSet<String>,
    path: &str,
    field: &str,
    v: &mut Value,
    acts: &mut Vec<Act>,
) {
    match v {
        Value::Null => {
            ui.label(theme::dim("null"));
        }
        Value::Bool(b) => {
            ui.checkbox(b, "");
        }
        Value::Number(n) => {
            let mut x = n.as_f64().unwrap_or(0.0);
            let speed = (x.abs() * 0.01).clamp(0.01, 100.0);
            let drag = if n.is_f64() {
                egui::DragValue::new(&mut x)
                    .speed(speed)
                    .min_decimals(1)
                    .max_decimals(3)
            } else {
                egui::DragValue::new(&mut x)
                    .speed(speed.max(1.0))
                    .fixed_decimals(0)
            };
            if ui.add(drag).changed() {
                *n = if n.is_f64() {
                    serde_json::Number::from_f64(x).unwrap_or(n.clone())
                } else {
                    serde_json::Number::from(x.round() as i64)
                };
            }
        }
        Value::String(s) => {
            let kind = records::field_kind(field, kinds).filter(|_| !s.contains(' '));
            match kind {
                Some(kind) => ref_picker(ui, catalog, path, &kind, s, acts),
                None if s.chars().count() > 40 || s.contains('\n') => {
                    ui.add(
                        egui::TextEdit::multiline(s)
                            .desired_rows(2)
                            .desired_width(ui.available_width().clamp(260.0, 520.0)),
                    );
                }
                None => {
                    ui.add(
                        egui::TextEdit::singleline(s)
                            .desired_width(ui.available_width().clamp(180.0, 300.0)),
                    );
                }
            }
        }
        Value::Array(items) if crate::people_ui::is_color(field, items) => {
            crate::people_ui::color_edit(ui, items);
        }
        Value::Array(items) => {
            let short = items.len() <= 6
                && items
                    .iter()
                    .all(|x| matches!(x, Value::Number(_) | Value::String(_) | Value::Bool(_)));
            let mut remove = None;
            let mut body =
                |ui: &mut egui::Ui, items: &mut Vec<Value>, remove: &mut Option<usize>| {
                    for (i, item) in items.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button("✖").on_hover_text("Remove").clicked() {
                                *remove = Some(i);
                            }
                            ui.vertical(|ui| {
                                edit_json(
                                    ui,
                                    catalog,
                                    kinds,
                                    &format!("{path}/{i}"),
                                    field,
                                    item,
                                    acts,
                                );
                            });
                        });
                    }
                    if ui.small_button("➕ Add").clicked() {
                        let next = items
                            .last()
                            .map_or(Value::String(String::new()), blank_like);
                        items.push(next);
                    }
                };
            if short {
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| body(ui, items, &mut remove));
                });
            } else {
                egui::CollapsingHeader::new(theme::dim(format!("{} entries", items.len())))
                    .id_salt(("json array", path))
                    .default_open(items.len() <= 4)
                    .show(ui, |ui| body(ui, items, &mut remove));
            }
            if let Some(i) = remove {
                items.remove(i);
            }
        }
        Value::Object(map) => {
            let title = map
                .get("name")
                .or(map.get("id"))
                .or(map.get("item"))
                .or(map.get("text"))
                .and_then(Value::as_str)
                .map_or_else(|| format!("{} fields", map.len()), str::to_string);
            egui::CollapsingHeader::new(theme::dim(title))
                .id_salt(("json object", path))
                .default_open(map.len() <= 3)
                .show(ui, |ui| {
                    egui::Grid::new(("json object grid", path))
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for (k, item) in map.iter_mut() {
                                ui.label(theme::dim(crate::inspector::pretty(k)));
                                ui.vertical(|ui| {
                                    edit_json(
                                        ui,
                                        catalog,
                                        kinds,
                                        &format!("{path}/{k}"),
                                        k,
                                        item,
                                        acts,
                                    );
                                });
                                ui.end_row();
                            }
                        });
                });
        }
    }
}

/// An empty value of the same shape (a new list entry).
fn blank_like(v: &Value) -> Value {
    match v {
        Value::String(_) => Value::String(String::new()),
        Value::Number(n) if n.is_f64() => serde_json::json!(0.0),
        Value::Number(_) => serde_json::json!(0),
        Value::Bool(_) => Value::Bool(false),
        Value::Array(_) => Value::Array(Vec::new()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, v)| (k.clone(), blank_like(v))).collect())
        }
        Value::Null => Value::Null,
    }
}

/// A reference: the records of `kind` to pick from (searchable), a jump to the one named, and
/// a red mark when it names none.
fn ref_picker(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    path: &str,
    kind: &str,
    s: &mut String,
    acts: &mut Vec<Act>,
) {
    let target = catalog.get(kind, s);
    ui.horizontal(|ui| {
        let shown = match target {
            Some(r) if r.label() != r.id => format!("{}  ·  {}", r.label(), r.id),
            _ => s.clone(),
        };
        let text = if target.is_some() {
            RichText::new(format!("{} {shown}", kind_icon(kind)))
        } else {
            RichText::new(format!("⚠ {shown}")).color(CONFLICT)
        };
        let search_id = ui.id().with(("ref search", path));
        egui::ComboBox::from_id_salt(("ref", path))
            .selected_text(text)
            .width(ui.available_width().clamp(160.0, 320.0))
            .height(360.0)
            .show_ui(ui, |ui| {
                let mut search: String = ui.data_mut(|d| d.get_temp(search_id).unwrap_or_default());
                ui.add(
                    egui::TextEdit::singleline(&mut search)
                        .hint_text("🔍 search")
                        .desired_width(240.0),
                )
                .request_focus();
                let lower = search.to_lowercase();
                for r in catalog.of_kind(kind) {
                    let label = format!("{}  ·  {}", r.label(), r.id);
                    if !lower.is_empty() && !label.to_lowercase().contains(&lower) {
                        continue;
                    }
                    if ui.selectable_label(*s == r.id, label).clicked() {
                        *s = r.id.clone();
                    }
                }
                ui.data_mut(|d| d.insert_temp(search_id, search));
            })
            .response
            .on_hover_text(if target.is_some() {
                format!("{kind}.{s}")
            } else {
                format!("No {kind} '{s}': pick one, or make it")
            });
        if target.is_some()
            && ui
                .small_button("➡")
                .on_hover_text(format!("Go to {kind}.{s}"))
                .clicked()
        {
            acts.push(Act::Select(kind.to_string(), s.clone()));
        }
    });
}

// ------------------------------------------------------------------------- acts

fn run(world: &mut World, editor: &mut Editor, tab: &mut RecordsTab, act: Act) {
    let t = now(world);
    let root = records::records_root(world);
    match act {
        Act::Select(k, id) => select(tab, k, id),
        Act::Back => {
            if let Some(prev) = tab.back.pop() {
                tab.view = View::Kind(prev.0.clone());
                tab.selected = Some(prev);
            }
        }
        Act::Show(view) => {
            tab.view = view;
            tab.new_id = None;
        }
        Act::Save => match save(world, tab) {
            Ok(n) => say(
                tab,
                t,
                format!(
                    "Saved {n} record{} into {}",
                    if n == 1 { "" } else { "s" },
                    tab.active
                ),
                false,
            ),
            Err(e) => say(tab, t, e, true),
        },
        Act::Revert(None) => {
            tab.drafts.clear();
            tab.new_rows.clear();
            tab.conflicts.clear();
            tab.import_errors.clear();
        }
        Act::Revert(Some(key)) => {
            tab.drafts.remove(&key);
        }
        Act::Reload => {
            reload(world, tab);
            say(tab, t, "Read every record again", false);
        }
        Act::New(kind, id) => {
            let fields = template(tab.catalog.as_ref(), &kind);
            write_now(
                world,
                tab,
                &root,
                &kind,
                &id,
                Change::Create(fields),
                "Made",
            );
            select(tab, kind, id);
        }
        Act::Copy(kind, from, id) => {
            let fields = tab
                .drafts
                .get(&(kind.clone(), from.clone()))
                .cloned()
                .or_else(|| {
                    tab.catalog
                        .as_ref()
                        .and_then(|c| c.get(&kind, &from))
                        .map(|r| r.data.clone())
                })
                .unwrap_or_default();
            write_now(
                world,
                tab,
                &root,
                &kind,
                &id,
                Change::Create(fields),
                "Copied to",
            );
            select(tab, kind, id);
        }
        Act::Delete(kind, id) => {
            let defines = tab
                .catalog
                .as_ref()
                .and_then(|c| c.get(&kind, &id))
                .is_some_and(|r| r.defined_in() == tab.active);
            tab.drafts.remove(&(kind.clone(), id.clone()));
            write_now(
                world,
                tab,
                &root,
                &kind,
                &id,
                Change::Delete { defines },
                "Deleted",
            );
            tab.selected = None;
        }
        Act::SetActive(f) => {
            tab.active = f;
            say(tab, t, format!("Edits now go to {}", tab.active), false);
        }
        Act::Play(kind, id) => {
            if !tab.drafts.is_empty()
                && let Err(e) = save(world, tab)
            {
                say(tab, t, e, true);
                return;
            }
            let Some(rec) = tab.catalog.as_ref().and_then(|c| c.get(&kind, &id)) else {
                return;
            };
            let Some(args) = records::play_args(rec) else {
                return;
            };
            match launch(&args, tab.dry_run) {
                Ok(text) => say(tab, t, text, false),
                Err(e) => say(tab, t, e, true),
            }
        }
        Act::PlayAt(place, stage) => {
            if tab.places_map.unsaved() > 0
                && let Err(e) = crate::places_ui::save(&mut tab.places_map)
            {
                say(tab, t, e, true);
                return;
            }
            if !tab.drafts.is_empty()
                && let Err(e) = save(world, tab)
            {
                say(tab, t, e, true);
                return;
            }
            let mut args = vec!["--at".to_string(), place];
            if let Some((quest, stage)) = stage {
                args.extend(["--quest".to_string(), quest, "--stage".to_string(), stage]);
            }
            let said = launch(&args, tab.dry_run);
            tab.places_map.status = Some(match &said {
                Ok(text) => (text.clone(), false),
                Err(e) => (e.clone(), true),
            });
            match said {
                Ok(text) => say(tab, t, text, false),
                Err(e) => say(tab, t, e, true),
            }
        }
        Act::OpenQuest(file) => {
            let scripts = engine_script::scripts_root(world);
            let full = root.join(&file);
            let rel = full
                .strip_prefix(&scripts)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"));
            match rel {
                Some(rel) => {
                    crate::story::open(world, &rel);
                    editor.open_tab = Some(Tab::Story);
                }
                None => say(
                    tab,
                    t,
                    format!(
                        "The Story tab shows {}; this quest is in {file}",
                        scripts.display()
                    ),
                    true,
                ),
            }
        }
        act => {
            let catalog = tab.catalog.take().unwrap_or_default();
            let said = sheet_act(tab, &catalog, act);
            tab.catalog = Some(catalog);
            if let Some((text, error)) = said {
                say(tab, t, text, error);
            }
        }
    }
}

/// The spreadsheet's acts; what to say.
fn sheet_act(tab: &mut RecordsTab, catalog: &Catalog, act: Act) -> Option<(String, bool)> {
    let what = |k: &str| kind_title(k).to_lowercase();
    match act {
        Act::Export(kind) => {
            let first = visible_columns(tab, catalog, &kind);
            Some(match sheet_ui::export(tab, catalog, &kind, &first) {
                Ok((path, n)) => (
                    format!(
                        "Wrote {n} {} to {}. Edit it in Excel or Google Sheets, then 📄 Sheet, {} \
                         reads it back.",
                        what(&kind),
                        path.display(),
                        path.file_name()
                            .map(|f| f.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                    false,
                ),
                Err(e) => (e, true),
            })
        }
        Act::Import(kind, path) => {
            let r = sheet_ui::import_file(tab, catalog, &kind, &path);
            if r.is_ok() {
                tab.view = View::Changes;
            }
            Some(match r {
                Ok(text) => (text, false),
                Err(e) => (e, true),
            })
        }
        Act::Paste(kind, text) => {
            let base = tab
                .clip_base
                .clone()
                .filter(|(k, _)| *k == kind)
                .map(|(_, rows)| rows);
            let r = sheet_ui::import_text(tab, catalog, &kind, &text, "the paste", base.as_ref());
            if r.is_ok() {
                tab.view = View::Changes;
            }
            Some(match r {
                Ok(text) => (text, false),
                Err(e) => (format!("The paste isn't a sheet: {e}"), true),
            })
        }
        Act::CopyRows(kind) => {
            let first = visible_columns(tab, catalog, &kind);
            let (text, n) = sheet_ui::copy_rows(tab, catalog, &kind, &first);
            tab.clipboard = Some(text);
            Some((
                format!(
                    "Copied {n} {} as a sheet: paste them into Excel or Google Sheets, and paste \
                     them back here (Ctrl+V)",
                    what(&kind)
                ),
                false,
            ))
        }
        Act::ApplyBulk => {
            let field = tab
                .bulk
                .as_ref()
                .map(|b| b.field.clone())
                .unwrap_or_default();
            let n = sheet_ui::apply_bulk(tab, catalog);
            Some((
                format!(
                    "Changed {} on {n} record{}: unsaved until 💾 Save",
                    crate::inspector::pretty(&field),
                    if n == 1 { "" } else { "s" }
                ),
                false,
            ))
        }
        Act::Resolve(i, take) => {
            if i < tab.conflicts.len() {
                let c = tab.conflicts.remove(i);
                if take {
                    let key = (c.kind.clone(), c.cell.id.clone());
                    sheet_ui::set_field(tab, catalog, &key, &c.cell.field, c.cell.theirs);
                }
            }
            None
        }
        Act::ResolveAll(take) => {
            for c in std::mem::take(&mut tab.conflicts) {
                if take {
                    let key = (c.kind.clone(), c.cell.id.clone());
                    sheet_ui::set_field(tab, catalog, &key, &c.cell.field, c.cell.theirs);
                }
            }
            None
        }
        Act::DiscardNew(key) => {
            tab.new_rows.remove(&key);
            None
        }
        Act::Draft(key, field, v) => {
            sheet_ui::set_field(tab, catalog, &key, &field, v);
            None
        }
        Act::SetField(key, field, v) => {
            sheet_ui::set_field(tab, catalog, &key, &field, Some(v));
            select(tab, key.0, key.1);
            None
        }
        Act::RevertField(key, field) => {
            let was = catalog
                .get(&key.0, &key.1)
                .and_then(|r| r.data.get(&field))
                .cloned();
            sheet_ui::set_field(tab, catalog, &key, &field, was);
            None
        }
        _ => None,
    }
}

fn select(tab: &mut RecordsTab, kind: String, id: String) {
    let key = (kind.clone(), id);
    if tab.selected.as_ref() == Some(&key) {
        return;
    }
    if let Some(prev) = tab.selected.take() {
        tab.back.push(prev);
        if tab.back.len() > 50 {
            tab.back.remove(0);
        }
    }
    if !matches!(&tab.view, View::Kind(k) if *k == kind) && !matches!(tab.view, View::File(_)) {
        tab.view = View::Kind(kind);
    }
    tab.selected = Some(key);
    tab.new_id = None;
    tab.copy_id = None;
    tab.block = None;
}

/// A new record's fields: the kind's usual fields, empty.
fn template(catalog: Option<&Catalog>, kind: &str) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(c) = catalog {
        let mut count: BTreeMap<String, (usize, Value)> = BTreeMap::new();
        let mut n = 0;
        for r in c.of_kind(kind) {
            n += 1;
            for (k, v) in &r.data {
                count.entry(k.clone()).or_insert((0, blank_like(v))).0 += 1;
            }
        }
        for (k, (c, v)) in count {
            if c * 2 >= n {
                out.insert(k, v);
            }
        }
    }
    if out.is_empty() {
        out.insert("name".into(), Value::String(String::new()));
        if records::PEOPLE_KINDS.contains(&kind) {
            for f in ["origin", "home", "work"] {
                out.insert(f.into(), Value::String(String::new()));
            }
            out.insert("items".into(), Value::Array(Vec::new()));
        }
    }
    out
}

fn write_now(
    world: &mut World,
    tab: &mut RecordsTab,
    root: &Path,
    kind: &str,
    id: &str,
    change: Change,
    verb: &str,
) {
    let t = now(world);
    let result = records::write_change(root, &tab.active, kind, id, &change)
        .and_then(|_| records::ensure_loaded(root, &tab.active));
    match result {
        Ok(_) => {
            reload(world, tab);
            say(
                tab,
                t,
                format!("{verb} {kind}.{id} in {}", tab.active),
                false,
            );
        }
        Err(e) => say(tab, t, e, true),
    }
}

/// Write every draft: a quest into its file, a record into the active file. The number saved.
pub fn save(world: &mut World, tab: &mut RecordsTab) -> Result<usize, String> {
    let root = records::records_root(world);
    let Some(catalog) = tab.catalog.as_ref() else {
        return Ok(0);
    };
    let mut n = 0;
    tab.cell = None;
    for ((kind, id), after) in &tab.drafts {
        let Some(rec) = catalog.get(kind, id) else {
            continue;
        };
        let d = records::delta(&rec.data, after);
        if d.is_empty() {
            continue;
        }
        let file = rec.quest_file.clone().unwrap_or_else(|| tab.active.clone());
        if rec.quest_file.is_none()
            && rec.defined_in() != file
            && d.iter().any(|(_, v)| v.is_none())
        {
            return Err(format!(
                "{kind}.{id}: a plugin can't remove a field; make {} active to remove it there",
                rec.defined_in()
            ));
        }
        records::write_change(&root, &file, kind, id, &Change::Fields(d))?;
        n += 1;
    }
    for ((kind, id), data) in &tab.new_rows {
        records::write_change(&root, &tab.active, kind, id, &Change::Create(data.clone()))?;
        n += 1;
    }
    tab.new_rows.clear();
    if n > 0 {
        records::ensure_loaded(&root, &tab.active)?;
    }
    tab.drafts.clear();
    reload(world, tab);
    Ok(n)
}

/// Start the game beside the editor's own program with `args`.
fn launch(args: &[String], dry_run: bool) -> Result<String, String> {
    let name = if cfg!(windows) { "rpg.exe" } else { "rpg" };
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(name);
    let line = format!("rpg {}", args.join(" "));
    if dry_run {
        return Ok(format!("⏵ Would start {line} (records saved)"));
    }
    if !exe.exists() {
        return Err(format!(
            "No game beside the editor ({}): build it with cargo build -p rpg --release",
            exe.display()
        ));
    }
    std::process::Command::new(&exe)
        .args(args)
        .spawn()
        .map_err(|e| format!("{line}: {e}"))?;
    Ok(format!("⏵ Started {line}"))
}
