//! The inspector and the craft's tree: what is selected and what can be done with it (pick a
//! part, a branch, a kind, a group or the whole craft; duplicate, copy, pick up, delete), and
//! the selected part's sections (specifications, material, colour, markings, exact position,
//! copies, engine mounts, what is on it, stage).

use engine_ui::style::Align;
use engine_ui::{Color, El};
use engine_vehicles::craft::catalog::{PartDef, PartKind};
use engine_vehicles::craft::geometry::{self, Form};
use engine_vehicles::craft::{self, engine as power, mounts, resolve};

use crate::editor::Editor;
use crate::panel::{
    CreatorUi, SWATCHES, chips, engine_section, flow, heading, shape_section, slider,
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

/// Does `def` match every word of `query`?
pub fn matches(def: &PartDef, query: &str) -> bool {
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
pub fn search_box(ui: &CreatorUi) -> El {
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

/// The craft's part tree: fold a branch with its arrow, click a name to select it,
/// shift-click to add it to the selection.
pub fn tree(ui: &CreatorUi, ed: &Editor) -> Vec<El> {
    let mut out = Vec::new();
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
        // A stack of the same part again and again is one row.
        let mut run = vec![id];
        let mut last = id;
        while let Some(k) = only_child(ed, last)
            && ed
                .design
                .part(k)
                .is_some_and(|q| q.part == p.part && q.label == p.label && q.stage == p.stage)
        {
            run.push(k);
            last = k;
        }
        if run.len() < 4 {
            run.truncate(1);
            last = id;
        }
        let kids: Vec<u32> = ed.design.children(last).map(|c| c.id).collect();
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
        if n * run.len() > 1 {
            tags.push(format!("×{}", n * run.len()));
        }
        if let Some(s) = p.stage {
            tags.push(format!("stage {s}"));
        }
        if !p.enabled {
            tags.push("off".into());
        }
        if folded && !kids.is_empty() {
            tags.push(format!("+{} under it", ed.design.subtree(last).len() - 1));
        }
        line = line.child(
            El::new()
                .class("list_item")
                .on_click(pick(&run))
                .selected(sel.contains(&id))
                .focusable(false)
                .with_style(|s| {
                    s.row()
                        .grow(1.0)
                        .gap(8.0)
                        .padding([2.0, 8.0, 2.0, 5.0])
                        .align_items(Align::Center)
                })
                .child(crate::dock::picture(
                    &crate::thumbs::part_key(p.part),
                    28.0,
                    27.0,
                ))
                .child(
                    El::text(part_name(ed, id))
                        .pick_ignore()
                        .with_style(|s| s.grow(1.0)),
                )
                .child(
                    El::text(tags.join(" · "))
                        .class("caption")
                        .pick_ignore()
                        .with_style(|s| s.shrink(0.0)),
                ),
        );
        rows.push(line);
        if !folded {
            // What goes on in one line keeps its place; branches step in.
            let deeper = depth + (kids.len() > 1) as usize;
            for k in kids {
                walk(ui, ed, sel, copies, k, deeper, rows);
            }
        }
    }
    if let Some(r) = ed.design.root() {
        walk(ui, ed, &sel, &copies, r.id, 0, &mut out);
    }
    out
}

/// The one part on `id`, if there is just one.
fn only_child(ed: &Editor, id: u32) -> Option<u32> {
    let mut kids = ed.design.children(id);
    let k = kids.next()?.id;
    kids.next().is_none().then_some(k)
}

/// The action that selects these parts.
pub fn pick(ids: &[u32]) -> String {
    let ids: Vec<String> = ids.iter().map(u32::to_string).collect();
    if ids.len() == 1 {
        format!("vc.select:{}", ids[0])
    } else {
        format!("vc.selmany:{}", ids.join(","))
    }
}

/// Does `ids` name exactly the selection?
fn same(sel: &[u32], ids: &[u32]) -> bool {
    ids.len() == sel.len() && ids.iter().all(|i| sel.contains(i))
}

/// The groups: select one, make one of the selection, undo the one selected.
pub fn groups(ed: &Editor) -> Vec<El> {
    let sel = ed.selection();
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
            .selected(same(&sel, &grp.parts))
        })
        .collect();
    let known = ed.design.groups.iter().any(|g| same(&sel, &g.parts));
    if sel.len() > 1 && !known {
        g.push(
            El::button(format!("Group these {}", sel.len()), "vc.groupnew")
                .class("chip")
                .tooltip("Group  Ctrl+G", "One click picks all of them again."),
        );
    }
    if let Some(i) = ed
        .design
        .groups
        .iter()
        .position(|grp| same(&sel, &grp.parts))
    {
        g.push(El::button("Ungroup", format!("vc.ungroup:{i}")).class("chip"));
    }
    if g.is_empty() {
        vec![caption(
            "Hold Shift or Ctrl and click parts to pick several, then group them to move and paint them together.",
        )]
    } else {
        vec![flow(g)]
    }
}

