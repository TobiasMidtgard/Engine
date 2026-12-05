//! Records › 📝 Stand-ins: everything the Valley's records, quests and dialogue still fake, in
//! one place for whoever writes it ([`crate::standins`] finds it). Four meters (names, quest
//! and notice texts, dialogue lines, item looks), then the lists: stand-in names to rename right
//! there (a draft until Save), texts with their quest's stage (open the quest in the Story
//! tab), what each quest fakes until a module can do it (grouped by that module), dialogue by
//! file and status, and armour and clothing without a look.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use egui::{Color32, RichText, vec2};
use engine::prelude::*;
use serde_json::Value;

use crate::records::Catalog;
use crate::records_ui::{self, Act, RecordsTab, View};
use crate::standins::{self, Scan};
use crate::theme;

const STAND_IN: Color32 = Color32::from_rgb(0xe8, 0xa8, 0x48);
const DONE: Color32 = Color32::from_rgb(0x7c, 0xd9, 0x7a);

/// One dialogue file's lines by `#status:`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileLines {
    /// Relative to the scripts root.
    pub file: String,
    pub by_status: BTreeMap<String, usize>,
    pub total: usize,
}

impl FileLines {
    /// Lines still stand-ins or not marked at all.
    pub fn to_write(&self) -> usize {
        ["stand_in", ""]
            .iter()
            .filter_map(|s| self.by_status.get(*s))
            .sum()
    }
}

/// The view's cache: dialogue is read from its files every few seconds.
#[derive(Default)]
pub struct StandinsState {
    lines: Option<(Instant, Vec<FileLines>)>,
}

/// The scripts folders that hold the records' dialogue (`<records root>/<game>/scripts` with a
/// `dialogue` folder), else the editor's own scripts root.
fn dialogue_roots(world: &World) -> Vec<std::path::PathBuf> {
    let found: Vec<_> = crate::records::script_folders(&crate::records::records_root(world))
        .into_iter()
        .filter(|d| d.join(engine_script::story::DIALOGUE_FOLDER).is_dir())
        .collect();
    if found.is_empty() {
        vec![engine_script::scripts_root(world)]
    } else {
        found
    }
}

/// Every `.yarn` file's lines by status ("" = unmarked).
pub fn dialogue(root: &Path) -> Vec<FileLines> {
    let (rows, _) = engine_script::lines::line_table(root, None);
    let mut by_file: BTreeMap<String, FileLines> = BTreeMap::new();
    for r in rows {
        let f = by_file.entry(r.file.clone()).or_insert_with(|| FileLines {
            file: r.file.clone(),
            ..Default::default()
        });
        *f.by_status.entry(r.status).or_default() += 1;
        f.total += 1;
    }
    by_file.into_values().collect()
}

