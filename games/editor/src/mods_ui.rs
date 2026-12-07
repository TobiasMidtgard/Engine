//! Records › 🔌 Mods ([`crate::mods`]): the plugins in load order, switched on and off and moved
//! up and down (written to `plugins/load_order.txt`), a new plugin made, and what each one does
//! to the game, the way xEdit shows it: records it adds, fields it changes, edits identical to
//! what they replace (cleaned with one press), deletes, and the changes a later plugin
//! overrides. Below, every field two plugins set differently, and which value stands.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use egui::{Color32, RichText};
use engine::prelude::World;
use serde_json::Value;

use crate::mods::{self, Change, Does, OrderLine, Report};
use crate::records::{self, Catalog};
use crate::records_ui::{self, Act, CONFLICT, DRAFT, RecordsTab};
use crate::theme;

const ADDS: Color32 = Color32::from_rgb(0x5a, 0xb8, 0x6a);
const SAME: Color32 = Color32::from_rgb(0x8a, 0x8e, 0x96);

#[derive(Default)]
pub struct ModsState {
    /// The plugin shown (`plugins/<name>`).
    pub selected: Option<String>,
    pub new_name: String,
    cache: Option<(u64, Vec<Report>)>,
    pub status: Option<(String, bool)>,
    /// Show only the changes that need a look (no-ops, overridden, deletes of nothing).
    pub only_problems: bool,
}

impl ModsState {
    /// The last report made for `file` (`plugins/<name>`), if the view has been drawn.
    pub(crate) fn report(&self, file: &str) -> Option<Report> {
        self.cache
            .as_ref()?
            .1
            .iter()
            .find(|r| r.file == file)
            .cloned()
    }
}

/// Takes `file`'s no-op edits (as `r` found them) out of it on disk.
pub(crate) fn clean_file(root: &Path, file: &str, r: &Report) -> Result<(), String> {
    let set: BTreeSet<(String, String, String)> = r
        .changes
        .iter()
        .filter(|c| c.does == Does::Same)
        .map(|c| (c.kind.clone(), c.id.clone(), c.field.clone()))
        .collect();
    let path = root.join(file);
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    std::fs::write(&path, mods::clean(&text, &set)?).map_err(|e| e.to_string())
}

fn chip(ui: &mut egui::Ui, text: String, color: Color32, hint: &str) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.22))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(theme::TEXT).size(12.0));
        })
        .response
        .on_hover_text(hint);
}

/// Every record file then the plugins switched on, as (name, text).
fn load_files(root: &Path, catalog: &Catalog, order: &[OrderLine]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = catalog
        .files
        .iter()
        .filter(|f| f.starts_with("records/"))
        .map(|f| {
            (
                f.clone(),
                std::fs::read_to_string(root.join(f)).unwrap_or_default(),
            )
        })
        .collect();
    for l in order {
        if let OrderLine::Plugin { name, on: true } = l {
            let f = format!("plugins/{name}");
            if let Ok(text) = std::fs::read_to_string(root.join(&f)) {
                out.push((f, text));
            }
        }
    }
    out
}

fn write_order(root: &Path, lines: &[OrderLine]) -> Result<(), String> {
    let dir = root.join("plugins");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("load_order.txt"), mods::write_order(lines)).map_err(|e| e.to_string())
}

