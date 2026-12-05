//! The Records table as a spreadsheet: cells typed into in place, many records picked and
//! changed at once (set, add, change by a percentage, remove) with the change previewed in the
//! table first, CSV sheets out to Excel or Google Sheets and back with a three-way merge, rows
//! copied and pasted as TSV, and the Unsaved changes view that lists every edit, new record and
//! conflict before Save. The logic is in [`crate::sheet`]; round notes in editor-import.md
//! (Round 30).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use egui::{Color32, RichText};
use serde_json::{Map, Value};

use crate::records::{self, Catalog};
use crate::records_ui::{Act, CONFLICT, DRAFT, RecordsTab, View, WINNER, kind_title};
use crate::sheet::{self, Fate, Op, Rows};
use crate::theme;

/// A record by kind and id.
pub type Key = (String, String);

/// A table cell being typed into.
pub struct CellEdit {
    pub key: Key,
    pub field: String,
    pub text: String,
    /// Focus was asked for (on the first frame).
    pub focused: bool,
    /// Why the text can't be the field's value.
    pub error: Option<String>,
}

/// What a bulk change does to the picked records' field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkOp {
    Set,
    Add,
    Percent,
    Remove,
}

/// A change to one field of the picked records, previewed in the table until it is applied.
#[derive(Debug, Clone)]
pub struct Bulk {
    pub field: String,
    pub op: BulkOp,
    pub text: String,
    /// Whole numbers stay whole.
    pub whole: bool,
}

impl Default for Bulk {
    fn default() -> Self {
        Self {
            field: String::new(),
            op: BulkOp::Add,
            text: String::new(),
            whole: true,
        }
    }
}

impl Bulk {
    /// The field's value after the change, for a record whose value is `v` (None: no change).
    pub fn after(&self, v: Option<&Value>) -> Option<Option<Value>> {
        let op = match self.op {
            BulkOp::Remove => Op::Remove,
            BulkOp::Set => Op::Set(sheet::value_of(&self.text, v).ok()??),
            BulkOp::Add => Op::Add(number(&self.text)?),
            BulkOp::Percent => Op::Mul(1.0 + number(&self.text)? / 100.0),
        };
        sheet::apply(&op, v, self.whole)
    }

    /// Whether the change is ready to preview.
    pub fn ready(&self) -> bool {
        !self.field.is_empty() && (self.op == BulkOp::Remove || !self.text.trim().is_empty())
    }
}

fn number(text: &str) -> Option<f64> {
    let t = text.trim().trim_start_matches('+').replace(',', ".");
    t.parse::<f64>().ok().filter(|f| f.is_finite())
}

/// A cell both the sheet and the editor changed since the export.
#[derive(Debug, Clone)]
pub struct Conflict {
    pub kind: String,
    /// The sheet's file name, or "paste".
    pub source: String,
    pub cell: sheet::Cell,
}

/// Where sheets go and how they are written.
pub struct Sheets {
    /// Sheets are written to `<home>/sheets`, their bases to `<home>/.editor/sheets`.
    pub home: PathBuf,
    /// `;` with a decimal comma (Excel where the decimal mark is a comma, as in Norway), or `,`
    /// with a decimal point.
    pub semicolon: bool,
}

impl Default for Sheets {
    fn default() -> Self {
        Self {
            home: PathBuf::from("."),
            semicolon: true,
        }
    }
}

impl Sheets {
    pub fn dir(&self) -> PathBuf {
        self.home.join("sheets")
    }

    fn base_path(&self, csv: &Path) -> PathBuf {
        let name = csv
            .file_name()
            .map_or_else(|| "sheet".to_string(), |n| n.to_string_lossy().into_owned());
        self.home
            .join(".editor/sheets")
            .join(format!("{name}.base.json"))
    }

