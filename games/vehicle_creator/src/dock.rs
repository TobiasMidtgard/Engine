//! The editor's screens: a bar along the top (craft, files, undo, the three workspaces,
//! launch), the parts shelf or the craft's tree on the left, a tool bar under the view, the
//! staging column beside it, and the vital figures and the selected part on the right. The
//! crafts and launch menus open over them. Everything here is hidden while a craft flies.

use engine_ui::style::{Align, Corners, Fill, Justify, Overflow, Pick, Position};
use engine_ui::{Color, El, StylePatch};
use engine_vehicles::craft::catalog::{CATALOG, Category, PartDef, PartKind};
use engine_vehicles::craft::{CraftDesign, CraftKind, Symmetry, presets};

use crate::cam::View;
use crate::editor::{DESIGN_DIR, Editor};
use crate::flight::Flight;
use crate::icons::glyph;
use crate::keep::{Piece, Pieces};
use crate::panel::{CreatorUi, SCHEMES, SWATCHES, TABS, chips, flow, heading};
use crate::sections::caption;
use crate::thumbs::{craft_key, part_key};
use crate::tools::{MOVE_STEPS, Snap, TURN_STEPS, Tool, Tools};

/// Space round the screens and between them.
const M: f32 = 14.0;
const TOP: f32 = 58.0;
/// Width of the shelf and of the inspector.
const LEFT_W: f32 = 412.0;
const WIDE_W: f32 = 516.0;
const RIGHT_W: f32 = 384.0;
const STAGE_W: f32 = 172.0;

const CYAN: u32 = 0x5fe1ff;
const DIM: u32 = 0x8fb8c8;
const AMBER: u32 = 0xffc04f;
const RED: u32 = 0xff6f61;

/// What the creator is used for: building, painting, or working out how it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Space {
    Build,
    Paint,
    Analyse,
}

/// The workspace a tab (`--tab`) belongs to.
pub fn space(tab: usize) -> Space {
    match TABS[tab.min(TABS.len() - 1)] {
        "Parts" | "Part" => Space::Build,
        "Craft" => Space::Paint,
        _ => Space::Analyse,
    }
}

/// A menu open over the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Pop {
    #[default]
    None,
    Open,
    New,
    Launch,
    Keys,
}

/// The side panels H puts away.
pub const SIDES: [&str; 3] = ["vc_left_panel", "vc_right_box", "vc_stages"];

/// The nodes whose content is rebuilt, by id.
pub const SLOTS: [&str; 9] = [
    "vc_top",
    "vc_left",
    "vc_bar",
    "vc_views",
    "vc_vitals",
    "vc_right",
    "vc_stages",
    "vc_pop",
    "vc_report",
];

fn icon(name: &str, px: f32) -> El {
    El::icon(glyph(name))
        .pick_ignore()
        .with_style(|s| s.width(px).height(px).shrink(0.0))
}

fn grow() -> El {
    El::new()
        .pick_ignore()
        .with_style(|s| s.grow(1.0).height(1.0))
}

fn rule() -> El {
    El::new().pick_ignore().with_style(|s| {
        s.width(1.0)
            .height(28.0)
            .shrink(0.0)
            .bg(Color::hexa(0x5fe1ff33))
            .margin([0.0, 5.0, 0.0, 5.0])
    })
}

fn small(text: impl Into<String>, px: f32, color: u32) -> El {
    El::text(text)
        .pick_ignore()
        .with_style(|s| s.font_size(px).color(Color::hex(color)))
}

/// A square glyph button; lit when `on`.
fn tool(name: &str, action: impl Into<String>, on: bool, title: &str, text: &str) -> El {
    El::new()
        .class("list_item")
        .on_click(action)
        .selected(on)
        .tooltip(title, text)
        .focusable(false)
        .with_style(|s| {
            s.center()
                .width(40.0)
                .height(40.0)
                .shrink(0.0)
                .padding(0.0)
                .radius(Corners::all(9.0))
                .color(Color::hex(if on { CYAN } else { 0xc4dde6 }))
        })
        .child(icon(name, 22.0))
}

/// A glyph with a word beside it.
fn worded(name: &str, word: &str, action: impl Into<String>, on: bool) -> El {
    El::new()
        .class("list_item")
        .on_click(action)
        .selected(on)
        .focusable(false)
        .with_style(|s| {
            s.row()
                .align_items(Align::Center)
                .gap(8.0)
                .height(40.0)
                .shrink(0.0)
                .padding([0.0, 13.0, 0.0, 11.0])
                .radius(Corners::all(9.0))
                .color(Color::hex(if on { CYAN } else { 0xc4dde6 }))
        })
        .child(icon(name, 19.0))
        .child(
            El::text(word)
                .pick_ignore()
                .with_style(|s| s.font_size(14.5).font_weight(600)),
        )
}

fn panel() -> El {
    El::new()
        .class("panel")
        .with_style(|s| s.position(Position::Absolute))
}

fn at_ease(s: StylePatch) -> StylePatch {
    s.padding(12.0).gap(8.0)
}

/// The whole screen, its slots empty.
pub fn screen() -> El {
    let slot = |id: &str| El::new().id(id);
    El::new()
        .class("screen")
        .id("vc_root")
        .child(crate::overlay::node())
        .child(panel().id("vc_top").with_style(|s| {
            s.left(M)
                .right(M)
                .top(M)
                .height(TOP)
                .row()
                .align_items(Align::Center)
                .gap(4.0)
                .padding([0.0, 9.0, 0.0, 12.0])
        }))
        .child(
            panel()
                .id("vc_left_panel")
                .with_style(|s| {
                    at_ease(s)
                        .left(M)
                        .top(M + TOP + 10.0)
                        .bottom(M)
                        .width(LEFT_W)
                })
                .child(
                    slot("vc_left").with_style(|s| s.column().gap(8.0).grow(1.0).min_height(0.0)),
                ),
        )
        .child(
            El::new()
                .id("vc_bar_box")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(LEFT_W + 2.0 * M)
                        .right(RIGHT_W + STAGE_W + 3.0 * M)
                        .bottom(M)
                        .column()
                        .align_items(Align::Center)
                        .gap(8.0)
                        .pick(Pick::Ignore)
                })
                .child(El::text("{vc_status}").pick_ignore().with_style(|s| {
                    s.font_size(13.5)
                        .color(Color::hex(0xcfeaf3))
                        .padding([5.0, 14.0, 5.0, 14.0])
                        .radius(Corners::all(9.0))
                        .bg(Color::hexa(0x050d16b8))
                }))
                .child(El::new().class("panel").id("vc_bar").with_style(|s| {
                    s.row()
                        .align_items(Align::Center)
                        .wrap(true)
                        .justify(Justify::Center)
                        .gap(3.0)
                        .padding([7.0, 9.0, 7.0, 9.0])
                })),
        )
        .child(
            El::new()
                .id("vc_right_box")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(M)
                        .top(M + TOP + 10.0)
                        .bottom(M)
                        .width(RIGHT_W)
                        .column()
                        .gap(10.0)
                        .pick(Pick::Ignore)
                })
                .child(
                    El::new()
                        .class("panel")
                        .id("vc_vitals")
                        .with_style(|s| at_ease(s).gap(5.0).shrink(0.0).max_height(430.0)),
                )
                .child(
                    El::new()
                        .class("panel")
                        .with_style(|s| at_ease(s).shrink(1.0).min_height(0.0))
                        .child(slot("vc_right").with_style(|s| {
                            s.column()
                                .gap(6.0)
                                .shrink(1.0)
                                .min_height(0.0)
                                .overflow(Overflow::Scroll)
                        })),
                ),
        )
        .child(El::new().id("vc_stages").with_style(|s| {
            s.position(Position::Absolute)
                .right(RIGHT_W + M + 10.0)
                .bottom(M)
                .width(STAGE_W)
                .column()
                .gap(6.0)
                .pick(Pick::Ignore)
        }))
        .child(panel().id("vc_views").with_style(|s| {
            s.left(LEFT_W + 2.0 * M)
                .top(M + TOP + 10.0)
                .row()
                .align_items(Align::Center)
                .gap(2.0)
                .padding([4.0, 5.0, 4.0, 5.0])
        }))
        .child(El::new().id("vc_report").with_style(|s| {
            s.position(Position::Absolute)
                .left(LEFT_W + 2.0 * M)
                .top(M + TOP + 66.0)
                .pick(Pick::Ignore)
        }))
        .child(
            El::new()
                .id("vc_pop")
                .with_style(|s| s.fill_parent().pick(Pick::Ignore)),
        )
}