fn short(v: Option<&Value>) -> String {
    let t = records::cell_text(v);
    if t.chars().count() > 40 {
        format!("{}…", t.chars().take(39).collect::<String>())
    } else if t.is_empty() {
        "·".into()
    } else {
        t
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    world: &World,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    acts: &mut Vec<Act>,
) {
    let root = records::records_root(world);
    let (mut order, unlisted) = mods::plugins(&root);
    let files = load_files(&root, catalog, &order);
    let key = records::hash_str(&format!(
        "{}|{}",
        tab.generation,
        files
            .iter()
            .map(|(n, t)| format!("{n}:{}", records::hash_str(t)))
            .collect::<Vec<_>>()
            .join(",")
    ));
    let st = &mut tab.mods;
    if st.cache.as_ref().is_none_or(|c| c.0 != key) {
        st.cache = Some((key, mods::reports(&files)));
    }
    let reports: Vec<Report> = st.cache.as_ref().map(|c| c.1.clone()).unwrap_or_default();
    let by_file: BTreeMap<&str, &Report> = reports.iter().map(|r| (r.file.as_str(), r)).collect();
    let plugin_names: Vec<String> = order
        .iter()
        .filter_map(|l| match l {
            OrderLine::Plugin { name, .. } => Some(format!("plugins/{name}")),
            OrderLine::Text(_) => None,
        })
        .collect();
    if st
        .selected
        .as_ref()
        .is_none_or(|s| !plugin_names.contains(s))
    {
        st.selected = plugin_names.first().cloned();
    }

    ui.horizontal(|ui| {
        ui.label(RichText::new("🔌  Mods").size(17.0).strong());
        if let Some((s, bad)) = &st.status {
            ui.add_space(12.0);
            ui.label(RichText::new(s).color(if *bad { CONFLICT } else { theme::TEXT_DIM }));
        }
    });
    ui.label(theme::dim(
        "Plugins load after the game's records, in this order, and a later one wins field by \
         field. Each one's report says what it does to the game, the way xEdit shows a mod: \
         what it adds, what it changes, edits that change nothing (clean them, or they undo a \
         later fix if the order changes), and changes a later plugin overrides.",
    ));
    ui.add_space(6.0);
    let mut new_order: Option<Vec<OrderLine>> = None;
    ui.columns(2, |cols| {
        let [left, right] = cols else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("mods left")
            .auto_shrink([false, false])
            .show(left, |ui| {
                records_ui::group(
                    ui,
                    "Load order",
                    "First loaded at the top. Untick to switch one off (its line is commented \
                     out, so it keeps its place).",
                    |ui| {
                        let base = catalog
                            .files
                            .iter()
                            .filter(|f| f.starts_with("records/"))
                            .count();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("The game's records").strong());
                            ui.label(theme::dim(format!(
                                "{base} files, {} records",
                                catalog
                                    .recs
                                    .values()
                                    .filter(|r| r.quest_file.is_none())
                                    .count()
                            )));
                        });
                        ui.add_space(4.0);
                        let idx: Vec<usize> = order
                            .iter()
                            .enumerate()
                            .filter(|(_, l)| matches!(l, OrderLine::Plugin { .. }))
                            .map(|(i, _)| i)
                            .collect();
                        if idx.is_empty() {
                            ui.label(theme::dim("No plugins yet: make one below."));
                        }
                        for (n, &i) in idx.iter().enumerate() {
                            let OrderLine::Plugin { name, on } = order[i].clone() else {
                                continue;
                            };
                            let file = format!("plugins/{name}");
                            ui.horizontal(|ui| {
                                ui.label(theme::dim(format!("{:>2}", n + 1)));
                                if ui
                                    .add_enabled(n > 0, egui::Button::new("⬆").small())
                                    .clicked()
                                {
                                    let mut o = order.clone();
                                    o.swap(i, idx[n - 1]);
                                    new_order = Some(o);
                                }
                                if ui
                                    .add_enabled(n + 1 < idx.len(), egui::Button::new("⬇").small())
                                    .clicked()
                                {
                                    let mut o = order.clone();
                                    o.swap(i, idx[n + 1]);
                                    new_order = Some(o);
                                }
                                let mut on_now = on;
                                if ui.checkbox(&mut on_now, "").changed() {
                                    let mut o = order.clone();
                                    o[i] = OrderLine::Plugin {
                                        name: name.clone(),
                                        on: on_now,
                                    };
                                    new_order = Some(o);
                                }
                                let selected = st.selected.as_deref() == Some(file.as_str());
                                let label = if on {
                                    RichText::new(&name).strong()
                                } else {
                                    RichText::new(&name).color(theme::TEXT_DIM).strikethrough()
                                };
                                if ui.selectable_label(selected, label).clicked() {
                                    st.selected = Some(file.clone());
                                }
                                if tab.active == file {
                                    ui.label(RichText::new("★").color(DRAFT))
                                        .on_hover_text("Edits are saved into this plugin");
                                }
                                if let Some(r) = by_file.get(file.as_str()) {
                                    counts(ui, r);
                                }
                            });
                        }
                        if !unlisted.is_empty() {
                            ui.add_space(6.0);
                            ui.label(theme::dim("In plugins/ but not in the load order:"));
                            for name in &unlisted {
                                ui.horizontal(|ui| {
                                    ui.label(name);
                                    if ui.small_button("Add to the end").clicked() {
                                        let mut o = order.clone();
                                        o.push(OrderLine::Plugin {
                                            name: name.clone(),
                                            on: true,
                                        });
                                        new_order = Some(o);
                                    }
                                });
                            }
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label("New plugin");
                            ui.add(
                                egui::TextEdit::singleline(&mut st.new_name)
                                    .hint_text("harder_bell_road")
                                    .desired_width(180.0),
                            );
                            let name: String = st
                                .new_name
                                .trim()
                                .trim_end_matches(".json")
                                .chars()
                                .map(|c| {
                                    if c.is_alphanumeric() || c == '_' || c == '-' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect();
                            if ui
                                .add_enabled(!name.is_empty(), egui::Button::new("Make it"))
                                .on_hover_text(
                                    "An empty plugin at the end of the load order; edits are \
                                     saved into it from now on",
                                )
                                .clicked()
                            {
                                let file = format!("{name}.json");
                                let path = root.join("plugins").join(&file);
                                let made = if path.exists() {
                                    Err(format!("plugins/{file} already exists"))
                                } else {
                                    std::fs::create_dir_all(root.join("plugins"))
                                        .and_then(|_| std::fs::write(&path, "[]\n"))
                                        .map_err(|e| e.to_string())
                                };
                                match made {
                                    Ok(()) => {
                                        let mut o = order.clone();
                                        o.push(OrderLine::Plugin {
                                            name: file.clone(),
                                            on: true,
                                        });
                                        new_order = Some(o);
                                        st.selected = Some(format!("plugins/{file}"));
                                        acts.push(Act::SetActive(format!("plugins/{file}")));
                                        st.new_name.clear();
                                        st.status = Some((format!("Made plugins/{file}"), false));
                                    }
                                    Err(e) => st.status = Some((e, true)),
                                }
                            }
                        });
                    },
                );
                conflicts(ui, catalog, &reports, acts);
            });
        egui::ScrollArea::vertical()
            .id_salt("mods right")
            .auto_shrink([false, false])
            .show(right, |ui| {
                let Some(sel) = st.selected.clone() else {
                    return;
                };
                let report = by_file.get(sel.as_str()).copied();
                plugin_view(
                    ui,
                    &root,
                    catalog,
                    &sel,
                    report,
                    tab_active(&tab.active),
                    st,
                    acts,
                );
            });
    });
    if let Some(o) = new_order {
        order = o;
        match write_order(&root, &order) {
            Ok(()) => {
                st.cache = None;
                acts.push(Act::Reload);
            }
            Err(e) => st.status = Some((e, true)),
        }
    }
}

