//! The Build tool's panels: the kit palette (left), the building panel (right) with its room,
//! the people who live and work there, its use spots and their owners, and the checks; and the
//! labels over buildings and spots in the scene view that show who uses what.

use engine::prelude::*;
use engine::world::{Room, UseSpot};

use crate::editor::Editor;
use crate::kit::{self, Group, Style};
use crate::theme;
use crate::town::{self, Person};
use crate::town_lines;
use crate::view::ViewInfo;

/// The palette, floating at the scene view's left while building.
pub fn palette(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let tool = &mut editor.build;
    ui.horizontal(|ui| {
        ui.label(theme::dim("Style"));
        for s in [Style::Timber, Style::Stone] {
            ui.selectable_value(&mut tool.style, s, s.label());
        }
        ui.separator();
        ui.label(theme::dim("Storey"));
        let text = tool.level.map_or("Auto".to_string(), |l| l.to_string());
        egui::ComboBox::from_id_salt("build level")
            .selected_text(text)
            .width(54.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut tool.level, None, "Auto")
                    .on_hover_text(
                        "The storey under the cursor: the top of a wall is the one above",
                    );
                for l in 0..4 {
                    ui.selectable_value(&mut tool.level, Some(l), l.to_string());
                }
            });
    });
    for group in Group::ALL {
        ui.label(theme::dim(group.label()));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for p in kit::PIECES.iter().filter(|p| p.group == group) {
                let on = tool.lines.kind.is_none() && tool.piece == p.key;
                if ui
                    .selectable_label(on, format!("{} {}", p.icon, p.label))
                    .on_hover_text(p.tip)
                    .clicked()
                {
                    tool.piece = p.key;
                    tool.lines.kind = None;
                    tool.lines.drawing.clear();
                }
            }
        });
    }
    ui.label(theme::dim("Roads and streams"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for l in town_lines::LINES {
            let on = tool.lines.kind == Some(l.key);
            if ui
                .selectable_label(on, format!("{} {}", l.icon, l.label))
                .on_hover_text(l.tip)
                .clicked()
            {
                tool.lines.kind = Some(l.key);
                tool.lines.drawing.clear();
            }
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut tool.cutaway, "Cut away")
            .on_hover_text("Hide roofs and the storeys above the one picked, to furnish inside");
        ui.label(theme::dim("Town"));
        ui.add(egui::TextEdit::singleline(&mut tool.town).desired_width(70.0))
            .on_hover_text(
                "New buildings' place ids start with this (\"brook\" makes brook.house_1)",
            );
    });
    if tool.lines.kind.is_some() {
        let drawn = &tool.lines.drawing;
        let hint = if drawn.is_empty() {
            "Click to start the line · drag a white dot to move a point".to_string()
        } else {
            let mut pts = drawn.clone();
            pts.extend(tool.lines.hover);
            format!(
                "{} points, {:.0} m · double-click or Enter ends it · Backspace takes the last \
                 point back · Esc drops it",
                drawn.len(),
                town_lines::length(&pts)
            )
        };
        ui.label(theme::dim(format!(
            "{hint} · points snap to others within 1.5 m · Shift: off the grid · Ctrl+click \
             takes a line out"
        )));
    } else {
        let hint = match &tool.hover {
            Some(p) if p.building.is_none() && p.new_root.is_some() => {
                "Click starts a new building"
            }
            Some(p) if p.building.is_some() => "Click adds it to the building",
            _ => "Click places it",
        };
        ui.label(theme::dim(format!(
            "{hint} · R turns · Shift: off the grid · Ctrl+click takes a piece out · Ctrl+Z \
             undoes"
        )));
    }
    ui.separator();
    let mut save = false;
    let path = crate::town_file::town_path(world, &tool.town, tool.example);
    ui.horizontal(|ui| {
        save = ui
            .button("💾 Save as town")
            .on_hover_text(format!(
                "Write {path} for the game: each building split into a plan the game keeps \
                 loaded (room, doors, use spots) and a look that streams"
            ))
            .clicked();
        ui.checkbox(&mut tool.example, "Example")
            .on_hover_text("Write it to towns/examples, which the game does not load");
    });
    if save {
        crate::editor::save_scene(world, editor, &path);
    }
}

fn owner_label(owner: &str, people: &[Person]) -> String {
    if owner.is_empty() {
        return "anyone".into();
    }
    if let Some(id) = owner.strip_prefix("npc.") {
        return people
            .iter()
            .find(|p| p.id == id)
            .map_or(owner.to_string(), |p| p.name.clone());
    }
    if let Some(h) = owner.strip_prefix("household.") {
        let mut name = h.replace('_', " ");
        if let Some(c) = name.get(0..1) {
            name = c.to_uppercase() + &name[1..];
        }
        return format!("the {name} household");
    }
    owner.to_string()
}

