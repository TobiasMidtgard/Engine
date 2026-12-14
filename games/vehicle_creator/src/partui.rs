//! The Parts and Part tabs: the part palette (search and folding categories), the craft's
//! part tree, the selection bar (pick a part, a branch, a kind, a group or the whole craft;
//! duplicate, cut, copy, paste, delete, group) and the selected part's sections (info,
//! specifications, material, colour, position, copies, engine mounts, what is on it, stage).

use engine_ui::style::Align;
use engine_ui::{Color, El};
use engine_vehicles::craft::catalog::{CATALOG, Category, PartDef, PartKind};
use engine_vehicles::craft::geometry::{self, Form};
use engine_vehicles::craft::{self, engine as power, mounts, resolve};

use crate::editor::Editor;
use crate::panel::{
    CreatorUi, MOVE_STEPS, SWATCHES, TURN_STEPS, chips, engine_section, flow, heading,
    shape_section, slider,
};
use crate::sections::{self, caption, row};

fn icon(name: &str, px: f32) -> El {
    El::icon(name)
        .pick_ignore()
        .with_style(|s| s.width(px).height(px).shrink(0.0))
}

fn part_name(ed: &Editor, id: u32) -> String {
    ed.design.part(id).map_or_else(String::new, |p| {
        if p.label.is_empty() {
            p.part.def().name.to_string()
        } else {
            p.label.clone()
        }
    })
}

/// The first clause of a blurb, short enough for a card.
fn short(blurb: &str) -> String {
    let end = blurb
        .find(['.', ':', ';'])
        .unwrap_or(blurb.len())
        .min(blurb.len());
    let s = blurb[..end].trim();
    if s.chars().count() > 64 {
        let cut: String = s.chars().take(61).collect();
        format!("{}…", cut.trim_end())
    } else {
        s.to_string()
    }
}

/// Does `def` match every word of `query`?
fn matches(def: &PartDef, query: &str) -> bool {
    let hay = format!(
        "{} {} {} {}",
        def.name,
        def.id.replace('_', " "),
        def.category.name(),
        def.blurb
    )
    .to_lowercase();
    query
        .split_whitespace()
        .all(|w| hay.contains(&w.to_lowercase()))
}

/// A part card: its name and what it is; click adds it to the selected part.
fn card(def: &PartDef) -> El {
    El::new()
        .class("list_item")
        .on_click(format!("vc.add:{}", def.id))
        .tooltip(def.name, def.blurb)
        .with_style(|s| {
            s.column()
                .width(222.0)
                .gap(2.0)
                .padding([6.0, 8.0, 6.0, 8.0])
        })
        .child(El::text(def.name).pick_ignore())
        .child(El::text(short(def.blurb)).class("caption").pick_ignore())
}

/// A section header that folds its section: arrow, name, and a note on the right.
fn fold_head(open: bool, name: &str, note: &str, action: String) -> El {
    El::new()
        .class("list_item")
        .on_click(action)
        .with_style(|s| {
            s.row()
                .align_items(Align::Center)
                .gap(8.0)
                .padding([6.0, 8.0, 6.0, 6.0])
                .margin([6.0, 0.0, 0.0, 0.0])
        })
        .child(icon(
            if open {
                "ui_arrow_down"
            } else {
                "ui_arrow_right"
            },
            14.0,
        ))
        .child(
            El::text(name.to_uppercase())
                .class("label_caps")
                .pick_ignore()
                .with_style(|s| s.grow(1.0)),
        )
        .child(El::text(note).class("caption").pick_ignore())
}

