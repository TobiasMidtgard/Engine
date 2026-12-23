//! The Build tool's panels: the kit palette (left), the building panel (right) with its room,
//! the people who live and work there, its use spots and their owners, and the checks; and the
//! labels over buildings and spots in the scene view that show who uses what.

use engine::prelude::*;
use engine::world::{Room, UseSpot};

use crate::editor::Editor;
use crate::kit::{self, Cover, Style};
use crate::theme;
use crate::town::{self, Page, Person};
use crate::town_icons;
use crate::town_lines;
use crate::view::ViewInfo;

/// The palette, floating at the scene view's left while building.
/// The palette's tabs: what the tab is called, what it holds, and the kit groups on it.
pub const TABS: [(&str, &str, &[&str]); 8] = [
    (
        "Blueprints",
        "Whole buildings in one click: houses, an inn, a keep, a market, Vantress's rafts",
        &[],
    ),
    (
        "Walls and roofs",
        "Floors, walls, doors, windows, stairs and the roofs over them",
        &[engine_kit::catalog::WALLS, engine_kit::catalog::ROOFS],
    ),
    (
        "Castle",
        "Curtain walls, towers, gatehouses and battlements",
        &[engine_kit::catalog::CASTLE],
    ),
    (
        "Furnish",
        "Beds, tables and hearths for indoors; wells, lamp posts and stalls for a square; \
         benches, wash tubs, nets, cook stands and shop signs for a lived-in street",
        &[
            engine_kit::catalog::FURNITURE,
            engine_kit::catalog::SQUARE,
            engine_kit::catalog::STREET,
        ],
    ),
    (
        "Outdoors",
        "Paving, fields and fences, camps and churchyards, and the roads, paths and streams \
         between places",
        &[
            engine_kit::catalog::YARD,
            engine_kit::catalog::CAMP,
            engine_kit::catalog::CHURCH,
        ],
    ),
    (
        "Water",
        "Ponds, jetties and bridges, Vantress's rafts and its layers of walks and lines",
        &[
            engine_kit::catalog::WATER,
            engine_kit::catalog::RAFTS,
            engine_kit::catalog::LAYERS,
        ],
    ),
    (
        "Cities",
        "What only one city has: Arena City's terraces, great stairs, Ward Wall and outer wall; \
         the Sifting Basin's mud terraces, sails and pools; Veyrhold's quarry benches, stairs \
         and testing ground; Orath's terraces, stairs and ribs; Keth Veyra's dam terraces, \
         buttresses and spillways; the Second City's rooftop street, bridges, glass arcades and \
         night-sails; Tessara's marble terraces, cascades, colonnades and canopies",
        &[
            engine_kit::catalog::ARENA,
            engine_kit::catalog::BASIN,
            engine_kit::catalog::VEYRHOLD,
            engine_kit::catalog::ORATH,
            engine_kit::catalog::KETH,
            engine_kit::catalog::SECOND,
            engine_kit::catalog::TESSARA,
        ],
    ),
    (
        "Models",
        "The generated models this machine has: whole houses, landmarks, boats, stalls, goods",
        &[],
    ),
];
const TAB_BLUEPRINTS: usize = 0;
const TAB_OUTDOORS: usize = 4;
const TAB_CASTLE: usize = 2;
const TAB_FURNISH: usize = 3;
const TAB_MODELS: usize = 7;

/// The tab a kit piece is on.
pub fn tab_of(piece: &str) -> usize {
    let group = kit::PIECES
        .iter()
        .find(|p| p.key == piece)
        .map_or("", |p| p.group);
    TABS.iter()
        .position(|(_, _, groups)| groups.contains(&group))
        .unwrap_or(1)
}

/// The Build tool's palette. It is taller than a small window, so it scrolls inside what
/// the window has.
pub fn palette(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let room = (ui.ctx().content_rect().bottom() - ui.cursor().top() - 40.0).max(160.0);
    // (An area offers its first 400 px by default: the palette takes what the window has
    // before it scrolls.)
    egui::ScrollArea::vertical()
        .id_salt("build palette scroll")
        .max_height(room)
        .min_scrolled_height(room)
        .show(ui, |ui| palette_body(ui, world, editor));
}

fn palette_body(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    crate::town_start::card(ui, world, editor);
    editor.build.follow_the_brush();
    follow_the_pick(&mut editor.build);
    pages(ui, world, editor);
    ui.add_space(2.0);
    match editor.build.page {
        Page::Place => place(ui, world, editor),
        Page::Draw => draw(ui, &mut editor.build),
        Page::Finish => finish(ui, &mut editor.build),
        Page::See => see(ui, world, &mut editor.build),
    }
    ui.separator();
    save(ui, world, editor);
}