/// A square glyph button with a tooltip.
fn act(name: &str, action: &str, title: &str, off: bool) -> El {
    El::new()
        .class("list_item")
        .on_click(action)
        .disabled(off)
        .focusable(false)
        .tooltip(title, "")
        .with_style(|s| {
            s.center()
                .width(38.0)
                .height(36.0)
                .padding(0.0)
                .shrink(0.0)
                .radius(engine_ui::widgets::radius(8.0))
                .bg(Color::hexa(0x02070d80))
        })
        .child(icon(&crate::icons::glyph(name), 19.0))
}

/// The right-hand panel: the selection, its actions, and the part's sections.
pub fn inspector(ui: &CreatorUi, ed: &Editor) -> Vec<El> {
    let sel = ed.selection();
    let Some(p) = ed.selected_part() else {
        return vec![
            El::text("Nothing selected").with_style(|s| s.font_size(17.0).font_weight(700)),
            caption(
                "Click a part of the craft to see and change it here, or take one from the \
                 shelf on the left.",
            ),
            flow([
                El::button("Select the whole craft", "vc.scope:craft").class("chip"),
                El::button("Paste", "vc.pastehand")
                    .class("chip")
                    .disabled(ed.clipboard.is_empty()),
            ]),
        ];
    };
    let main = p.id;
    let def = p.part.def();
    let total = ed.design.parts.len();
    let mut out = Vec::new();
    // Its picture, name and what it is.
    out.push(
        El::new()
            .tooltip(def.name, def.blurb)
            .with_style(|s| {
                s.row()
                    .align_items(Align::Center)
                    .gap(10.0)
                    .shrink(0.0)
                    .padding([4.0, 8.0, 4.0, 4.0])
                    .radius(engine_ui::widgets::radius(10.0))
                    .background(crate::dock::lit())
            })
            .child(crate::dock::picture(
                &crate::thumbs::part_key(p.part),
                66.0,
                62.0,
            ))
            .child(
                El::new()
                    .pick_ignore()
                    .with_style(|s| s.column().gap(1.0).shrink(1.0))
                    .child(
                        El::text(part_name(ed, main))
                            .with_style(|s| s.font_size(19.0).font_weight(700)),
                    )
                    .child(caption(match sel.len() {
                        1 => def.category.name().to_string(),
                        n if n == total => format!("and the whole craft: {n} parts"),
                        n => format!("and {} more selected", n - 1),
                    })),
            ),
    );
    out.push(
        El::new()
            .with_style(|s| s.row().gap(5.0).shrink(0.0))
            .children([
                act("copy", "vc.dup", "Duplicate  Ctrl+D", false),
                act("grid", "vc.copy", "Copy  Ctrl+C", false),
                act(
                    "pick_up",
                    "vc.pastehand",
                    &match ed.clipboard.len() {
                        0 => "Nothing to paste yet".to_string(),
                        1 => "Take the copy in hand  Ctrl+V".to_string(),
                        n => format!("Take the {n} copied parts in hand  Ctrl+V"),
                    },
                    ed.clipboard.is_empty(),
                ),
                act(
                    "star",
                    "vc.keep",
                    "Keep it on the shelf, with what's on it",
                    false,
                ),
                act("frame", "vc.frame", "Look at it  F", false),
                act("bin", "vc.delete", "Take it off  Del", false),
            ]),
    );
    let branch = ed.design.subtree(main);
    let of_kind: Vec<u32> = ed
        .design
        .parts
        .iter()
        .filter(|q| q.part == p.part)
        .map(|q| q.id)
        .collect();
    let mut scopes = vec![("This part", "part", sel.len() == 1)];
    if branch.len() > 1 {
        scopes.push(("With what's on it", "branch", same(&sel, &branch)));
    }
    if of_kind.len() > 1 {
        scopes.push(("All of its kind", "kind", same(&sel, &of_kind)));
    }
    if total > 1 {
        scopes.push(("Whole craft", "craft", sel.len() == total));
    }
    let mut row: Vec<El> = scopes
        .into_iter()
        .map(|(label, scope, on)| {
            El::button(label, format!("vc.scope:{scope}"))
                .class("chip")
                .selected(on)
        })
        .collect();
    if p.parent.is_some() {
        row.push(El::button("Its parent", "vc.parent").class("chip"));
    }
    out.push(flow(row));
    out.extend(part_tab(ui, ed));
    out
}