fn status_color(status: &str) -> Color32 {
    match status {
        "stand_in" => STAND_IN,
        "draft" => Color32::from_rgb(0x6a, 0x9c, 0xe8),
        "written" => DONE,
        "final" => Color32::from_rgb(0x4c, 0xc2, 0xb0),
        "rework" => Color32::from_rgb(0xf0, 0x5a, 0x5a),
        _ => Color32::from_rgb(0x70, 0x72, 0x78),
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    world: &World,
    catalog: &Catalog,
    tab: &mut RecordsTab,
    acts: &mut Vec<Act>,
) {
    let scan = standins::scan(catalog);
    let fresh = tab
        .standins
        .lines
        .as_ref()
        .is_some_and(|(at, _)| at.elapsed().as_secs_f32() < 3.0);
    if !fresh {
        let mut files = Vec::new();
        for root in dialogue_roots(world) {
            files.extend(dialogue(&root).into_iter().map(|mut f| {
                f.file = root.join(&f.file).to_string_lossy().into_owned();
                f
            }));
        }
        tab.standins.lines = Some((Instant::now(), files));
    }
    let files = tab
        .standins
        .lines
        .as_ref()
        .map(|l| l.1.clone())
        .unwrap_or_default();
    let lines_total: usize = files.iter().map(|f| f.total).sum();
    // Lines nobody has marked count as still to write, like stand-ins.
    let lines_to_write: usize = files.iter().map(FileLines::to_write).sum();

    ui.label(RichText::new("📝  Stand-ins").size(17.0).strong());
    ui.label(theme::dim(
        "What the records, quests and dialogue still fake, as the data marks it: names with \
         stand_in, texts that say STAND-IN, quest steps with a stand_in note, lines with \
         #status:stand_in, armour and clothing with no look.",
    ));
    ui.add_space(8.0);
    let meters = [
        ("People's names", scan.people, scan.names.len(), "named"),
        (
            "Quest and notice texts",
            scan.texts_total,
            scan.texts.len(),
            "written",
        ),
        (
            "Dialogue lines",
            lines_total,
            lines_to_write,
            "draft or better",
        ),
        (
            "Worn things' looks",
            scan.items(),
            scan.looks_missing(),
            "dressed",
        ),
    ];
    let shares: Vec<f32> = meters
        .iter()
        .filter(|m| m.1 > 0)
        .map(|m| (m.1 - m.2) as f32 / m.1 as f32)
        .collect();
    let overall = shares.iter().sum::<f32>() / shares.len().max(1) as f32;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{:.0}%", overall * 100.0))
                .size(30.0)
                .strong()
                .color(if overall > 0.8 { DONE } else { STAND_IN }),
        );
        ui.label(theme::dim(
            "written, the four kinds of work weighed alike\n(the armour and clothing are the \
             whole game's; the people, quests and dialogue are the Valley's)",
        ));
    });
    ui.add_space(6.0);
    ui.columns(4, |cols| {
        for (col, (title, total, todo, done_word)) in cols.iter_mut().zip(meters) {
            meter(col, title, total, todo, done_word);
        }
    });

    ui.add_space(4.0);
    ui.columns(2, |cols| {
        let [left, right] = cols else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("stand-ins left")
            .auto_shrink([false, false])
            .show(left, |ui| {
                names(ui, catalog, tab, &scan, acts);
                texts(ui, catalog, &scan, acts);
            });
        egui::ScrollArea::vertical()
            .id_salt("stand-ins right")
            .auto_shrink([false, false])
            .show(right, |ui| {
                fakes(ui, catalog, &scan, acts);
                dialogue_files(ui, world, &files, acts);
                looks(ui, tab, &scan, acts);
            });
    });
}

/// A fixed-width cell in a row, so the rows line up like a table's.
fn cell(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        vec2(width, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            body(ui);
        },
    );
}

fn meter(ui: &mut egui::Ui, title: &str, total: usize, todo: usize, done_word: &str) {
    egui::Frame::new()
        .fill(theme::WIDGET)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong());
            let done = total - todo.min(total);
            ui.label(
                RichText::new(format!("{done} of {total} {done_word}"))
                    .size(20.0)
                    .color(theme::TEXT),
            );
            let share = if total == 0 {
                1.0
            } else {
                done as f32 / total as f32
            };
            ui.add(
                egui::ProgressBar::new(share)
                    .desired_height(10.0)
                    .fill(if todo == 0 { DONE } else { STAND_IN }),
            );
            ui.label(theme::dim(if todo == 0 {
                "nothing left to write".to_string()
            } else {
                format!("{todo} still stand-ins")
            }));
        });
}

