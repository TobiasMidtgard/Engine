//! The creator's panels. Left: presets, undo and save, and three tabs: Parts (the palette
//! by category, and the craft's part tree to select from), Part (the selected part's sliders
//! and choices, where it sits, symmetry, stage, paint) and Craft (name, kind, livery).
//! Right: the live readouts (mass, delta-v and thrust-to-weight per stage, stability,
//! draft, lift, acceleration) and warnings.
//!
//! Sliders write into `UiData` under `vc_part` (the selected part's parameters) and
//! `vc_attach` (where it sits); [`sync`] carries edits into the design as undoable changes.

use bevy_ecs::message::MessageCursor;
use engine::prelude::*;
use engine_ui::input::read_events;
use engine_ui::style::{Align, Overflow, Position, Val};
use engine_ui::widgets::{self, Slider};
use engine_ui::{Color, El, Screen, UiData, UiEvent, el, screens};
use engine_vehicles::craft::catalog::{Category, PartKind};
use engine_vehicles::craft::loft::{Skin, Station};
use engine_vehicles::craft::{self, CraftKind, Livery, Params, Symmetry, engine as power, presets};
use serde_json::{Map, Value};

use crate::editor::Editor;
use crate::sections::{self, MissionUi};
use crate::tunnel::{self, TunnelLab};

const TABS: [&str; 13] = [
    "Parts",
    "Part",
    "Craft",
    "Systems",
    "Structure",
    "Power",
    "Life",
    "Float",
    "Orbit",
    "Comms",
    "Mission",
    "Entry",
    "Tunnel",
];

/// Race numbers offered in the Craft tab (0 = none).
const RACE_NUMBERS: [u16; 9] = [0, 3, 7, 11, 23, 42, 55, 88, 99];

/// Livery swatches (sRGB hex).
pub(crate) const SWATCHES: [u32; 16] = [
    0xe9e7e2, 0xf4f1ea, 0x22252b, 0x3a3f47, 0x9aa0a6, 0xc8452c, 0xb3261e, 0xe0a21b, 0x2f6fb3,
    0x1d3f6e, 0x2f7d4f, 0x14532d, 0x6b4fa0, 0x0f7c8a, 0xd86a2a, 0x111214,
];

/// What the panels were built for: design version, main selection, tab, shaped section,
/// panel brush, the panel's own changes, and the whole selection.
type Shown = (u64, Option<u32>, usize, usize, Option<Skin>, u64, u64);

#[derive(Resource, Debug)]
pub struct CreatorUi {
    tab: usize,
    tabs: Option<Entity>,
    left: Option<Entity>,
    right: Option<Entity>,
    /// What the panels show was built for this design version, selection, tab, shaped
    /// section and panel brush.
    shown: Shown,
    data_version: u64,
    /// The Systems tab's sunlight choice.
    sun: usize,
    mission: MissionUi,
    /// The Entry tab's choices.
    pub(crate) entry: crate::entry::EntryUi,
    /// The Orbit tab's choices.
    pub(crate) orbit: crate::orbit::OrbitUi,
    pub(crate) comms: crate::comms::CommsUi,
    pub(crate) life: crate::life::LifeUi,
    pub(crate) float: crate::float::FloatUi,
    pub(crate) structure: crate::structure::StructUi,
    /// The Parts tab's search text, and whether keys type into it.
    pub search: String,
    pub typing: bool,
    /// Keys type the words of the marking (the Part tab's Markings section).
    pub typing_mark: bool,
    /// Open part categories (bit per [`Category::ALL`] entry).
    pub(crate) open_cats: u32,
    /// Branches of the craft's part tree folded shut.
    pub(crate) folded: std::collections::BTreeSet<u32>,
    /// Part tab sections folded shut.
    pub(crate) closed: std::collections::BTreeSet<String>,
    /// The example craft list is open.
    pub(crate) examples: bool,
    /// Move and turn steps (indices into [`MOVE_STEPS`], [`TURN_STEPS`]).
    pub(crate) move_step: usize,
    pub(crate) turn_step: usize,
    /// Bumped by changes only the panel shows.
    rev: u64,
}

/// Steps the move buttons take, metres.
pub(crate) const MOVE_STEPS: [f32; 4] = [0.05, 0.25, 1.0, 5.0];
/// Steps the turn buttons take, degrees.
pub(crate) const TURN_STEPS: [f32; 4] = [5.0, 15.0, 45.0, 90.0];

impl CreatorUi {
    /// Rebuild the panels on the next frame.
    pub fn refresh(&mut self) {
        self.shown.0 = 0;
    }

    /// Show a change only the panel holds.
    pub fn bump(&mut self) {
        self.rev += 1;
    }
}

pub fn setup(world: &mut World) {
    let tab = std::env::args()
        .skip_while(|a| a != "--tab")
        .nth(1)
        .and_then(|t| TABS.iter().position(|n| n.eq_ignore_ascii_case(&t)))
        .unwrap_or(0);
    world.insert_resource(CreatorUi {
        tab,
        tabs: None,
        left: None,
        right: None,
        shown: (0, None, usize::MAX, 0, None, 0, 0),
        data_version: 0,
        sun: 1,
        mission: MissionUi::new(),
        entry: crate::entry::EntryUi::from_args(),
        orbit: crate::orbit::OrbitUi::from_args(),
        comms: crate::comms::CommsUi::from_args(),
        life: crate::life::LifeUi::from_args(),
        float: crate::float::FloatUi::from_args(),
        structure: crate::structure::StructUi::from_args(),
        search: arg("--search").unwrap_or_default(),
        typing: false,
        typing_mark: false,
        // The categories a new design most likely needs first.
        open_cats: arg("--open")
            .map(|list| {
                Category::ALL
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        list.split(',').any(|n| {
                            c.name()
                                .to_lowercase()
                                .starts_with(&n.trim().to_lowercase())
                        })
                    })
                    .fold(0, |m, (i, _)| m | 1 << i)
            })
            .unwrap_or(1 << 3),
        folded: Default::default(),
        closed: arg("--closed")
            .map(|l| l.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_default(),
        examples: std::env::args().any(|a| a == "--examples"),
        move_step: 1,
        turn_step: 1,
        rev: 0,
    });
    let left = El::new()
        .class("panel")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(20.0)
                .top(20.0)
                .bottom(20.0)
                .width(500.0)
                .gap(8.0)
        })
        .child(El::text("Vehicle creator").class("title"))
        .child(El::text("{vc_status}").class("caption"))
        .child(button_row(&[
            ("Undo", "vc.undo"),
            ("Redo", "vc.redo"),
            ("Save", "vc.save"),
            ("Load", "vc.load"),
            ("Examples", "vc.examples"),
        ]))
        .child(button_row(&[
            ("Fly", "vc.fly"),
            ("{vc_pilot}", "vc.pilot"),
            ("Markers", "vc.markers"),
            ("Cutaway", "vc.cutaway"),
        ]))
        .child(
            El::new()
                .class("row")
                .id("vc_tabs")
                .with_style(|s| s.wrap(true).gap(6.0))
                .children(tab_chips(tab)),
        )
        .child(
            El::new()
                .class("scroll")
                .id("vc_left")
                .with_style(|s| s.grow(1.0).overflow(Overflow::Scroll).gap(4.0)),
        );
    let right = El::new()
        .class("panel")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(20.0)
                .top(20.0)
                .width(400.0)
                .gap(4.0)
        })
        .child(El::text("{vc_title}").class("title"))
        .child(El::text("{vc_flight}").class("caption"))
        .child(El::text("{vc_fdata}").class("caption"))
        .child(El::text("{vc_car}").class("caption"))
        .child(
            El::new()
                .id("vc_right")
                .with_style(|s| s.column().gap(2.0).overflow(Overflow::Scroll)),
        );
    let screen = El::new().class("screen").child(left).child(right);
    match screens::spawn_screen(
        world,
        Screen {
            key: "vehicle_creator".into(),
            layer: 5,
            ..Default::default()
        },
        &screen,
    ) {
        Ok(sp) => {
            let mut ui = world.resource_mut::<CreatorUi>();
            ui.left = sp.get("vc_left");
            ui.tabs = sp.get("vc_tabs");
            ui.right = sp.get("vc_right");
        }
        Err(e) => tracing::warn!("creator panel: {e}"),
    }
}

fn tab_chips(tab: usize) -> Vec<El> {
    TABS.iter()
        .enumerate()
        .map(|(i, t)| {
            El::button(*t, format!("vc.tab:{i}"))
                .class("chip")
                .selected(i == tab)
        })
        .collect()
}