// ---- The top bar ----------------------------------------------------------------------

pub fn top_bar(ui: &CreatorUi, ed: &Editor, fl: &Flight) -> Vec<El> {
    let (back, on) = ed.steps();
    let now = space(ui.tab);
    let name = if let Some(t) = &ui.typing_name {
        format!("{t}|")
    } else {
        ed.design.name.clone()
    };
    let mut out = vec![
        El::new()
            .class("list_item")
            .on_click("vc.name")
            .selected(ui.typing_name.is_some())
            .focusable(false)
            .tooltip("Craft name", "Click to type a new one.")
            .with_style(|s| {
                s.column()
                    .gap(0.0)
                    .justify(Justify::Center)
                    .min_width(170.0)
                    .max_width(290.0)
                    .height(44.0)
                    .padding([0.0, 14.0, 0.0, 8.0])
                    .align_items(Align::Start)
            })
            .child(
                El::text(name)
                    .pick_ignore()
                    .with_style(|s| s.font_size(18.0).font_weight(700)),
            )
            .child(small(
                format!("{} · {}", ed.design.kind.name(), parts(ed.placed.len())),
                12.0,
                DIM,
            )),
        rule(),
        tool(
            "new",
            "vc.pop:new",
            ui.pop == Pop::New,
            "New craft",
            "Start from a first part.",
        ),
        tool(
            "open",
            "vc.pop:open",
            ui.pop == Pop::Open,
            "Open",
            "Your crafts and the examples, with pictures.",
        ),
        tool(
            "save",
            "vc.save",
            false,
            "Save  Ctrl+S",
            "Writes the craft to the designs folder.",
        ),
        rule(),
        tool(
            "undo",
            "vc.undo",
            false,
            "Undo  Ctrl+Z",
            &format!("{back} steps back."),
        )
        .disabled(back == 0),
        tool(
            "redo",
            "vc.redo",
            false,
            "Redo  Ctrl+Y",
            &format!("{on} steps forward."),
        )
        .disabled(on == 0),
        grow(),
        worded("build", "Build", "vc.space:build", now == Space::Build),
        worded("paint", "Paint", "vc.space:paint", now == Space::Paint),
        worded(
            "analyse",
            "Analyse",
            "vc.space:analyse",
            now == Space::Analyse,
        ),
        grow(),
        tool(
            "keys",
            "vc.pop:keys",
            ui.pop == Pop::Keys,
            "Keys and mouse  F1",
            "Every shortcut on one card.",
        ),
        rule(),
    ];
    let how = [
        if fl.manual {
            "You fly"
        } else {
            "Test pilot flies"
        }
        .to_string(),
        start_words(ed.design.kind, fl),
    ];
    out.push(
        El::new()
            .class("list_item")
            .on_click("vc.pop:launch")
            .selected(ui.pop == Pop::Launch)
            .focusable(false)
            .tooltip("Launch settings", "Pilot, start, road, weather and tests.")
            .with_style(|s| {
                s.row()
                    .align_items(Align::Center)
                    .gap(9.0)
                    .height(44.0)
                    .padding([0.0, 12.0, 0.0, 10.0])
            })
            .child(icon("tune", 19.0))
            .child(
                El::new()
                    .pick_ignore()
                    .with_style(|s| s.column().gap(0.0))
                    .children(
                        how.iter().enumerate().map(|(i, t)| {
                            small(t.clone(), 12.5, if i == 0 { 0xe4fbff } else { DIM })
                        }),
                    ),
            ),
    );
    out.push(
        El::new()
            .class("button primary")
            .on_click("vc.launch")
            .focusable(false)
            .with_style(|s| {
                s.row()
                    .center()
                    .gap(9.0)
                    .height(42.0)
                    .shrink(0.0)
                    .padding([0.0, 24.0, 0.0, 18.0])
            })
            .child(icon("launch", 21.0))
            .child(
                El::text(if ed.design.kind == CraftKind::Car {
                    "Drive"
                } else {
                    "Launch"
                })
                .pick_ignore()
                .with_style(|s| s.font_size(17.0).font_weight(700)),
            ),
    );
    out
}

/// Where a flight starts, in a few words.
fn start_words(kind: CraftKind, fl: &Flight) -> String {
    match kind {
        CraftKind::Plane => {
            let h =
                crate::flight::AIR_STARTS[fl.air_start.min(crate::flight::AIR_STARTS.len() - 1)];
            if h == 0.0 {
                "From the runway".into()
            } else {
                format!("From {} up", metres(h))
            }
        }
        CraftKind::Car => {
            if fl.crash {
                "Crash test".into()
            } else if fl.jump {
                "Jump test".into()
            } else {
                format!(
                    "{} road",
                    crate::flight::ROADS[fl.road.min(crate::flight::ROADS.len() - 1)].0
                )
            }
        }
        CraftKind::Boat => "From the basin".into(),
        _ => "From the pad".into(),
    }
}

fn metres(h: f32) -> String {
    if h >= 1000.0 {
        format!("{:.1} km", h / 1000.0)
    } else {
        format!("{h:.0} m")
    }
}

// ---- The left panel -------------------------------------------------------------------

/// What stands to the right of the left panel and moves with its edge.
pub const BESIDE: [&str; 3] = ["vc_bar_box", "vc_views", "vc_report"];

/// How far in they start.
pub fn beside(tab: usize) -> f32 {
    left_width(tab) + 2.0 * M
}

/// How wide the left panel is for a tab.
pub fn left_width(tab: usize) -> f32 {
    if space(tab) == Space::Analyse {
        WIDE_W
    } else {
        LEFT_W
    }
}

fn scroll(kids: Vec<El>) -> El {
    El::new()
        .class("scroll")
        .with_style(|s| {
            s.column()
                .grow(1.0)
                .min_height(0.0)
                .overflow(Overflow::Scroll)
                .gap(5.0)
        })
        .children(kids)
}