fn tab_active(active: &str) -> String {
    active.to_string()
}

fn counts(ui: &mut egui::Ui, r: &Report) {
    let adds = r.count(Does::Adds);
    let changes = r.count(Does::Changes);
    let same = r.count(Does::Same);
    let deletes = r.count(Does::Deletes) + r.count(Does::DeletesNothing);
    let lost = r.lost();
    if adds > 0 {
        chip(ui, format!("+{adds}"), ADDS, "records it adds");
    }
    if changes > 0 {
        chip(
            ui,
            format!("~{changes}"),
            theme::ACCENT,
            "fields it changes",
        );
    }
    if same > 0 {
        chip(ui, format!("={same}"), SAME, "edits that change nothing");
    }
    if deletes > 0 {
        chip(ui, format!("-{deletes}"), theme::WARN, "records it deletes");
    }
    if lost > 0 {
        chip(
            ui,
            format!("lost {lost}"),
            CONFLICT,
            "changes a later plugin overrides",
        );
    }
    if r.error.is_some() {
        chip(
            ui,
            "unreadable".into(),
            CONFLICT,
            r.error.as_deref().unwrap_or(""),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn plugin_view(
    ui: &mut egui::Ui,
    root: &Path,
    catalog: &Catalog,
    file: &str,
    report: Option<&Report>,
    active: String,
    st: &mut ModsState,
    acts: &mut Vec<Act>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(file).size(16.0).strong());
        if active == file {
            ui.label(RichText::new("★ edits are saved here").color(DRAFT));
        } else if ui
            .button("Save edits into this")
            .on_hover_text("Make it the active file: edits, new records and deletes go here")
            .clicked()
        {
            acts.push(Act::SetActive(file.to_string()));
        }
    });
    let Some(r) = report else {
        ui.label(theme::dim(
            "Switched off: tick it in the load order to see what it does.",
        ));
        return;
    };
    if let Some(e) = &r.error {
        ui.label(RichText::new(format!("⚠ It can't be read: {e}")).color(CONFLICT));
        return;
    }
    let adds = r.count(Does::Adds);
    let changes = r.count(Does::Changes);
    let same = r.count(Does::Same);
    let deletes = r.count(Does::Deletes);
    let nothing = r.count(Does::DeletesNothing);
    let mut parts = Vec::new();
    if adds > 0 {
        parts.push(format!(
            "adds {adds} record{}",
            if adds == 1 { "" } else { "s" }
        ));
    }
    if changes > 0 {
        parts.push(format!(
            "changes {changes} field{}",
            if changes == 1 { "" } else { "s" }
        ));
    }
    if deletes > 0 {
        parts.push(format!("deletes {deletes}"));
    }
    ui.label(if parts.is_empty() {
        "It changes nothing yet.".to_string()
    } else {
        format!("It {} across {} records.", parts.join(", "), r.records())
    });
    let masters = r.masters();
    if !masters.is_empty() {
        ui.label(theme::dim(format!(
            "Changes records from: {}",
            masters.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    if same > 0 {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{same} edit{} set a field to the value it already has.",
                    if same == 1 { "" } else { "s" }
                ))
                .color(theme::WARN),
            );
            if ui
                .button(format!("Clean {same}"))
                .on_hover_text(
                    "Take them out of the file (the rest stays as written): they do nothing \
                     now, but would undo a fix a plugin before this one makes",
                )
                .clicked()
            {
                st.status = Some(match clean_file(root, file, r) {
                    Ok(()) => {
                        acts.push(Act::Reload);
                        st.cache = None;
                        (format!("Cleaned {same} no-op edits out of {file}"), false)
                    }
                    Err(e) => (e, true),
                });
            }
        });
    }
    if nothing > 0 {
        ui.label(
            RichText::new(format!(
                "It deletes {nothing} record{} no earlier file has (a typo, or a record \
                 removed since).",
                if nothing == 1 { "" } else { "s" }
            ))
            .color(theme::WARN),
        );
    }
    if r.lost() > 0 {
        ui.label(
            RichText::new(if r.lost() == 1 {
                "1 of its changes doesn't reach the game: a later plugin sets it again.".into()
            } else {
                format!(
                    "{} of its changes don't reach the game: later plugins set them again.",
                    r.lost()
                )
            })
            .color(CONFLICT),
        );
    }
    ui.add_space(6.0);
    ui.checkbox(&mut st.only_problems, "Only what needs a look");
    ui.add_space(4.0);
    // Its changes by record.
    let mut by_rec: BTreeMap<(String, String), Vec<&Change>> = BTreeMap::new();
    for c in &r.changes {
        if st.only_problems
            && !(c.does == Does::Same || c.does == Does::DeletesNothing || c.lost_to.is_some())
        {
            continue;
        }
        by_rec
            .entry((c.kind.clone(), c.id.clone()))
            .or_default()
            .push(c);
    }
    egui::Grid::new(("mod changes", file))
        .striped(true)
        .spacing(egui::vec2(10.0, 3.0))
        .show(ui, |ui| {
            for h in ["Record", "Field", "Before", "Now", ""] {
                ui.label(theme::dim(h));
            }
            ui.end_row();
            for ((kind, id), list) in by_rec {
                for (k, c) in list.iter().enumerate() {
                    if k == 0 {
                        let reference = format!("{kind}.{id}");
                        let label = catalog
                            .get(&kind, &id)
                            .map_or(reference.clone(), |r| r.label());
                        if ui.link(label).on_hover_text(&reference).clicked()
                            && catalog.get(&kind, &id).is_some()
                        {
                            acts.push(Act::Select(kind.clone(), id.clone()));
                        }
                    } else {
                        ui.label("");
                    }
                    ui.label(if c.field.is_empty() {
                        theme::dim(format!("({kind})"))
                    } else {
                        RichText::new(crate::inspector::pretty(&c.field))
                    });
                    ui.label(theme::dim(short(c.before.as_ref())));
                    let now = match c.does {
                        Does::Adds => "new record".to_string(),
                        Does::Deletes | Does::DeletesNothing => "deleted".to_string(),
                        _ => short(c.value.as_ref()),
                    };
                    ui.label(now);
                    match (&c.does, &c.lost_to) {
                        (_, Some(w)) => chip(
                            ui,
                            format!("overridden by {}", w.trim_start_matches("plugins/")),
                            CONFLICT,
                            "A later plugin's value stands",
                        ),
                        (Does::Adds, None) => chip(ui, "adds".into(), ADDS, "A new record"),
                        (Does::Changes, None) => {
                            chip(ui, "changes".into(), theme::ACCENT, "This value stands")
                        }
                        (Does::Same, None) => {
                            chip(ui, "no-op".into(), SAME, "Already this value: cleanable")
                        }
                        (Does::Deletes, None) => chip(ui, "deletes".into(), theme::WARN, ""),
                        (Does::DeletesNothing, None) => chip(
                            ui,
                            "deletes nothing".into(),
                            theme::WARN,
                            "No earlier file has this record",
                        ),
                    }
                    ui.end_row();
                }
            }
        });
}