    /// The CSV files in the sheets folder, newest first.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut out: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("csv")))
            .map(|p| {
                let t = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                (t, p)
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        out.into_iter().map(|(_, p)| p).collect()
    }
}

// ------------------------------------------------------------------------- records as rows

/// The kind's records as the editor has them now: loaded, with unsaved edits and new records.
pub fn current(tab: &RecordsTab, catalog: &Catalog, kind: &str) -> Rows {
    let mut out = Rows::new();
    for r in catalog.of_kind(kind) {
        let data = tab
            .drafts
            .get(&(r.kind.clone(), r.id.clone()))
            .unwrap_or(&r.data);
        out.insert(r.id.clone(), data.clone());
    }
    for ((k, id), data) in &tab.new_rows {
        if k == kind {
            out.insert(id.clone(), data.clone());
        }
    }
    out
}

/// The record's key under its own kind (a view's kind may be an alias).
fn key_for(catalog: &Catalog, kind: &str, id: &str) -> Key {
    let k = catalog
        .of_kind(kind)
        .find(|r| r.id == id)
        .map_or_else(|| kind.to_string(), |r| r.kind.clone());
    (k, id.to_string())
}

/// A record's fields as the editor has them now.
pub fn data_of<'a>(
    tab: &'a RecordsTab,
    catalog: &'a Catalog,
    key: &Key,
) -> Option<&'a Map<String, Value>> {
    tab.new_rows
        .get(key)
        .or_else(|| tab.drafts.get(key))
        .or_else(|| catalog.get(&key.0, &key.1).map(|r| &r.data))
}

/// Sets (or, with None, removes) one field, as an unsaved edit.
pub fn set_field(
    tab: &mut RecordsTab,
    catalog: &Catalog,
    key: &Key,
    field: &str,
    v: Option<Value>,
) {
    if let Some(new) = tab.new_rows.get_mut(key) {
        match v {
            Some(v) => {
                new.insert(field.to_string(), v);
            }
            None => {
                new.remove(field);
            }
        }
        return;
    }
    let Some(rec) = catalog.get(&key.0, &key.1) else {
        return;
    };
    let mut data = tab
        .drafts
        .get(key)
        .cloned()
        .unwrap_or_else(|| rec.data.clone());
    match v {
        Some(v) => {
            data.insert(field.to_string(), v);
        }
        None => {
            data.remove(field);
        }
    }
    if data == rec.data {
        tab.drafts.remove(key);
    } else {
        tab.drafts.insert(key.clone(), data);
    }
}

/// A file name for a kind's sheet: "items", "loot_lists".
pub fn file_stem(kind: &str) -> String {
    kind_title(kind).to_lowercase().replace(' ', "_")
}

// ------------------------------------------------------------------------- out and back

/// Writes the kind as `sheets/<kind>.csv` (with Excel's byte order mark) and keeps what it wrote
/// as the sheet's base. The path and how many records.
pub fn export(
    tab: &RecordsTab,
    catalog: &Catalog,
    kind: &str,
    first: &[String],
) -> Result<(PathBuf, usize), String> {
    let rows = current(tab, catalog, kind);
    if rows.is_empty() {
        return Err(format!("No {} to export", kind_title(kind).to_lowercase()));
    }
    let cols = sheet::columns(rows.values(), first);
    let comma = tab.sheets.semicolon;
    let table = sheet::sheet(&rows, &cols, comma);
    let path = tab.sheets.dir().join(format!("{}.csv", file_stem(kind)));
    let sep = if comma { ';' } else { ',' };
    std::fs::create_dir_all(tab.sheets.dir()).map_err(|e| e.to_string())?;
    std::fs::write(&path, format!("\u{feff}{}", sheet::write(&table, sep)))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let base = tab.sheets.base_path(&path);
    if let Some(dir) = base.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let doc = serde_json::json!({ "kind": kind, "rows": rows });
    std::fs::write(&base, serde_json::to_string(&doc).unwrap_or_default())
        .map_err(|e| format!("{}: {e}", base.display()))?;
    Ok((path, rows.len()))
}