/// Stand-in names, renamed in place: a new name clears `stand_in`; ✔ keeps the name as it is.
fn names(ui: &mut egui::Ui, catalog: &Catalog, tab: &RecordsTab, scan: &Scan, acts: &mut Vec<Act>) {
    if scan.names.is_empty() {
        return;
    }
    records_ui::group(
        ui,
        &format!("People with stand-in names ({})", scan.names.len()),
        "Type the name the story gives them, or ✔ to keep the one they have. Either sets \
         stand_in to false, as a draft until Save.",
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("stand-in names scroll")
                .max_height(470.0)
                .show(ui, |ui| {
                    egui::Grid::new("stand-in names")
                        .num_columns(5)
                        .spacing(vec2(14.0, 4.0))
                        .striped(true)
                        .show(ui, |ui| {
                            for reference in &scan.names {
                                let Some((kind, id)) = reference.split_once('.') else {
                                    continue;
                                };
                                let key = (kind.to_string(), id.to_string());
                                let Some(rec) = catalog.get(kind, id) else {
                                    continue;
                                };
                                let data = tab.drafts.get(&key).unwrap_or(&rec.data);
                                let text =
                                    |k: &str| data.get(k).and_then(Value::as_str).unwrap_or("");
                                let still =
                                    data.get("stand_in").and_then(Value::as_bool) == Some(true);
                                let mut name = text("name").to_string();
                                let edit =
                                    ui.add_sized(
                                        [200.0, 20.0],
                                        egui::TextEdit::singleline(&mut name)
                                            .text_color(if still { STAND_IN } else { DONE }),
                                    );
                                if edit.changed() {
                                    acts.push(Act::Draft(
                                        key.clone(),
                                        "name".into(),
                                        Some(name.into()),
                                    ));
                                    acts.push(Act::Draft(
                                        key.clone(),
                                        "stand_in".into(),
                                        Some(false.into()),
                                    ));
                                }
                                ui.label(theme::dim(text("role")));
                                ui.label(theme::dim(text("home")));
                                if still {
                                    if ui
                                        .small_button("✔ Keep")
                                        .on_hover_text("Keep this name: stand_in becomes false")
                                        .clicked()
                                    {
                                        acts.push(Act::Draft(
                                            key.clone(),
                                            "stand_in".into(),
                                            Some(false.into()),
                                        ));
                                    }
                                } else {
                                    ui.label(RichText::new("✔ named, unsaved").color(DONE));
                                }
                                if ui
                                    .small_button("➡")
                                    .on_hover_text("Open the record")
                                    .clicked()
                                {
                                    acts.push(Act::Select(key.0.clone(), key.1.clone()));
                                }
                                ui.end_row();
                            }
                        });
                });
        },
    );
}

fn quest_link(ui: &mut egui::Ui, catalog: &Catalog, reference: &str, acts: &mut Vec<Act>) {
    let rec = catalog.by_ref(reference);
    match rec.and_then(|r| r.quest_file.clone().map(|f| (r.label(), f))) {
        Some((label, file)) => {
            if ui
                .link(format!("📜 {label}"))
                .on_hover_text(format!("Open {file} in the Story tab"))
                .clicked()
            {
                acts.push(Act::OpenQuest(file));
            }
        }
        None => records_ui::ref_button(ui, catalog, reference, acts),
    }
}

fn texts(ui: &mut egui::Ui, catalog: &Catalog, scan: &Scan, acts: &mut Vec<Act>) {
    if scan.texts.is_empty() {
        return;
    }
    records_ui::group(
        ui,
        &format!(
            "Quest and notice texts still stand-ins ({} of {})",
            scan.texts.len(),
            scan.texts_total
        ),
        "The journal's entries and the boards' notices as they read now. Click a quest to open \
         it in the Story tab.",
        |ui| {
            for t in &scan.texts {
                ui.horizontal(|ui| {
                    cell(ui, 230.0, |ui| quest_link(ui, catalog, &t.reference, acts));
                    cell(ui, 120.0, |ui| {
                        ui.label(theme::dim(if t.stage.is_empty() {
                            t.field.clone()
                        } else {
                            format!("{} › {}", t.stage, t.field)
                        }));
                    });
                    ui.add(egui::Label::new(RichText::new(&t.text).color(STAND_IN)).truncate())
                        .on_hover_text(&t.text);
                });
            }
        },
    );
}

fn fakes(ui: &mut egui::Ui, catalog: &Catalog, scan: &Scan, acts: &mut Vec<Act>) {
    if scan.fakes.is_empty() {
        return;
    }
    let mut by_module: BTreeMap<&str, Vec<&standins::Fake>> = BTreeMap::new();
    for f in &scan.fakes {
        by_module
            .entry(if f.module.is_empty() {
                "Quests"
            } else {
                f.module
            })
            .or_default()
            .push(f);
    }
    records_ui::group(
        ui,
        &format!("What the quests fake for now ({})", scan.fakes.len()),
        "Steps that do something simpler until a module can do what the note says, by the \
         module that would make them real.",
        |ui| {
            for (module, list) in by_module {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("{module}  ({})", list.len()))
                        .strong()
                        .color(theme::TEXT),
                );
                for f in list {
                    ui.horizontal(|ui| {
                        cell(ui, 190.0, |ui| quest_link(ui, catalog, &f.reference, acts));
                        cell(ui, 80.0, |ui| {
                            ui.label(theme::dim(&f.stage));
                        });
                        cell(ui, 150.0, |ui| {
                            ui.label(RichText::new(&f.does).monospace().color(theme::TEXT_DIM));
                        });
                        ui.add(egui::Label::new(RichText::new(&f.note).color(STAND_IN)).truncate())
                            .on_hover_text(&f.note);
                    });
                }
            }
        },
    );
}