fn two_tabs(tree: bool, parts: usize) -> El {
    El::new()
        .with_style(|s| s.row().gap(4.0).shrink(0.0))
        .children([
            worded("grid", "Parts", "vc.shelf:parts", !tree),
            worded(
                "tree",
                &format!("This craft · {parts}"),
                "vc.shelf:tree",
                tree,
            ),
        ])
}

pub fn build_dock(ui: &CreatorUi, ed: &Editor, kept: &Pieces) -> Vec<El> {
    let mut out = vec![two_tabs(ui.tree, ed.placed.len())];
    if ui.tree {
        let mut kids = crate::partui::tree(ui, ed);
        kids.push(heading("Groups"));
        kids.extend(crate::partui::groups(ed));
        kids.push(heading("It is a"));
        kids.extend(chips(KINDS.iter().map(|(k, ..)| {
            (
                k.name().to_string(),
                format!("vc.kind:{k:?}"),
                ed.design.kind == *k,
            )
        })));
        out.push(scroll(kids));
        return out;
    }
    out.push(crate::partui::search_box(ui));
    let searching = !ui.search.trim().is_empty();
    let n = Category::ALL.len();
    // One past the last category is what the player kept.
    let own = ui.cat >= n;
    let first = if own { 0 } else { ui.cat };
    let rail = El::new()
        .with_style(|s| s.column().gap(2.0).width(44.0).shrink(0.0))
        .children(Category::ALL.iter().enumerate().map(|(i, c)| {
            tool(
                &format!("cat_{i}"),
                format!("vc.cat:{i}"),
                !searching && !own && first == i,
                c.name(),
                &parts(CATALOG.iter().filter(|d| d.category == *c).count()),
            )
            .with_style(|s| s.width(44.0).height(44.0))
        }))
        .child(
            tool(
                "star",
                format!("vc.cat:{n}"),
                !searching && own,
                "Yours",
                "Pieces you kept from your crafts.",
            )
            .with_style(|s| s.width(44.0).height(44.0)),
        );
    let title = |text: String| {
        small(text, 15.0, 0xe4fbff)
            .with_style(|s| s.font_weight(700).margin([6.0, 0.0, 2.0, 2.0]).shrink(0.0))
    };
    let tiles = |parts: Vec<&PartDef>| {
        El::new()
            .with_style(|s| {
                s.row()
                    .wrap(true)
                    .gap(7.0)
                    .align_items(Align::Start)
                    .shrink(0.0)
            })
            .children(parts.into_iter().map(tile))
    };
    let mut kids = Vec::new();
    let find = ui.search.trim().to_lowercase();
    let yours: Vec<&Piece> = kept
        .all
        .iter()
        .filter(|p| p.design.name.to_lowercase().contains(&find))
        .collect();
    let mine = || {
        let mut out = vec![title("Yours".to_string())];
        if yours.is_empty() {
            out.push(caption(
                "Nothing here yet. Select a part of a craft and press the star on the right: it \
                 is kept here with everything on it.",
            ));
        } else {
            out.push(
                El::new()
                    .with_style(|s| {
                        s.row()
                            .wrap(true)
                            .gap(7.0)
                            .align_items(Align::Start)
                            .shrink(0.0)
                    })
                    .children(yours.iter().map(|p| piece_tile(p))),
            );
        }
        out
    };
    if searching {
        let found: Vec<&PartDef> = CATALOG
            .iter()
            .filter(|d| crate::partui::matches(d, &ui.search))
            .collect();
        kids.push(title(match found.len() {
            0 => "Nothing matches".to_string(),
            1 => "1 part matches".to_string(),
            n => format!("{n} parts match"),
        }));
        kids.push(tiles(found));
        if !yours.is_empty() {
            kids.extend(mine());
        }
    } else {
        if own {
            kids.extend(mine());
        }
        // The chosen category on top, the others after it: the shelf holds every part.
        for k in 0..n {
            let c = Category::ALL[(first + k) % n];
            let parts: Vec<&PartDef> = CATALOG.iter().filter(|d| d.category == c).collect();
            if !parts.is_empty() {
                kids.push(title(c.name().to_string()));
                kids.push(tiles(parts));
            }
        }
        if !own && !yours.is_empty() {
            kids.extend(mine());
        }
    }
    out.push(
        El::new()
            .with_style(|s| s.row().gap(10.0).grow(1.0).min_height(0.0))
            .child(rail)
            .child(scroll(kids)),
    );
    out.push(caption(
        "Click a part to take it in hand, or drag it onto the craft. Shift keeps it for more.",
    ));
    out
}

/// A part on the shelf: its picture and name.
fn tile(def: &PartDef) -> El {
    El::new()
        .class("card")
        .on_click(format!("vc.hold:{}", def.id))
        .drag(format!("vc.part:{}", def.id))
        .tooltip(def.name, def.blurb)
        .focusable(false)
        .with_style(|s| {
            s.column()
                .align_items(Align::Center)
                .width(103.0)
                .height(122.0)
                .shrink(0.0)
                .gap(2.0)
                .padding([4.0, 4.0, 4.0, 4.0])
        })
        .child(picture(&part_key(def.kind), 86.0, 82.0))
        .child(
            El::text(def.name)
                .pick_ignore()
                .text_style(|t| engine_ui::Text {
                    align: engine_ui::TextAlign::Center,
                    ..t
                })
                .with_style(|s| s.font_size(12.5).width(95.0).font_weight(600)),
        )
}

/// A kept piece on the shelf, with a small cross to take it off for good.
fn piece_tile(p: &Piece) -> El {
    El::new()
        .class("card")
        .on_click(format!("vc.piece:{}", p.id))
        .drag(format!("vc.piece:{}", p.id))
        .tooltip(&p.design.name, parts(p.design.parts.len()))
        .focusable(false)
        .with_style(|s| {
            s.column()
                .align_items(Align::Center)
                .width(158.0)
                .height(122.0)
                .shrink(0.0)
                .gap(2.0)
                .padding([4.0, 4.0, 4.0, 4.0])
        })
        .child(picture(
            &craft_key(&crate::keep::picture_name(&p.id)),
            146.0,
            82.0,
        ))
        .child(
            El::text(&p.design.name)
                .pick_ignore()
                .text_style(|t| engine_ui::Text {
                    align: engine_ui::TextAlign::Center,
                    ..t
                })
                .with_style(|s| s.font_size(12.5).width(148.0).font_weight(600)),
        )
        .child(
            El::new()
                .class("list_item")
                .on_click(format!("vc.forget:{}", p.id))
                .tooltip("Take it off the shelf", "Crafts that use it keep theirs.")
                .focusable(false)
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(3.0)
                        .top(3.0)
                        .width(24.0)
                        .height(24.0)
                        .center()
                        .padding(0.0)
                        .radius(Corners::all(6.0))
                })
                .child(icon("bin", 14.0).with_style(|s| s.color(Color::hex(DIM)))),
        )
}

pub fn picture(key: &str, w: f32, h: f32) -> El {
    El::icon(key)
        .pick_ignore()
        .with_style(|s| s.width(w).height(h).shrink(0.0))
}