/// The building panel, floating at the scene view's right while building.
pub fn building_panel(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let list = town::buildings(world);
    if editor
        .build
        .building
        .is_some_and(|b| !list.iter().any(|(e, _)| *e == b))
    {
        editor.build.building = None;
    }
    let Some(b) = editor.build.building.or(list.first().map(|(e, _)| *e)) else {
        ui.label(theme::dim(
            "No buildings yet. Pick a floor or a wall and click the ground: the first piece starts a building.",
        ));
        return;
    };
    editor.build.building = Some(b);
    let label = |world: &World, e: Entity| crate::scene_ops::label(world, e);
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("build building")
            .selected_text(format!("🏠 {}", label(world, b)))
            .width(220.0)
            .show_ui(ui, |ui| {
                for (e, room) in &list {
                    if ui
                        .selectable_label(*e == b, format!("{}  ·  {room}", label(world, *e)))
                        .clicked()
                    {
                        editor.build.building = Some(*e);
                    }
                }
            });
        if ui
            .button("Select")
            .on_hover_text("Select it in the scene")
            .clicked()
        {
            editor.select(Some(b));
        }
        if ui
            .button("🔺 Roof it")
            .on_hover_text(
                "Put one gabled roof over each rectangle of the top floor, made to fit: the \
                 ridge along the longer side, 40° pitch, gables in the walls' style. Takes out \
                 the roofs and gables already there.",
            )
            .clicked()
        {
            town::roof_building(world, editor, b);
        }
    });
    let Some(room) = world.get::<Room>(b).cloned() else {
        return;
    };
    // The place id: what people's home and work name.
    ui.horizontal(|ui| {
        ui.label(theme::dim("Place id"));
        // The typed text, kept while it is being edited (the room it started from tells a
        // stale one: renamed elsewhere, or undone).
        let fresh =
            !matches!(&editor.build.rename, Some((e, from, _)) if *e == b && *from == room.name);
        if fresh {
            editor.build.rename = Some((b, room.name.clone(), room.name.clone()));
        }
        let Some((_, _, typed)) = &mut editor.build.rename else {
            return;
        };
        let edit = ui.add(egui::TextEdit::singleline(typed).desired_width(150.0));
        let new_name = typed.clone();
        if (edit.lost_focus() || ui.button("Rename").clicked()) && new_name != room.name {
            town::rename_room(world, editor, b, &new_name);
            editor.build.rename = None;
        }
    });
    if let Some(info) = world.get::<engine::world::Building>(b).cloned() {
        use engine::world::BuildingUse as U;
        let mut use_ = info.use_.clone();
        ui.horizontal(|ui| {
            ui.label(theme::dim("Use"));
            egui::ComboBox::from_id_salt("build use")
                .selected_text(format!("{use_:?}"))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for u in [
                        U::Home,
                        U::Workshop,
                        U::Shop,
                        U::Tavern,
                        U::Farm,
                        U::Shrine,
                        U::Barracks,
                        U::Store,
                        U::Yard,
                    ] {
                        let label = format!("{u:?}");
                        ui.selectable_value(&mut use_, u, label);
                    }
                });
        })
        .response
        .on_hover_text(
            "engine_world::Building: what NPCs, fire and the game read this building as",
        );
        if use_ != info.use_
            && let Some(cmd) = town::set_building(world, b, |x| x.use_ = use_)
        {
            let t = crate::editor::now(world);
            editor.history.record(world, cmd, t);
        }
    }
    let people = town::people(world);
    let residents: Vec<&Person> = people
        .iter()
        .filter(|p| town::in_room(&p.home, &room.name))
        .collect();
    let workers: Vec<&Person> = people
        .iter()
        .filter(|p| town::in_room(&p.work, &room.name) && !town::in_room(&p.home, &room.name))
        .collect();
    let household = town::household(world, b);
    ui.separator();
    ui.label(egui::RichText::new(format!("Lives here ({})", residents.len())).strong());
    if let Some(h) = &household {
        ui.label(theme::dim(format!("Household: {h}")));
    }
    let mut out_id = None;
    for p in &residents {
        ui.horizontal(|ui| {
            ui.label(format!("👤 {}", p.name));
            ui.label(theme::dim(&p.role));
            if ui.small_button("Move out").clicked() {
                out_id = Some(p.id.clone());
            }
        });
    }
    if let Some(id) = out_id {
        town::move_out(world, editor, b, &id);
    }
    if !residents.is_empty()
        && ui
            .button("Hand out beds, chairs and work places")
            .on_hover_text("A free bed to each who has none, the free chairs and the hearth to the household, a free work spot to each whose day needs one")
            .clicked()
    {
        town::furnish(world, editor, b);
    }
    let mut chosen = None;
    ui.horizontal(|ui| {
        let tool = &mut editor.build;
        let picked = people.iter().find(|p| p.id == tool.move_in);
        egui::ComboBox::from_id_salt("build move in")
            .selected_text(picked.map_or("Someone…".to_string(), |p| p.name.clone()))
            .width(170.0)
            .show_ui(ui, |ui| {
                for p in &people {
                    if town::in_room(&p.home, &room.name) {
                        continue;
                    }
                    let home = if p.home.is_empty() { "no home" } else { &p.home };
                    ui.selectable_value(
                        &mut tool.move_in,
                        p.id.clone(),
                        format!("{} ({}, {home})", p.name, p.role),
                    );
                }
            });
        if ui
            .add_enabled(picked.is_some(), egui::Button::new("Move in"))
            .on_hover_text("Their record's home becomes this place id and their household this building's (drafts: save them in Records)")
            .clicked()
        {
            chosen = Some(tool.move_in.clone());
        }
    });
    if let Some(id) = chosen {
        town::move_in(world, editor, b, &id);
        editor.build.move_in.clear();
    }
    ui.label(egui::RichText::new(format!("Works here ({})", workers.len())).strong());
    for p in &workers {
        ui.label(format!("🔨 {} · {}", p.name, p.role));
    }
    let mut hired = None;
    ui.horizontal(|ui| {
        let tool = &mut editor.build;
        let picked = people.iter().find(|p| p.id == tool.hire);
        egui::ComboBox::from_id_salt("build hire")
            .selected_text(picked.map_or("Someone…".to_string(), |p| p.name.clone()))
            .width(170.0)
            .show_ui(ui, |ui| {
                for p in people.iter().filter(|p| !p.work_blocks.is_empty()) {
                    let kinds: Vec<String> = p
                        .work_blocks
                        .iter()
                        .flat_map(|w| w.kinds.clone())
                        .collect();
                    ui.selectable_value(
                        &mut tool.hire,
                        p.id.clone(),
                        format!("{} ({}: {})", p.name, p.role, kinds.join(", ")),
                    );
                }
            });
        if ui
            .add_enabled(picked.is_some(), egui::Button::new("Works here"))
            .on_hover_text("Their record's work becomes this place id, and a free spot of each kind their day works at becomes theirs")
            .clicked()
        {
            hired = Some(tool.hire.clone());
        }
    });
    if let Some(id) = hired {
        town::hire(world, editor, Some(b), &id, &room.name);
        editor.build.hire.clear();
    }
    let waiting = town::drafts_waiting(world);
    if waiting > 0 {
        ui.label(
            egui::RichText::new(format!(
                "{waiting} record change{} waiting: save them in Records",
                if waiting == 1 { "" } else { "s" }
            ))
            .color(theme::WARN),
        );
    }
    ui.separator();
    ui.label(egui::RichText::new("Use spots").strong());
    let all = town::spots(world);
    let here: Vec<&town::SpotAt> = all.iter().filter(|s| s.building == Some(b)).collect();
    if here.is_empty() {
        ui.label(theme::dim(
            "None yet: beds, chairs, a hearth and work places are spots.",
        ));
    }
    let mut owners: Vec<(String, String)> = vec![(String::new(), "anyone".into())];
    if let Some(h) = &household {
        owners.push((h.clone(), owner_label(h, &people)));
    }
    for p in residents.iter().chain(workers.iter()) {
        owners.push((p.npc(), p.name.clone()));
        if !p.household.is_empty() && !owners.iter().any(|(o, _)| *o == p.household) {
            owners.push((p.household.clone(), owner_label(&p.household, &people)));
        }
    }
    let mut give = None;
    egui::Grid::new("build spots")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for s in &here {
                ui.label(format!(
                    "{} {}",
                    town::kind_icon(&s.spot.kind),
                    label(world, s.entity)
                ));
                ui.label(theme::dim(if s.spot.hours[0] == s.spot.hours[1] {
                    "all day".to_string()
                } else {
                    format!(
                        "{}–{}",
                        town::hour(s.spot.hours[0]),
                        town::hour(s.spot.hours[1])
                    )
                }));
                egui::ComboBox::from_id_salt(("build owner", s.entity))
                    .selected_text(owner_label(&s.spot.owner, &people))
                    .width(130.0)
                    .show_ui(ui, |ui| {
                        for (o, l) in &owners {
                            if ui.selectable_label(*o == s.spot.owner, l).clicked() {
                                give = Some((s.entity, o.clone()));
                            }
                        }
                    });
                ui.end_row();
            }
        });
    if let Some((e, o)) = give {
        town::give(world, editor, e, &o);
    }
    ui.separator();
    ui.label(egui::RichText::new("Checks").strong())
        .on_hover_text("What games/rpg's village tests ask of homes and work places");
    for c in town::checks(world, b, &people) {
        let (icon, color) = if c.ok {
            ("✔", theme::PLAY)
        } else {
            ("⚠", theme::WARN)
        };
        ui.label(egui::RichText::new(format!("{icon} {}", c.text)).color(color));
        if let Some(name) = c.rename_to
            && ui
                .button(format!("Rename the place to {name}"))
                .on_hover_text(
                    "Renames its room, doors and spots, and the people's records that name it \
                     (as drafts)",
                )
                .clicked()
        {
            town::rename_room(world, editor, b, &name);
            editor.build.rename = None;
        }
    }
}