/// The search box: click to type, Esc to stop, the clear button empties it.
fn search_box(ui: &CreatorUi) -> El {
    let text = if ui.search.is_empty() {
        if ui.typing {
            "Type a part name or what it does…".to_string()
        } else {
            "Search parts".to_string()
        }
    } else if ui.typing {
        format!("{}|", ui.search)
    } else {
        ui.search.clone()
    };
    let mut bar = El::new()
        .class("card")
        .on_click("vc.search:focus")
        .selected(ui.typing)
        .with_style(|s| {
            s.row()
                .align_items(Align::Center)
                .gap(10.0)
                .padding([8.0, 10.0, 8.0, 10.0])
        })
        .child(icon("ui_search", 18.0))
        .child(
            El::text(text)
                .pick_ignore()
                .with_style(|s| s.grow(1.0))
                .class(if ui.search.is_empty() { "caption" } else { "" }),
        );
    if !ui.search.is_empty() {
        bar = bar.child(El::button("Clear", "vc.search:clear").class("ghost"));
    }
    bar
}

/// The palette: a search box, then the categories (open ones show their parts), or the
/// parts matching the search.
pub fn palette(ui: &CreatorUi) -> Vec<El> {
    let mut out = vec![search_box(ui)];
    if !ui.search.trim().is_empty() {
        let found: Vec<&PartDef> = CATALOG.iter().filter(|d| matches(d, &ui.search)).collect();
        out.push(caption(match found.len() {
            0 => "No part matches: try fewer letters".to_string(),
            1 => "1 part matches · click it to add it to the selected part".to_string(),
            n => format!("{n} parts match · click one to add it to the selected part"),
        }));
        out.push(flow(found.into_iter().map(card)));
        return out;
    }
    out.push(caption(
        "Click a part to add it to the selected one · hover for what it does",
    ));
    for (i, c) in Category::ALL.iter().enumerate() {
        let parts: Vec<&PartDef> = CATALOG.iter().filter(|d| d.category == *c).collect();
        if parts.is_empty() {
            continue;
        }
        let open = ui.open_cats & (1 << i) != 0;
        out.push(fold_head(
            open,
            c.name(),
            &format!("{}", parts.len()),
            format!("vc.cat:{i}"),
        ));
        if open {
            out.push(flow(parts.into_iter().map(card)));
        }
    }
    out
}

/// The craft's part tree: fold a branch with its arrow, click a name to select it,
/// shift-click to add it to the selection.
pub fn tree(ui: &CreatorUi, ed: &Editor) -> Vec<El> {
    let mut out = vec![heading(&format!(
        "This craft · {} parts",
        ed.design.parts.len()
    ))];
    let sel = ed.selection();
    let mut copies = std::collections::HashMap::new();
    for p in &ed.placed {
        *copies.entry(p.source).or_insert(0usize) += 1;
    }
    fn walk(
        ui: &CreatorUi,
        ed: &Editor,
        sel: &[u32],
        copies: &std::collections::HashMap<u32, usize>,
        id: u32,
        depth: usize,
        rows: &mut Vec<El>,
    ) {
        let Some(p) = ed.design.part(id) else {
            return;
        };
        let kids: Vec<u32> = ed.design.children(id).map(|c| c.id).collect();
        let folded = ui.folded.contains(&id);
        let n = copies.get(&id).copied().unwrap_or(1);
        let mut line = El::new()
            .with_style(|s| {
                s.row().align_items(Align::Center).gap(4.0).margin([
                    0.0,
                    0.0,
                    0.0,
                    depth as f32 * 16.0,
                ])
            })
            .child(if kids.is_empty() {
                El::new().with_style(|s| s.width(22.0).height(14.0))
            } else {
                El::new()
                    .class("icon_button")
                    .on_click(format!("vc.fold:{id}"))
                    .with_style(|s| s.width(22.0).height(22.0).center())
                    .child(icon(
                        if folded {
                            "ui_arrow_right"
                        } else {
                            "ui_arrow_down"
                        },
                        12.0,
                    ))
            });
        let mut tags = Vec::new();
        if n > 1 {
            tags.push(format!("×{n}"));
        }
        if let Some(s) = p.stage {
            tags.push(format!("stage {s}"));
        }
        if !p.enabled {
            tags.push("off".into());
        }
        if folded && !kids.is_empty() {
            tags.push(format!("+{} under it", ed.design.subtree(id).len() - 1));
        }
        line = line.child(
            El::new()
                .class("list_item")
                .on_click(format!("vc.select:{id}"))
                .selected(sel.contains(&id))
                .with_style(|s| {
                    s.row()
                        .grow(1.0)
                        .gap(8.0)
                        .padding([4.0, 8.0, 4.0, 8.0])
                        .align_items(Align::Center)
                })
                .child(
                    El::text(part_name(ed, id))
                        .pick_ignore()
                        .with_style(|s| s.grow(1.0)),
                )
                .child(El::text(tags.join(" · ")).class("caption").pick_ignore()),
        );
        rows.push(line);
        if !folded {
            for k in kids {
                walk(ui, ed, sel, copies, k, depth + 1, rows);
            }
        }
    }
    if let Some(r) = ed.design.root() {
        walk(ui, ed, &sel, &copies, r.id, 0, &mut out);
    }
    out
}