/// The Paint workspace: livery colours, stripes and numbers, and markings.
pub fn paint_dock(ui: &CreatorUi, ed: &Editor, in_hand: bool) -> Vec<El> {
    let l = ed.design.livery;
    // Whole schemes first, each as a strip of its four colours.
    let now = [l.primary, l.secondary, l.accent, l.trim];
    let mut kids = vec![flow(SCHEMES.iter().enumerate().map(|(i, (name, c))| {
        El::new()
            .class("card")
            .on_click(format!("vc.scheme:{i}"))
            .selected(*c == now)
            .tooltip(*name, "Paints the whole craft in these four colours.")
            .focusable(false)
            .with_style(|s| {
                s.row()
                    .shrink(0.0)
                    .gap(0.0)
                    .padding([4.0, 4.0, 4.0, 4.0])
                    .radius(Corners::all(8.0))
            })
            .children(c.iter().zip([26.0, 14.0, 9.0, 7.0]).map(|(c, w)| {
                El::new()
                    .pick_ignore()
                    .with_style(|s| s.width(w).height(26.0).bg(Color::hex(*c)))
            }))
    }))];
    kids.push(heading("The four colours"));
    let slots = [
        ("Primary", l.primary),
        ("Secondary", l.secondary),
        ("Accent", l.accent),
        ("Trim", l.trim),
    ];
    // The four side by side; the palette below sets the one picked.
    let slot = ui.paint_slot.min(3);
    kids.push(
        El::new()
            .with_style(|s| s.row().gap(6.0).shrink(0.0).margin([6.0, 0.0, 4.0, 0.0]))
            .children(slots.iter().enumerate().map(|(i, (name, now))| {
                El::new()
                    .class("card")
                    .on_click(format!("vc.slot:{i}"))
                    .selected(i == slot)
                    .tooltip(*name, format!("#{now:06x}. Pick it, then a colour below."))
                    .with_style(|s| {
                        s.column()
                            .align_items(Align::Center)
                            .gap(5.0)
                            .grow(1.0)
                            .width(60.0)
                            .padding([8.0, 2.0, 7.0, 2.0])
                            .radius(Corners::all(9.0))
                    })
                    .child(crate::partui::swatch(*now, 38.0, false).pick_ignore())
                    .child(small(*name, 12.5, 0xd3e9f0))
            })),
    );
    let (name, now) = slots[slot];
    kids.push(flow(SWATCHES.iter().map(|c| {
        crate::partui::swatch(*c, 38.0, *c == now)
            .on_click(format!("vc.color:{slot}:{c:06x}"))
            .tooltip(format!("#{c:06x}"), format!("{name} colour"))
    })));
    if ed.design.kind == CraftKind::Car {
        kids.push(heading("Stripes (accent colour)"));
        kids.extend(chips(
            engine_vehicles::craft::STRIPES
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    (
                        n.to_string(),
                        format!("vc.stripes:{i}"),
                        l.stripes as usize == i,
                    )
                }),
        ));
        kids.push(heading("Race number"));
        kids.extend(chips(crate::panel::RACE_NUMBERS.iter().map(|&n| {
            (
                if n == 0 {
                    "None".to_string()
                } else {
                    n.to_string()
                },
                format!("vc.number:{n}"),
                l.number == n,
            )
        })));
    }
    kids.push(heading("Markings"));
    kids.extend(crate::partui::markings(ui, ed, in_hand));
    vec![
        small("Livery", 17.0, 0xe4fbff).with_style(|s| s.font_weight(700).shrink(0.0)),
        scroll(kids),
    ]
}

/// The Analyse workspace: which study, then the study.
pub fn analyse_dock(tab: usize, study: Vec<El>) -> Vec<El> {
    vec![
        El::new()
            .with_style(|s| s.row().wrap(true).gap(6.0).shrink(0.0))
            .children(TABS.iter().enumerate().skip(3).map(|(i, t)| {
                El::button(*t, format!("vc.tab:{i}"))
                    .class("chip")
                    .selected(i == tab)
            })),
        scroll(study),
    ]
}

// ---- The tool bar ---------------------------------------------------------------------

/// A value with a button either side.
fn stepper(name: &str, value: String, verb: &str, title: &str, text: &str) -> El {
    let small_button = |g: &str, action: String| {
        El::new()
            .class("list_item")
            .on_click(action)
            .focusable(false)
            .with_style(|s| {
                s.center()
                    .width(22.0)
                    .height(32.0)
                    .padding(0.0)
                    .shrink(0.0)
                    .radius(Corners::all(6.0))
                    .color(Color::hex(DIM))
            })
            .child(icon(g, 12.0))
    };
    El::new()
        .tooltip(title, text)
        .with_style(|s| {
            s.row()
                .align_items(Align::Center)
                .shrink(0.0)
                .padding([0.0, 2.0, 0.0, 8.0])
                .height(38.0)
                .radius(Corners::all(9.0))
                .bg(Color::hexa(0x02070d90))
        })
        .child(icon(name, 18.0).with_style(|s| s.color(Color::hex(DIM))))
        .child(small_button("minus", format!("vc.{verb}:-")))
        .child(
            El::text(value)
                .pick_ignore()
                .text_style(|t| engine_ui::Text {
                    align: engine_ui::TextAlign::Center,
                    ..t
                })
                .with_style(|s| s.font_size(14.0).font_weight(700).min_width(44.0)),
        )
        .child(small_button("plus", format!("vc.{verb}:+")))
}

/// The symmetry the next change goes by: the selected part's, or a new part's.
pub fn symmetry_now(ed: &Editor, tools: &Tools) -> Symmetry {
    if tools.held.is_some() {
        ed.symmetry
    } else {
        ed.selected_part().map_or(ed.symmetry, |p| p.symmetry)
    }
}