fn dialogue_files(ui: &mut egui::Ui, world: &World, files: &[FileLines], acts: &mut Vec<Act>) {
    if files.is_empty() {
        return;
    }
    let _ = world;
    records_ui::group(
        ui,
        "Dialogue by file",
        "Each file's lines by #status: stand-in (amber), draft (blue), written (green), final \
         (teal), rework (red), unmarked (grey). Open one in the Story tab to write it.",
        |ui| {
            egui::Grid::new("stand-in dialogue")
                .num_columns(4)
                .spacing(vec2(14.0, 6.0))
                .show(ui, |ui| {
                    for f in files {
                        let name = f
                            .file
                            .rsplit_once("scripts/")
                            .map_or(f.file.as_str(), |(_, b)| b);
                        if ui
                            .link(format!("💬 {name}"))
                            .on_hover_text("Open in the Story tab")
                            .clicked()
                        {
                            acts.push(Act::OpenQuest(f.file.clone()));
                        }
                        let (r, _) =
                            ui.allocate_exact_size(vec2(240.0, 14.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 3.0, Color32::from_rgb(0x18, 0x19, 0x1c));
                        let mut x = r.left();
                        let order = ["final", "written", "draft", "rework", "", "stand_in"];
                        for st in order {
                            let n = f.by_status.get(st).copied().unwrap_or(0);
                            if n == 0 {
                                continue;
                            }
                            let w = r.width() * n as f32 / f.total.max(1) as f32;
                            p.rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(x, r.top()),
                                    vec2(w, r.height()),
                                ),
                                0.0,
                                status_color(st),
                            );
                            x += w;
                        }
                        ui.label(format!("{} lines", f.total));
                        let parts: Vec<String> = order
                            .iter()
                            .filter_map(|st| {
                                let n = f.by_status.get(*st).copied()?;
                                Some(format!(
                                    "{n} {}",
                                    if st.is_empty() {
                                        "unmarked".to_string()
                                    } else {
                                        st.replace('_', "-")
                                    }
                                ))
                            })
                            .collect();
                        ui.label(theme::dim(parts.join(", ")));
                        ui.end_row();
                    }
                });
        },
    );
}

fn looks(ui: &mut egui::Ui, tab: &mut RecordsTab, scan: &Scan, acts: &mut Vec<Act>) {
    if scan.looks_missing() == 0 {
        return;
    }
    records_ui::group(
        ui,
        &format!(
            "Armour and clothing without a look ({} of {})",
            scan.looks_missing(),
            scan.items()
        ),
        "A look says what a piece is on the body (top, bottom, headgear, colours). Without \
         one, wearing it changes nothing you can see. Show them lists them in Items \
         (search no:look).",
        |ui| {
            egui::Grid::new("stand-in looks")
                .num_columns(4)
                .spacing(vec2(14.0, 6.0))
                .show(ui, |ui| {
                    for (category, (missing, total)) in &scan.looks {
                        ui.label(RichText::new(crate::inspector::pretty(category)).strong());
                        ui.add(
                            egui::ProgressBar::new(
                                (total - missing) as f32 / *total.max(&1) as f32,
                            )
                            .desired_width(200.0)
                            .desired_height(10.0)
                            .fill(if *missing == 0 {
                                DONE
                            } else {
                                STAND_IN
                            }),
                        );
                        ui.label(theme::dim(format!("{missing} of {total} without a look")));
                        if *missing > 0 && ui.small_button("Show them").clicked() {
                            tab.search = format!("no:look category={category}");
                            acts.push(Act::Show(View::Kind("item".into())));
                        }
                        ui.end_row();
                    }
                });
        },
    );
}