/// The four pages of the tool as big buttons, and the walk through what is built.
fn pages(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    const PAGES: [(Page, &str, &str, &str); 4] = [
        (
            Page::Place,
            "🏠",
            "Place",
            "Whole villages, buildings and single pieces: pick one, click where it goes",
        ),
        (
            Page::Draw,
            "✏",
            "Draw",
            "Houses drawn by hand: drag a floor out of the ground, a wing out of a wall",
        ),
        (
            Page::Finish,
            "🎨",
            "Finish",
            "Paint houses, dress their walls with benches and barrels, swap a window or a door, \
             or let them fall to ruin",
        ),
        (
            Page::See,
            "☀",
            "See it",
            "The hour, the weather, who lives there. Clicks put nothing down",
        ),
    ];
    let wide = ((ui.available_width() - 4.0 * 3.0) / 5.0)
        .floor()
        .clamp(52.0, 64.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (page, icon, label, tip) in PAGES {
            let on = editor.build.page == page;
            if big_button(ui, wide, icon, label, on)
                .on_hover_text(tip)
                .clicked()
            {
                editor.build.open(page);
            }
        }
        if editor.mode == crate::editor::Mode::Edit {
            if big_button(ui, wide, "🏃", "Walk", false)
                .on_hover_text(
                    "Play, with a runner set down on whatever is six meters before the view: a \
                     deck, a roof, a catwalk. WASD runs, Space jumps (again in the air), Shift \
                     sprints, Ctrl crouches and slides. Beams and ropes are balanced over, \
                     ladders, nets and scaffold poles climbed, zip lines ridden from the top. \
                     Esc ends the run and puts everything back",
                )
                .clicked()
            {
                crate::town_run::run_from_view(world, editor);
            }
        } else if big_button(ui, wide, "■", "Stop", true)
            .on_hover_text("Back to building: the scene is put back as it was")
            .clicked()
        {
            crate::editor::stop(world, editor);
        }
    });
}

/// A button with its picture over its name.
fn big_button(ui: &mut egui::Ui, wide: f32, icon: &str, label: &str, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(wide, 42.0), egui::Sense::click());
    let (fill, color) = match (on, response.hovered()) {
        (true, _) => (theme::ACCENT_DIM, egui::Color32::WHITE),
        (false, true) => (theme::HOVER, theme::TEXT),
        _ => (theme::WIDGET.gamma_multiply(0.75), theme::TEXT),
    };
    let p = ui.painter();
    p.rect_filled(rect, 4.0, fill);
    if on {
        let edge = egui::Stroke::new(1.5, theme::ACCENT);
        p.rect_stroke(rect, 4.0, edge, egui::StrokeKind::Inside);
    }
    let middle = egui::Align2::CENTER_CENTER;
    let (top, foot) = (rect.center_top(), rect.center_bottom());
    let font = egui::FontId::proportional;
    p.text(top + egui::vec2(0.0, 15.0), middle, icon, font(17.0), color);
    p.text(
        foot - egui::vec2(0.0, 9.0),
        middle,
        label,
        font(11.5),
        color,
    );
    response
}

/// What is picked now. When that changed since the last frame, by a click in the palette or
/// from elsewhere, its tab comes to the front.
fn follow_the_pick(tool: &mut town::BuildTool) {
    let pick = if let Some(k) = tool.keep.pick {
        (TAB_BLUEPRINTS, format!("kept:{k}"))
    } else if let Some(k) = tool.settle.kind {
        (TAB_BLUEPRINTS, format!("place:{k:?}"))
    } else if let Some(l) = tool.lines.kind {
        (TAB_OUTDOORS, format!("line:{l}"))
    } else if let Some(k) = tool.ward {
        (TAB_MODELS, format!("ward:{k}"))
    } else if let Some(m) = &tool.model {
        (TAB_MODELS, format!("model:{m}"))
    } else if let Some(b) = tool.blueprint {
        (TAB_BLUEPRINTS, format!("blueprint:{b}"))
    } else if tool.drawing_wall {
        (TAB_CASTLE, "castle wall".to_string())
    } else {
        (tab_of(tool.piece), format!("piece:{}", tool.piece))
    };
    if tool.tab_pick == pick.1 {
        return;
    }
    // (A tool never used yet opens on the blueprints, where a first house is one click.)
    let used = !tool.tab_pick.is_empty();
    if used || pick.1 != "piece:wall" {
        tool.tab = pick.0;
    }
    tool.tab_pick = pick.1;
    if used {
        tool.open(Page::Place);
    }
}