fn arg(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

/// Chips or buttons that wrap onto as many lines as they need.
pub(crate) fn flow(items: impl IntoIterator<Item = El>) -> El {
    El::new()
        .class("row")
        .with_style(|s| s.wrap(true).gap(6.0))
        .children(items)
}

fn button_row(buttons: &[(&str, &str)]) -> El {
    El::new().class("row").children(
        buttons
            .iter()
            .map(|(label, action)| El::button(*label, *action).class("ghost")),
    )
}

pub(crate) fn heading(text: &str) -> El {
    El::text(text.to_uppercase())
        .class("label_caps")
        .with_style(|s| s.margin([10.0, 4.0, 2.0, 4.0]))
}

pub(crate) fn chips(items: impl Iterator<Item = (String, String, bool)>) -> Vec<El> {
    vec![flow(items.map(|(label, action, on)| {
        El::button(label, action).class("chip").selected(on)
    }))]
}

pub(crate) fn slider(label: &str, bind: String, min: f32, max: f32, step: f32, unit: &str) -> El {
    widgets::slider_row(
        &if unit.is_empty() {
            label.to_string()
        } else {
            format!("{label} ({unit})")
        },
        Slider {
            value: min,
            min,
            max,
            step,
            bind,
            decimals: if step >= 1.0 {
                0
            } else if step >= 0.1 {
                1
            } else {
                2
            },
            ..Default::default()
        },
    )
}

/// `fl`: the flight's air-start height and speed choices.
fn left_content(
    ui: &CreatorUi,
    ed: &Editor,
    fl: (usize, usize, usize, bool, bool, usize),
    lab: &TunnelLab,
) -> Vec<El> {
    let mut out = Vec::new();
    if ui.examples {
        out.push(heading("Example craft"));
        out.push(flow(presets::all().into_iter().map(|(n, d)| {
            El::button(d.name.clone(), format!("vc.preset:{n}")).class("chip")
        })));
    }
    match TABS[ui.tab] {
        "Tunnel" => out.extend(tunnel_section(ed, lab)),
        "Systems" => out.extend(sections::systems_section(ed, ui.sun)),
        "Mission" => out.extend(sections::mission_section(ed, &ui.mission)),
        "Entry" => out.extend(crate::entry::section(ed, &ui.entry)),
        "Orbit" => out.extend(crate::orbit::section(ed, &ui.orbit)),
        "Comms" => out.extend(crate::comms::section(ed, &ui.comms)),
        "Life" => out.extend(crate::life::section(ed, &ui.life)),
        "Float" => out.extend(crate::float::section(ed, &ui.float)),
        "Power" => out.extend(crate::power::section(ed)),
        "Structure" => out.extend(crate::structure::section(ed, &ui.structure)),
        "Parts" => {
            out.extend(crate::partui::selection_bar(ed));
            out.extend(crate::partui::palette(ui));
            out.extend(crate::partui::tree(ui, ed));
        }
        "Part" => {
            out.extend(crate::partui::selection_bar(ed));
            out.extend(crate::partui::part_tab(ui, ed));
        }
        _ => {
            out.push(heading("Test drive"));
            out.push(button_row(&[
                ("{vc_road}", "vc.road"),
                ("{vc_crash}", "vc.crash"),
                ("{vc_jump}", "vc.jump"),
            ]));
            out.push(heading("Kind"));
            out.extend(chips(
                [
                    CraftKind::Rocket,
                    CraftKind::Missile,
                    CraftKind::Plane,
                    CraftKind::Car,
                    CraftKind::Boat,
                    CraftKind::Airship,
                    CraftKind::Spaceship,
                ]
                .into_iter()
                .map(|k| {
                    (
                        format!("{k:?}"),
                        format!("vc.kind:{k:?}"),
                        ed.design.kind == k,
                    )
                }),
            ));
            if ed.design.kind == CraftKind::Plane {
                out.push(heading("Test flight start"));
                out.extend(chips(crate::flight::AIR_STARTS.iter().enumerate().map(
                    |(i, h)| {
                        (
                            if *h == 0.0 {
                                "Runway".to_string()
                            } else if *h >= 5000.0 {
                                format!("{:.1} km up", h / 1000.0)
                            } else {
                                format!("{h:.0} m up")
                            },
                            format!("vc.airstart:{i}"),
                            fl.0 == i,
                        )
                    },
                )));
                out.extend(chips(crate::flight::AIR_SPEEDS.iter().enumerate().map(
                    |(i, (k, name))| {
                        (
                            format!("{name} ({k}× stall)"),
                            format!("vc.airspeed:{i}"),
                            fl.1 == i,
                        )
                    },
                )));
                out.push(heading("The air"));
                out.extend(chips(crate::vapour::HUMIDITY_ORDER.iter().map(|&i| {
                    let (name, rh) = crate::vapour::HUMIDITY[i];
                    (
                        format!("{name} ({:.0}%)", rh * 100.0),
                        format!("vc.humid:{i}"),
                        fl.2 == i,
                    )
                })));
                out.extend(chips(
                    [
                        ("Airshow smoke".to_string(), "vc.smoke".to_string(), fl.3),
                        (
                            "Lift and drag arrows".to_string(),
                            "vc.arrows".to_string(),
                            !fl.4,
                        ),
                    ]
                    .into_iter(),
                ));
                out.push(heading("The sky"));
                out.extend(chips(crate::weather::SKIES.iter().enumerate().map(
                    |(i, sky)| {
                        (
                            format!("{} ({:.0}% cloud)", sky.label, sky.cover * 100.0),
                            format!("vc.sky:{i}"),
                            fl.5 == i,
                        )
                    },
                )));
                out.push(crate::sections::caption(
                    "In humid air a hard pull draws white threads from the wingtips (the \
                     vortex cores cool below the dew point) and a sheet of cloud over the \
                     wings. Above about 8 km the jets leave contrails.",
                ));
            }
            out.push(heading("New design"));
            out.extend(chips(
                [
                    ("Rocket", "capsule"),
                    ("Plane", "cockpit"),
                    ("Car", "car_body"),
                    ("Boat", "hull"),
                    ("Airship", "envelope"),
                    ("Missile", "seeker"),
                ]
                .into_iter()
                .map(|(n, root)| (n.to_string(), format!("vc.new:{n}:{root}"), false)),
            ));
            let l = ed.design.livery;
            // Livery first: the colour lists below are long.
            if ed.design.kind == engine_vehicles::craft::CraftKind::Car {
                out.push(heading("Stripes (accent colour)"));
                out.extend(chips(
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
                out.push(heading("Race number"));
                out.extend(chips(RACE_NUMBERS.iter().map(|&n| {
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
            for (slot, name, now) in [
                (0, "Primary", l.primary),
                (1, "Secondary", l.secondary),
                (2, "Accent", l.accent),
                (3, "Trim", l.trim),
            ] {
                out.push(heading(&format!("{name} colour")));
                out.extend(chips(SWATCHES.iter().map(|c| {
                    (
                        format!("#{c:06x}"),
                        format!("vc.color:{slot}:{c:06x}"),
                        *c == now,
                    )
                })));
            }
        }
    }
    out
}

/// The Tunnel tab: run length, Measure / Stop, progress, the measured numbers and the flow
/// pictures.
fn tunnel_section(ed: &Editor, lab: &TunnelLab) -> Vec<El> {
    let mut out = Vec::new();
    let water = ed.design.kind == engine_vehicles::craft::CraftKind::Boat;
    out.push(
        El::text(if water {
            "The towing tank: the hull's real shape in simulated sea water. Water is the same \
             fluid physics as air, about 840 times denser."
        } else {
            "The wind tunnel: the craft's real shape in simulated air (lattice Boltzmann \
             flow). Lift, drag, downforce and the moments come from the flow; the craft then \
             flies on what it measured."
        })
        .class("caption")
        .with_style(|s| s.margin([4.0, 4.0, 0.0, 4.0])),
    );
    out.push(heading("Run"));
    out.extend(chips(tunnel::QUALITIES.iter().enumerate().map(
        |(i, (n, q))| {
            (
                format!("{n} ({} cells long)", q.cells),
                format!("vc.tunnel:q{i}"),
                lab.quality == i,
            )
        },
    )));
    let mut buttons = vec![if lab.running() {
        ("Stop", "vc.tunnel:stop")
    } else {
        ("Measure", "vc.tunnel:run")
    }];
    if ed.design.aero.is_some() {
        buttons.push(("Forget", "vc.tunnel:forget"));
    }
    out.push(button_row(&buttons));
    out.push(El::text("{vc_tunnel}").class("caption"));
    let hash = engine_vehicles::craft::tunnel::shape_hash(&ed.design);
    match &ed.design.aero {
        Some(map) if map.is_valid() && map.shape_hash == hash => {
            out.push(heading(if water { "Measured hull" } else { "Measured" }));
            for (k, v) in tunnel::summary(&ed.design, map) {
                out.push(El::text(k).class("caption"));
                out.push(El::text(v).with_style(|s| s.margin([0.0, 0.0, 4.0, 8.0])));
            }
            if water {
                out.push(
                    El::text("Boats keep their hull model afloat; this is the hull's measured drag.")
                        .class("caption"),
                );
            } else if map.flight_grade() {
                out.push(El::text("It flies on these numbers now.").class("caption"));
            } else {
                out.push(
                    El::text(
                        "A preview grid: it shows the flow and the trends, but its drag reads \
                         two to three times high, so the craft keeps flying on its estimate. \
                         Runs 128 cells long and finer fly on the measurement.",
                    )
                    .class("caption"),
                );
            }
        }
        Some(_) => out.push(
            El::text("The shape changed since it was measured: measure again. Until then it flies on its estimate.")
                .class("caption"),
        ),
        None => out.push(
            El::text("Not measured yet: it flies on an estimate from its parts.").class("caption"),
        ),
    }
    if lab.matches(&ed.design) {
        out.push(heading("Show the flow"));
        out.extend(chips(
            [
                ("Smoke (blue slow, red fast)", "vc.tunnel:smoke", lab.smoke),
                (
                    "Pressure (red pushes, blue pulls)",
                    "vc.tunnel:pressure",
                    lab.pressure,
                ),
            ]
            .into_iter()
            .map(|(n, a, on)| (n.to_string(), a.to_string(), on)),
        ));
    }
    out
}

/// The shape tools for a shaped fuselage: its sections, the selected one's size and place,
/// and the panel brush.
pub(crate) fn shape_section(ed: &Editor) -> Vec<El> {
    let mut out = vec![heading("Shape")];
    let Some((_, shape, _)) = crate::shape::selected_fuselage(ed) else {
        return out;
    };
    out.push(
        El::text(
            "Drag the white handles in the view to shape the selected section (the other \
             side follows); the orange one slides it along. Click a blue ball to pick \
             another section. With a brush on, click the skin to paint panels.",
        )
        .class("caption")
        .with_style(|s| s.margin([0.0, 4.0, 4.0, 4.0])),
    );
    let st = ed.shape.station.min(shape.stations.len() - 1);
    out.extend(chips((0..shape.stations.len()).map(|i| {
        (
            format!("Section {}", i + 1),
            format!("vc.station:{i}"),
            i == st,
        )
    })));
    out.push(button_row(&[
        ("Add section", "vc.shape:add"),
        ("Remove", "vc.shape:remove"),
        ("Round", "vc.shape:round"),
        ("Square", "vc.shape:square"),
    ]));
    out.push(slider(
        "Section width",
        "vc_shape.width".into(),
        0.02,
        8.0,
        0.01,
        "m",
    ));
    out.push(slider(
        "Section height",
        "vc_shape.height".into(),
        0.02,
        8.0,
        0.01,
        "m",
    ));
    out.push(slider(
        "Section raised",
        "vc_shape.center".into(),
        -3.0,
        3.0,
        0.01,
        "m",
    ));
    out.push(slider(
        "Section along",
        "vc_shape.y".into(),
        -30.0,
        30.0,
        0.01,
        "m",
    ));
    out.push(
        El::text("Panel brush")
            .class("caption")
            .with_style(|s| s.margin([4.0, 4.0, 0.0, 4.0])),
    );
    out.extend(chips(
        [
            ("Off", "off", None),
            ("Metal", "paint", Some(Skin::Paint)),
            ("Glass", "glass", Some(Skin::Glass)),
            ("Open", "open", Some(Skin::Open)),
        ]
        .into_iter()
        .map(|(label, arg, b)| {
            (
                label.to_string(),
                format!("vc.brush:{arg}"),
                ed.shape.brush == b,
            )
        }),
    ));
    out
}

/// The selected section's size and place, for its sliders.
fn shape_values(ed: &Editor) -> Value {
    let Some((_, shape, _)) = crate::shape::selected_fuselage(ed) else {
        return Value::Null;
    };
    let s = &shape.stations[ed.shape.station.min(shape.stations.len() - 1)];
    let h = s.half_size();
    let mut m = Map::new();
    for (k, v) in [
        ("width", h.x * 2.0),
        ("height", h.y * 2.0),
        ("center", s.center()),
        ("y", s.y),
    ] {
        m.insert(k.into(), Value::from(v as f64));
    }
    Value::Object(m)
}

fn right_content(ed: &Editor) -> Vec<El> {
    let s = &ed.stats;
    let mut out: Vec<El> = Vec::new();
    for (k, v) in &s.lines {
        if v.chars().count() > 22 {
            // Too long for a row beside its label: the label over the value.
            out.push(El::text(k.clone()).class("caption"));
            out.push(El::text(v.clone()));
        } else {
            out.push(widgets::stat_row(k, v, None));
        }
    }
    if !s.warnings.is_empty() {
        out.push(heading("Check"));
        for w in &s.warnings {
            out.push(El::text(format!("• {w}")).class("caption"));
        }
    }
    out
}

/// The engine designer: standard engines, what the design makes, its curve and notes.
pub(crate) fn engine_section(ed: &Editor, kind: PartKind, params: &Params) -> Vec<El> {
    let mut out = Vec::new();
    let Some(design) = power::design(kind, params) else {
        return out;
    };
    let m = power::model(kind, params);
    out.push(heading("Engine"));
    out.push(El::text(m.describe(&design)).class("body"));
    let which = power::which_standard(kind, params);
    out.push(
        El::text(match which {
            Some(i) => power::standards(kind)[i].blurb.to_string(),
            None => "Your own engine. Pick a standard one to start from.".into(),
        })
        .class("caption"),
    );
    out.extend(chips(power::standards(kind).iter().enumerate().map(
        |(i, st)| (st.name.to_string(), format!("vc.std:{i}"), which == Some(i)),
    )));
    out.push(button_row(&[(
        if ed.bench.is_some() {
            "Back to the craft"
        } else {
            "Show it on a stand"
        },
        "vc.bench",
    )]));
    // What it makes.
    let mut rows: Vec<(String, String)> = Vec::new();
    let kw = m.peak_power_w * 1e-3;
    if m.peak_power_w > 0.0 {
        rows.push((
            "Power".into(),
            format!(
                "{} ({:.0} hp) at {:.0} rpm",
                fmt_kw(kw),
                kw * 1.341,
                m.peak_power_rpm
            ),
        ));
        rows.push((
            "Torque".into(),
            if m.peak_torque_rpm > 0.0 {
                format!(
                    "{:.0} N·m at {:.0} rpm",
                    m.peak_torque_nm, m.peak_torque_rpm
                )
            } else {
                format!("{:.0} N·m from rest", m.peak_torque_nm)
            },
        ));
    }
    if m.thrust_n > 0.0 && m.peak_power_w <= 0.0 {
        rows.push((
            "Thrust".into(),
            if m.thrust_n > m.dry_thrust_n * 1.01 {
                format!(
                    "{:.1} kN dry, {:.1} kN with afterburner",
                    m.dry_thrust_n * 1e-3,
                    m.thrust_n * 1e-3
                )
            } else {
                format!("{:.1} kN", m.thrust_n * 1e-3)
            },
        ));
        rows.push(("Pressure ratio".into(), format!("{:.1}", m.opr)));
    }
    match m.family {
        power::Family::Piston => {
            rows.push((
                "Displacement".into(),
                format!("{:.2} L, {} cylinders", m.litres, m.cylinders),
            ));
            rows.push((
                "Revs".into(),
                format!("idle {:.0}, redline {:.0} rpm", m.idle_rpm, m.redline_rpm),
            ));
            rows.push((
                "Mean pressure / piston speed".into(),
                format!("{:.1} bar / {:.1} m/s", m.bmep_bar, m.piston_speed),
            ));
        }
        power::Family::Turbine => {
            rows.push(("Spool speed".into(), format!("{:.0} rpm", m.redline_rpm)));
        }
        power::Family::Electric => {
            rows.push(("Top speed".into(), format!("{:.0} rpm", m.redline_rpm)));
            rows.push(("Battery".into(), format!("{:.0} kWh", m.battery_kwh)));
            if m.peak_power_w > 0.0 {
                rows.push((
                    "Full power for".into(),
                    format!("{:.0} min", m.battery_kwh / kw.max(0.1) * 60.0 * 0.92),
                ));
            }
        }
    }
    if m.bsfc_g_kwh > 0.0 {
        // Litres an hour at full power (petrol 0.74 kg/L, diesel 0.84, kerosene 0.8).
        let density = match design {
            power::Design::Piston(e) if e.fuel == power::Fuel::Petrol => 0.74,
            power::Design::Piston(_) => 0.85,
            _ => 0.8,
        };
        rows.push((
            "Fuel at full power".into(),
            format!(
                "{:.0} g/kWh, {}",
                m.bsfc_g_kwh,
                fmt_flow(m.fuel_kg_s * 3600.0 / density)
            ),
        ));
    }
    if m.tsfc_g_kn_s > 0.0 && m.peak_power_w <= 0.0 {
        rows.push((
            "Fuel at full thrust".into(),
            format!(
                "{:.1} g/(kN·s), {:.0} kg/h",
                m.tsfc_g_kn_s,
                m.fuel_kg_s * 3600.0
            ),
        ));
    }
    if matches!(kind, PartKind::Propeller | PartKind::Screw) && m.output_rpm > 0.0 {
        rows.push((
            if kind == PartKind::Screw {
                "Screw speed"
            } else {
                "Propeller speed"
            }
            .into(),
            format!("{:.0} rpm", m.output_rpm),
        ));
    }
    rows.push((
        "Engine mass".into(),
        if m.mass_kg >= 10_000.0 {
            format!("{:.0} t", m.mass_kg * 1e-3)
        } else {
            format!("{:.0} kg", m.mass_kg)
        },
    ));
    rows.push((
        "Size".into(),
        format!("{:.2} × {:.2} × {:.2} m", m.size.z, m.size.x, m.size.y),
    ));
    for (k, v) in &rows {
        out.push(widgets::stat_row(k, v, None));
    }
    if !m.curve.is_empty() && m.family != power::Family::Turbine {
        out.push(curve_chart(&m));
    }
    for n in &m.notes {
        out.push(El::text(format!("• {n}")).class("caption"));
    }
    out
}

fn fmt_kw(kw: f32) -> String {
    if kw >= 10_000.0 {
        format!("{:.1} MW", kw * 1e-3)
    } else {
        format!("{kw:.0} kW")
    }
}

fn fmt_flow(l_h: f32) -> String {
    if l_h >= 10_000.0 {
        format!("{:.1} m³/h", l_h * 1e-3)
    } else {
        format!("{l_h:.0} L/h")
    }
}

/// Torque (blue) and power (orange) against rpm, as bars, idle to redline.
fn curve_chart(m: &power::EngineModel) -> El {
    const N: usize = 28;
    const H: f32 = 84.0;
    let lo = m.curve.first().map_or(0.0, |c| c[0]);
    let hi = m.curve.last().map_or(1.0, |c| c[0]).max(lo + 1.0);
    let rad = std::f32::consts::PI / 30.0;
    let pts: Vec<(f32, f32)> = (0..N)
        .map(|i| {
            let n = lo + (hi - lo) * (i as f32 + 0.5) / N as f32;
            let t = m.torque_at(n);
            (t, t * n * rad)
        })
        .collect();
    let t_max = pts.iter().map(|p| p.0).fold(1.0, f32::max);
    let p_max = pts.iter().map(|p| p.1).fold(1.0, f32::max);
    let bar = |h: f32, c: u32| {
        El::new().with_style(|s| {
            s.size(Val::Px(3.0), Val::Px(h.max(1.0)))
                .bg(Color::hex(c))
                .margin([0.0, 1.0, 0.0, 0.0])
        })
    };
    let bars: Vec<El> = pts
        .iter()
        .map(|&(t, p)| {
            El::new()
                .with_style(|s| {
                    s.row()
                        .size(Val::Px(9.0), Val::Px(H))
                        .align_items(Align::End)
                })
                .children([bar(t / t_max * H, 0x4f9ad8), bar(p / p_max * H, 0xe38b2c)])
        })
        .collect();
    El::new().with_style(|s| s.column()).children([
        El::text(format!(
            "Torque (blue) and power (orange), {:.0} to {:.0} rpm",
            lo, hi
        ))
        .class("caption"),
        El::new()
            .with_style(|s| {
                s.row()
                    .size(Val::Auto, Val::Px(H))
                    .align_items(Align::End)
                    .margin([4.0, 4.0, 6.0, 4.0])
            })
            .children(bars),
    ])
}

fn part_values(ed: &Editor) -> (Value, Value, Value) {
    let Some(p) = ed.selected_part() else {
        return (Value::Null, Value::Null, Value::Null);
    };
    let mut m = Map::new();
    for spec in p.part.def().params {
        m.insert(spec.key.into(), Value::from(p.param(spec.key) as f64));
    }
    let a = &p.attach;
    let mut at = Map::new();
    for (k, v) in [
        ("along", a.along),
        ("around_deg", a.around_deg),
        ("out_m", a.out_m),
        ("ox", a.offset.x),
        ("oy", a.offset.y),
        ("oz", a.offset.z),
        ("rx", a.rotation_deg.x),
        ("ry", a.rotation_deg.y),
        ("rz", a.rotation_deg.z),
    ] {
        at.insert(k.into(), Value::from(v as f64));
    }
    let mut sym = Map::new();
    sym.insert("ring_m".into(), Value::from(p.symmetry.ring_m as f64));
    sym.insert(
        "row_step_m".into(),
        Value::from(p.symmetry.row_step_m as f64),
    );
    (Value::Object(m), Value::Object(at), Value::Object(sym))
}

pub fn apply_actions(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let actions: Vec<String> = read_events(world, &mut seen)
        .into_iter()
        .filter_map(|e| match e {
            UiEvent::Action { action, .. } => Some(action),
            _ => None,
        })
        .collect();
    for action in actions {
        act(world, &action);
    }
}

/// Carry out one panel action (`vc.verb:arg`).
pub fn act(world: &mut World, action: &str) {
    {
        let Some(rest) = action.strip_prefix("vc.") else {
            return;
        };
        let (verb, arg) = rest.split_once(':').unwrap_or((rest, ""));
        if verb == "fly" {
            // Off the engine stand before flying.
            if world.resource::<Editor>().bench.is_some() {
                world.resource_mut::<Editor>().toggle_bench();
            }
            world.resource_mut::<Editor>().set_entry_view(false);
            crate::flight::toggle(world);
            return;
        }
        if verb == "pilot" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.manual = !f.manual;
            return;
        }
        if verb == "road" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.road = (f.road + 1) % crate::flight::ROADS.len();
            return;
        }
        if verb == "crash" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.crash = !f.crash;
            f.jump &= !f.crash;
            return;
        }
        if verb == "pull" {
            // The pull-up test: fast and high, stick hauled back until something gives.
            {
                let mut f = world.resource_mut::<crate::flight::Flight>();
                f.pull = true;
                f.crash = false;
                f.jump = false;
                f.air_start = 2;
                f.air_speed = 2;
            }
            if !world.resource::<crate::flight::Flight>().active() {
                crate::flight::toggle(world);
            }
            return;
        }
        if verb == "jump" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.jump = !f.jump;
            f.crash &= !f.jump;
            return;
        }
        if verb == "humid" || verb == "smoke" || verb == "arrows" {
            {
                let mut f = world.resource_mut::<crate::flight::Flight>();
                if verb == "humid" {
                    f.humidity = arg
                        .parse::<usize>()
                        .unwrap_or(0)
                        .min(crate::vapour::HUMIDITY.len() - 1);
                } else if verb == "smoke" {
                    f.smoke = !f.smoke;
                } else {
                    f.hide_arrows = !f.hide_arrows;
                }
            }
            world.resource_mut::<CreatorUi>().shown.0 = 0;
            return;
        }
        if verb == "sky" {
            let i = arg
                .parse::<usize>()
                .unwrap_or(1)
                .min(crate::weather::SKIES.len() - 1);
            crate::weather::set_sky(world, i);
            world.resource_mut::<CreatorUi>().shown.0 = 0;
            return;
        }
        if verb == "airstart" || verb == "airspeed" {
            let i: usize = arg.parse().unwrap_or(0);
            {
                let mut f = world.resource_mut::<crate::flight::Flight>();
                if verb == "airstart" {
                    f.air_start = i.min(crate::flight::AIR_STARTS.len() - 1);
                } else {
                    f.air_speed = i.min(crate::flight::AIR_SPEEDS.len() - 1);
                }
            }
            // Show the new choice.
            world.resource_mut::<CreatorUi>().shown.0 = 0;
            return;
        }
        if verb == "tunnel" {
            let design = world.resource::<Editor>().design.clone();
            let mut lab = world.resource_mut::<TunnelLab>();
            match arg {
                "run" => lab.start(&design),
                "stop" => lab.stop(),
                "smoke" => lab.smoke = !lab.smoke,
                "pressure" => lab.pressure = !lab.pressure,
                q if q.starts_with('q') => {
                    lab.quality = q[1..].parse().unwrap_or(0).min(tunnel::QUALITIES.len() - 1);
                }
                "forget" => {
                    lab.last = None;
                    lab.line.clear();
                    world.resource_mut::<Editor>().edit(|d| d.aero = None);
                }
                _ => {}
            }
            world.resource_mut::<CreatorUi>().refresh();
            return;
        }
        if matches!(verb, "sun" | "target" | "year" | "from") {
            let mut ui = world.resource_mut::<CreatorUi>();
            match verb {
                "sun" => ui.sun = arg.parse().unwrap_or(1).min(sections::SUNLIGHT.len() - 1),
                "target" => {
                    ui.mission.target = arg
                        .parse()
                        .unwrap_or(0)
                        .min(crate::mission::TARGETS.len() - 1)
                }
                "year" => ui.mission.year = arg.parse().unwrap_or(2026).clamp(2000, 2200),
                _ => ui.mission.from_orbit = arg == "orbit",
            }
            ui.refresh();
            return;
        }
        if verb == "tab" {
            let tab = arg.parse().unwrap_or(0).min(TABS.len() - 1);
            world.resource_mut::<CreatorUi>().tab = tab;
            // The entry view belongs to the Entry tab.
            if TABS[tab] != "Entry" {
                world.resource_mut::<Editor>().set_entry_view(false);
            }
            if TABS[tab] != "Orbit" {
                world.resource_mut::<Editor>().set_thermal(None);
            }
            if TABS[tab] != "Power" {
                world.resource_mut::<Editor>().set_wiring(false);
            }
            if TABS[tab] != "Structure" {
                world.resource_mut::<Editor>().set_stress(false);
                world.resource_mut::<Editor>().set_bend(false);
            }
            return;
        }
        if matches!(verb, "lmission" | "lfault") {
            use engine_vehicles::craft::life_support::{Fault, MISSIONS};
            let mut ui = world.resource_mut::<CreatorUi>();
            if verb == "lmission" {
                ui.life.mission = arg.parse().unwrap_or(1usize).min(MISSIONS.len() - 1);
            } else {
                ui.life.fault = match arg {
                    "Water" => Fault::Water,
                    "Oxygen" => Fault::Oxygen,
                    _ => Fault::None,
                };
            }
            ui.refresh();
            return;
        }
        if matches!(verb, "pbus" | "pwire" | "pview") {
            let mut ed = world.resource_mut::<Editor>();
            match verb {
                "pview" => ed.set_wiring(arg == "1"),
                "pbus" => {
                    let v: f32 = arg.parse().unwrap_or(0.0);
                    ed.edit(|d| d.power.bus_v = v);
                }
                _ => {
                    let c: u8 = arg.parse().unwrap_or(0);
                    ed.edit(|d| d.power.conductor = c);
                }
            }
            world.resource_mut::<CreatorUi>().refresh();
            return;
        }
        if matches!(verb, "sload" | "sview" | "sbuild" | "sbend") {
            match verb {
                "sload" => {
                    world.resource_mut::<CreatorUi>().structure.case = arg.parse().unwrap_or(0);
                }
                "sview" => world.resource_mut::<Editor>().set_stress(arg == "1"),
                "sbend" => world.resource_mut::<Editor>().set_bend(arg == "1"),
                _ => {
                    let id = arg.to_string();
                    world
                        .resource_mut::<Editor>()
                        .edit(|d| *d = engine_vehicles::craft::structure::built_in(d, &id));
                }
            }
            world.resource_mut::<CreatorUi>().refresh();
            return;
        }
        if verb == "fheel" {
            let mut ui = world.resource_mut::<CreatorUi>();
            ui.float.heel = arg.parse().unwrap_or(30.0f32).clamp(0.0, 180.0);
            ui.refresh();
            return;
        }
        if verb == "fbags" {
            // Inflate or stow every uprighting bag.
            let on = arg == "1";
            world.resource_mut::<Editor>().edit(|d| {
                for p in d.parts.iter_mut() {
                    if p.part == engine_vehicles::craft::PartKind::Float && p.param("kind") == 1.0 {
                        p.enabled = on;
                    }
                }
            });
            world.resource_mut::<CreatorUi>().refresh();
            return;
        }
        if matches!(verb, "ccase" | "cnet") {
            let mut ui = world.resource_mut::<CreatorUi>();
            let i: usize = arg.parse().unwrap_or(0);
            if verb == "ccase" {
                ui.comms.case = i.min(engine_vehicles::craft::comms_day::CASES.len() - 1);
            } else {
                ui.comms.network = i.min(engine_vehicles::craft::comms_day::NETWORKS.len() - 1);
            }
            ui.refresh();
            return;
        }
        if matches!(verb, "ocase" | "obeta" | "opoint" | "othermal") {
            if verb == "othermal" {
                let t = match arg {
                    "noon" => Some(true),
                    "dawn" => Some(false),
                    _ => None,
                };
                world.resource_mut::<Editor>().set_thermal(t);
            }
            let mut ui = world.resource_mut::<CreatorUi>();
            match verb {
                "ocase" => ui.orbit.set_case(arg.parse().unwrap_or(0)),
                "obeta" => ui.orbit.beta = arg.parse::<f32>().unwrap_or(0.0).clamp(0.0, 90.0),
                "opoint" => {
                    ui.orbit.pointing = match arg {
                        "Fixed" => engine_vehicles::craft::orbit_day::Pointing::Fixed,
                        "OneAxis" => engine_vehicles::craft::orbit_day::Pointing::OneAxis,
                        _ => engine_vehicles::craft::orbit_day::Pointing::Tracking,
                    }
                }
                _ => {}
            }
            ui.refresh();
            return;
        }
        if matches!(verb, "eplanet" | "earrive" | "eangle" | "elift" | "eview") {
            if verb == "eview" {
                let on = match arg {
                    "on" => true,
                    "off" => false,
                    _ => !world.resource::<Editor>().entry_view,
                };
                world.resource_mut::<Editor>().set_entry_view(on);
            }
            let mut ui = world.resource_mut::<CreatorUi>();
            match verb {
                "eplanet" => ui.entry.set_planet(arg.parse().unwrap_or(0)),
                "earrive" => ui.entry.set_arrival(arg.parse().unwrap_or(0)),
                "eangle" => ui.entry.angle = arg.parse::<f32>().unwrap_or(-2.0).clamp(-90.0, -0.1),
                "elift" => ui.entry.lifting = arg != "off",
                _ => {}
            }
            ui.refresh();
            return;
        }
        if matches!(
            verb,
            "examples" | "search" | "cat" | "fold" | "sec" | "mstep" | "tstep" | "mtype"
        ) {
            let Some(mut ui) = world.get_resource_mut::<CreatorUi>() else {
                return;
            };
            match verb {
                "examples" => ui.examples = !ui.examples,
                "mtype" => {
                    ui.typing_mark = !ui.typing_mark;
                    ui.typing = false;
                }
                "search" => match arg {
                    "focus" => ui.typing = true,
                    "clear" => {
                        ui.search.clear();
                        ui.typing = false;
                    }
                    _ => {}
                },
                "cat" => {
                    let i: u32 = arg.parse().unwrap_or(0);
                    ui.open_cats ^= 1 << i.min(31);
                }
                "fold" => {
                    if let Ok(id) = arg.parse::<u32>()
                        && !ui.folded.remove(&id)
                    {
                        ui.folded.insert(id);
                    }
                }
                "sec" => {
                    if !ui.closed.remove(arg) {
                        ui.closed.insert(arg.to_string());
                    }
                }
                "mstep" => ui.move_step = arg.parse().unwrap_or(1).min(MOVE_STEPS.len() - 1),
                _ => ui.turn_step = arg.parse().unwrap_or(1).min(TURN_STEPS.len() - 1),
            }
            ui.bump();
            return;
        }
        let (mstep, tstep) = world.get_resource::<CreatorUi>().map_or((0.25, 15.0), |u| {
            (MOVE_STEPS[u.move_step], TURN_STEPS[u.turn_step])
        });
        let shift = world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|k| k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight));
        let mut ed = world.resource_mut::<Editor>();
        let sel = ed.selected;
        match verb {
            "undo" => ed.undo(),
            "redo" => ed.redo(),
            "save" => ed.save(),
            "load" => {
                let name: String = ed
                    .design
                    .name
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() {
                            c.to_ascii_lowercase()
                        } else {
                            '_'
                        }
                    })
                    .collect();
                ed.load(&name);
            }
            "markers" => {
                ed.show_markers = !ed.show_markers;
            }
            "cutaway" => {
                let on = !ed.cutaway;
                ed.set_cutaway(on);
            }
            "preset" => {
                if let Some(d) = presets::by_name(arg) {
                    ed.replace(d);
                }
            }
            "add" => {
                if let Some(k) = PartKind::from_id(arg) {
                    ed.add_part(k);
                }
            }
            "select" => {
                if let Ok(id) = arg.parse() {
                    ed.select(id, shift);
                }
            }
            "scope" => ed.select_scope(arg),
            // The first part of a kind (scripted shots).
            "pick" => {
                // `tank/2`: the second tank.
                let (kind, nth) = arg.split_once('/').unwrap_or((arg, "1"));
                let nth: usize = nth.parse().unwrap_or(1);
                if let Some(id) = ed
                    .design
                    .parts
                    .iter()
                    .filter(|p| p.part.def().id == kind)
                    .nth(nth.saturating_sub(1))
                    .map(|p| p.id)
                {
                    ed.select(id, false);
                }
            }
            "group" => ed.select_group(arg.parse().unwrap_or(0)),
            "groupnew" => ed.group_sel(),
            "ungroup" => ed.ungroup(arg.parse().unwrap_or(usize::MAX)),
            "dup" => ed.duplicate(),
            "cut" => ed.cut_sel(),
            "paste" => ed.paste(),
            "move" => {
                let (neg, axis) = match arg.strip_prefix('-') {
                    Some(a) => (-1.0, a),
                    None => (1.0, arg),
                };
                let unit = match axis {
                    "x" => Vec3::X,
                    "y" => Vec3::Y,
                    _ => Vec3::Z,
                };
                ed.nudge(unit * neg * mstep);
            }
            "turn" => {
                if let Some((a, sgn)) = arg.split_once(':') {
                    let sgn: f32 = sgn.parse().unwrap_or(1.0);
                    ed.turn(a.parse().unwrap_or(0), sgn * tstep);
                }
            }
            "tint" => {
                if let Ok(c) = u32::from_str_radix(arg, 16) {
                    ed.edit_sel(|p| p.color = Some(c));
                }
            }
            // Markings: the draft (and the marking being edited).
            "mshape" => {
                let k: u8 = arg.parse().unwrap_or(0);
                ed.set_mark(|d| d.shape = k.min(craft::DECALS.len() as u8 - 1));
            }
            "mtext" => {
                let t: String = arg
                    .to_uppercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || " -./".contains(*c))
                    .take(24)
                    .collect();
                ed.set_mark(|d| {
                    d.shape = 0;
                    d.text = t.clone();
                });
            }
            "mcol" | "mcol2" => {
                if let Ok(c) = u32::from_str_radix(arg, 16) {
                    let second = verb == "mcol2";
                    ed.set_mark(|d| {
                        if second {
                            d.color2 = c;
                        } else {
                            d.color = c;
                        }
                    });
                }
            }
            "msize" | "mwide" | "mturn" => {
                let k: f32 = arg.parse().unwrap_or(1.0);
                match verb {
                    "msize" => ed.set_mark(|d| d.size = (d.size * k).clamp(0.05, 20.0)),
                    "mwide" => ed.set_mark(|d| d.stretch = (d.stretch * k).clamp(0.2, 8.0)),
                    _ => ed.set_mark(|d| d.turn = (d.turn + k + 180.0).rem_euclid(360.0) - 180.0),
                }
            }
            "stick" => {
                // `stick:ox,oy,oz,dx,dy,dz[,ux,uy,uz]`: a craft-frame ray (scripted shots);
                // bare: the next click on the craft sticks it.
                let v: Vec<f32> = arg.split(',').filter_map(|x| x.parse().ok()).collect();
                if v.len() >= 6 {
                    let up = if v.len() >= 9 {
                        Vec3::new(v[6], v[7], v[8])
                    } else {
                        Vec3::Y
                    };
                    ed.stick_mark(Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]), up);
                } else {
                    ed.sticking = !ed.sticking;
                }
            }
            "msel" => {
                if let Ok(i) = arg.parse() {
                    ed.pick_mark(i);
                }
            }
            "mnew" => ed.mark_sel = None,
            "mdrop" => ed.drop_mark(),
            "pattern" => {
                let size = ed.selected_part().map_or(1.0, |p| {
                    let (lo, hi) =
                        engine_vehicles::craft::geometry::Form::of(p.part, &p.all_params())
                            .bounds();
                    (hi - lo).max_element().max(0.1)
                });
                let vertical = ed.design.kind.vertical();
                ed.edit_tops(|p| {
                    let s = &mut p.symmetry;
                    match arg {
                        "around" => {
                            s.count = s.count.max(2);
                            s.ring_m = 0.0;
                            s.row = 1;
                        }
                        "ring" => {
                            if s.count < 2 {
                                s.count = 6;
                            }
                            if s.ring_m <= 0.0 {
                                s.ring_m = (size * 1.2).clamp(0.2, 8.0);
                            }
                            s.row = 1;
                        }
                        "row" => {
                            s.count = 1;
                            s.ring_m = 0.0;
                            s.row = s.row.max(3);
                            if s.row_step_m <= 0.0 {
                                s.row_step_m = (size * 1.25).clamp(0.1, 20.0);
                            }
                            if !vertical && s.row_axis == 0 {
                                s.row_axis = 2;
                            }
                        }
                        _ => {
                            let m = s.mirror;
                            *s = Symmetry {
                                mirror: m,
                                ..Symmetry::NONE
                            };
                        }
                    }
                });
                if let Some(p) = ed.selected_part() {
                    ed.symmetry = p.symmetry;
                }
            }
            "row" => {
                let n: u8 = arg.parse().unwrap_or(1);
                ed.edit_tops(|p| p.symmetry.row = n.clamp(1, 16));
            }
            "rowstep" => {
                let m: f32 = arg.parse().unwrap_or(1.0);
                ed.edit_tops(|p| p.symmetry.row_step_m = m.clamp(0.05, 50.0));
            }
            "rowaxis" => {
                let a: u8 = arg.parse().unwrap_or(0);
                ed.edit_tops(|p| p.symmetry.row_axis = a.min(2));
            }
            "center" => {
                let on = !ed.selected_part().is_some_and(|p| p.symmetry.center);
                ed.edit_tops(|p| p.symmetry.center = on);
            }
            "mounts" => ed.engine_mounts(arg.parse().unwrap_or(0)),
            "station" => ed.shape.station = arg.parse().unwrap_or(0),
            "brush" => {
                ed.shape.brush = match arg {
                    "paint" => Some(Skin::Paint),
                    "glass" => Some(Skin::Glass),
                    "open" => Some(Skin::Open),
                    _ => None,
                };
            }
            "shape" => {
                if let Some(id) = sel {
                    let mut st = ed.shape.station;
                    ed.edit(|d| {
                        let Some(p) = d.part_mut(id) else {
                            return;
                        };
                        if p.part != PartKind::Fuselage {
                            return;
                        }
                        let mut l = p.loft();
                        st = st.min(l.stations.len() - 1);
                        match arg {
                            "add" => {
                                let seg = st.min(l.stations.len() - 2);
                                st = l.insert_station(seg);
                            }
                            "remove" => {
                                if l.remove_station(st) {
                                    st = st.min(l.stations.len() - 1);
                                }
                            }
                            "round" | "square" => {
                                let s = &l.stations[st];
                                let h = s.half_size();
                                l.stations[st] = Station::ellipse(
                                    s.y,
                                    h.x,
                                    h.y,
                                    s.center(),
                                    if arg == "square" { 0.85 } else { 0.0 },
                                );
                            }
                            _ => {}
                        }
                        p.shape = Some(l);
                    });
                    ed.shape.station = st;
                }
            }
            "parent" => {
                if let Some(p) = ed.selected_part().and_then(|p| p.parent) {
                    ed.selected = Some(p);
                }
            }
            "delete" => ed.delete_sel(),
            "copy" => ed.copy_sel(),
            "enable" => {
                let on = !ed.selected_part().is_some_and(|p| p.enabled);
                ed.edit_sel(|p| p.enabled = on);
            }
            "material" => {
                let m = arg.to_string();
                ed.edit_sel(|p| p.material = m.clone());
            }
            "bench" => ed.toggle_bench(),
            // A standard engine: every engine param of the part from it.
            "std" => {
                if let Some(id) = sel {
                    let i: usize = arg.parse().unwrap_or(0);
                    ed.edit(|d| {
                        if let Some(p) = d.part_mut(id)
                            && let Some(st) = power::standards(p.part).get(i)
                        {
                            for (k, v) in power::standard_params(p.part, st.name) {
                                p.set(k, v);
                            }
                        }
                    });
                }
            }
            "choice" => {
                if let (Some(id), Some((key, v))) = (sel, arg.split_once(':')) {
                    let v: f32 = v.parse().unwrap_or(0.0);
                    ed.edit(|d| {
                        let mut plate = false;
                        if let Some(p) = d.part_mut(id) {
                            p.set(key, v);
                            plate = p.part == PartKind::EngineMount && key == "layout";
                        }
                        if plate {
                            engine_vehicles::craft::mounts::refit(d, id);
                        }
                    });
                }
            }
            "sym" | "mirror" => {
                if sel.is_some() {
                    let n: u8 = arg.parse().unwrap_or(1);
                    let on = !ed.selected_part().is_some_and(|p| p.symmetry.mirror);
                    ed.edit_tops(|p| {
                        if verb == "mirror" {
                            p.symmetry.mirror = on;
                        } else {
                            p.symmetry.count = n.max(1);
                        }
                    });
                    if let Some(p) = ed.selected_part() {
                        ed.symmetry = p.symmetry;
                    }
                } else if verb == "sym" {
                    ed.symmetry = Symmetry::radial(arg.parse().unwrap_or(1));
                }
            }
            "stage" => {
                let arg = arg.to_string();
                ed.edit_sel(|p| {
                    if !p.part.def().stages {
                        return;
                    }
                    p.stage = match arg.as_str() {
                        "none" => None,
                        "1" => Some(p.stage.unwrap_or(0) + 1),
                        _ => p.stage.map(|s| s.saturating_sub(1).max(1)),
                    };
                });
            }
            "paint" => {
                let slot: u8 = arg.parse().unwrap_or(0);
                ed.edit_sel(|p| {
                    p.paint = slot.min(3);
                    p.color = None;
                });
            }
            "color" => {
                if let Some((slot, hex)) = arg.split_once(':')
                    && let Ok(c) = u32::from_str_radix(hex, 16)
                {
                    let slot: u8 = slot.parse().unwrap_or(0);
                    ed.edit(|d| {
                        let l: &mut Livery = &mut d.livery;
                        match slot {
                            1 => l.secondary = c,
                            2 => l.accent = c,
                            3 => l.trim = c,
                            _ => l.primary = c,
                        }
                    });
                }
            }
            "stripes" => {
                let i: u8 = arg.parse().unwrap_or(0);
                ed.edit(|d| d.livery.stripes = i.min(3));
            }
            "number" => {
                let n: u16 = arg.parse().unwrap_or(0);
                ed.edit(|d| d.livery.number = n.min(999));
            }
            "kind" => {
                let k = match arg {
                    "Missile" => CraftKind::Missile,
                    "Plane" => CraftKind::Plane,
                    "Car" => CraftKind::Car,
                    "Boat" => CraftKind::Boat,
                    "Airship" => CraftKind::Airship,
                    "Spaceship" => CraftKind::Spaceship,
                    _ => CraftKind::Rocket,
                };
                ed.edit(|d| d.kind = k);
            }
            "new" => {
                if let Some((name, root)) = arg.split_once(':')
                    && let Some(k) = PartKind::from_id(root)
                {
                    let kind = match name {
                        "Plane" => CraftKind::Plane,
                        "Car" => CraftKind::Car,
                        "Boat" => CraftKind::Boat,
                        "Airship" => CraftKind::Airship,
                        "Missile" => CraftKind::Missile,
                        _ => CraftKind::Rocket,
                    };
                    let mut d =
                        engine_vehicles::craft::CraftDesign::new(&format!("New {name}"), kind);
                    d.add(engine_vehicles::craft::Part::new(k), None);
                    ed.replace(d);
                }
            }
            _ => {}
        }
        // Marking choices the design may not hold yet: the panel shows them.
        if matches!(
            verb,
            "mshape"
                | "mtext"
                | "mcol"
                | "mcol2"
                | "msize"
                | "mwide"
                | "mturn"
                | "stick"
                | "msel"
                | "mnew"
                | "mdrop"
        ) && let Some(mut ui) = world.get_resource_mut::<CreatorUi>()
        {
            ui.bump();
        }
    }
}