/// What is selected and what can be done with it, above the Parts and Part tabs.
pub fn selection_bar(ed: &Editor) -> Vec<El> {
    let mut out = Vec::new();
    let sel = ed.selection();
    let Some(main) = ed.selected else {
        return out;
    };
    let total = ed.design.parts.len();
    let what = match sel.len() {
        1 => format!("Selected: {}", part_name(ed, main)),
        n if n == total => format!("Selected: the whole craft, {n} parts"),
        n => format!("Selected: {n} parts · main {}", part_name(ed, main)),
    };
    out.push(El::text(what).with_style(|s| s.margin([6.0, 4.0, 0.0, 4.0])));
    let kind = ed.design.part(main).map(|p| p.part);
    let branch = ed.design.subtree(main);
    let same = |ids: &[u32]| ids.len() == sel.len() && ids.iter().all(|i| sel.contains(i));
    let of_kind: Vec<u32> = ed
        .design
        .parts
        .iter()
        .filter(|p| Some(p.part) == kind)
        .map(|p| p.id)
        .collect();
    out.push(flow(
        [
            ("This part", "part", sel.len() == 1),
            (
                "With what's on it",
                "branch",
                branch.len() > 1 && same(&branch),
            ),
            (
                "All of its kind",
                "kind",
                of_kind.len() > 1 && same(&of_kind),
            ),
            ("Whole craft", "craft", sel.len() == total && total > 1),
        ]
        .into_iter()
        .map(|(label, scope, on)| {
            El::button(label, format!("vc.scope:{scope}"))
                .class("chip")
                .selected(on)
        }),
    ));
    out.push(flow([
        El::button("Duplicate", "vc.dup").class("ghost"),
        El::button("Cut", "vc.cut").class("ghost"),
        El::button("Copy", "vc.copy").class("ghost"),
        El::button(
            if ed.clipboard.is_empty() {
                "Paste".to_string()
            } else {
                format!("Paste {}", ed.clipboard.len())
            },
            "vc.paste",
        )
        .class("ghost")
        .disabled(ed.clipboard.is_empty()),
        El::button("Delete", "vc.delete").class("ghost"),
    ]));
    // Groups: select one, make one of the selection, undo the one selected.
    let mut g: Vec<El> = ed
        .design
        .groups
        .iter()
        .enumerate()
        .map(|(i, grp)| {
            El::button(
                format!("{} · {}", grp.name, grp.parts.len()),
                format!("vc.group:{i}"),
            )
            .class("chip")
            .selected(same(&grp.parts))
        })
        .collect();
    if sel.len() > 1 {
        g.push(El::button("Group these", "vc.groupnew").class("chip"));
    }
    if let Some(i) = ed.design.groups.iter().position(|grp| same(&grp.parts)) {
        g.push(El::button("Ungroup", format!("vc.ungroup:{i}")).class("chip"));
    }
    if !g.is_empty() {
        out.push(flow(g));
    }
    out.push(caption(
        "Shift-click adds parts · Ctrl+C, X, V copy, cut, paste · Ctrl+D duplicates · Del deletes",
    ));
    out
}