/// What a house is built of and roofed with.
fn styles(ui: &mut egui::Ui, tool: &mut town::BuildTool) {
    ui.horizontal(|ui| {
        ui.label(theme::dim("Style"));
        for s in Style::ALL {
            ui.selectable_value(&mut tool.style, s, s.label())
                .on_hover_text(match s {
                    Style::Timber => {
                        "Half-timbered: lime plaster between oak posts, rails and braces"
                    }
                    Style::Stone => "Coursed rubble stone with dressed quoins and arched doors",
                    Style::Castle => "Big dressed ashlar blocks, arched windows, thick walls",
                    Style::Lacquer => "Vantress: black lacquered boards, red trim, copper roofs",
                });
        }
    });
    ui.horizontal(|ui| {
        ui.label(theme::dim("Roof"));
        let text = tool
            .cover
            .map_or("Style's own".to_string(), |c| c.label().to_string());
        egui::ComboBox::from_id_salt("build cover")
            .selected_text(text)
            .width(96.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut tool.cover, None, "Style's own")
                    .on_hover_text(
                        "Clay for timber, slate for stone and castles, copper for Vantress",
                    );
                for c in Cover::ALL {
                    ui.selectable_value(&mut tool.cover, Some(c), c.label());
                }
            });
        ui.checkbox(&mut tool.hip, "Hipped")
            .on_hover_text("Roofs slope on all four sides instead of ending in gables");
    });
}

/// Houses drawn by hand.
fn draw(ui: &mut egui::Ui, tool: &mut town::BuildTool) {
    crate::town_sketch::rows(ui, &mut tool.sketch);
    styles(ui, tool);
}

/// The four brushes for what stands: one at a time.
fn finish(ui: &mut egui::Ui, tool: &mut town::BuildTool) {
    let (dress, ruin, part) = (tool.dressed.brush, tool.ruin.brush, tool.part.brush);
    let paint = !dress && !ruin && !part;
    let brushes = [
        ("🎨 Paint", crate::town_paint::TIP, paint),
        ("🎍 Dress", crate::town_dress::TIP, dress),
        ("🍂 Ruin", crate::town_ruin::TIP, ruin),
        ("🚪 Parts", crate::town_part::TIP, part),
    ];
    ui.horizontal(|ui| {
        for (k, (label, tip, on)) in brushes.into_iter().enumerate() {
            let text = egui::RichText::new(label).strong();
            if ui.selectable_label(on, text).on_hover_text(tip).clicked() {
                tool.put_brushes_away();
                tool.paint.brush = k == 0;
                tool.dressed.brush = k == 1;
                tool.ruin.brush = k == 2;
                tool.part.brush = k == 3;
            }
        }
    });
    if tool.dressed.brush {
        crate::town_dress::rows(ui, &mut tool.dressed);
    } else if tool.ruin.brush {
        crate::town_ruin::rows(ui, &mut tool.ruin);
    } else if tool.part.brush {
        crate::town_part::rows(ui, &mut tool.part);
    } else {
        crate::town_paint::rows(ui, &mut tool.paint);
    }
}

/// What is built at another hour and in other weather, and who comes out at Play.
fn see(ui: &mut egui::Ui, world: &mut World, tool: &mut town::BuildTool) {
    ui.label(theme::dim(
        "Click a house: who lives and works there · clicks put nothing down",
    ));
    crate::town_mood::rows(ui, world);
    cut_away(ui, tool);
    ui.checkbox(&mut tool.folk, "People move in when you press Play")
        .on_hover_text(
            "Families in the houses, keepers behind the market stalls, the smith at the anvil, \
             guests at the inn, children and a dog in the street. They come out at Play and are \
             gone at Stop: nothing is kept in the scene",
        );
    ui.checkbox(&mut tool.wild, "Wild grass and flowers grow around it")
        .on_hover_text(
            "On a landscape of your own the ground is grown with a meadow, up to the walls and \
             the edges of the roads, as soon as something stands on it",
        );
}

fn cut_away(ui: &mut egui::Ui, tool: &mut town::BuildTool) {
    ui.checkbox(&mut tool.cutaway, "Cut away: look into the houses")
        .on_hover_text("Hide roofs and the storeys above the one picked, to furnish inside");
}

/// The town as a file of the game's: for whoever makes the game's own places.
fn save(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let mut save = None;
    egui::CollapsingHeader::new("Save it as a town of the game").show(ui, |ui| {
        let tool = &mut editor.build;
        let path = crate::town_file::town_path(world, &tool.town, tool.example);
        ui.horizontal(|ui| {
            ui.label(theme::dim("Name"));
            ui.add(egui::TextEdit::singleline(&mut tool.town).desired_width(70.0))
                .on_hover_text(
                    "New buildings' place ids start with this (\"brook\" makes brook.house_1)",
                );
            ui.checkbox(&mut tool.example, "Example")
                .on_hover_text("Write it to towns/examples, which the game does not load");
            if ui
                .button("💾 Save")
                .on_hover_text(format!(
                    "Write {path} for the game: each building split into a plan the game keeps \
                     loaded (room, doors, use spots) and a look that streams"
                ))
                .clicked()
            {
                save = Some(path);
            }
        });
    });
    if let Some(path) = save {
        crate::editor::save_scene(world, editor, &path);
    }
}

