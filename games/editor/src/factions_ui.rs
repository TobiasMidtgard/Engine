//! Records › ⚔ Factions: who fights whom, read the way the game reads it ([`crate::factions`]).
//! Left: the people records' factions, each with its members and what the game makes of it
//! (a side in fights, or a label only), then households. Right: every fight a quest stage sets
//! up with `npc.spawn`, its parties and a who-attacks-whom grid (the player and each side),
//! and records a quest spawns on a different side than their record says.

use egui::{Color32, RichText, vec2};
use engine::world::Faction;

use crate::factions::{self, Fight, Scan};
use crate::records::Catalog;
use crate::records_ui::{self, Act, RecordsTab};
use crate::theme;

const HOSTILE: Color32 = Color32::from_rgb(0xe0, 0x56, 0x4c);
const CALM: Color32 = Color32::from_rgb(0x5a, 0xb8, 0x6a);
const NO_SIDE: Color32 = Color32::from_rgb(0x70, 0x72, 0x78);

fn side_color(f: Option<Faction>) -> Color32 {
    match f {
        Some(Faction::PLAYER) => theme::ACCENT,
        Some(Faction::ENEMY) => HOSTILE,
        Some(Faction::RIVAL) => Color32::from_rgb(0xe8, 0xa8, 0x48),
        Some(_) => Color32::from_rgb(0xb0, 0x8c, 0xe0),
        None => NO_SIDE,
    }
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.25))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(theme::TEXT).size(12.5));
        });
}

pub fn panel(ui: &mut egui::Ui, catalog: &Catalog, _tab: &mut RecordsTab, acts: &mut Vec<Act>) {
    let scan = factions::scan(catalog);
    ui.label(RichText::new("⚔  Factions").size(17.0).strong());
    ui.label(theme::dim(
        "Who fights whom, as the game reads it. A person's faction gives them a side in fights \
         only when it is \"bandit\" (the enemy side); any other name is a label for the story. \
         Quests give the people they spawn a side with npc.spawn's faction (enemy when none).",
    ));
    ui.add_space(6.0);
    ui.columns(2, |cols| {
        let [left, right] = cols else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("factions left")
            .auto_shrink([false, false])
            .show(left, |ui| {
                groups(ui, catalog, &scan, acts);
                households(ui, catalog, &scan, acts);
            });
        egui::ScrollArea::vertical()
            .id_salt("factions right")
            .auto_shrink([false, false])
            .show(right, |ui| {
                mismatches(ui, catalog, &scan, acts);
                fights(ui, catalog, &scan, acts);
            });
    });
}

fn person_link(ui: &mut egui::Ui, catalog: &Catalog, reference: &str, acts: &mut Vec<Act>) {
    let label = catalog
        .by_ref(reference)
        .map_or(reference.to_string(), |r| r.label());
    if ui.link(label).on_hover_text(reference).clicked()
        && let Some((k, id)) = reference.split_once('.')
    {
        acts.push(Act::Select(k.into(), id.into()));
    }
}

fn groups(ui: &mut egui::Ui, catalog: &Catalog, scan: &Scan, acts: &mut Vec<Act>) {
    records_ui::group(
        ui,
        &format!("The people records' factions ({})", scan.groups.len()),
        "Each name in the people's faction field, its members, and what the game makes of it.",
        |ui| {
            for g in &scan.groups {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::inspector::pretty(&g.name))
                            .size(15.0)
                            .strong(),
                    );
                    ui.label(theme::dim(format!(
                        "{} {}",
                        g.members.len(),
                        if g.members.len() == 1 {
                            "person"
                        } else {
                            "people"
                        }
                    )));
                    match g.side {
                        Some(s) => chip(
                            ui,
                            &format!("fights: {} side", factions::side_name(s)),
                            side_color(Some(s)),
                        ),
                        None => chip(ui, "no side: never in a fight", NO_SIDE),
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let shown = 24;
                    for m in g.members.iter().take(shown) {
                        person_link(ui, catalog, m, acts);
                    }
                    if g.members.len() > shown {
                        ui.label(theme::dim(format!("and {} more", g.members.len() - shown)));
                    }
                });
            }
        },
    );
}

fn households(ui: &mut egui::Ui, catalog: &Catalog, scan: &Scan, acts: &mut Vec<Act>) {
    if scan.households.is_empty() {
        return;
    }
    let mut list: Vec<(&String, &Vec<String>)> = scan.households.iter().collect();
    list.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    records_ui::group(
        ui,
        &format!("Households ({})", list.len()),
        "People who share a home: the NPC module keeps a household together at meals and at \
         night.",
        |ui| {
            for (h, members) in list {
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [130.0, 18.0],
                        egui::Label::new(RichText::new(crate::inspector::pretty(h)).strong()),
                    );
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for m in members {
                        person_link(ui, catalog, m, acts);
                    }
                });
            }
        },
    );
}