pub fn sync(world: &mut World) {
    // Status line.
    let status = {
        let ed = world.resource::<Editor>();
        if ed.note.is_empty() {
            "Click a part to select it · left-drag orbit · right-drag pan · scroll zoom".to_string()
        } else {
            ed.note.clone()
        }
    };
    let title = {
        let ed = world.resource::<Editor>();
        format!("{} · {} parts", ed.design.name, ed.placed.len())
    };
    {
        // Only on change: every set bumps the data version the sliders are watched by.
        let (flight, fdata) = {
            let f = world.resource::<crate::flight::Flight>();
            if f.active() {
                let air = world
                    .get_resource::<crate::vapour::AirNow>()
                    .map_or(String::new(), |a| a.line.clone());
                let data = if air.is_empty() {
                    f.data.clone()
                } else if f.data.is_empty() {
                    air
                } else {
                    format!("{} · {air}", f.data)
                };
                (f.readout.clone(), data)
            } else {
                (String::new(), String::new())
            }
        };
        let pilot = if world.resource::<crate::flight::Flight>().manual {
            "Pilot: you"
        } else {
            "Pilot: test"
        }
        .to_string();
        let tunnel_line = world.resource::<TunnelLab>().line.clone();
        let (road, crash, jump, car) = {
            let f = world.resource::<crate::flight::Flight>();
            (
                format!(
                    "Road: {}",
                    crate::flight::ROADS[f.road.min(crate::flight::ROADS.len() - 1)].0
                ),
                if f.crash {
                    format!("Crash test {:.0} km/h: on", crate::flight::CRASH_KMH)
                } else {
                    "Crash test: off".to_string()
                },
                if f.jump {
                    format!("Jump test {:.0} km/h: on", crate::flight::JUMP_KMH)
                } else {
                    "Jump test: off".to_string()
                },
                if f.active() {
                    f.car.clone()
                } else {
                    f.report.clone()
                },
            )
        };
        let seen = world.resource::<CreatorUi>().data_version;
        let mut data = world.resource_mut::<UiData>();
        let before = data.version;
        for (k, v) in [
            ("vc_status", status),
            ("vc_title", title),
            ("vc_flight", flight),
            ("vc_fdata", fdata),
            ("vc_pilot", pilot),
            ("vc_tunnel", tunnel_line),
            ("vc_road", road),
            ("vc_crash", crash),
            ("vc_jump", jump),
            ("vc_car", car.join("\n")),
        ] {
            if data.get(k).and_then(|x| x.as_str()) != Some(v.as_str()) {
                data.set(k, v);
            }
        }
        // These lines are ours, not a slider moving: don't read them back as edits.
        let after = data.version;
        if seen == before {
            world.resource_mut::<CreatorUi>().data_version = after;
        }
    }
    let key: Shown = {
        let ed = world.resource::<Editor>();
        let ui = world.resource::<CreatorUi>();
        (
            ed.version,
            ed.selected,
            ui.tab,
            ed.shape.station,
            ed.shape.brush,
            ui.rev,
            ed.selection_key(),
        )
    };
    let shown = world.resource::<CreatorUi>().shown;
    let data_version = world.resource::<UiData>().version;
    if shown != key {
        // Rebuild the panels and write the selection's values for the sliders.
        let (vals, attach, sym) = part_values(world.resource::<Editor>());
        let shape = shape_values(world.resource::<Editor>());
        {
            let mut data = world.resource_mut::<UiData>();
            data.set("vc_part", vals);
            data.set("vc_attach", attach);
            data.set("vc_shape", shape);
            data.set("vc_sym", sym);
        }
        let (left, right, tabs, tab) = {
            let ui = world.resource::<CreatorUi>();
            (ui.left, ui.right, ui.tabs, ui.tab)
        };
        if let Some(t) = tabs
            && let Err(e) = el::replace_children(world, t, &tab_chips(tab))
        {
            tracing::warn!("creator panel: {e}");
        }
        let fl = {
            let f = world.resource::<crate::flight::Flight>();
            (f.air_start, f.air_speed, f.humidity, f.smoke, f.hide_arrows)
        };
        let fl = (
            fl.0,
            fl.1,
            fl.2,
            fl.3,
            fl.4,
            world
                .get_resource::<crate::weather::SkyNow>()
                .map_or(1, |s| s.0),
        );
        world.resource_mut::<CreatorUi>().mission.plan();
        let lc = left_content(
            world.resource::<CreatorUi>(),
            world.resource::<Editor>(),
            fl,
            world.resource::<TunnelLab>(),
        );
        let rc = right_content(world.resource::<Editor>());
        if let Some(l) = left
            && let Err(e) = el::replace_children(world, l, &lc)
        {
            tracing::warn!("creator panel: {e}");
        }
        if let Some(r) = right
            && let Err(e) = el::replace_children(world, r, &rc)
        {
            tracing::warn!("creator panel: {e}");
        }
        let v = world.resource::<UiData>().version;
        let mut ui = world.resource_mut::<CreatorUi>();
        ui.shown = key;
        ui.data_version = v;
        return;
    }
    if data_version == world.resource::<CreatorUi>().data_version {
        return;
    }
    world.resource_mut::<CreatorUi>().data_version = data_version;
    // A slider moved: carry it into the design.
    let (vals, attach, shape, sym) = {
        let data = world.resource::<UiData>();
        (
            data.get("vc_part").cloned(),
            data.get("vc_attach").cloned(),
            data.get("vc_shape").cloned(),
            data.get("vc_sym").cloned(),
        )
    };
    let mut ed = world.resource_mut::<Editor>();
    let Some(id) = ed.selected else {
        return;
    };
    let station = ed.shape.station;
    let get = |v: &Option<Value>, k: &str| -> Option<f32> {
        v.as_ref()?.get(k)?.as_f64().map(|f| f as f32)
    };
    ed.edit(|d| {
        let Some(p) = d.part_mut(id) else {
            return;
        };
        for spec in p.part.def().params {
            if spec.is_choice() {
                continue;
            }
            if let Some(v) = get(&vals, spec.key)
                && (v - p.param(spec.key)).abs() > 1e-6
            {
                p.set(spec.key, v);
            }
        }
        let a = &mut p.attach;
        let set = |slot: &mut f32, k: &str| {
            if let Some(v) = get(&attach, k) {
                *slot = v;
            }
        };
        set(&mut a.along, "along");
        set(&mut a.around_deg, "around_deg");
        set(&mut a.out_m, "out_m");
        set(&mut a.offset.x, "ox");
        set(&mut a.offset.y, "oy");
        set(&mut a.offset.z, "oz");
        set(&mut a.rotation_deg.x, "rx");
        set(&mut a.rotation_deg.y, "ry");
        set(&mut a.rotation_deg.z, "rz");
        if let Some(v) = get(&sym, "ring_m")
            && p.symmetry.ring_m > 0.0
        {
            p.symmetry.ring_m = v.max(0.05);
        }
        if let Some(v) = get(&sym, "row_step_m")
            && p.symmetry.row > 1
        {
            p.symmetry.row_step_m = v;
        }
        // The selected section's sliders.
        if p.part == PartKind::Fuselage {
            let mut l = p.loft();
            let i = station.min(l.stations.len() - 1);
            let s = &l.stations[i];
            let (h, c, y) = (s.half_size(), s.center(), s.y);
            let mut changed = false;
            if let Some(w) = get(&shape, "width")
                && (w - h.x * 2.0).abs() > 1e-4
            {
                l.scale_station(i, w / (h.x * 2.0).max(1e-3), 1.0);
                changed = true;
            }
            if let Some(v) = get(&shape, "height")
                && (v - h.y * 2.0).abs() > 1e-4
            {
                l.scale_station(i, 1.0, v / (h.y * 2.0).max(1e-3));
                changed = true;
            }
            let dc = get(&shape, "center").map_or(0.0, |v| v - c);
            let dy = get(&shape, "y").map_or(0.0, |v| v - y);
            if dc.abs() > 1e-4 || dy.abs() > 1e-4 {
                l.move_station(i, dy, dc);
                changed = true;
            }
            if changed {
                p.shape = Some(l);
            }
        }
    });
    // The panel stays as it is (its sliders already show the values).
    let key = (
        ed.version,
        ed.selected,
        ed.shape.station,
        ed.shape.brush,
        ed.selection_key(),
    );
    let mut ui = world.resource_mut::<CreatorUi>();
    ui.shown = (key.0, key.1, ui.tab, key.2, key.3, ui.rev, key.4);
}