/// Whether every stamp comes out different.
fn vary(ui: &mut egui::Ui, tool: &mut town::BuildTool) {
    let mut vary = tool.variant != 0;
    if ui
        .checkbox(&mut vary, "Vary: no two alike")
        .on_hover_text(
            "Every stamp of a Vantress raft comes out different: where the house stands, how its \
             top steps back, its annex, its windows and the goods on its deck. A generated model \
             is turned a few degrees and made a little bigger or smaller each time",
        )
        .changed()
    {
        tool.variant = vary as u32;
    }
}

/// The storey a piece goes on.
fn storey(ui: &mut egui::Ui, tool: &mut town::BuildTool) {
    ui.label(theme::dim("Storey"));
    ui.selectable_value(&mut tool.level, None, "Auto")
        .on_hover_text("The storey under the cursor: the top of a wall is the one above");
    for l in 0..4 {
        ui.selectable_value(&mut tool.level, Some(l), l.to_string());
    }
}

/// The palette: what a click puts down.
fn place(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let tool = &mut editor.build;
    let picks = |t: &town::BuildTool| {
        let other = (t.settle.kind, t.lines.kind, t.ward, t.model.clone());
        (other, t.blueprint, t.drawing_wall, t.piece)
    };
    let (kept, picked) = (tool.keep.pick, picks(tool));
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    let mut icons = world
        .remove_resource::<town_icons::Icons>()
        .unwrap_or_default();
    icons.receive(ui.ctx());
    let mut thumbs = world
        .remove_resource::<crate::thumbs::Thumbs>()
        .unwrap_or_default();
    thumbs.receive(ui.ctx());
    let models = tool
        .models
        .take()
        .unwrap_or_else(|| town::city_models(&root));
    if tool.tab == TAB_MODELS && models.is_empty() {
        tool.tab = TAB_BLUEPRINTS;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for (k, (label, tip, _)) in TABS.iter().enumerate() {
            // (No models on this machine, no tab for them.)
            if k == TAB_MODELS && models.is_empty() {
                continue;
            }
            let text = egui::RichText::new(*label).strong();
            if ui
                .selectable_label(tool.tab == k, text)
                .on_hover_text(*tip)
                .clicked()
            {
                tool.tab = k;
            }
        }
    });
    ui.separator();
    let tab = tool.tab;
    if tab != TAB_MODELS {
        styles(ui, tool);
    }
    // (Only Vantress's rafts and the generated models come in varieties of their own.)
    if tab == TAB_MODELS || tab == TAB_BLUEPRINTS && tool.style == Style::Lacquer {
        vary(ui, tool);
    } else if tab != TAB_BLUEPRINTS {
        ui.horizontal(|ui| storey(ui, tool));
    }
    if tab == TAB_FURNISH {
        cut_away(ui, tool);
    }
    // What to do with the pick, and what it can be made as.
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
        // A bridge or a line being drawn: how long it is so far.
        let far_end = match (tool.span_from, tool.span_hover) {
            (Some(a), Some(b)) => format!(
                "Click the far end ({:.1} m so far): it is made as long as the gap · right \
                 click or Esc starts again",
                (b.x - a.x).hypot(b.z - a.z)
            ),
            _ => "Click the far end: it is made as long as the gap".to_string(),
        };
        let hint = match &tool.hover {
            _ if tool.ward.is_some() => "Click builds the ward · R rolls another",
            _ if tool.model.is_some() => "Click places the model",
            _ if tool.keep.pick.is_some() => "Click builds another one",
            _ if tool.blueprint.is_some() => "Click builds it",
            _ if tool.drawing_wall && tool.wall_from.is_some() => {
                "Click: the next tower · right click or Esc ends the wall"
            }
            _ if tool.drawing_wall => "Click puts the first tower",
            _ if tool.piece == "house" && tool.house.row => match tool.span_from {
                Some(_) => "Click where the row ends · right click or Esc starts it again",
                None => "Click where the row of houses starts, then where it ends",
            },
            _ if kit::spans(tool.piece) && tool.span_from.is_some() => far_end.as_str(),
            _ if kit::spans(tool.piece) => "Click where it starts, then where it ends",
            Some(p) if p.building.is_none() && p.new_root.is_some() => {
                "Click starts a new building"
            }
            Some(p) if p.building.is_some() => {
                "Click adds it to the building (a wall on a wall swaps it)"
            }
            _ => "Click places it",
        };
        ui.label(theme::dim(format!(
            "{hint} · R turns · Shift: off the grid · Ctrl+click takes a piece out · Ctrl+Z \
             undoes"
        )));
    }
    if let Some(b) = tool.blueprint.and_then(crate::town_blueprints::find)
        && b.sized
        && tab == TAB_BLUEPRINTS
    {
        ui.horizontal(|ui| {
            ui.label(theme::dim("Size"));
            ui.add(
                egui::DragValue::new(&mut tool.bp_size[0])
                    .range(1..=8)
                    .suffix(" wide"),
            );
            ui.add(
                egui::DragValue::new(&mut tool.bp_size[1])
                    .range(1..=8)
                    .suffix(" deep"),
            );
            ui.add(
                egui::DragValue::new(&mut tool.bp_size[2])
                    .range(1..=6)
                    .suffix(" storeys"),
            );
        })
        .response
        .on_hover_text("In 4 m cells and 3 m storeys");
    }
    // The kinds the picked piece comes in: a rope line as a washing line or a zip line, a
    // walk with no rail, a bridge with lanterns.
    let kinds = kit::kinds(tool.piece);
    if !kinds.is_empty()
        && tool.blueprint.is_none()
        && tool.model.is_none()
        && tool.ward.is_none()
        && !tool.drawing_wall
        && tool.lines.kind.is_none()
    {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            ui.label(theme::dim("Kind"));
            for &(label, flags) in kinds {
                if ui.selectable_label(tool.kind == flags, label).clicked() {
                    tool.kind = flags;
                }
            }
        });
    }
    // A whole house out of parts: how big it is, and whose parts.
    if tool.piece == "house"
        && tool.blueprint.is_none()
        && tool.model.is_none()
        && tool.ward.is_none()
        && !tool.drawing_wall
        && tool.lines.kind.is_none()
    {
        crate::town_house::rows(ui, &root, &mut tool.house);
    }
    let wide = town_icons::width(ui);
    if tab == TAB_BLUEPRINTS {
        if crate::town_settle::row(ui, &mut tool.settle, &mut icons) {
            let kind = tool.settle.kind;
            tool.drop_pick();
            tool.settle.kind = kind;
        }
        if let Some(kind) = tool.settle.kind.filter(|k| k.has_homes()) {
            // (A quarter's closed rows are only made of parts.)
            if kind != crate::town_settle::Kind::Quarter {
                ui.horizontal(|ui| {
                    ui.label(theme::dim("Homes"));
                    ui.selectable_value(&mut tool.settle.rooms, false, "Out of parts")
                        .on_hover_text(
                            "Put together from modelled walls, windows, doors and roofs, no two \
                             alike. The Parts brush on the Finish page changes them",
                        );
                    ui.selectable_value(&mut tool.settle.rooms, true, "With rooms")
                        .on_hover_text("Built wall by wall, with furnished rooms to walk into");
                });
            }
            if kind == crate::town_settle::Kind::Quarter || !tool.settle.rooms {
                if crate::town_house::parts(ui, &root, &mut tool.house) {
                    tool.settle.roll = tool.settle.roll.wrapping_add(1);
                }
                tool.settle.parts = tool.house.look.clone();
            }
        }
        if crate::town_keep::row(ui, &root, &mut tool.keep, &mut icons) {
            tool.drop_pick();
        }
        ui.label(theme::dim("A whole building in one click"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for b in crate::town_blueprints::BLUEPRINTS {
                let on = tool.blueprint == Some(b.key);
                let (style, cover, hip) = (tool.style, tool.cover, tool.hip);
                let picture = icons.get(&format!("{}:{style:?}:{cover:?}:{hip}", b.key), || {
                    crate::town_blueprints::plan(b.key, b.size, style, cover, hip)
                        .items
                        .into_iter()
                        .map(|i| (i.piece, i.at))
                        .collect()
                });
                if town_icons::tile(ui, wide, picture, b.icon, b.label, on)
                    .on_hover_text(format!("{}. {}", b.label, b.tip))
                    .clicked()
                {
                    tool.drop_pick();
                    if !on {
                        tool.blueprint = Some(b.key);
                        if b.sized {
                            // Every sized blueprint starts at its own size.
                            tool.bp_size = b.size;
                        }
                    }
                }
            }
        });
    }
    for group in kit::GROUPS {
        if !TABS[tab].2.contains(&group) {
            continue;
        }
        ui.label(theme::dim(group));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            if group == engine_kit::catalog::CASTLE {
                let on = tool.drawing_wall;
                if ui
                    .selectable_label(on, "✏ Draw castle wall")
                    .on_hover_text(
                        "Click, click, click: a round tower at every click and a curtain wall \
                         with battlements between them. Right click or Esc ends the wall.",
                    )
                    .clicked()
                {
                    tool.drop_pick();
                    tool.drawing_wall = !on;
                }
            }
            for p in kit::PIECES.iter().filter(|p| p.group == group) {
                let on = tool.lines.kind.is_none()
                    && tool.keep.pick.is_none()
                    && tool.blueprint.is_none()
                    && tool.model.is_none()
                    && tool.ward.is_none()
                    && !tool.drawing_wall
                    && !tool.on_houses()
                    && tool.piece == p.key;
                let (style, cover) = (tool.style, tool.cover);
                let picture = icons.get(&format!("{}:{style:?}:{cover:?}", p.key), || {
                    let mut piece = engine_kit::KitPiece::new(p.key, style);
                    piece.cover = cover.unwrap_or(piece.cover);
                    vec![(piece, Transform::IDENTITY)]
                });
                if town_icons::tile(ui, wide, picture, p.icon, p.label, on)
                    .on_hover_text(format!("{}. {}", p.label, p.tip))
                    .clicked()
                {
                    if tool.piece != p.key {
                        tool.kind = 0;
                    }
                    tool.piece = p.key;
                    tool.keep.pick = None;
                    tool.put_brushes_away();
                    tool.drop_pick();
                }
            }
        });
    }
    // Whole wards of Vantress, built of the generated models as the city's own wards are:
    // one click a block of rafts with its rows of houses, yards, quays, boats and lamps.
    if tab == TAB_MODELS && models.iter().any(|m| m.city == "vantress") {
        ui.label(theme::dim(
            "Whole wards: rafts, houses, quays, boats and lamps in one click",
        ));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for (k, (_, label, rows)) in crate::shots_vantress_city::WARDS.iter().enumerate() {
                let on = tool.ward == Some(k);
                let rafts: usize = rows
                    .iter()
                    .map(|r| r.bytes().filter(|&b| b != b'.').count())
                    .sum();
                if ui
                    .selectable_label(on, *label)
                    .on_hover_text(format!(
                        "{rafts} rafts of Vantress, built as the city's own wards are: rows of \
                         houses and yards, plank quays, piers and boats along the water, \
                         lantern posts, strings of lanterns and washing across the lanes. No \
                         two come out alike: R rolls another. Join wards with a bridge from \
                         the Water tab."
                    ))
                    .clicked()
                {
                    tool.drop_pick();
                    tool.ward = (!on).then_some(k);
                }
            }
        });
    }
    // The generated models this machine has (they are kept out of git): whole buildings, and
    // the boats, goods and works that stand round them. One click places one.
    for (title, buildings) in [
        ("Buildings and big things: a whole model in one click", true),
        ("Boats, stalls and goods", false),
    ] {
        if tab != TAB_MODELS || !models.iter().any(|m| m.building() == buildings) {
            continue;
        }
        ui.label(theme::dim(title));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for m in models.iter().filter(|m| m.building() == buildings) {
                let on = tool.model.as_deref() == Some(m.key.as_str());
                let size = m.size.map_or(String::new(), |s| {
                    format!(
                        " · {:.1} m wide, {:.1} m tall, {:.1} m deep",
                        s[0], s[1], s[2]
                    )
                });
                let picture = thumbs.get(&m.key, &root.join(&m.key));
                if town_icons::tile(ui, wide, picture, "🏠", &m.label, on)
                    .on_hover_text(format!(
                        "{}: a generated model made for {}{size}. It stands where you click (boats \
                         float on open water); \"Vary\" turns and sizes each one a little.",
                        m.label, m.city
                    ))
                    .clicked()
                {
                    tool.drop_pick();
                    tool.model = (!on).then(|| m.key.clone());
                }
            }
        });
    }
    // (Something else was picked: that it is.)
    if tool.keep.pick == kept && picks(tool) != picked {
        tool.keep.pick = None;
    }
    tool.models = Some(models);
    if icons.busy() {
        ui.ctx().request_repaint();
    }
    world.insert_resource(icons);
    world.insert_resource(thumbs);
    if tab == TAB_OUTDOORS {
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
                    tool.drop_pick();
                    tool.lines.kind = Some(l.key);
                }
            }
        });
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
    // (While one draws, the house is what there is to see.)
    if editor.build.sketch.on {
        crate::town_sketch::help(ui);
        return;
    }
    // (With a kept house in hand it is the ground that one looks at.)
    if let Some(kept) = editor.build.keep.picked() {
        let title = format!("⭐ {}", kept.name);
        let rows = [
            ("Click", "builds another one"),
            ("R", "turns it"),
            ("Shift", "off the grid"),
            ("Ctrl+Z", "takes it back"),
            ("Esc", "done"),
        ];
        crate::town_sketch::card(ui, &title, &rows);
        return;
    }
    if editor.build.part.brush {
        crate::town_part::help(ui, &editor.build.part);
        return;
    }
    let list = town::buildings(world);
    if editor
        .build
        .building
        .is_some_and(|b| !list.iter().any(|(e, _)| *e == b))
    {
        editor.build.building = None;
    }
    let Some(b) = editor.build.building.or(list.first().map(|(e, _)| *e)) else {
        // A ward or a model is no building's piece: say what its click does instead.
        let hint = if editor.build.ward.is_some() {
            "A ward is built whole: click the water where its middle should lie. R rolls another, Shift goes off the grid."
        } else if editor.build.model.is_some() {
            "A model stands by itself: click where it should stand. R turns it, Ctrl+click takes one away."
        } else if crate::town_part::any(world) {
            "Houses made of parts: change a window, a door or a shop's front with Parts, on the Finish page."
        } else {
            "Nothing built yet. Pick a place or a house on the left and click where it should stand."
        };
        ui.label(theme::dim(hint));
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
        crate::town_keep::button(ui, world, editor, b);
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
        if ui
            .button("🎍 Dress it")
            .on_hover_text(
                "Put what people leave about a house along its walls: benches, barrels, \
                 firewood, a wash tub, a shop's sign, rain chains from the eaves. The ways in \
                 stay open. Again for another arrangement; what you put there yourself stays.",
            )
            .clicked()
        {
            crate::town_dress::dress(world, editor, &[b]);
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
    if !residents.is_empty() || !workers.is_empty() {
        let text = if residents.is_empty() {
            "Hand out work places"
        } else {
            "Hand out beds, chairs and work places"
        };
        if ui
            .button(text)
            .on_hover_text(
                "A free bed to each who lives here and has none, the free chairs and the hearth \
                 to the household, a free work spot to each whose day needs one; then, hour by \
                 hour, a free spot to whoever still waits for one (or to whoever holds the one \
                 they need)",
            )
            .clicked()
        {
            town::furnish(world, editor, b);
        }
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
    if !here.is_empty() {
        let mine: Vec<town::SpotAt> = here.iter().map(|s| (*s).clone()).collect();
        who_where(ui, world, editor, &people, &mine);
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
    if editor.build.sketch.on {
        // (A house being drawn needs no name over its roof.)
        return;
    }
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

/// The building's day as the game seats people: a row for each spot, a bar for each person who
/// holds it (their colour, their name), and a red row for each who waits.
fn who_where(
    ui: &mut egui::Ui,
    world: &World,
    editor: &mut Editor,
    people: &[Person],
    spots: &[town::SpotAt],
) {
    use crate::town_days::{self as days, PER_HOUR, QUARTERS};
    use engine_npc::trades::{MARKET_DAY, REST_DAY};
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Who's where").strong())
            .on_hover_text(
                "Everyone's day (their record's, or their trade's) run over these spots by the \
                 NPC module's rules: beds and work places only their own or their household's, \
                 one person to a spot",
            );
        let day = &mut editor.build.chart_day;
        for (d, name) in [
            (0u64, "Working day"),
            (MARKET_DAY as u64, "Market day"),
            (REST_DAY as u64, "Rest day"),
        ] {
            ui.selectable_value(day, d, name);
        }
    });
    let day = days::day(people, spots, editor.build.chart_day);
    // Rows: spots someone holds that day, then each person who waits.
    let used: Vec<usize> = (0..spots.len())
        .filter(|&i| day.quarters.iter().flatten().any(|h| h.spot == Some(i)))
        .collect();
    let waiting: Vec<usize> = {
        let mut w: Vec<usize> = day
            .quarters
            .iter()
            .flatten()
            .filter(|h| h.spot.is_none())
            .map(|h| h.person)
            .collect();
        w.sort();
        w.dedup();
        w
    };
    if used.is_empty() && waiting.is_empty() {
        ui.label(theme::dim(
            "Nobody's day brings them to these spots yet: give them a home or work here.",
        ));
        return;
    }
    let label_w = 150.0;
    let row_h = 17.0;
    let rows = used.len() + waiting.len();
    let width = ui.available_width().max(260.0);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, row_h * (rows as f32 + 1.0) + 4.0),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let x0 = rect.left() + label_w;
    let bar_w = rect.width() - label_w - 4.0;
    let x_of = |q: f32| x0 + bar_w * q / QUARTERS as f32;
    let font = egui::FontId::proportional(11.0);
    for hour in (0..=24).step_by(3) {
        let x = x_of((hour * PER_HOUR) as f32);
        painter.line_segment(
            [
                egui::pos2(x, rect.top() + row_h),
                egui::pos2(x, rect.bottom()),
            ],
            egui::Stroke::new(1.0, egui::Color32::from_gray(58)),
        );
        painter.text(
            egui::pos2(x, rect.top() + 2.0),
            egui::Align2::CENTER_TOP,
            format!("{hour}"),
            font.clone(),
            theme::TEXT_DIM,
        );
    }
    let color_of = |pi: usize| person_color(&people[pi].id);
    let mut hover: Option<String> = None;
    let pointer = response.hover_pos();
    let row_top = |r: usize| rect.top() + row_h * (r as f32 + 1.0);
    // Runs of quarters: (row, person, from, to).
    let mut runs: Vec<(usize, usize, usize, usize, bool)> = Vec::new();
    for (q, holds) in day.quarters.iter().enumerate() {
        for h in holds {
            let (row, waits) = match h.spot {
                Some(s) => match used.iter().position(|&u| u == s) {
                    Some(r) => (r, false),
                    None => continue,
                },
                None => match waiting.iter().position(|&w| w == h.person) {
                    Some(r) => (used.len() + r, true),
                    None => continue,
                },
            };
            match runs
                .iter_mut()
                .find(|r| r.0 == row && r.1 == h.person && r.3 == q)
            {
                Some(r) => r.3 = q + 1,
                None => runs.push((row, h.person, q, q + 1, waits)),
            }
        }
    }
    let labels = painter.with_clip_rect(egui::Rect::from_min_max(
        rect.left_top(),
        egui::pos2(x0 - 4.0, rect.bottom()),
    ));
    for (r, &s) in used.iter().enumerate() {
        let y = row_top(r);
        let owner = owner_label(&spots[s].spot.owner, people);
        labels.text(
            egui::pos2(rect.left(), y + row_h * 0.5),
            egui::Align2::LEFT_CENTER,
            format!(
                "{} {} · {}",
                town::kind_icon(&spots[s].spot.kind),
                crate::scene_ops::label(world, spots[s].entity),
                owner
            ),
            font.clone(),
            theme::TEXT,
        );
    }
    for (r, &p) in waiting.iter().enumerate() {
        let y = row_top(used.len() + r);
        labels.text(
            egui::pos2(rect.left(), y + row_h * 0.5),
            egui::Align2::LEFT_CENTER,
            format!("⚠ {} waits", people[p].name),
            font.clone(),
            theme::WARN,
        );
    }
    for &(row, pi, from, to, waits) in &runs {
        let y = row_top(row);
        let bar = egui::Rect::from_min_max(
            egui::pos2(x_of(from as f32), y + 2.0),
            egui::pos2(x_of(to as f32), y + row_h - 2.0),
        );
        let fill = if waits {
            egui::Color32::from_rgb(0xc8, 0x4b, 0x3c)
        } else {
            color_of(pi)
        };
        painter.rect_filled(bar, 3.0, fill);
        let name = people[pi].name.split(' ').next().unwrap_or_default();
        let galley = painter.layout_no_wrap(name.to_string(), font.clone(), egui::Color32::BLACK);
        if galley.size().x + 6.0 < bar.width() {
            painter.galley(
                egui::pos2(bar.left() + 3.0, bar.center().y - galley.size().y * 0.5),
                galley,
                egui::Color32::BLACK,
            );
        }
        if pointer.is_some_and(|p| bar.contains(p)) {
            let what = day.quarters[from]
                .iter()
                .find(|h| h.person == pi)
                .map_or(String::new(), |h| days::activity_name(h.activity));
            hover = Some(format!(
                "{} · {what} · {}{}",
                people[pi].name,
                days::span(from, to),
                if waits {
                    " · waiting: every spot they may use is held"
                } else {
                    ""
                }
            ));
        }
    }
    if let Some(text) = hover {
        response.on_hover_text(text);
    }
}

/// A steady colour for a person, from their id.
fn person_color(id: &str) -> egui::Color32 {
    let mut h: u32 = 0x811c9dc5;
    for b in id.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    let hue = (h % 360) as f32 / 360.0;
    egui::ecolor::Hsva::new(hue, 0.45, 0.85, 1.0).into()
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn every_kit_group_is_on_one_tab_and_every_piece_has_a_tab() {
        for group in kit::GROUPS {
            let on = TABS
                .iter()
                .filter(|(_, _, groups)| groups.contains(&group))
                .count();
            assert_eq!(on, 1, "{group}");
        }
        for p in kit::PIECES {
            assert!(TABS[tab_of(p.key)].2.contains(&p.group), "{}", p.key);
        }
        assert_eq!(TABS[tab_of("rope_bridge")].0, "Water");
        assert_eq!(TABS[tab_of("wall")].0, "Walls and roofs");
        assert_eq!(TABS[TAB_BLUEPRINTS].0, "Blueprints");
        assert_eq!(TABS[TAB_OUTDOORS].0, "Outdoors");
        assert_eq!(TABS[TAB_MODELS].0, "Models");
    }
}