/// Spot and building labels in the scene view: who sleeps, sits and works where.
pub fn labels(painter: &egui::Painter, world: &mut World, editor: &Editor, view: &ViewInfo) {
    let people = if world
        .get_resource::<crate::records_ui::RecordsTab>()
        .is_some_and(|t| t.catalog.is_some())
    {
        town::people(world)
    } else {
        Vec::new()
    };
    let font = egui::FontId::proportional(12.5);
    let pill = |painter: &egui::Painter,
                at: egui::Pos2,
                text: String,
                color: egui::Color32,
                strong: bool| {
        let galley = painter.layout_no_wrap(
            text,
            if strong {
                egui::FontId::proportional(14.0)
            } else {
                font.clone()
            },
            color,
        );
        let rect = egui::Rect::from_center_size(at, galley.size() + egui::vec2(12.0, 5.0));
        painter.rect_filled(
            rect,
            4.0,
            egui::Color32::from_rgba_unmultiplied(16, 17, 20, 215),
        );
        painter.galley(rect.min + egui::vec2(6.0, 2.5), galley, color);
    };
    for s in town::spots(world) {
        let Some(at) = view.project(s.at + DVec3::Y * 1.25) else {
            continue;
        };
        // Spots inside roofed buildings show while cut away; all of them only up close.
        let indoors = !s.outdoors && s.building.is_some();
        if !view.screen.contains(at)
            || editor.hide.hidden.contains(&s.entity)
            || (s.at - view.origin).length() > 40.0
            || (indoors && !editor.build.cutaway)
        {
            continue;
        }
        let owner = owner_label(&s.spot.owner, &people);
        let mine = s.spot.owner.starts_with("npc.");
        let color = if s.spot.owner.is_empty() {
            egui::Color32::from_gray(200)
        } else if mine {
            egui::Color32::from_rgb(140, 210, 255)
        } else {
            egui::Color32::from_rgb(240, 205, 120)
        };
        pill(
            painter,
            at,
            format!("{} {owner}", town::kind_icon(&s.spot.kind)),
            color,
            false,
        );
    }
    for (b, room) in town::buildings(world) {
        let Some(r) = world.get::<Room>(b) else {
            continue;
        };
        let Some(t) = world.get::<Transform>(b) else {
            continue;
        };
        let top = r
            .boxes
            .iter()
            .map(|x| x.center + Vec3::Y * x.half_extents.y)
            .fold(None::<Vec3>, |acc, p| {
                Some(acc.map_or(p, |a| if p.y > a.y { p } else { a }))
            });
        let mid = r.boxes.iter().map(|x| x.center).sum::<Vec3>() / r.boxes.len().max(1) as f32;
        let local = Vec3::new(mid.x, top.map_or(3.0, |p| p.y) + 3.2, mid.z);
        let at = t.translation + t.rotation.as_dquat() * local.as_dvec3();
        let Some(screen) = view.project(at) else {
            continue;
        };
        let living = people
            .iter()
            .filter(|p| town::in_room(&p.home, &room))
            .count();
        let working = people
            .iter()
            .filter(|p| town::in_room(&p.work, &room) && !town::in_room(&p.home, &room))
            .count();
        let mut text = format!("🏠 {}  ·  {room}", crate::scene_ops::label(world, b));
        if living > 0 {
            text += &format!("  ·  {living} live here");
        }
        if working > 0 {
            text += &format!("  ·  {working} work here");
        }
        let color = if editor.build.building == Some(b) {
            egui::Color32::from_rgb(255, 226, 150)
        } else {
            egui::Color32::from_gray(235)
        };
        pill(painter, screen, text, color, true);
    }
    let _ = UseSpot::default;
}