/// A section header; `true` when the section is open.
fn section(ui: &CreatorUi, out: &mut Vec<El>, name: &str, note: &str) -> bool {
    let open = !ui.closed.contains(name);
    out.push(fold_head(open, name, note, format!("vc.sec:{name}")));
    open
}

/// The selected part's sections.
fn part_tab(ui: &CreatorUi, ed: &Editor) -> Vec<El> {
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

    // While painting, only what paint is about.
    if ed.painting {
        if let Some(f) = def.params.iter().find(|s| s.key == "finish") {
            out.push(caption(f.label));
            let now = p.param(f.key).round() as usize;
            out.extend(chips(f.choices.iter().enumerate().map(|(i, c)| {
                (c.to_string(), format!("vc.choice:{}:{i}", f.key), i == now)
            })));
        }
        paint_sections(ui, ed, p, &mut out);
        return out;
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
    // Material.
    let mat_note = params
        .material
        .as_ref()
        .map_or("usual".to_string(), |m| m.name.clone());
    if section(ui, &mut out, "Material", &mat_note) {
        out.extend(sections::material_picker(p, &params).into_iter().skip(1));
    }

    paint_sections(ui, ed, p, &mut out);

    if let Some(par) = parent {
        let on_ring =
            par.part == PartKind::EngineMount && mounts::ring_index(&p.attach.node).is_some();
        // Position: the handles in the view move it; these give the exact figures.
        if section(ui, &mut out, "Position", "exact figures") {
            out.push(caption(
                "The arrows and rings in the view move it (2 and 3). Here it is in figures.",
            ));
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
            // Each layout drawn as its rings of engines, with how many there are.
            out.push(flow(mounts::LAYOUTS.iter().enumerate().map(
                |(i, (_, rings))| {
                    let on = now == Some(i);
                    let engines: u32 = rings.iter().map(|&n| n as u32).sum();
                    let each: Vec<String> = rings.iter().map(u8::to_string).collect();
                    El::new()
                        .class("card")
                        .on_click(format!("vc.mounts:{i}"))
                        .selected(on)
                        .tooltip(
                            if engines == 1 {
                                "1 engine".to_string()
                            } else {
                                format!("{engines} engines")
                            },
                            format!("From the middle out: {}.", each.join(", ")),
                        )
                        .with_style(|s| {
                            s.column()
                                .align_items(Align::Center)
                                .width(58.0)
                                .gap(3.0)
                                .padding([6.0, 2.0, 5.0, 2.0])
                                .radius(engine_ui::widgets::radius(8.0))
                        })
                        .child(
                            El::new()
                                .pick_ignore()
                                .paint("flight_rings")
                                .attach(
                                    "FlightRings",
                                    &engine_ui::flight::FlightRings {
                                        rings: rings.iter().map(|&n| n as _).collect(),
                                        lit: on,
                                    },
                                )
                                .with_style(|s| s.width(34.0).height(34.0).shrink(0.0)),
                        )
                        .child(
                            El::text(engines.to_string())
                                .pick_ignore()
                                .with_style(|s| s.font_size(13.0).font_weight(700)),
                        )
                },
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

    out
}

/// The part's colour and its markings.
fn paint_sections(ui: &CreatorUi, ed: &Editor, p: &craft::Part, out: &mut Vec<El>) {
    // Colour: a livery slot, or a colour of its own.
    let part = |out: &mut Vec<El>, name: &str, note: &str| {
        // Nothing to fold away while painting: these two are all there is.
        if ed.painting {
            out.push(heading(name));
            return true;
        }
        section(ui, out, name, note)
    };
    if part(
        out,
        "Colour",
        if p.color.is_some() { "own" } else { "livery" },
    ) {
        out.push(caption(if ed.painting {
            "One of the craft's four"
        } else {
            "Livery colour (set them in the Paint workspace)"
        }));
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
    if part(
        out,
        "Markings",
        &match p.decals.len() {
            0 => "none".to_string(),
            n => format!("{n} on it"),
        },
    ) {
        // They are worked on in the Paint workspace.
        out.extend(chips(
            p.decals
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    (
                        d.name(),
                        format!("vc.mopen:{i}"),
                        ed.mark_sel == Some((p.id, i)),
                    )
                })
                .chain((!ed.painting).then(|| ("Add one".into(), "vc.mopen".into(), false))),
        ));
    }
}

/// The Markings section: shapes to take in hand; then the words, size and colours of the one
/// in hand or picked out on the craft.
pub fn markings(ui: &CreatorUi, ed: &Editor, in_hand: bool) -> Vec<El> {
    let mut out = Vec::new();
    let m = &ed.mark;
    let picked = ed.mark_sel.is_some();
    out.push(
        flow(craft::DECALS.iter().enumerate().map(|(i, n)| {
            El::new()
                .class("card")
                .on_click(format!("vc.mtake:{i}"))
                .selected(in_hand && m.shape as usize == i)
                .tooltip(*n, "Take it in hand, then click the craft where it goes.")
                .focusable(false)
                .with_style(|s| {
                    s.column()
                        .align_items(Align::Center)
                        .width(67.0)
                        .height(62.0)
                        .shrink(0.0)
                        .gap(3.0)
                        .padding([6.0, 3.0, 4.0, 3.0])
                })
                .child(crate::dock::picture(
                    &crate::thumbs::mark_key(i as u8),
                    54.0,
                    30.0,
                ))
                .child(
                    El::text(*n)
                        .pick_ignore()
                        .with_style(|s| s.font_size(11.5).font_weight(600)),
                )
        }))
        .with_style(|s| s.shrink(0.0)),
    );
    if !picked && !in_hand {
        out.push(caption(
            "Take one and click the craft where it goes. Click one on the craft to change it.",
        ));
        return out;
    }
    out.push(heading(&format!(
        "{} {}",
        craft::DECALS[(m.shape as usize).min(craft::DECALS.len() - 1)],
        if in_hand { "in hand" } else { "on the craft" }
    )));
    if picked {
        out.push(flow([
            El::button("Another like it", "vc.mtake").class("chip"),
            El::button("Take it off", "vc.mdrop").class("chip"),
            El::button("Done", "vc.mnew").class("chip"),
        ]));
    }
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
    let own = ed
        .mark_sel
        .and_then(|(id, _)| ed.design.part(id))
        .or(ed.selected_part())
        .map_or(0, |p| p.paint);
    let liv = ed.design.livery;
    let slots = [
        craft::DECAL_PRIMARY,
        craft::DECAL_SECONDARY,
        craft::DECAL_ACCENT,
        craft::DECAL_TRIM,
    ];
    let shown = |c: u32| match c {
        craft::DECAL_OWN => liv.slot(own),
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
    out.push(caption(if in_hand {
        "W and S size it, Q and E turn it. Shift keeps it in hand for more."
    } else {
        "Pull a corner to size it, a side to stretch it, the knob to turn it."
    }));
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
pub fn swatch(c: u32, px: f32, on: bool) -> El {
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