/// The base kept when a sheet was exported, if it was exported from here as this kind.
fn base_of(tab: &RecordsTab, csv: &Path, kind: &str) -> Option<Rows> {
    let text = std::fs::read_to_string(tab.sheets.base_path(csv)).ok()?;
    let doc: Value = serde_json::from_str(&text).ok()?;
    if doc.get("kind")?.as_str()? != kind {
        return None;
    }
    serde_json::from_value(doc.get("rows")?.clone()).ok()
}

/// Reads a sheet back into the kind. Cells only the sheet changed become unsaved edits, rows
/// with new ids new records, and cells both changed conflicts to decide. What it did, in words.
pub fn import_file(
    tab: &mut RecordsTab,
    catalog: &Catalog,
    kind: &str,
    path: &Path,
) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let base = base_of(tab, path, kind);
    let name = path
        .file_name()
        .map_or_else(|| "the sheet".into(), |n| n.to_string_lossy().into_owned());
    import_text(tab, catalog, kind, &text, &name, base.as_ref())
}

/// Reads sheet text (CSV, or TSV from a paste) back into the kind; see [`import_file`].
pub fn import_text(
    tab: &mut RecordsTab,
    catalog: &Catalog,
    kind: &str,
    text: &str,
    source: &str,
    base: Option<&Rows>,
) -> Result<String, String> {
    let table = sheet::read(text, sheet::detect_separator(text))?;
    let ours = current(tab, catalog, kind);
    let m = sheet::merge(&table, &ours, base)?;
    let mut records = BTreeSet::new();
    let mut applied = 0;
    let mut conflicts = 0;
    for c in m.cells {
        let key = key_for(catalog, kind, &c.id);
        tab.conflicts
            .retain(|x| !(x.kind == key.0 && x.cell.id == c.id && x.cell.field == c.field));
        match c.fate {
            Fate::Apply => {
                set_field(tab, catalog, &key, &c.field, c.theirs.clone());
                records.insert(c.id.clone());
                applied += 1;
            }
            Fate::Conflict => {
                conflicts += 1;
                tab.conflicts.push(Conflict {
                    kind: key.0,
                    source: source.to_string(),
                    cell: c,
                });
            }
        }
    }
    let new = m.new.len();
    for (id, data) in m.new {
        tab.new_rows.insert((kind.to_string(), id), data);
    }
    tab.import_errors = m.errors.iter().map(|e| format!("{source}: {e}")).collect();
    let what = kind_title(kind).to_lowercase();
    let mut parts = vec![format!(
        "{applied} cell{} in {} {what}",
        if applied == 1 { "" } else { "s" },
        records.len()
    )];
    if new > 0 {
        parts.push(format!("{new} new"));
    }
    if conflicts > 0 {
        parts.push(format!(
            "{conflicts} conflict{} to decide",
            if conflicts == 1 { "" } else { "s" }
        ));
    }
    if m.kept > 0 {
        parts.push(format!(
            "{} editor change{} kept",
            m.kept,
            if m.kept == 1 { "" } else { "s" }
        ));
    }
    if !m.errors.is_empty() {
        parts.push(format!("{} unreadable", m.errors.len()));
    }
    if m.skipped_rows > 0 {
        parts.push(format!("{} rows without an id skipped", m.skipped_rows));
    }
    Ok(format!(
        "From {source}{}: {}. Nothing is saved until 💾 Save.",
        if base.is_some() {
            " (three-way, against its export)"
        } else {
            ""
        },
        parts.join(", ")
    ))
}

/// The picked rows as TSV with a header, for a spreadsheet; what was copied becomes the base a
/// paste of the same rows is weighed against.
pub fn copy_rows(
    tab: &mut RecordsTab,
    catalog: &Catalog,
    kind: &str,
    first: &[String],
) -> (String, usize) {
    let all = current(tab, catalog, kind);
    let picked: BTreeSet<&str> = tab.picked.iter().map(|(_, id)| id.as_str()).collect();
    let rows: Rows = all
        .into_iter()
        .filter(|(id, _)| picked.is_empty() || picked.contains(id.as_str()))
        .collect();
    let cols = sheet::columns(rows.values(), first);
    let text = sheet::write(&sheet::sheet(&rows, &cols, tab.sheets.semicolon), '\t');
    let n = rows.len();
    tab.clip_base = Some((kind.to_string(), rows));
    (text, n)
}