/// A Part tab section header; `true` when the section is open.
fn section(ui: &CreatorUi, out: &mut Vec<El>, name: &str, note: &str) -> bool {
    let open = !ui.closed.contains(name);
    out.push(fold_head(open, name, note, format!("vc.sec:{name}")));
    open
}

/// The Part tab.
pub fn part_tab(ui: &CreatorUi, ed: &Editor) -> Vec<El> {
    let mut out = Vec::new();
    let Some(p) = ed.selected_part() else {
        out.push(caption("Nothing selected: click a part."));
        return out;
    };
    let def = p.part.def();
    let params = p.all_params();
    let id = p.id;
    let placed: Vec<&resolve::Placed> = ed.placed.iter().filter(|x| x.source == id).collect();
    let copies = placed.len().max(1);
    let parent = p.parent.and_then(|q| ed.design.part(q));
    let kids: Vec<u32> = ed.design.children(id).map(|c| c.id).collect();

    out.push(
        El::text(part_name(ed, id))
            .class("title")
            .with_style(|s| s.margin([8.0, 4.0, 0.0, 4.0])),
    );
    out.push(caption(def.blurb));
    out.push(flow([
        El::button("Select parent", "vc.parent")
            .class("ghost")
            .disabled(parent.is_none()),
        El::button("Add a part to it", "vc.tab:0").class("ghost"),
    ]));

    // Info: what it is, where it is, what it weighs and does.
    if section(ui, &mut out, "Info", def.category.name()) {
        let (lo, hi) = Form::of(p.part, &params).bounds();
        let size = hi - lo;
        out.push(row(
            "Size",
            format!("{:.2} × {:.2} × {:.2} m", size.x, size.y, size.z),
        ));
        out.push(row(
            "On the craft",
            if copies > 1 {
                format!("{copies} copies")
            } else {
                "1".into()
            },
        ));
        out.push(row(
            "Attached to",
            match parent {
                Some(q) => format!(
                    "{} ({})",
                    part_name(ed, q.id),
                    if p.attach.node == "surface" {
                        "on its skin".to_string()
                    } else {
                        format!("{} node", p.attach.node)
                    }
                ),
                None => "nothing: the root part".into(),
            },
        ));
        out.push(row(
            "Made of",
            params
                .material
                .as_ref()
                .map_or("its usual build".to_string(), |m| m.name.clone()),
        ));
        out.push(row(
            "Colour",
            match p.color {
                Some(c) => format!("own, #{c:06x}"),
                None => {
                    ["primary", "secondary", "accent", "trim"][p.paint.min(3) as usize].to_string()
                }
            },
        ));
        out.push(row(
            "Parts on it",
            format!("{}", ed.design.subtree(id).len() - 1),
        ));
        out.extend(sections::part_controls(p, &params, copies));
    }

    // Specifications: the part's own sizes and choices.
    let custom = p.part == PartKind::Custom;
    if section(
        ui,
        &mut out,
        if custom { "Shape" } else { "Specifications" },
        &format!("{} settings", def.params.len()),
    ) {
        if p.part == PartKind::Fuselage {
            out.extend(shape_section(ed));
        }
        let has_engine = power::design(p.part, &params).is_some();
        if has_engine {
            out.extend(engine_section(ed, p.part, &params));
            out.push(heading("Design it yourself"));
        }
        for spec in def.params {
            if has_engine && !power::relevant(p.part, &params, spec.key) {
                continue;
            }
            if !sections::shown_param(p.part, &params, spec.key) {
                continue;
            }
            if spec.is_choice() {
                out.push(caption(spec.label));
                let now = p.param(spec.key).round() as usize;
                out.extend(chips(spec.choices.iter().enumerate().map(|(i, c)| {
                    (
                        c.to_string(),
                        format!("vc.choice:{}:{i}", spec.key),
                        i == now,
                    )
                })));
            } else {
                out.push(slider(
                    spec.label,
                    format!("vc_part.{}", spec.key),
                    spec.min,
                    spec.max,
                    spec.step,
                    spec.unit,
                ));
            }
        }
    }

    // Material.
    let mat_note = params
        .material
        .as_ref()
        .map_or("usual".to_string(), |m| m.name.clone());
    if section(ui, &mut out, "Material", &mat_note) {
        out.extend(sections::material_picker(p, &params).into_iter().skip(1));
    }

    // Colour: a livery slot, or a colour of its own.
    if section(
        ui,
        &mut out,
        "Colour",
        if p.color.is_some() { "own" } else { "livery" },
    ) {
        out.push(caption("Livery colour (set the colours on the Craft tab)"));
        let liv = ed.design.livery;
        out.push(flow(
            ["Primary", "Secondary", "Accent", "Trim"]
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    El::new()
                        .class("chip")
                        .on_click(format!("vc.paint:{i}"))
                        .selected(p.color.is_none() && p.paint as usize == i)
                        .with_style(|s| s.row().gap(6.0).align_items(Align::Center))
                        .child(swatch(liv.slot(i as u8), 14.0, false).pick_ignore())
                        .child(El::text(*n).pick_ignore())
                }),
        ));
        out.push(caption("Or a colour of its own"));
        out.push(flow(SWATCHES.iter().map(|c| {
            swatch(*c, 30.0, p.color == Some(*c))
                .on_click(format!("vc.tint:{c:06x}"))
                .tooltip(format!("#{c:06x}"), "Paint the selection this colour")
        })));
    }

    // Markings: lettering, roundels, stripes and flags stuck anywhere.
    if section(
        ui,
        &mut out,
        "Markings",
        &match p.decals.len() {
            0 => "none".to_string(),
            n => format!("{n} on it"),
        },
    ) {
        out.extend(markings(ui, ed, p));
    }

    if let Some(par) = parent {
        let on_ring =
            par.part == PartKind::EngineMount && mounts::ring_index(&p.attach.node).is_some();
        // Position: nudge and turn buttons, then the exact sliders.
        if section(ui, &mut out, "Position", "move and turn") {
            out.push(caption("Move the selection"));
            out.push(flow(MOVE_STEPS.iter().enumerate().map(|(i, m)| {
                El::button(
                    if *m < 1.0 {
                        format!("{:.0} cm", m * 100.0)
                    } else {
                        format!("{m:.0} m")
                    },
                    format!("vc.mstep:{i}"),
                )
                .class("chip")
                .selected(ui.move_step == i)
            })));
            out.push(flow(
                [
                    ("Left", "-x"),
                    ("Right", "x"),
                    ("Down", "-y"),
                    ("Up", "y"),
                    ("Back", "z"),
                    ("Forward", "-z"),
                ]
                .into_iter()
                .map(|(l, a)| El::button(l, format!("vc.move:{a}")).class("ghost")),
            ));
            out.push(caption("Turn it"));
            out.push(flow(TURN_STEPS.iter().enumerate().map(|(i, d)| {
                El::button(format!("{d:.0}°"), format!("vc.tstep:{i}"))
                    .class("chip")
                    .selected(ui.turn_step == i)
            })));
            out.push(flow(
                [
                    ("Pitch −", "0:-1"),
                    ("Pitch +", "0:1"),
                    ("Yaw −", "1:-1"),
                    ("Yaw +", "1:1"),
                    ("Roll −", "2:-1"),
                    ("Roll +", "2:1"),
                ]
                .into_iter()
                .map(|(l, a)| El::button(l, format!("vc.turn:{a}")).class("ghost")),
            ));
            out.push(caption("Exactly"));
            if p.attach.node == "surface" {
                out.push(slider(
                    "Along the parent",
                    "vc_attach.along".into(),
                    0.0,
                    1.0,
                    0.005,
                    "",
                ));
                out.push(slider(
                    "Around",
                    "vc_attach.around_deg".into(),
                    0.0,
                    360.0,
                    1.0,
                    "deg",
                ));
            } else {
                out.push(caption(format!("On the parent's {} node", p.attach.node)));
            }
            for (label, key, lo, hi, step, unit) in [
                ("Out from the skin", "out_m", -2.0, 4.0, 0.01, "m"),
                ("Shift sideways", "ox", -10.0, 10.0, 0.01, "m"),
                ("Shift up", "oy", -10.0, 10.0, 0.01, "m"),
                ("Shift forward", "oz", -10.0, 10.0, 0.01, "m"),
                ("Pitch", "rx", -180.0, 180.0, 1.0, "deg"),
                ("Yaw", "ry", -180.0, 180.0, 1.0, "deg"),
                ("Roll", "rz", -180.0, 180.0, 1.0, "deg"),
            ] {
                out.push(slider(
                    label,
                    format!("vc_attach.{key}"),
                    lo,
                    hi,
                    step,
                    unit,
                ));
            }
        }

        // Copies: around the parent, on a ring, in a row, mirrored.
        let s = p.symmetry;
        let pattern = if on_ring {
            "on the mount ring"
        } else if s.ring_m > 0.0 {
            "ring"
        } else if s.row > 1 {
            "row"
        } else if s.count > 1 {
            "around"
        } else if s.mirror {
            "mirrored"
        } else {
            "single"
        };
        if section(ui, &mut out, "Copies", &format!("{copies} · {pattern}")) {
            if on_ring {
                let ring = mounts::ring_index(&p.attach.node).unwrap_or(0);
                let r = mounts::rings(&par.all_params());
                let n = r.get(ring).map_or(1, |r| r.count);
                out.push(caption(format!(
                    "On ring {} of the engine mount plate: one copy on each of its {n} mounts. \
                     Change the plate's layout under Engine mounts.",
                    ring + 1
                )));
            } else {
                out.push(caption(
                    "How many of it, and how they are laid out. Everything on it is copied too.",
                ));
                out.push(flow(
                    [
                        (
                            "Single",
                            "single",
                            pattern == "single" || pattern == "mirrored",
                        ),
                        ("Around the parent", "around", pattern == "around"),
                        ("On a ring", "ring", pattern == "ring"),
                        ("In a row", "row", pattern == "row"),
                    ]
                    .into_iter()
                    .map(|(l, a, on)| {
                        El::button(l, format!("vc.pattern:{a}"))
                            .class("chip")
                            .selected(on)
                    }),
                ));
                if s.count > 1 || s.ring_m > 0.0 {
                    out.push(caption("Copies, spaced evenly"));
                    out.extend(chips(
                        [2u8, 3, 4, 5, 6, 8, 10, 12]
                            .into_iter()
                            .map(|n| (format!("×{n}"), format!("vc.sym:{n}"), s.count == n)),
                    ));
                }
                if s.ring_m > 0.0 {
                    out.push(slider(
                        "Ring radius",
                        "vc_sym.ring_m".into(),
                        0.05,
                        10.0,
                        0.01,
                        "m",
                    ));
                    out.push(flow([El::button("One in the centre too", "vc.center")
                        .class("chip")
                        .selected(s.center)]));
                }
                if s.row > 1 {
                    out.push(caption("Copies in the row"));
                    out.extend(chips(
                        [2u8, 3, 4, 5, 6, 8, 10, 12]
                            .into_iter()
                            .map(|n| (format!("×{n}"), format!("vc.row:{n}"), s.row == n)),
                    ));
                    out.push(slider(
                        "Spacing",
                        "vc_sym.row_step_m".into(),
                        0.05,
                        20.0,
                        0.01,
                        "m",
                    ));
                    out.extend(chips(["Sideways", "Up", "Forward"].iter().enumerate().map(
                        |(i, l)| {
                            (
                                l.to_string(),
                                format!("vc.rowaxis:{i}"),
                                s.row_axis as usize == i,
                            )
                        },
                    )));
                }
                out.push(flow([El::button("Mirror left and right", "vc.mirror")
                    .class("chip")
                    .selected(s.mirror)]));
            }
        }
    }

    // Engine mounts: split a stage's bottom (or change the plate under it).
    let plate = if p.part == PartKind::EngineMount {
        Some(p)
    } else {
        ed.design
            .children(id)
            .find(|c| c.part == PartKind::EngineMount && c.attach.node == "bottom")
    };
    let can_mount = plate.is_some()
        || (geometry::nodes(p.part, &params)
            .iter()
            .any(|n| n.name == "bottom")
            && !matches!(
                p.part,
                PartKind::RocketEngine | PartKind::Nose | PartKind::Seeker | PartKind::Parachute
            )
            && ed.design.kind.vertical());
    if can_mount {
        let now = plate.map(|q| q.all_params().choice("layout"));
        let total = plate.map_or(0, |q| mounts::mount_count(&q.all_params()));
        if section(
            ui,
            &mut out,
            "Engine mounts",
            &if total > 0 {
                format!("{total} mounts")
            } else {
                "one engine".into()
            },
        ) {
            out.push(caption(
                "Split the bottom of this stage into engine mounts. Each ring gets an engine \
                 sized to fit its mounts; the engines on a ring are one part, so change one \
                 and the whole ring follows.",
            ));
            out.extend(chips(mounts::LAYOUTS.iter().enumerate().map(
                |(i, (name, _))| (name.to_string(), format!("vc.mounts:{i}"), now == Some(i)),
            )));
        }
    }

    // What hangs on it.
    if !kids.is_empty() && section(ui, &mut out, "Parts on it", &format!("{}", kids.len())) {
        out.push(flow(kids.iter().map(|k| {
            let node = ed
                .design
                .part(*k)
                .map(|c| c.attach.node.clone())
                .unwrap_or_default();
            El::button(
                format!(
                    "{} · {}",
                    part_name(ed, *k),
                    match (node.as_str(), mounts::ring_index(&node)) {
                        ("surface", _) => "skin".to_string(),
                        (_, Some(r)) => format!("mount ring {}", r + 1),
                        (n, None) => n.to_string(),
                    }
                ),
                format!("vc.select:{k}"),
            )
            .class("chip")
        })));
    }

    if def.stages
        && section(
            ui,
            &mut out,
            "Stage",
            &p.stage
                .map_or("always on".to_string(), |s| format!("stage {s}")),
        )
    {
        out.push(flow([
            El::button("Earlier", "vc.stage:-1").class("ghost"),
            El::text(match p.stage {
                Some(s) => format!("Stage {s}"),
                None => "Always on".into(),
            })
            .class("caption"),
            El::button("Later", "vc.stage:1").class("ghost"),
            El::button("Always on", "vc.stage:none").class("ghost"),
        ]));
    }
    out
}