/// `slim`: only the tools and the mirror, beside a wide study.
pub fn tool_bar(ed: &Editor, tools: &Tools, slim: bool) -> Vec<El> {
    let mut out = Vec::new();
    if ed.painting {
        // The brush stands in for the tools: markings carry their own grips.
        out.push(
            tool(
                "place",
                "vc.roller",
                ed.brush.is_none(),
                "Pick",
                "Click parts and markings. Drag a marking to move it.",
            )
            .with_style(|s| s.width(46.0).height(46.0)),
        );
        for i in 0..4u8 {
            let name = ["Primary", "Secondary", "Accent", "Trim"][i as usize];
            let c = ed.design.livery.slot(i);
            out.push(
                tool(
                    "paint",
                    format!("vc.roller:{i}"),
                    ed.brush == Some(i),
                    &format!("Paint parts {}", name.to_lowercase()),
                    "Click parts to paint them, Shift with all that is on them.",
                )
                .with_style(|s| s.column().gap(2.0).width(46.0).height(46.0))
                .child(
                    crate::partui::swatch(c, 13.0, false)
                        .pick_ignore()
                        .with_style(|s| s.width(30.0).height(8.0)),
                ),
            );
        }
        out.push(rule());
        out.push(tool(
            "magnet",
            "vc.snapping",
            tools.snapping,
            "Snap  N",
            "Size and turn markings in steps. Hold Ctrl to switch it for one drag.",
        ));
        out.push(stepper(
            "turn",
            format!("{}°", TURN_STEPS[tools.turn_step.min(TURN_STEPS.len() - 1)]),
            "tstep",
            "Turn step",
            "How far one step of a turn goes. Q and E turn a marking by it.",
        ));
        return out;
    }
    let now = tools.drag.as_ref().map_or(tools.tool, |d| d.tool);
    let shaped = crate::shape::selected_fuselage(ed).is_some();
    for (i, (t, id, name, text)) in Tool::ALL.into_iter().enumerate() {
        if t == Tool::Shape && !shaped {
            continue;
        }
        out.push(
            tool(
                id,
                format!("vc.tool:{id}"),
                now == t,
                &format!("{name}  {}", i + 1),
                text,
            )
            .with_style(|s| s.width(46.0).height(46.0)),
        );
    }
    out.push(rule());
    out.push(tool(
        "magnet",
        "vc.snapping",
        tools.snapping,
        "Snap  N",
        "Move and turn in steps. Hold Ctrl to switch it for one drag, Shift to go finely.",
    ));
    if !slim {
        let m = MOVE_STEPS[tools.move_step.min(MOVE_STEPS.len() - 1)];
        out.push(stepper(
            "move",
            if m < 1.0 {
                format!("{} cm", (m * 100.0).round())
            } else {
                format!("{m} m")
            },
            "mstep",
            "Move step",
            "How far one step of a move goes.",
        ));
        out.push(stepper(
            "turn",
            format!("{}°", TURN_STEPS[tools.turn_step.min(TURN_STEPS.len() - 1)]),
            "tstep",
            "Turn step",
            "How far one step of a turn goes.",
        ));
        out.push(tool(
            if tools.local {
                "axes_part"
            } else {
                "axes_craft"
            },
            "vc.local",
            tools.local,
            if tools.local {
                "The part's own axes  L"
            } else {
                "The craft's axes  L"
            },
            "Which way the arrows and rings point.",
        ));
    }
    out.push(rule());
    let sym = symmetry_now(ed, tools);
    out.push(tool(
        "mirror",
        "vc.mirror",
        sym.mirror,
        "Mirror  M",
        "A second copy on the craft's other side.",
    ));
    out.push(stepper(
        "radial",
        format!("×{}", sym.count.max(1)),
        "symstep",
        "Copies round the parent  X",
        "Spaced evenly. X goes through 1, 2, 3, 4, 6 and 8.",
    ));
    if slim {
        return out;
    }
    out.push(rule());
    let (g, title, text) = match tools.snap {
        Snap::Auto => (
            "nodes",
            "Goes on: attach points or skin",
            "An attach point when the cursor is near one, else the skin. Click to change.",
        ),
        Snap::Nodes => (
            "nodes",
            "Goes on: attach points only",
            "Never on the skin. Click to change.",
        ),
        Snap::Skin => (
            "skin",
            "Goes on: the skin only",
            "Never on attach points. Click to change.",
        ),
    };
    out.push(
        tool(g, "vc.attach", tools.snap != Snap::Auto, title, text)
            .with_style(|s| s.row().gap(6.0).width(76.0))
            .child(small(
                match tools.snap {
                    Snap::Auto => "Auto",
                    Snap::Nodes => "Point",
                    Snap::Skin => "Skin",
                },
                12.5,
                DIM,
            )),
    );
    out
}

/// How the craft is looked at: over the view's top left corner.
pub fn view_bar(ed: &Editor, view: View) -> Vec<El> {
    let mut out: Vec<El> = View::ALL
        .into_iter()
        .map(|(v, name)| {
            El::new()
                .class("list_item")
                .on_click(format!("vc.view:{}", name.to_lowercase()))
                .focusable(false)
                .selected(v == view)
                .with_style(|s| {
                    s.center()
                        .height(34.0)
                        .shrink(0.0)
                        .padding([0.0, 12.0, 0.0, 12.0])
                        .radius(Corners::all(8.0))
                })
                .child(
                    small(name, 13.5, if v == view { CYAN } else { 0xc4dde6 })
                        .with_style(|s| s.font_weight(600)),
                )
        })
        .collect();
    let small_tool = |name: &str, action: &str, on: bool, title: &str, text: &str| {
        tool(name, action, on, title, text).with_style(|s| s.width(36.0).height(34.0))
    };
    out.push(rule());
    out.push(small_tool(
        "frame",
        "vc.frame",
        false,
        "Look at it  F",
        "Fits the selection in the view, or the craft (Home).",
    ));
    out.push(small_tool(
        "markers",
        "vc.markers",
        ed.show_markers,
        "Balance  B",
        "Centres of mass, lift and thrust.",
    ));
    out.push(small_tool(
        "cutaway",
        "vc.cutaway",
        ed.cutaway,
        "Cutaway",
        "Slices the cabins open.",
    ));
    out
}

// ---- The right side -------------------------------------------------------------------

/// The figures shown large, the most telling first, with their short names. A craft shows
/// the first two it has.
const HEADLINES: [(&str, &str); 12] = [
    ("Delta-v (vacuum)", "Delta-v"),
    ("Lift-off TWR", "Thrust to weight"),
    ("Static margin", "Stability"),
    ("Stall speed", "Stall"),
    ("0–100 km/h (estimate)", "0 to 100 km/h"),
    ("Top speed (estimate)", "Top speed"),
    ("Net lift", "Net lift"),
    ("Metacentric height GM", "Righting height"),
    ("Buoyancy", "Buoyancy"),
    ("Antigravity lift", "Lift"),
    ("Mass", "Mass"),
    ("Size", "Size"),
];

/// Amber for a figure to look at, red for one that keeps the craft from working.
fn tone(label: &str, value: &str) -> Option<u32> {
    let v: f32 = value.split([' ', '%']).next()?.parse().ok()?;
    let (red, amber) = match label {
        "Lift-off TWR" => (1.0, 1.2),
        "Static margin" => (0.0, 5.0),
        "Metacentric height GM" => (0.15, 0.3),
        "Rollover threshold" => (0.7, 0.9),
        // Engines that swivel hold what the air would tumble.
        "Stability margin" if value.contains("hold") => (f32::MIN, 0.0),
        "Stability margin" => (0.0, 1.0),
        _ => return None,
    };
    (v < red)
        .then_some(RED)
        .or_else(|| (v < amber).then_some(AMBER))
}