// ------------------------------------------------------------------------- bulk

/// The bar over the table while more than one record is picked.
pub fn bulk_bar(
    ui: &mut egui::Ui,
    tab: &mut RecordsTab,
    catalog: &Catalog,
    kind: &str,
    visible: &[String],
    acts: &mut Vec<Act>,
) {
    let picked: Vec<Key> = tab.picked.iter().cloned().collect();
    let datas: Vec<Map<String, Value>> = picked
        .iter()
        .filter_map(|k| data_of(tab, catalog, k).cloned())
        .collect();
    let mut fields: Vec<String> = datas
        .iter()
        .flat_map(|d| d.keys().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    fields.sort_by_key(|f| (!visible.contains(f), f.clone()));
    let bulk = tab.bulk.get_or_insert_with(Bulk::default);
    if bulk.field.is_empty() || !fields.contains(&bulk.field) {
        bulk.field = visible
            .iter()
            .find(|c| {
                datas
                    .iter()
                    .any(|d| d.get(*c).is_some_and(Value::is_number))
            })
            .or(fields.first())
            .cloned()
            .unwrap_or_default();
    }
    let changes = datas
        .iter()
        .filter(|d| bulk.ready() && bulk.after(d.get(&bulk.field)).is_some())
        .count();
    egui::Frame::new()
        .fill(Color32::from_rgb(0x1c, 0x28, 0x3a))
        .stroke(egui::Stroke::new(1.0, theme::ACCENT_DIM))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {} picked",
                        picked.len(),
                        kind_title(kind).to_lowercase()
                    ))
                    .strong()
                    .color(theme::ACCENT),
                );
                ui.separator();
                egui::ComboBox::from_id_salt("records bulk field")
                    .selected_text(crate::inspector::pretty(&bulk.field))
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for f in &fields {
                            ui.selectable_value(
                                &mut bulk.field,
                                f.clone(),
                                crate::inspector::pretty(f),
                            );
                        }
                    });
                for (op, name) in [
                    (BulkOp::Set, "Set to"),
                    (BulkOp::Add, "Add"),
                    (BulkOp::Percent, "Change by %"),
                    (BulkOp::Remove, "Remove field"),
                ] {
                    ui.selectable_value(&mut bulk.op, op, name);
                }
                if bulk.op != BulkOp::Remove {
                    ui.add(
                        egui::TextEdit::singleline(&mut bulk.text)
                            .hint_text(match bulk.op {
                                BulkOp::Set => "value",
                                BulkOp::Add => "+3 or -2",
                                _ => "+15 or -10",
                            })
                            .desired_width(90.0),
                    );
                }
                let numbers = datas
                    .iter()
                    .any(|d| d.get(&bulk.field).is_some_and(|v| v.is_i64() || v.is_u64()));
                if numbers && matches!(bulk.op, BulkOp::Add | BulkOp::Percent) {
                    ui.checkbox(&mut bulk.whole, "Whole numbers");
                }
                let apply = egui::Button::new(
                    RichText::new(format!("✔ Apply to {changes}")).color(if changes > 0 {
                        DRAFT
                    } else {
                        theme::TEXT_DIM
                    }),
                );
                if ui
                    .add_enabled(changes > 0, apply)
                    .on_hover_text("Make the previewed change as unsaved edits")
                    .clicked()
                {
                    acts.push(Act::ApplyBulk);
                }
                ui.separator();
                if ui
                    .button("📋 Copy rows")
                    .on_hover_text(
                        "The picked rows as a sheet, to paste into Excel or Google Sheets (Ctrl+C)",
                    )
                    .clicked()
                {
                    acts.push(Act::CopyRows(kind.to_string()));
                }
                if ui.button("✖").on_hover_text("Pick nothing (Esc)").clicked() {
                    tab.picked.clear();
                }
            });
            let field = bulk.field.clone();
            let before = sheet::stats(datas.iter().filter_map(|d| d.get(&field)));
            if let Some((sum, mean, lo, hi, n)) = before {
                let mut line = format!(
                    "{} over {n}:  sum {}  ·  mean {}  ·  least {}  ·  most {}",
                    crate::inspector::pretty(&field),
                    short_num(sum),
                    short_num(mean),
                    short_num(lo),
                    short_num(hi)
                );
                if bulk.ready() && changes > 0 {
                    let after: Vec<Value> = datas
                        .iter()
                        .filter_map(|d| match bulk.after(d.get(&field)) {
                            Some(v) => v,
                            None => d.get(&field).cloned(),
                        })
                        .collect();
                    if let Some((_, m2, lo2, hi2, _)) = sheet::stats(after.iter()) {
                        line.push_str(&format!(
                            "     ➡  mean {}  ·  least {}  ·  most {}",
                            short_num(m2),
                            short_num(lo2),
                            short_num(hi2)
                        ));
                    }
                }
                ui.label(theme::dim(line));
            }
        });
}