/// Keys: typing into the part search while it has focus; otherwise Ctrl+C / X / V / D / Z / Y
/// / G / A, Delete and Escape for the selection, and Ctrl+F (or /) to search.
pub fn keys(world: &mut World) {
    if world.resource::<crate::flight::Flight>().active() {
        return;
    }
    let Some(k) = world.get_resource::<ButtonInput<KeyCode>>() else {
        return;
    };
    let pressed: Vec<KeyCode> = k.get_just_pressed().copied().collect();
    if pressed.is_empty() {
        return;
    }
    let ctrl = k.pressed(KeyCode::ControlLeft) || k.pressed(KeyCode::ControlRight);
    if world
        .get_resource::<CreatorUi>()
        .is_some_and(|u| u.typing_mark)
    {
        let mut text = world.resource::<Editor>().mark.text.clone();
        let mut done = false;
        for key in pressed {
            match key {
                KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => done = true,
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Space => text.push(' '),
                KeyCode::Minus => text.push('-'),
                KeyCode::Period => text.push('.'),
                KeyCode::Slash => text.push('/'),
                other => {
                    if let Some(c) = key_char(other)
                        && text.chars().count() < 24
                    {
                        text.push(c.to_ascii_uppercase());
                    }
                }
            }
        }
        let mut ed = world.resource_mut::<Editor>();
        if ed.mark.text != text {
            ed.set_mark(|d| {
                d.shape = 0;
                d.text = text.clone();
            });
        }
        let mut ui = world.resource_mut::<CreatorUi>();
        if done {
            ui.typing_mark = false;
        }
        ui.bump();
        return;
    }
    let typing = world.get_resource::<CreatorUi>().is_some_and(|u| u.typing);
    if typing {
        let mut ui = world.resource_mut::<CreatorUi>();
        for key in pressed {
            let c = match key {
                KeyCode::Escape => {
                    ui.search.clear();
                    ui.typing = false;
                    None
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    ui.typing = false;
                    None
                }
                KeyCode::Backspace => {
                    ui.search.pop();
                    None
                }
                KeyCode::Space => Some(' '),
                KeyCode::Minus => Some('-'),
                other => key_char(other),
            };
            if let Some(c) = c
                && ui.search.chars().count() < 40
            {
                ui.search.push(c);
            }
        }
        ui.bump();
        return;
    }
    for key in pressed {
        let action = match (ctrl, key) {
            (true, KeyCode::C) => "vc.copy",
            (true, KeyCode::X) => "vc.cut",
            (true, KeyCode::V) => "vc.paste",
            (true, KeyCode::D) => "vc.dup",
            (true, KeyCode::Z) => "vc.undo",
            (true, KeyCode::Y) => "vc.redo",
            (true, KeyCode::G) => "vc.groupnew",
            (true, KeyCode::A) => "vc.scope:craft",
            (true, KeyCode::S) => "vc.save",
            (true, KeyCode::F) | (false, KeyCode::Slash) => {
                let mut ui = world.resource_mut::<CreatorUi>();
                ui.tab = 0;
                ui.typing = true;
                ui.bump();
                continue;
            }
            (false, KeyCode::Delete) => "vc.delete",
            (false, KeyCode::Escape) => "vc.scope:part",
            _ => continue,
        };
        act(world, action);
    }
}

/// The letter or digit a key types.
fn key_char(k: KeyCode) -> Option<char> {
    use KeyCode::*;
    const LETTERS: [KeyCode; 26] = [
        A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    ];
    const DIGITS: [KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    if let Some(i) = LETTERS.iter().position(|l| *l == k) {
        return Some((b'a' + i as u8) as char);
    }
    DIGITS
        .iter()
        .position(|d| *d == k)
        .map(|i| (b'0' + i as u8) as char)
}