fn mismatches(ui: &mut egui::Ui, catalog: &Catalog, scan: &Scan, acts: &mut Vec<Act>) {
    if scan.mismatches.is_empty() {
        return;
    }
    records_ui::group(
        ui,
        &format!("Record and quest disagree ({})", scan.mismatches.len()),
        "A quest spawns these people on a side their record doesn't give them. Not wrong in \
         itself (the quest decides the fight), but met outside it they fight differently.",
        |ui| {
            for m in &scan.mismatches {
                ui.horizontal(|ui| {
                    person_link(ui, catalog, &format!("person.{}", m.person), acts);
                    ui.label(theme::dim(format!("record: {}", m.record)));
                    chip(
                        ui,
                        &factions::person_side(&m.record)
                            .map_or("no side".to_string(), factions::side_name),
                        side_color(factions::person_side(&m.record)),
                    );
                    ui.label("but");
                    quest_name(ui, catalog, &m.quest, acts);
                    ui.label("spawns them");
                    chip(
                        ui,
                        &factions::side_name(m.spawned),
                        side_color(Some(m.spawned)),
                    );
                });
            }
        },
    );
}

fn quest_name(ui: &mut egui::Ui, catalog: &Catalog, reference: &str, acts: &mut Vec<Act>) {
    let rec = catalog.by_ref(reference);
    let label = rec.map_or(reference.to_string(), |r| r.label());
    match rec.and_then(|r| r.quest_file.clone()) {
        Some(file) => {
            if ui
                .link(format!("📜 {label}"))
                .on_hover_text(format!("Open {file} in the Story tab"))
                .clicked()
            {
                acts.push(Act::OpenQuest(file));
            }
        }
        None => {
            ui.label(label);
        }
    }
}

fn fights(ui: &mut egui::Ui, catalog: &Catalog, scan: &Scan, acts: &mut Vec<Act>) {
    records_ui::group(
        ui,
        &format!("Fights the quests set up ({})", scan.fights.len()),
        "Each quest stage that spawns fighters: who comes, on which side and squad, and who \
         attacks whom (red) or leaves whom alone (green), by the world's relations.",
        |ui| {
            if scan.fights.is_empty() {
                ui.label(theme::dim("No quest spawns fighters yet"));
            }
            for (i, f) in scan.fights.iter().enumerate() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    quest_name(ui, catalog, &f.quest, acts);
                    ui.label(theme::dim(format!("› {}", f.stage)));
                });
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        for p in &f.parties {
                            party(ui, catalog, p, acts);
                        }
                    });
                    ui.add_space(16.0);
                    grid(ui, f, i);
                });
            }
        },
    );
}

fn party(ui: &mut egui::Ui, catalog: &Catalog, p: &factions::Party, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(r.center(), 5.0, side_color(p.side.clone().ok()));
        ui.add_sized(
            [170.0, 18.0],
            egui::Label::new(RichText::new(if p.count > 1 {
                format!("{} ×{}", p.label, p.count)
            } else {
                p.label.clone()
            })),
        );
        match &p.side {
            Ok(s) => {
                ui.add_sized(
                    [70.0, 18.0],
                    egui::Label::new(theme::dim(factions::side_name(*s))),
                );
            }
            Err(e) => {
                ui.label(RichText::new(format!("⚠ {e}")).color(HOSTILE));
            }
        }
        ui.add_sized(
            [70.0, 18.0],
            egui::Label::new(theme::dim(
                p.squad.map_or(String::new(), |s| format!("squad {s}")),
            )),
        );
        if let Some(person) = &p.person {
            person_link(ui, catalog, &format!("person.{person}"), acts);
        }
    });
}

/// Who attacks whom among the fight's sides: rows attack columns.
fn grid(ui: &mut egui::Ui, f: &Fight, i: usize) {
    let rel = factions::relations();
    let sides = f.sides();
    egui::Grid::new(("fight grid", i))
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            ui.label(theme::dim("attacks ➡"));
            for s in &sides {
                ui.label(RichText::new(short(*s)).color(side_color(Some(*s))).small());
            }
            ui.end_row();
            for a in &sides {
                ui.label(RichText::new(short(*a)).color(side_color(Some(*a))).small());
                for b in &sides {
                    let (r, resp) = ui.allocate_exact_size(vec2(46.0, 18.0), egui::Sense::hover());
                    let (fill, text) = if a == b {
                        (Color32::from_rgb(0x2a, 0x2b, 0x30), "")
                    } else if rel.hostile(*a, *b) {
                        (HOSTILE.gamma_multiply(0.7), "⚔")
                    } else {
                        (CALM.gamma_multiply(0.6), "–")
                    };
                    ui.painter().rect_filled(r, 3.0, fill);
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        text,
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                    resp.on_hover_text(format!(
                        "{} {} {}",
                        factions::side_name(*a),
                        if a == b {
                            "is"
                        } else if rel.hostile(*a, *b) {
                            "attacks"
                        } else {
                            "leaves alone"
                        },
                        factions::side_name(*b)
                    ));
                }
                ui.end_row();
            }
        });
}

fn short(f: Faction) -> String {
    match f {
        Faction::PLAYER => "player".into(),
        other => factions::side_name(other),
    }
}