pub fn vitals(ed: &Editor, staged: bool) -> Vec<El> {
    let s = &ed.stats;
    let mut head = El::new()
        .with_style(|s| s.row().align_items(Align::Center).gap(8.0).shrink(0.0))
        .child(small("Vital figures", 15.0, 0xe4fbff).with_style(|s| s.font_weight(700)))
        .child(grow());
    if s.warnings.is_empty() {
        head = head.child(small("Ready", 13.0, 0x5cf2a0));
    } else {
        head = head
            .child(icon("warn", 17.0).with_style(|s| s.color(Color::hex(AMBER))))
            .child(small(format!("{} to check", s.warnings.len()), 13.0, AMBER));
    }
    let mut out = vec![head];
    let mut kids = Vec::new();
    for w in &s.warnings {
        // The padding is a box's of its own: text measures its lines without it.
        kids.push(
            El::new()
                .with_style(|s| {
                    s.column()
                        .padding([5.0, 9.0, 5.0, 9.0])
                        .radius(Corners::all(7.0))
                        .bg(Color::hexa(0xffc04f1c))
                        .shrink(0.0)
                })
                .child(small(w.clone(), 13.0, 0xffd591)),
        );
    }
    // What decides whether it flies, drives or floats, large.
    let heads: Vec<&(String, String)> = HEADLINES
        .iter()
        .filter_map(|(h, _)| s.lines.iter().find(|(k, _)| k == h))
        .take(2)
        .collect();
    if !heads.is_empty() {
        out.push(
            El::new()
                .with_style(|s| s.row().gap(8.0).shrink(0.0))
                .children(heads.iter().map(|(k, v)| {
                    let short = HEADLINES.iter().find(|h| h.0 == k).map_or("", |h| h.1);
                    // "233 km/h (200 with flaps)": the figure, and the rest beside its name.
                    let (v, more) = match v.split_once(" (") {
                        Some((v, more)) => (v, format!("{short}, {}", more.trim_end_matches(')'))),
                        None => (v.as_str(), short.to_string()),
                    };
                    El::new()
                        .with_style(|s| {
                            s.column()
                                .grow(1.0)
                                .width(100.0)
                                .gap(1.0)
                                .padding([6.0, 10.0, 7.0, 10.0])
                                .radius(Corners::all(8.0))
                                .bg(Color::hexa(0x5fe1ff14))
                        })
                        .child(
                            small(
                                v,
                                if v.len() > 12 { 15.0 } else { 21.0 },
                                tone(k, v).unwrap_or(0xe4fbff),
                            )
                            .with_style(|s| s.font_weight(700)),
                        )
                        .child(small(more, 12.0, DIM))
                })),
        );
    }
    for (k, v) in &s.lines {
        // The staging column shows its own, and what stands large above needs no second line.
        if staged && k.starts_with("  ") || heads.iter().any(|h| h.0 == *k) {
            continue;
        }
        let color = tone(k, v).unwrap_or(0xe4fbff);
        let long = v.chars().count() > 22;
        kids.push(
            El::new()
                .with_style(|s| {
                    let s = s.gap(if long { 0.0 } else { 8.0 }).shrink(0.0);
                    if long { s.column() } else { s.row() }.padding([3.0, 2.0, 3.0, 2.0])
                })
                .child(small(k.trim(), 13.5, DIM).with_style(|s| s.grow(1.0)))
                .child(small(v.clone(), 14.0, color).with_style(|s| s.font_weight(600))),
        );
    }
    out.push(
        El::new()
            .class("scroll")
            .with_style(|s| {
                s.column()
                    .gap(3.0)
                    .shrink(1.0)
                    .min_height(0.0)
                    .overflow(Overflow::Scroll)
            })
            .children(kids),
    );
    out
}

/// Does the craft fire in stages worth a column?
pub fn staged(d: &CraftDesign) -> bool {
    d.kind.vertical() && d.last_stage() > 0
}

/// The staging column: the last stage on top, the first to fire at the bottom, each with
/// what it gives and pictures of what fires, to drag from one stage to another.
pub fn stages(ed: &Editor) -> Vec<El> {
    if !staged(&ed.design) || ed.solo() || ed.painting {
        return Vec::new();
    }
    let last = ed.design.last_stage();
    let sel = ed.selection();
    let mut out = Vec::new();
    let accepts = ["vc.fires:"];
    out.push(
        El::new()
            .class("list_item")
            .drop_target(format!("vc.stage_to:{}", last + 1), &accepts)
            .with_style(|s| {
                s.center()
                    .height(30.0)
                    .padding(0.0)
                    .radius(Corners::all(9.0))
                    .bg(Color::hexa(0x050d1690))
                    .border(1.0, Color::hexa(0x5fe1ff33))
            })
            .child(small("Drop here for a new stage", 11.5, DIM)),
    );
    for n in (1..=last).rev() {
        let line = ed
            .stats
            .stages
            .iter()
            .find(|l| l.name == format!("Stage {n}"));
        // One picture for all the parts of a kind.
        let mut fires: Vec<(PartKind, Vec<u32>)> = Vec::new();
        for p in &ed.design.parts {
            if p.stage == Some(n) && p.part.def().stages {
                match fires.iter_mut().find(|f| f.0 == p.part) {
                    Some(f) => f.1.push(p.id),
                    None => fires.push((p.part, vec![p.id])),
                }
            }
        }
        let copies = |id: u32| ed.placed.iter().filter(|p| p.source == id).count();
        let mut head = El::new()
            .with_style(|s| s.row().align_items(Align::Center).gap(7.0))
            .child(
                El::text(format!("{n}"))
                    .pick_ignore()
                    .text_style(|t| engine_ui::Text {
                        align: engine_ui::TextAlign::Center,
                        ..t
                    })
                    .with_style(|s| {
                        s.font_size(17.0)
                            .font_weight(700)
                            .width(27.0)
                            .padding([2.0, 0.0, 2.0, 0.0])
                            .radius(Corners::all(7.0))
                            .bg(Color::hexa(if n == 1 { 0x5fe1ff40 } else { 0x5fe1ff1c }))
                    }),
            );
        head = match line {
            Some(l) if l.delta_v_vac > 1.0 => head.child(
                El::new()
                    .pick_ignore()
                    .with_style(|s| s.column().gap(0.0))
                    .child(
                        small(format!("{:.0} m/s", l.delta_v_vac), 15.0, 0xe4fbff)
                            .with_style(|s| s.font_weight(700)),
                    )
                    .child(small(
                        format!("TWR {:.2} · {:.0} s", l.twr_sl, l.burn_s),
                        11.5,
                        if n == 1 && l.twr_sl < 1.0 { AMBER } else { DIM },
                    )),
            ),
            _ => head,
        };
        let burns = line.is_some_and(|l| l.delta_v_vac > 1.0);
        out.push(
            El::new()
                .class("panel")
                .drop_target(format!("vc.stage_to:{n}"), &accepts)
                .with_style(|s| {
                    // A stage that only lets something go is one low row.
                    let s = if burns {
                        s.padding(7.0)
                    } else {
                        s.row()
                            .align_items(Align::Center)
                            .padding([4.0, 7.0, 4.0, 7.0])
                    };
                    s.gap(6.0).radius(Corners::all(12.0)).shrink(0.0)
                })
                .child(head)
                .child(
                    El::new()
                        .with_style(|s| s.row().wrap(true).gap(4.0))
                        .children(fires.into_iter().map(|(kind, ids)| {
                            let many: usize = ids.iter().map(|id| copies(*id)).sum();
                            let list: Vec<String> = ids.iter().map(u32::to_string).collect();
                            let mut c = El::new()
                                .class("card")
                                .on_click(crate::partui::pick(&ids))
                                .drag(format!("vc.fires:{}", list.join(",")))
                                .selected(ids.iter().any(|id| sel.contains(id)))
                                .focusable(false)
                                .tooltip(kind.def().name, "Drag it to the stage it should fire in.")
                                .with_style(|s| {
                                    s.center()
                                        .width(49.0)
                                        .height(46.0)
                                        .padding(2.0)
                                        .shrink(0.0)
                                        .radius(Corners::all(8.0))
                                })
                                .child(picture(&part_key(kind), 42.0, 40.0));
                            if many > 1 {
                                c = c.child(small(format!("×{many}"), 11.0, 0xe4fbff).with_style(
                                    |s| {
                                        s.position(Position::Absolute)
                                            .right(3.0)
                                            .bottom(1.0)
                                            .font_weight(700)
                                    },
                                ));
                            }
                            c
                        })),
                ),
        );
    }
    out.push(
        El::new()
            .pick_ignore()
            .with_style(|s| {
                s.row()
                    .center()
                    .height(26.0)
                    .radius(Corners::all(9.0))
                    .bg(Color::hexa(0x050d16b8))
            })
            .child(small(
                format!("{:.0} m/s in all", ed.stats.delta_v_vac),
                12.5,
                0xe4fbff,
            )),
    );
    out
}