/// The plugins (in load order) that change each (kind, id, field).
type ByField<'a> = BTreeMap<(String, String, String), Vec<(&'a str, &'a Change)>>;

/// Fields two plugins change to different values, and which value stands.
fn conflicts(ui: &mut egui::Ui, catalog: &Catalog, reports: &[Report], acts: &mut Vec<Act>) {
    let mut by_field: ByField = BTreeMap::new();
    for r in reports {
        for c in &r.changes {
            if c.does == Does::Changes {
                by_field
                    .entry((c.kind.clone(), c.id.clone(), c.field.clone()))
                    .or_default()
                    .push((r.file.as_str(), c));
            }
        }
    }
    by_field.retain(|_, v| v.len() > 1);
    records_ui::group(
        ui,
        &format!("Plugins that disagree ({})", by_field.len()),
        "Fields more than one plugin changes, each plugin's value in load order: the last one \
         stands (green), the others are overridden (red).",
        |ui| {
            if by_field.is_empty() {
                ui.label(theme::dim("No two plugins change the same field"));
            }
            for ((kind, id, field), list) in by_field {
                ui.horizontal_wrapped(|ui| {
                    let label = catalog.get(&kind, &id).map_or(id.clone(), |r| r.label());
                    if ui.link(label).clicked() && catalog.get(&kind, &id).is_some() {
                        acts.push(Act::Select(kind.clone(), id.clone()));
                    }
                    ui.label(theme::dim(crate::inspector::pretty(&field)));
                    let last = list.len() - 1;
                    for (k, (file, c)) in list.iter().enumerate() {
                        let color = if k == last { ADDS } else { CONFLICT };
                        chip(
                            ui,
                            format!(
                                "{}: {}",
                                file.trim_start_matches("plugins/"),
                                short(c.value.as_ref())
                            ),
                            color,
                            if k == last { "stands" } else { "overridden" },
                        );
                    }
                });
            }
        },
    );
}