/// The picked records' field as the bulk change would leave it, for the table's preview.
pub fn preview(
    tab: &RecordsTab,
    key: &Key,
    field: &str,
    v: Option<&Value>,
) -> Option<Option<Value>> {
    let bulk = tab.bulk.as_ref()?;
    if bulk.field != field || tab.picked.len() < 2 || !tab.picked.contains(key) || !bulk.ready() {
        return None;
    }
    bulk.after(v)
}

/// Makes the previewed bulk change. How many records changed.
pub fn apply_bulk(tab: &mut RecordsTab, catalog: &Catalog) -> usize {
    let Some(bulk) = tab.bulk.clone() else {
        return 0;
    };
    let mut n = 0;
    for key in tab.picked.clone() {
        let Some(data) = data_of(tab, catalog, &key) else {
            continue;
        };
        if let Some(v) = bulk.after(data.get(&bulk.field)) {
            set_field(tab, catalog, &key, &bulk.field, v);
            n += 1;
        }
    }
    if let Some(b) = tab.bulk.as_mut() {
        b.text.clear();
    }
    n
}

pub fn short_num(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1.0e12 {
        format!("{}", f as i64)
    } else {
        let s = format!("{f:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

// ------------------------------------------------------------------------- the sheet menu

/// The 📄 Sheet menu beside a kind's title.
pub fn sheet_menu(ui: &mut egui::Ui, tab: &mut RecordsTab, kind: &str, acts: &mut Vec<Act>) {
    ui.menu_button("📄 Sheet", |ui| {
        ui.set_min_width(330.0);
        let file = format!("sheets/{}.csv", file_stem(kind));
        if ui
            .button(format!("💾 Export {} to {file}", kind_title(kind).to_lowercase()))
            .on_hover_text(
                "Every record of this kind as a row, unsaved edits included, for Excel or Google \
                 Sheets. What it writes is kept, so the sheet can come back with a three-way merge.",
            )
            .clicked()
        {
            acts.push(Act::Export(kind.to_string()));
            ui.close();
        }
        let files = tab.sheets.files();
        ui.add_space(4.0);
        ui.label(theme::dim(if files.is_empty() {
            "No sheets in sheets/ yet".to_string()
        } else {
            "Read a sheet back:".to_string()
        }));
        for f in files.iter().take(12) {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let three_way = tab.sheets.base_path(f).exists();
            if ui
                .button(format!("📂 {name}"))
                .on_hover_text(if three_way {
                    "Exported from here: merged three ways, cell by cell"
                } else {
                    "Not exported from here: filled cells that differ are taken"
                })
                .clicked()
            {
                acts.push(Act::Import(kind.to_string(), f.clone()));
                ui.close();
            }
        }
        ui.separator();
        ui.label(theme::dim("Rows: pick with Ctrl/Shift+click, Ctrl+A for all"));
        ui.label(theme::dim("Ctrl+C copies them as a sheet; Ctrl+V pastes rows back"));
        ui.separator();
        ui.radio_value(&mut tab.sheets.semicolon, true, "; and decimal comma (Excel in Norway)");
        ui.radio_value(&mut tab.sheets.semicolon, false, ", and decimal point (English Excel, Sheets)");
    });
}

// ------------------------------------------------------------------------- unsaved changes

/// How many things wait for Save: edited and new records, and conflicts.
pub fn pending(tab: &RecordsTab) -> usize {
    tab.drafts.len() + tab.new_rows.len() + tab.conflicts.len()
}

fn value_text(v: Option<&Value>) -> RichText {
    match v {
        None => RichText::new("(left out)").italics().color(theme::TEXT_DIM),
        Some(v) => {
            let mut t = sheet::cell_of(Some(v));
            if t.chars().count() > 60 {
                t = t.chars().take(60).collect::<String>() + "…";
            }
            RichText::new(t)
        }
    }
}

/// The Unsaved changes view: conflicts to decide, new records and every edited field.
pub fn changes(ui: &mut egui::Ui, catalog: &Catalog, tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("⏺  Unsaved changes").size(17.0).strong());
        ui.label(theme::dim(format!(
            "{} edited, {} new, {} to decide  ·  💾 Save writes them into {}",
            tab.drafts.len(),
            tab.new_rows.len(),
            tab.conflicts.len(),
            tab.active
        )));
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .id_salt("records changes")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if pending(tab) == 0 && tab.import_errors.is_empty() {
                ui.add_space(20.0);
                ui.label(theme::dim(
                    "Nothing waits for Save. Edits in the table, the details, a bulk change or a \
                     sheet read back show here first.",
                ));
            }
            if !tab.import_errors.is_empty() {
                heading(ui, "CELLS THAT COULDN'T BE READ", CONFLICT);
                for e in &tab.import_errors {
                    ui.label(RichText::new(format!("⚠ {e}")).color(CONFLICT));
                }
                if ui.small_button("✖ Clear").clicked() {
                    tab.import_errors.clear();
                }
                ui.add_space(10.0);
            }
            if !tab.conflicts.is_empty() {
                heading(ui, "CHANGED IN BOTH: DECIDE", CONFLICT);
                ui.label(theme::dim(
                    "The sheet and the editor both changed these cells since the export.",
                ));
                ui.horizontal(|ui| {
                    if ui.button("Keep all of the editor's").clicked() {
                        acts.push(Act::ResolveAll(false));
                    }
                    if ui.button("Take all of the sheet's").clicked() {
                        acts.push(Act::ResolveAll(true));
                    }
                });
                egui::Grid::new("records conflicts")
                    .striped(true)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for h in ["Record", "Field", "At export", "In the editor", "In the sheet", ""] {
                            ui.label(theme::dim(h));
                        }
                        ui.end_row();
                        for (i, c) in tab.conflicts.iter().enumerate() {
                            if ui.link(format!("{}.{}", c.kind, c.cell.id)).clicked() {
                                acts.push(Act::Select(c.kind.clone(), c.cell.id.clone()));
                            }
                            ui.label(crate::inspector::pretty(&c.cell.field));
                            ui.label(value_text(c.cell.base.as_ref()).color(theme::TEXT_DIM));
                            ui.label(value_text(c.cell.ours.as_ref()).color(DRAFT));
                            ui.label(value_text(c.cell.theirs.as_ref()).color(theme::ACCENT))
                                .on_hover_text(format!("From {}", c.source));
                            ui.horizontal(|ui| {
                                if ui.small_button("Keep editor's").clicked() {
                                    acts.push(Act::Resolve(i, false));
                                }
                                if ui.small_button("Take sheet's").clicked() {
                                    acts.push(Act::Resolve(i, true));
                                }
                            });
                            ui.end_row();
                        }
                    });
                ui.add_space(12.0);
            }
            if !tab.new_rows.is_empty() {
                heading(ui, "NEW RECORDS", WINNER);
                egui::Grid::new("records new rows")
                    .striped(true)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for ((k, id), data) in &tab.new_rows {
                            ui.label(RichText::new(format!("➕ {k}.{id}")).color(WINNER));
                            let name = data
                                .get("name")
                                .or(data.get("title"))
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            ui.label(name);
                            let fields: Vec<String> = data
                                .iter()
                                .filter(|(f, _)| *f != "name")
                                .map(|(f, v)| format!("{f} {}", sheet::cell_of(Some(v))))
                                .collect();
                            ui.label(theme::dim(fields.join("  ·  ")));
                            if ui.small_button("✖ Drop").clicked() {
                                acts.push(Act::DiscardNew((k.clone(), id.clone())));
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(12.0);
            }
            if !tab.drafts.is_empty() {
                heading(ui, "EDITED", DRAFT);
                let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
                for (k, _) in tab.drafts.keys() {
                    *by_kind.entry(k.as_str()).or_default() += 1;
                }
                ui.label(theme::dim(
                    by_kind
                        .iter()
                        .map(|(k, n)| format!("{n} {}", kind_title(k).to_lowercase()))
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
                egui::Grid::new("records edited")
                    .striped(true)
                    .spacing([18.0, 5.0])
                    .show(ui, |ui| {
                        for h in ["Record", "Field", "Loaded", "Now", ""] {
                            ui.label(theme::dim(h));
                        }
                        ui.end_row();
                        for (key, after) in &tab.drafts {
                            let Some(rec) = catalog.get(&key.0, &key.1) else {
                                continue;
                            };
                            let plugin_cant_remove =
                                rec.quest_file.is_none() && rec.defined_in() != tab.active;
                            let mut first = true;
                            for (field, now) in records::delta(&rec.data, after) {
                                if first {
                                    if ui
                                        .link(format!("{} {}", rec.reference(), rec.label()))
                                        .clicked()
                                    {
                                        acts.push(Act::Select(key.0.clone(), key.1.clone()));
                                    }
                                    first = false;
                                } else {
                                    ui.label("");
                                }
                                ui.label(crate::inspector::pretty(&field));
                                ui.label(value_text(rec.data.get(&field)).color(theme::TEXT_DIM));
                                let mut t = value_text(now.as_ref()).color(DRAFT);
                                if now.is_none() && plugin_cant_remove {
                                    t = t.color(CONFLICT);
                                }
                                let r = ui.label(t);
                                if now.is_none() && plugin_cant_remove {
                                    r.on_hover_text(format!(
                                        "A plugin can't remove a field: make {} active to remove it",
                                        rec.defined_in()
                                    ));
                                }
                                if ui.small_button("↺").on_hover_text("Undo this field").clicked() {
                                    acts.push(Act::RevertField(key.clone(), field.clone()));
                                }
                                ui.end_row();
                            }
                        }
                    });
            }
        });
}

fn heading(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).small().strong().color(color));
}

/// The sidebar line for the Unsaved changes view.
pub fn sidebar_line(ui: &mut egui::Ui, tab: &RecordsTab, acts: &mut Vec<Act>) {
    let n = pending(tab);
    let text = RichText::new(format!("⏺  Unsaved changes  {n}"))
        .size(14.0)
        .color(if !tab.conflicts.is_empty() {
            CONFLICT
        } else if n > 0 {
            DRAFT
        } else {
            theme::TEXT_DIM
        });
    if ui
        .selectable_label(tab.view == View::Changes, text)
        .clicked()
    {
        acts.push(Act::Show(View::Changes));
    }
}