/// What the last flight reported, until it is closed.
pub fn report(fl: &Flight) -> Vec<El> {
    if fl.report.is_empty() {
        return Vec::new();
    }
    vec![
        El::new()
            .class("panel")
            .with_style(|s| at_ease(s).max_width(430.0))
            .child(
                El::new()
                    .with_style(|s| s.row().align_items(Align::Center).gap(20.0))
                    .child(El::text("After the test").with_style(|s| s.font_weight(700)))
                    .child(grow())
                    .child(El::button("Close", "vc.report").class("ghost")),
            )
            .children(
                fl.report
                    .iter()
                    .map(|l| El::text(l.clone()).with_style(|s| s.font_size(14.0))),
            ),
    ]
}

// ---- Menus over the screens -------------------------------------------------------------

/// What a new craft can be, and the first part it starts from.
/// "1 part", "7 parts".
fn parts(n: usize) -> String {
    format!("{n} part{}", if n == 1 { "" } else { "s" })
}

/// What a new craft can be: its first part, the example its card shows, and a line on it.
const KINDS: [(CraftKind, PartKind, &str, &str); 7] = [
    (
        CraftKind::Rocket,
        PartKind::Capsule,
        "crew_launcher",
        "Stacks up from the pad, in stages",
    ),
    (
        CraftKind::Plane,
        PartKind::Fuselage,
        "prop_plane",
        "Wings, tail, wheels and a runway",
    ),
    (
        CraftKind::Car,
        PartKind::CarBody,
        "coupe",
        "Four wheels and the test track",
    ),
    (
        CraftKind::Boat,
        PartKind::Hull,
        "speedboat",
        "Hull, screw and the harbour basin",
    ),
    (
        CraftKind::Airship,
        PartKind::Envelope,
        "airship",
        "Lighter than air, slow and huge",
    ),
    (
        CraftKind::Missile,
        PartKind::Seeker,
        "missile",
        "Small, quick and guided",
    ),
    (
        CraftKind::Spaceship,
        PartKind::Truss,
        "orbital_station",
        "Never lands: built for orbit",
    ),
];

fn shade() -> El {
    El::new()
        .on_click("vc.pop:none")
        .focusable(false)
        .with_style(|s| s.fill_parent().bg(Color::hexa(0x01060bb0)))
}

fn sheet(title: &str, w: f32, kids: Vec<El>) -> Vec<El> {
    vec![
        shade(),
        El::new()
            .with_style(|s| s.fill_parent().center().pick(Pick::Ignore))
            .child(
                El::new()
                    .class("panel")
                    .with_style(|s| s.width(w).max_height(900.0).padding(20.0).gap(12.0))
                    .child(
                        El::new()
                            .with_style(|s| s.row().align_items(Align::Center).shrink(0.0))
                            .child(El::text(title).class("title"))
                            .child(grow())
                            .child(El::button("Close", "vc.pop:none").class("ghost")),
                    )
                    .children(kids),
            ),
    ]
}

/// A saved design's file name and the design.
pub fn saved() -> Vec<(String, CraftDesign)> {
    let Ok(dir) = std::fs::read_dir(DESIGN_DIR) else {
        return Vec::new();
    };
    let mut out: Vec<(String, CraftDesign)> = dir
        .flatten()
        .filter_map(|f| {
            let p = f.path();
            if p.extension()? != "json" {
                return None;
            }
            let d = CraftDesign::from_json(&std::fs::read_to_string(&p).ok()?).ok()?;
            Some((p.file_stem()?.to_str()?.to_string(), d))
        })
        .collect();
    out.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    out
}

fn craft_card(key: &str, d: &CraftDesign, action: String) -> El {
    El::new()
        .class("card")
        .on_click(action)
        .focusable(false)
        .with_style(|s| {
            s.column()
                .width(226.0)
                .shrink(0.0)
                .gap(3.0)
                .padding([6.0, 8.0, 9.0, 8.0])
        })
        .child(picture(&craft_key(key), 210.0, 118.0))
        .child(
            El::text(d.name.clone())
                .pick_ignore()
                .with_style(|s| s.font_size(15.0).font_weight(700)),
        )
        .child(small(
            format!("{} · {}", d.kind.name(), parts(d.parts.len())),
            12.0,
            DIM,
        ))
}

pub fn pop(ui: &CreatorUi, ed: &Editor, fl: &Flight, sky: usize) -> Vec<El> {
    match ui.pop {
        Pop::None => Vec::new(),
        Pop::Open => {
            let mut kids = Vec::new();
            if !ui.saved.is_empty() {
                kids.push(heading("Your crafts"));
                kids.push(
                    flow(ui.saved.iter().map(|(n, d)| {
                        craft_card(&format!("my.{n}"), d, format!("vc.loadfile:{n}"))
                    }))
                    .with_style(|s| s.gap(10.0).shrink(0.0)),
                );
            }
            kids.push(heading("Examples"));
            kids.push(
                flow(
                    presets::all()
                        .iter()
                        .map(|(n, d)| craft_card(n, d, format!("vc.preset:{n}"))),
                )
                .with_style(|s| s.gap(10.0).shrink(0.0)),
            );
            sheet("Open a craft", 1240.0, vec![scroll(kids)])
        }
        Pop::New => sheet(
            "Start a new craft",
            1010.0,
            vec![
                caption("Pick what it is. It starts from one part, and the shelf is on the left."),
                flow(KINDS.iter().map(|(k, root, like, what)| {
                    El::new()
                        .class("card")
                        .on_click(format!("vc.new:{k:?}:{}", root.id()))
                        .focusable(false)
                        .with_style(|s| {
                            s.column()
                                .align_items(Align::Center)
                                .width(232.0)
                                .shrink(0.0)
                                .gap(3.0)
                                .padding(10.0)
                        })
                        .child(picture(&craft_key(like), 208.0, 117.0))
                        .child(
                            El::text(k.name())
                                .pick_ignore()
                                .with_style(|s| s.font_size(17.0).font_weight(700)),
                        )
                        .child(small(*what, 12.5, DIM))
                }))
                .with_style(|s| s.gap(10.0)),
            ],
        ),
        Pop::Launch => vec![
            El::new()
                .on_click("vc.pop:none")
                .focusable(false)
                .with_style(|s| s.fill_parent()),
            panel()
                .with_style(|s| {
                    s.right(M)
                        .top(M + TOP + 10.0)
                        .width(430.0)
                        .max_height(900.0)
                        .padding(16.0)
                        .gap(6.0)
                })
                .children(launch_settings(ed, fl, sky)),
        ],
        Pop::Keys => sheet("Keys and mouse", 1412.0, vec![keys_card()]),
    }
}