/// The Markings section: pick a shape, its words, colours and size, then click the craft
/// where it goes; the part's markings below, to change or take off.
fn markings(ui: &CreatorUi, ed: &Editor, p: &craft::Part) -> Vec<El> {
    let mut out = Vec::new();
    let m = &ed.mark;
    out.push(caption(
        "Stick lettering, roundels, stripes and flags anywhere on the craft: choose one, \
         then click where it goes. It is painted onto the surface, follows the part's \
         curves and is mirrored onto its copies.",
    ));
    out.extend(chips(craft::DECALS.iter().enumerate().map(|(i, n)| {
        (
            n.to_string(),
            format!("vc.mshape:{i}"),
            m.shape as usize == i,
        )
    })));
    if m.shape == 0 {
        let words = if ui.typing_mark {
            format!("{}|", m.text)
        } else if m.text.is_empty() {
            "Click to type".to_string()
        } else {
            m.text.clone()
        };
        out.push(
            El::new()
                .class("card")
                .on_click("vc.mtype")
                .selected(ui.typing_mark)
                .with_style(|s| {
                    s.row()
                        .align_items(Align::Center)
                        .gap(10.0)
                        .padding([8.0, 10.0, 8.0, 10.0])
                })
                .child(El::text("Words").class("caption").pick_ignore())
                .child(El::text(words).pick_ignore().with_style(|s| s.grow(1.0))),
        );
    }
    out.push(flow([El::button(
        if ed.sticking {
            "Now click the craft where it goes…"
        } else if ed.mark_sel.is_some() {
            "Stick another like it"
        } else {
            "Stick it on: click the craft"
        },
        "vc.stick",
    )
    .class("chip")
    .selected(ed.sticking)]));
    if !p.decals.is_empty() {
        out.push(caption("On this part (pick one to change it)"));
        out.extend(chips(p.decals.iter().enumerate().map(|(i, d)| {
            (
                d.name(),
                format!("vc.msel:{i}"),
                ed.mark_sel == Some((p.id, i)),
            )
        })));
        if ed.mark_sel.is_some_and(|(id, _)| id == p.id) {
            out.push(flow([
                El::button("Take it off", "vc.mdrop").class("ghost"),
                El::button("Done with it", "vc.mnew").class("ghost"),
            ]));
        }
    }
    let liv = ed.design.livery;
    let slots = [
        craft::DECAL_PRIMARY,
        craft::DECAL_SECONDARY,
        craft::DECAL_ACCENT,
        craft::DECAL_TRIM,
    ];
    let shown = |c: u32| match c {
        craft::DECAL_OWN => liv.slot(p.paint),
        2..=5 => liv.slot((c - 2) as u8),
        c => c,
    };
    let palette = |verb: &str, now: u32| {
        flow(
            slots
                .iter()
                .copied()
                .chain(SWATCHES.iter().copied())
                .map(|c| {
                    swatch(shown(c), 24.0, now == c)
                        .on_click(format!("vc.{verb}:{c:06x}"))
                        .tooltip(
                            match c {
                                craft::DECAL_PRIMARY => "Livery primary".to_string(),
                                craft::DECAL_SECONDARY => "Livery secondary".to_string(),
                                craft::DECAL_ACCENT => "Livery accent".to_string(),
                                craft::DECAL_TRIM => "Livery trim".to_string(),
                                c => format!("#{c:06x}"),
                            },
                            "The marking's colour (livery ones follow a repaint)",
                        )
                }),
        )
    };
    out.push(row(
        "Size",
        format!(
            "{:.2} m tall{}{}",
            m.size,
            if (m.stretch - 1.0).abs() > 0.01 {
                format!(", ×{:.2} wide", m.stretch)
            } else {
                String::new()
            },
            if m.turn.abs() > 0.5 {
                format!(", turned {:.0}°", m.turn)
            } else {
                String::new()
            }
        ),
    ));
    out.push(flow([
        El::button("Smaller", "vc.msize:0.8").class("ghost"),
        El::button("Larger", "vc.msize:1.25").class("ghost"),
        El::button("Narrower", "vc.mwide:0.8").class("ghost"),
        El::button("Wider", "vc.mwide:1.25").class("ghost"),
        El::button("Turn left", "vc.mturn:15").class("ghost"),
        El::button("Turn right", "vc.mturn:-15").class("ghost"),
    ]));
    out.push(caption("Colour"));
    out.push(palette("mcol", m.color));
    if matches!(m.shape, 1 | 3 | 5 | 6 | 7) {
        out.push(caption(match m.shape {
            1 => "Centre colour",
            3 => "Star colour",
            5 => "Pinstripe colour",
            6 => "Second square colour",
            _ => "Right-hand colour",
        }));
        out.push(palette("mcol2", m.color2));
    }
    out
}

/// A colour square, ringed in white when it is the one in use.
fn swatch(c: u32, px: f32, on: bool) -> El {
    El::new().with_style(|s| {
        s.width(px)
            .height(px)
            .bg(Color::hex(c))
            .radius(engine_ui::widgets::radius(px * 0.2))
            .border(
                if on { 3.0 } else { 1.0 },
                if on {
                    Color::hex(0xffffff)
                } else {
                    Color::hexa(0xffffff40)
                },
            )
    })
}