fn choice(out: &mut Vec<El>, title: &str, items: Vec<(String, String, bool)>) {
    out.push(heading(title));
    out.extend(chips(items.into_iter()));
}

fn launch_settings(ed: &Editor, fl: &Flight, sky: usize) -> Vec<El> {
    let mut out = vec![small("Launch settings", 17.0, 0xe4fbff).with_style(|s| s.font_weight(700))];
    let c = |l: &str, a: &str, on: bool| (l.to_string(), a.to_string(), on);
    choice(
        &mut out,
        "Who flies",
        vec![
            c("Test pilot", "vc.pilot:test", !fl.manual),
            c("You, at the keys", "vc.pilot:you", fl.manual),
        ],
    );
    match ed.design.kind {
        CraftKind::Plane => {
            choice(
                &mut out,
                "Start",
                crate::flight::AIR_STARTS
                    .iter()
                    .enumerate()
                    .map(|(i, h)| {
                        (
                            if *h == 0.0 {
                                "Runway".to_string()
                            } else {
                                format!("{} up", metres(*h))
                            },
                            format!("vc.airstart:{i}"),
                            fl.air_start == i,
                        )
                    })
                    .collect(),
            );
            if fl.air_start > 0 {
                choice(
                    &mut out,
                    "Speed up there",
                    crate::flight::AIR_SPEEDS
                        .iter()
                        .enumerate()
                        .map(|(i, (k, name))| {
                            (
                                format!("{name} ({k}× stall)"),
                                format!("vc.airspeed:{i}"),
                                fl.air_speed == i,
                            )
                        })
                        .collect(),
                );
            }
            choice(
                &mut out,
                "The air",
                crate::vapour::HUMIDITY_ORDER
                    .iter()
                    .map(|&i| {
                        let (name, rh) = crate::vapour::HUMIDITY[i];
                        (
                            format!("{name} ({:.0}%)", rh * 100.0),
                            format!("vc.humid:{i}"),
                            fl.humidity == i,
                        )
                    })
                    .collect(),
            );
            choice(
                &mut out,
                "Show",
                vec![
                    c("Airshow smoke", "vc.smoke", fl.smoke),
                    c("Lift and drag arrows", "vc.arrows", !fl.hide_arrows),
                ],
            );
        }
        CraftKind::Car => {
            choice(
                &mut out,
                "Road",
                crate::flight::ROADS
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (r.0.to_string(), format!("vc.road:{i}"), fl.road == i))
                    .collect(),
            );
            choice(
                &mut out,
                "Test",
                vec![
                    c("A lap of the circuit", "vc.lap", !fl.crash && !fl.jump),
                    (
                        format!("Crash at {:.0} km/h", crate::flight::CRASH_KMH),
                        "vc.crash".into(),
                        fl.crash,
                    ),
                    (
                        format!("Jump at {:.0} km/h", crate::flight::JUMP_KMH),
                        "vc.jump".into(),
                        fl.jump,
                    ),
                ],
            );
        }
        _ => {}
    }
    choice(
        &mut out,
        "The sky",
        crate::weather::SKIES
            .iter()
            .enumerate()
            .map(|(i, s)| {
                (
                    format!("{} ({:.0}% cloud)", s.label, s.cover * 100.0),
                    format!("vc.sky:{i}"),
                    sky == i,
                )
            })
            .collect(),
    );
    out
}

/// Every shortcut, in three columns.
fn keys_card() -> El {
    let group = |title: &str, rows: &[(&str, &str)]| {
        El::new()
            .with_style(|s| s.column().gap(5.0).width(324.0).shrink(0.0))
            .child(heading(title))
            .children(rows.iter().map(|(k, what)| {
                El::new()
                    .with_style(|s| s.row().align_items(Align::Center).gap(10.0))
                    .child(
                        El::new()
                            .with_style(|s| s.width(112.0).row().shrink(0.0))
                            .child(El::text(*k).class("kbd")),
                    )
                    .child(small(*what, 13.5, 0xcfeaf3))
            }))
    };
    El::new()
        .with_style(|s| s.row().gap(28.0).align_items(Align::Start))
        .children([
            group(
                "The view",
                &[
                    ("Drag", "Turn round the craft"),
                    ("Right drag", "The same, from anywhere"),
                    ("Middle drag", "Slide the view"),
                    ("Wheel", "Closer, further"),
                    ("F", "Look at the selection"),
                    ("Home", "Look at the craft"),
                    ("Num 1 3 7 5", "Front, side, top, free"),
                    ("B", "Centres of mass, lift, thrust"),
                    ("H", "Hide or show the panels"),
                    ("Ctrl F or /", "Search the shelf"),
                    ("F1", "This card"),
                ],
            ),
            group(
                "The selected part",
                &[
                    ("1 2 3 4 5", "Place, move, turn, size, shape"),
                    ("G  R  S", "Move, turn, size at once"),
                    ("then X Y Z", "Along one axis (Shift: the other two)"),
                    ("then 1.25", "Type the exact amount"),
                    ("Enter, click", "Keep it"),
                    ("Esc, right", "Put it back"),
                    ("Shift, Ctrl", "Finely, snap on or off"),
                    ("L  N", "Part or craft axes, snap"),
                    ("M  X", "Mirror, copies round the parent"),
                    ("Shift click", "Select more (Ctrl too)"),
                    ("Ctrl G", "Group them"),
                ],
            ),
            group(
                "Parts in hand",
                &[
                    ("Click", "Put it on"),
                    ("Shift click", "Put it on and keep another"),
                    ("W S A D Q E", "Turn it"),
                    ("F", "Other end first"),
                    ("X  M", "Copies, mirror"),
                    ("Esc, right", "Let go"),
                    ("Ctrl C V", "Copy, take a copy in hand"),
                    ("Ctrl D  X", "Duplicate, cut"),
                    ("Ctrl Z  Y", "Undo, redo"),
                    ("Del", "Take it off the craft"),
                ],
            ),
            group(
                "Markings (Paint)",
                &[
                    ("Click", "Stick it on, or pick one out"),
                    ("Drag", "Move it along the skin"),
                    ("A corner", "Size it"),
                    ("A side", "Stretch it"),
                    ("The knob", "Turn it"),
                    ("Q  E", "Turn it by a step"),
                    ("W  S", "Larger, smaller"),
                    ("F", "Look straight at it"),
                    ("Ctrl D", "Another like it"),
                    ("Del", "Take it off"),
                ],
            ),
        ])
}

/// Lit fill for a list row, for the inspector's heading.
pub fn lit() -> Fill {
    Fill::Linear {
        from: Color::hexa(0x5fe1ff30),
        to: Color::hexa(0x5fe1ff06),
        angle_deg: 0.0,
    }
}
