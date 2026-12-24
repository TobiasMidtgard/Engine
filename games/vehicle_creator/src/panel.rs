//! What the editor's screens do: every button's action ([`act`]), the keys, and keeping the
//! screens ([`crate::dock`]) up to date with the design.
//!
//! Sliders write into `UiData` under `vc_part` (the selected part's parameters) and
//! `vc_attach` (where it sits); [`sync`] carries edits into the design as undoable changes.

use std::collections::HashMap;

use bevy_ecs::message::MessageCursor;
use engine::prelude::*;
use engine_ui::input::read_events;
use engine_ui::style::{Align, Display, Val};
use engine_ui::widgets::{self, Slider};
use engine_ui::{Color, El, Screen, UiData, UiEvent, el, screens};
use engine_vehicles::craft::catalog::{Category, PartKind};
use engine_vehicles::craft::loft::{Skin, Station};
use engine_vehicles::craft::{self, CraftKind, Livery, Params, Symmetry, engine as power, presets};
use serde_json::{Map, Value};

use crate::cam::{BuildCam, View};
use crate::dock::{self, Pop, Space};
use crate::editor::Editor;
use crate::hold;
use crate::mark;
use crate::sections::{self, MissionUi};
use crate::tools::{self, MOVE_STEPS, Snap, TURN_STEPS, Tool, Tools};
use crate::tunnel::{self, TunnelLab};

pub(crate) const TABS: [&str; 13] = [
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
pub(crate) const RACE_NUMBERS: [u16; 9] = [0, 3, 7, 11, 23, 42, 55, 88, 99];

/// Livery swatches (sRGB hex).
/// Ready-made liveries: name, then primary, secondary, accent and trim.
pub(crate) const SCHEMES: [(&str, [u32; 4]); 10] = [
    ("Nordlys", [0xe9e7e2, 0x1d6f7c, 0xe0a21b, 0x9aa0a6]),
    ("Deep sea", [0x14324a, 0x1f8f9c, 0xf1ede2, 0x8b97a1]),
    ("Rescue", [0xd9471e, 0xf5f1e8, 0x22252b, 0xa4a9ae]),
    ("Night mail", [0x20242c, 0x3c424d, 0xe0a21b, 0x9aa0a6]),
    ("Glacier", [0xf5f7f8, 0xb9d4de, 0x2f6db5, 0x9aa0a6]),
    ("Forest", [0x2c4a36, 0xe7e0c9, 0xd0862a, 0x7d8378]),
    ("Racing red", [0xb3201d, 0xf3f0ea, 0x1b1d22, 0xb5babf]),
    ("Desert", [0xc9ab78, 0x6e5a3c, 0x2f3a35, 0x8f8a7e]),
    ("Violet", [0x5b3f8f, 0xece8f4, 0xf0b63a, 0x9aa0a6]),
    ("Bare metal", [0xb4babf, 0x4b5158, 0xc8452c, 0x868c92]),
];

pub(crate) const SWATCHES: [u32; 16] = [
    0xe9e7e2, 0xf4f1ea, 0x22252b, 0x3a3f47, 0x9aa0a6, 0xc8452c, 0xb3261e, 0xe0a21b, 0x2f6fb3,
    0x1d3f6e, 0x2f7d4f, 0x14532d, 0x6b4fa0, 0x0f7c8a, 0xd86a2a, 0x111214,
];

/// The screens' state: which tab and menu is open, what is typed, the studies' choices.
#[derive(Resource, Debug)]
pub struct CreatorUi {
    pub(crate) tab: usize,
    /// The nodes the content goes in ([`dock::SLOTS`]) and what each was built from.
    slots: HashMap<&'static str, Entity>,
    built: HashMap<&'static str, u64>,
    root: Option<Entity>,
    flying: Option<Entity>,
    left_panel: Option<Entity>,
    /// The nodes beside it ([`dock::BESIDE`]).
    beside: Vec<Entity>,
    /// The screens are hidden: a craft flies.
    hidden: bool,
    /// The side panels are put away (H), to see the craft alone.
    bare: bool,
    /// The panels put away with it ([`dock::SIDES`]).
    sides: Vec<Entity>,
    /// The livery colour the palette sets (0 primary to 3 trim).
    pub(crate) paint_slot: usize,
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
    /// The shelf's search text, and whether keys type into it.
    pub search: String,
    pub typing: bool,
    /// Keys type the words of the marking (the Markings section).
    pub typing_mark: bool,
    /// The craft's name while it is typed.
    pub(crate) typing_name: Option<String>,
    /// The part category on the shelf (index into [`Category::ALL`]).
    pub(crate) cat: usize,
    /// The left panel shows the craft's tree, not the shelf.
    pub(crate) tree: bool,
    /// The menu open over the screens.
    pub(crate) pop: Pop,
    /// The saved designs, read when the crafts menu opens.
    pub(crate) saved: Vec<(String, craft::CraftDesign)>,
    /// Branches of the craft's part tree folded shut.
    pub(crate) folded: std::collections::BTreeSet<u32>,
    /// Inspector sections folded shut.
    pub(crate) closed: std::collections::BTreeSet<String>,
    /// Bumped by changes only the screens show.
    rev: u64,
}

impl CreatorUi {
    /// Rebuild the screens on the next frame.
    pub fn refresh(&mut self) {
        self.rev += 1;
    }

    /// Show a change only the screens hold.
    pub fn bump(&mut self) {
        self.rev += 1;
    }
}

pub fn setup(world: &mut World) {
    let tab = arg("--tab")
        .and_then(|t| TABS.iter().position(|n| n.eq_ignore_ascii_case(&t)))
        .unwrap_or(0);
    let flag = |name: &str| std::env::args().any(|a| a == name);
    let mut ui = CreatorUi {
        tab,
        slots: HashMap::new(),
        built: HashMap::new(),
        root: None,
        flying: None,
        left_panel: None,
        beside: Vec::new(),
        hidden: false,
        bare: false,
        sides: Vec::new(),
        paint_slot: 0,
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
        typing_name: None,
        // The shelf opens on the engines unless `--open` names another category.
        cat: arg("--open")
            .and_then(|n| {
                let n = n.split(',').next().unwrap_or("").trim().to_lowercase();
                Category::ALL
                    .iter()
                    .position(|c| c.name().to_lowercase().starts_with(&n))
            })
            .unwrap_or(3),
        tree: flag("--tree"),
        pop: Pop::None,
        saved: Vec::new(),
        folded: Default::default(),
        closed: arg("--closed")
            .map(|l| l.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_else(|| {
                // The long lists start folded: the part's settings come first.
                [
                    "Info",
                    "Material",
                    "Colour",
                    "Markings",
                    "Position",
                    "Parts on it",
                ]
                .map(String::from)
                .into()
            }),
        rev: 0,
    };
    if flag("--examples") {
        ui.pop = Pop::Open;
    }
    let root = El::new().class("screen").child(dock::screen());
    match screens::spawn_screen(
        world,
        Screen {
            key: "vehicle_creator".into(),
            modal: false,
            closable: false,
            layer: 5,
            ..Default::default()
        },
        &root,
    ) {
        Ok(sp) => {
            ui.root = sp.get("vc_root");
            ui.flying = sp.get("vc_flying");
            ui.left_panel = sp.get("vc_left_panel");
            ui.beside = dock::BESIDE.iter().filter_map(|id| sp.get(id)).collect();
            ui.sides = dock::SIDES.iter().filter_map(|id| sp.get(id)).collect();
            for id in dock::SLOTS {
                if let Some(e) = sp.get(id) {
                    ui.slots.insert(id, e);
                }
            }
        }
        Err(e) => tracing::warn!("creator screens: {e}"),
    }
    kept_pictures(world);
    world.insert_resource(ui);
    if let Some(mut t) = world.get_resource_mut::<crate::thumbs::Thumbs>() {
        t.parts();
        t.crafts(
            presets::all()
                .into_iter()
                .map(|(n, d)| (n.to_string(), d))
                .collect(),
            false,
        );
    }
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
    flow(buttons.iter().map(|(label, action)| {
        El::button(*label, *action)
            .class("ghost")
            .with_style(|s| s.shrink(0.0))
    }))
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
    // The unit stands by the value, so the name keeps the row's width to itself.
    let (label, unit) = if unit.starts_with("of ") {
        (format!("{label}, {unit}"), "")
    } else {
        (label.to_string(), unit)
    };
    let slider = El::new()
        .class("slider")
        .focusable(true)
        .paint("slider")
        .attach("Adjustable", &engine_ui::input::Adjustable)
        .with_style(|s| s.width(100.0).grow(1.0).height(26.0))
        .attach(
            "Slider",
            &Slider {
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
                suffix: match unit {
                    "" => String::new(),
                    "deg" => "°".into(),
                    u => format!(" {u}"),
                },
                ..Default::default()
            },
        );
    El::new()
        .class("setting_row")
        .with_style(|s| s.min_height(40.0).padding([4.0, 12.0]).gap(8.0))
        .child(
            El::text(label)
                .class("caption")
                .with_style(|s| s.width(118.0).shrink(0.0)),
        )
        .child(slider)
}

/// The study a tab of the Analyse workspace shows.
fn study(ui: &CreatorUi, ed: &Editor, lab: &TunnelLab) -> Vec<El> {
    match TABS[ui.tab] {
        "Tunnel" => tunnel_section(ed, lab),
        "Systems" => sections::systems_section(ed, ui.sun),
        "Mission" => sections::mission_section(ed, &ui.mission),
        "Entry" => crate::entry::section(ed, &ui.entry),
        "Orbit" => crate::orbit::section(ed, &ui.orbit),
        "Comms" => crate::comms::section(ed, &ui.comms),
        "Life" => crate::life::section(ed, &ui.life),
        "Float" => crate::float::section(ed, &ui.float),
        "Power" => crate::power::section(ed),
        _ => crate::structure::section(ed, &ui.structure),
    }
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
            // A part dragged off the shelf goes into the hand; the view shows it there.
            UiEvent::DragStarted { payload } => payload
                .strip_prefix("vc.part:")
                .map(|k| format!("vc.drag:{k}"))
                .or_else(|| {
                    Some(format!(
                        "vc.piecedrag:{}",
                        payload.strip_prefix("vc.piece:")?
                    ))
                }),
            // A picture dropped on a stage.
            UiEvent::Dropped { payload, slot, .. } => {
                Some(format!("{slot}:{}", payload.strip_prefix("vc.fires:")?))
            }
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
        if act_screen(world, verb, arg) {
            return;
        }
        if verb == "pilot" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.manual = match arg {
                "you" => true,
                "test" => false,
                _ => !f.manual,
            };
            return;
        }
        if verb == "road" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.road = arg
                .parse()
                .unwrap_or(f.road + 1)
                .rem_euclid(crate::flight::ROADS.len());
            return;
        }
        if verb == "lap" {
            let mut f = world.resource_mut::<crate::flight::Flight>();
            f.crash = false;
            f.jump = false;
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
            world.resource_mut::<CreatorUi>().refresh();
            return;
        }
        if verb == "sky" {
            let i = arg
                .parse::<usize>()
                .unwrap_or(1)
                .min(crate::weather::SKIES.len() - 1);
            crate::weather::set_sky(world, i);
            world.resource_mut::<CreatorUi>().refresh();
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
            world.resource_mut::<CreatorUi>().refresh();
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
        if matches!(verb, "search" | "cat" | "fold" | "sec" | "mtype") {
            let Some(mut ui) = world.get_resource_mut::<CreatorUi>() else {
                return;
            };
            match verb {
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
                    // One past the last is the shelf of kept pieces.
                    ui.cat = arg.parse().unwrap_or(0).min(Category::ALL.len());
                    ui.search.clear();
                    ui.typing = false;
                }
                "fold" => {
                    if let Ok(id) = arg.parse::<u32>()
                        && !ui.folded.remove(&id)
                    {
                        ui.folded.insert(id);
                    }
                }
                _ => {
                    if !ui.closed.remove(arg) {
                        ui.closed.insert(arg.to_string());
                    }
                }
            }
            ui.bump();
            return;
        }
        // Shift or Ctrl: one more, not another.
        let more = world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|k| {
                [
                    KeyCode::ShiftLeft,
                    KeyCode::ShiftRight,
                    KeyCode::ControlLeft,
                    KeyCode::ControlRight,
                ]
                .into_iter()
                .any(|c| k.pressed(c))
            });
        let (mstep, tstep) = world
            .get_resource::<Tools>()
            .map_or((0.1, 15.0), |t| (t.move_m(), t.turn_deg()));
        // Shaping by button brings its tool out.
        if matches!(verb, "station" | "brush")
            && let Some(mut t) = world.get_resource_mut::<Tools>()
        {
            t.tool = Tool::Shape;
        }
        let holding = world
            .get_resource::<Tools>()
            .is_some_and(|t| t.held.is_some());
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
                    ed.note.clear();
                }
                fresh_craft(world);
                return;
            }
            "add" => {
                if let Some(k) = PartKind::from_id(arg) {
                    ed.add_part(k);
                }
            }
            "select" => {
                if let Ok(id) = arg.parse() {
                    ed.select(id, more);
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
            // The clipboard, in hand.
            "pastehand" => {
                let parts = ed.clipboard.clone();
                world.resource_scope(|world, mut ed: Mut<Editor>| {
                    let mut tools = world.resource_mut::<Tools>();
                    hold::take_parts(&mut ed, &mut tools, parts, false);
                });
                return;
            }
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
                }
            }
            "msel" => {
                if let (Ok(i), Some(id)) = (arg.parse(), ed.selected) {
                    ed.pick_mark(id, i);
                }
            }
            // Paint parts by clicking them, in the livery colour picked.
            "roller" => {
                ed.mark_sel = None;
                ed.brush = match arg.parse() {
                    Ok(slot) if ed.brush != Some(slot) => Some(slot),
                    _ => None,
                };
                ed.note = if ed.brush.is_some() {
                    "Click parts to paint them, Shift with all that is on them. Esc puts the brush away.".into()
                } else {
                    String::new()
                };
            }
            "scheme" => {
                if let Some(s) = arg.parse().ok().and_then(|i: usize| SCHEMES.get(i)) {
                    ed.edit(|d| {
                        let l = &mut d.livery;
                        [l.primary, l.secondary, l.accent, l.trim] = s.1;
                    });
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
                if sel.is_some() && !holding {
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
                    ed.symmetry.count = arg.parse::<u8>().unwrap_or(1).max(1);
                } else {
                    ed.symmetry.mirror = !ed.symmetry.mirror;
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
                        "Spaceship" => CraftKind::Spaceship,
                        _ => CraftKind::Rocket,
                    };
                    let mut d =
                        engine_vehicles::craft::CraftDesign::new(&format!("New {name}"), kind);
                    d.add(first_part(kind, k), None);
                    ed.replace(d);
                    // The shelf opens at what comes next, and a line says what that is.
                    let (shelf, next) = match kind {
                        CraftKind::Rocket => (
                            Category::Propellant,
                            "Put a propellant tank under the capsule, then an engine under the tank.",
                        ),
                        CraftKind::Plane => (
                            Category::Aero,
                            "Put wings and a tail on the body, a propeller on its nose and gear under it.",
                        ),
                        CraftKind::Car => (
                            Category::Ground,
                            "Put wheels in the arches and a powertrain under the bonnet.",
                        ),
                        CraftKind::Boat => (
                            Category::Water,
                            "Put a ship propeller and a rudder at the stern.",
                        ),
                        CraftKind::Airship => (
                            Category::Air,
                            "Hang a gondola below, fins at the tail and propellers at its sides.",
                        ),
                        CraftKind::Missile => (
                            Category::Propellant,
                            "Stack a warhead and a solid booster behind the seeker, then add fins.",
                        ),
                        CraftKind::Spaceship => (
                            Category::Structure,
                            "Build out from the truss: modules, solar arrays, radiators, ports.",
                        ),
                    };
                    ed.note = next.into();
                    if let Some(mut ui) = world.get_resource_mut::<CreatorUi>() {
                        ui.cat = Category::ALL.iter().position(|c| *c == shelf).unwrap_or(0);
                        ui.tree = false;
                        ui.search.clear();
                    }
                    fresh_craft(world);
                    return;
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
                | "roller"
        ) && let Some(mut ui) = world.get_resource_mut::<CreatorUi>()
        {
            ui.bump();
        }
    }
}

/// Lets go of the part in hand (back where it was) and keeps the drag under way, before the
/// screen changes.
fn free_hands(world: &mut World) {
    world.resource_scope(|world, mut ed: Mut<Editor>| {
        if let Some(mut t) = world.get_resource_mut::<Tools>() {
            if t.held.is_some() {
                hold::put_back(&mut ed, &mut t);
                ed.note.clear();
            }
            mark::put_back(&mut ed, &mut t);
            tools::keep(&mut t);
        }
        ed.brush = None;
        ed.note.clear();
    });
}

/// The buttons of the screens themselves: workspaces, menus, tools, views, parts in hand and
/// stages. True when it was one of them.
fn act_screen(world: &mut World, verb: &str, arg: &str) -> bool {
    match verb {
        "launch" => {
            close_pop(world);
            {
                let mut ed = world.resource_mut::<Editor>();
                if ed.bench.is_some() {
                    ed.toggle_bench();
                }
                ed.set_entry_view(false);
            }
            free_hands(world);
            if !world.resource::<crate::flight::Flight>().active() {
                let mut f = world.resource_mut::<crate::flight::Flight>();
                f.pull = false;
                f.report.clear();
                crate::flight::start(world);
            }
        }
        "report" => {
            world.resource_mut::<crate::flight::Flight>().report.clear();
        }
        "space" => {
            free_hands(world);
            let tab = {
                let ui = world.resource::<CreatorUi>();
                match arg {
                    "paint" => 2,
                    "analyse" if dock::space(ui.tab) == Space::Analyse => ui.tab,
                    "analyse" => {
                        // The study the craft most likely needs.
                        let first = match world.resource::<Editor>().design.kind {
                            CraftKind::Boat => "Float",
                            CraftKind::Spaceship => "Systems",
                            CraftKind::Airship => "Power",
                            _ => "Structure",
                        };
                        TABS.iter().position(|t| *t == first).unwrap_or(3)
                    }
                    _ => 0,
                }
            };
            act(world, &format!("vc.tab:{tab}"));
        }
        "shelf" => {
            let mut ui = world.resource_mut::<CreatorUi>();
            ui.tree = arg == "tree";
            ui.typing = false;
            ui.bump();
        }
        "pop" | "examples" => {
            let want = match arg {
                "open" => Pop::Open,
                "new" => Pop::New,
                "launch" => Pop::Launch,
                "keys" => Pop::Keys,
                _ if verb == "examples" => Pop::Open,
                _ => Pop::None,
            };
            let now = world.resource::<CreatorUi>().pop;
            let want = if now == want { Pop::None } else { want };
            if matches!(want, Pop::Open | Pop::New) {
                free_hands(world);
            }
            if want == Pop::Open {
                let saved = dock::saved();
                let named = saved
                    .iter()
                    .map(|(n, d)| (format!("my.{n}"), d.clone()))
                    .collect();
                crate::thumbs::saved(world, named);
                world.resource_mut::<CreatorUi>().saved = saved;
            }
            world.resource_mut::<CreatorUi>().pop = want;
        }
        "loadfile" => {
            world.resource_mut::<Editor>().load(arg);
            fresh_craft(world);
        }
        "name" => {
            let name = world.resource::<Editor>().design.name.clone();
            let mut ui = world.resource_mut::<CreatorUi>();
            ui.typing_name = Some(name);
            ui.typing = false;
            ui.typing_mark = false;
        }
        "tool" => {
            if let Some(t) = Tool::from_id(arg) {
                let mut tools = world.resource_mut::<Tools>();
                tools.tool = t;
                let hint = Tool::ALL.iter().find(|x| x.0 == t).map_or("", |x| x.3);
                let mut ed = world.resource_mut::<Editor>();
                let first = ed.selected_part().is_some_and(|p| p.parent.is_none());
                ed.note = if first && matches!(t, Tool::Move | Tool::Turn) {
                    "The first part holds all the others, so it stays put. Pick another part."
                        .into()
                } else {
                    hint.to_string()
                };
            }
        }
        "bare" => {
            let (bare, sides) = {
                let mut ui = world.resource_mut::<CreatorUi>();
                ui.bare = !ui.bare;
                (ui.bare, ui.sides.clone())
            };
            for e in sides {
                if let Some(mut n) = world.get_mut::<engine_ui::Node>(e) {
                    n.style.display = Some(if bare { Display::None } else { Display::Flex });
                }
            }
        }
        // The Paint workspace, on marking `arg` of the selected part.
        "mopen" => {
            if !world.resource::<Editor>().painting {
                act(world, "vc.space:paint");
            }
            let mut ed = world.resource_mut::<Editor>();
            if let (Ok(i), Some(id)) = (arg.parse(), ed.selected) {
                ed.pick_mark(id, i);
            }
            world.resource_mut::<CreatorUi>().bump();
        }
        // A marking in hand: a shape off the shelf, or (bare) another like the last.
        "mtake" => {
            world.resource_scope(|world, mut ed: Mut<Editor>| {
                let mut t = world.resource_mut::<Tools>();
                hold::put_back(&mut ed, &mut t);
                mark::take(&mut ed, &mut t, arg.parse().ok());
            });
            world.resource_mut::<CreatorUi>().bump();
        }
        "slot" => {
            let mut ui = world.resource_mut::<CreatorUi>();
            ui.paint_slot = arg.parse().unwrap_or(0);
            ui.bump();
        }
        "local" => {
            let mut t = world.resource_mut::<Tools>();
            t.local = !t.local;
        }
        "snapping" => {
            let mut t = world.resource_mut::<Tools>();
            t.snapping = !t.snapping;
        }
        "attach" => {
            let mut t = world.resource_mut::<Tools>();
            t.snap = match t.snap {
                Snap::Auto => Snap::Nodes,
                Snap::Nodes => Snap::Skin,
                Snap::Skin => Snap::Auto,
            };
        }
        "mstep" | "tstep" => {
            let mut t = world.resource_mut::<Tools>();
            let (now, n) = if verb == "mstep" {
                (t.move_step, MOVE_STEPS.len())
            } else {
                (t.turn_step, TURN_STEPS.len())
            };
            let to = match arg {
                "+" => now + 1,
                "-" => now.saturating_sub(1),
                _ => arg.parse().unwrap_or(now),
            }
            .min(n - 1);
            if verb == "mstep" {
                t.move_step = to;
            } else {
                t.turn_step = to;
            }
            t.snapping = true;
        }
        "symstep" => {
            const COUNTS: [u8; 9] = [1, 2, 3, 4, 5, 6, 8, 10, 12];
            // `x`: the key's round of the usual ones.
            const ROUND: [u8; 6] = [1, 2, 3, 4, 6, 8];
            let now = dock::symmetry_now(world.resource::<Editor>(), world.resource::<Tools>())
                .count
                .max(1);
            let to = match arg {
                "+" => COUNTS.into_iter().find(|c| *c > now).unwrap_or(12),
                "-" => COUNTS.into_iter().rev().find(|c| *c < now).unwrap_or(1),
                _ => ROUND.into_iter().find(|c| *c > now).unwrap_or(1),
            };
            act(world, &format!("vc.sym:{to}"));
        }
        "frame" | "view" => {
            let aspect = world
                .get_resource::<engine::core::window::Window>()
                .map_or(16.0 / 9.0, |w| {
                    w.width.max(1) as f32 / w.height.max(1) as f32
                });
            // A marking picked out: straight in front of it.
            let seen = world
                .get_resource::<crate::overlay::Seen>()
                .and_then(|s| s.0);
            let mark = {
                let ed = world.resource::<Editor>();
                seen.filter(|_| ed.painting && verb == "frame" && arg != "craft")
                    .and_then(|l| mark::chosen(ed, &l))
                    .map(|(p, d)| (mark::frame(p, d), ed.lift))
            };
            if let Some((f, lift)) = mark {
                if let Some(mut cam) = world.get_resource_mut::<BuildCam>() {
                    let size = (f.half.y * 2.0).max(f.half.x * 2.0 / aspect / 0.56);
                    cam.face(f.at + Vec3::Y * lift, f.n, size * 1.5);
                }
                return true;
            }
            let (lo, hi) = {
                let ed = world.resource::<Editor>();
                let sel = ed.selection();
                let of: Vec<_> = ed
                    .placed
                    .iter()
                    .filter(|p| sel.contains(&p.source))
                    .cloned()
                    .collect();
                if verb == "view" || arg == "craft" || of.is_empty() {
                    ed.world_bounds()
                } else {
                    let (lo, hi) = craft::resolve::bounds(&of);
                    let up = Vec3::Y * ed.lift;
                    (lo + up, hi + up)
                }
            };
            if let Some(mut cam) = world.get_resource_mut::<BuildCam>() {
                if verb == "view"
                    && let Some(v) = View::ALL
                        .iter()
                        .find(|v| v.1.eq_ignore_ascii_case(arg))
                        .map(|v| v.0)
                {
                    cam.look(v);
                }
                cam.frame(lo, hi, aspect);
            }
        }
        // A part off the shelf: by a click, or dragged.
        "hold" | "drag" => {
            let Some(k) = PartKind::from_id(arg) else {
                return true;
            };
            if verb == "drag" {
                drop_ghost(world);
            }
            world.resource_scope(|world, mut ed: Mut<Editor>| {
                let mut t = world.resource_mut::<Tools>();
                hold::take(&mut ed, &mut t, k, verb == "drag");
                ed.note = format!(
                    "{} in hand · W S A D Q E turn it · F flips it · X copies, M mirror · Esc lets go",
                    k.def().name
                );
            });
        }
        // A kept piece in hand, by a click or a drag.
        "piece" | "piecedrag" => {
            if verb == "piecedrag" {
                drop_ghost(world);
            }
            let Some((name, parts)) = world
                .resource::<crate::keep::Pieces>()
                .get(arg)
                .map(|p| (p.design.name.clone(), p.design.parts.clone()))
            else {
                return true;
            };
            world.resource_scope(|world, mut ed: Mut<Editor>| {
                let mut t = world.resource_mut::<Tools>();
                hold::take_parts(&mut ed, &mut t, parts, verb == "piecedrag");
                ed.note = format!("{name} in hand · F flips it · X copies, M mirror · Esc lets go");
            });
        }
        // The selected part and what is on it, onto the shelf.
        "keep" => {
            let (parts, kind, like) = {
                let ed = world.resource::<Editor>();
                (ed.gather(), ed.design.kind, ed.design.clone())
            };
            let kept = world
                .resource_mut::<crate::keep::Pieces>()
                .keep(&parts, kind, &like);
            let note = match kept {
                Ok(id) => {
                    kept_pictures(world);
                    let mut ui = world.resource_mut::<CreatorUi>();
                    ui.tree = false;
                    ui.search.clear();
                    ui.cat = Category::ALL.len();
                    let n = world.resource::<crate::keep::Pieces>();
                    let name = n.get(&id).map_or("", |p| p.design.name.as_str());
                    format!("Kept: {name}. It is on the shelf for any craft.")
                }
                Err(e) => e,
            };
            world.resource_mut::<Editor>().note = note;
        }
        "forget" => {
            let gone = world.resource_mut::<crate::keep::Pieces>().forget(arg);
            if let Some(name) = gone {
                world.resource_mut::<Editor>().note = format!("{name} is off the shelf.");
            }
        }
        // Scripted pictures: the cursor at a share of the view, a handle tugged by pixels.
        "at" | "tug" => {
            let Some(lens) = world
                .get_resource::<crate::overlay::Seen>()
                .and_then(|s| s.0)
            else {
                return true;
            };
            let v: Vec<f32> = arg.split(',').filter_map(|x| x.parse().ok()).collect();
            let scale = world
                .get_resource::<engine_ui::UiViewport>()
                .map_or(1.0, |v| v.scale);
            world.resource_scope(|world, mut ed: Mut<Editor>| {
                let mut t = world.resource_mut::<Tools>();
                if verb == "at" {
                    let px = lens.size
                        * Vec2::new(
                            v.first().copied().unwrap_or(0.5),
                            v.get(1).copied().unwrap_or(0.5),
                        );
                    tools::point(&mut ed, &mut t, &lens, scale, px);
                } else {
                    let name = arg.split(',').next().unwrap_or("");
                    let by = Vec2::new(
                        v.first().copied().unwrap_or(0.0),
                        v.get(1).copied().unwrap_or(0.0),
                    );
                    tools::tug(&mut ed, &mut t, &lens, scale, name, by);
                }
            });
        }
        // And what is in hand put down there.
        "drop" => {
            world.resource_scope(|world, mut ed: Mut<Editor>| {
                let mut t = world.resource_mut::<Tools>();
                hold::put_down(&mut ed, &mut t, false, false);
                mark::put_down(&mut ed, &mut t, false, false);
            });
        }
        // `stage_to:N:id,id`: those parts fire in stage N.
        "stage_to" => {
            if let Some((n, ids)) = arg.split_once(':')
                && let Ok(n) = n.parse::<u32>()
            {
                let ids: Vec<u32> = ids.split(',').filter_map(|i| i.parse().ok()).collect();
                let mut ed = world.resource_mut::<Editor>();
                ed.edit(|d| {
                    for p in d.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
                        p.stage = Some(n);
                    }
                    close_gaps(d);
                });
            }
        }
        "selmany" => {
            let mut ids = arg.split(',').filter_map(|i| i.parse().ok());
            let mut ed = world.resource_mut::<Editor>();
            if let Some(first) = ids.next() {
                ed.select(first, false);
                ed.extra = ids.collect();
            }
        }
        _ => return false,
    }
    if let Some(mut ui) = world.get_resource_mut::<CreatorUi>() {
        ui.bump();
    }
    true
}

/// The view draws what is dragged itself: no picture on the cursor.
fn drop_ghost(world: &mut World) {
    let ghost = world
        .get_resource_mut::<engine_ui::input::UiInputState>()
        .and_then(|mut u| u.drag.take())
        .and_then(|d| d.ghost);
    if let Some(g) = ghost
        && let Ok(g) = world.get_entity_mut(g)
    {
        g.despawn();
    }
}

/// Draw the kept pieces' pictures.
fn kept_pictures(world: &mut World) {
    let named: Vec<_> = world
        .resource::<crate::keep::Pieces>()
        .all
        .iter()
        .map(|p| (crate::keep::picture_name(&p.id), p.design.clone()))
        .collect();
    if !named.is_empty() {
        crate::thumbs::saved(world, named);
    }
}

/// Stage numbers without holes, in the same order.
fn close_gaps(d: &mut craft::CraftDesign) {
    let used: std::collections::BTreeSet<u32> = d.parts.iter().filter_map(|p| p.stage).collect();
    let used: Vec<u32> = used.into_iter().collect();
    for p in &mut d.parts {
        if let Some(s) = p.stage {
            p.stage = used.iter().position(|u| *u == s).map(|i| i as u32 + 1);
        }
    }
}

/// What a new craft of `kind` starts from: `usual`, or the body of the example of its kind,
/// lying the way it goes and without markings.
fn first_part(kind: CraftKind, usual: PartKind) -> engine_vehicles::craft::Part {
    let like = match kind {
        CraftKind::Plane => presets::prop_plane(),
        CraftKind::Boat => presets::speedboat(),
        CraftKind::Airship => presets::airship(),
        _ => return engine_vehicles::craft::Part::new(usual),
    };
    let mut p = like
        .root()
        .cloned()
        .unwrap_or_else(|| engine_vehicles::craft::Part::new(usual));
    p.decals.clear();
    p
}

/// Another craft is on the apron: the gallery shuts and the last one's test report goes.
fn fresh_craft(world: &mut World) {
    if let Some(mut f) = world.get_resource_mut::<crate::flight::Flight>() {
        f.report.clear();
    }
    close_pop(world);
}

fn close_pop(world: &mut World) {
    if let Some(mut ui) = world.get_resource_mut::<CreatorUi>() {
        ui.pop = Pop::None;
        ui.bump();
    }
}

fn hash(v: impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// What the inspector was built from.
fn right_key(world: &World) -> u64 {
    let ed = world.resource::<Editor>();
    let ui = world.resource::<CreatorUi>();
    hash((
        ed.version,
        ed.selected,
        ed.selection_key(),
        ed.shape.station,
        format!("{:?}", ed.shape.brush),
        ed.clipboard.len(),
        ed.bench,
        ui.rev,
    ))
}

/// Rebuild the parts of the screens whose content changed.
fn build_slots(world: &mut World) {
    let right = right_key(world);
    // While a handle is dragged only the figures follow; the rest waits for the end. A study
    // also waits for a slider to be let go: some take a while to work out.
    let dragging = {
        let t = world.resource::<Tools>();
        t.drag.is_some() || t.mark.as_ref().is_some_and(|h| h.by_drag())
    };
    let pressed = world
        .get_resource::<ButtonInput<MouseButton>>()
        .is_some_and(|m| m.pressed(MouseButton::Left));
    let view = world
        .get_resource::<BuildCam>()
        .map_or(View::Free, |c| c.view);
    let sky = world
        .get_resource::<crate::weather::SkyNow>()
        .map_or(1, |s| s.0);
    let (keys, tab) = {
        let ed = world.resource::<Editor>();
        let ui = world.resource::<CreatorUi>();
        let t = world.resource::<Tools>();
        let f = world.resource::<crate::flight::Flight>();
        let craft = (ed.version, ed.selected, ed.selection_key());
        let fly = (
            (f.manual, f.air_start, f.air_speed, f.road),
            (f.crash, f.jump, f.humidity, f.smoke, f.hide_arrows),
            sky,
            ed.design.kind.name(),
        );
        let shelf = dock::space(ui.tab) == Space::Build && !ui.tree;
        let sym = dock::symmetry_now(ed, t);
        (
            [
                (
                    "vc_top",
                    hash((ed.version, ed.steps(), ui.tab, ui.pop, fly, &ui.typing_name)),
                    false,
                ),
                (
                    "vc_left",
                    if shelf {
                        let kept: Vec<&str> = world
                            .resource::<crate::keep::Pieces>()
                            .all
                            .iter()
                            .map(|p| p.id.as_str())
                            .collect();
                        hash((
                            (ui.tab, ui.cat, &ui.search, ui.typing),
                            (ed.placed.len(), kept),
                        ))
                    } else {
                        let h = t.mark.as_ref();
                        hash((
                            (craft, ui.tab, ui.rev, ui.tree),
                            (ed.mark.hash(), ed.mark_sel, h.is_some(), ed.brush),
                        ))
                    },
                    !shelf && (dragging || pressed && dock::space(ui.tab) == Space::Analyse),
                ),
                (
                    "vc_bar",
                    hash((
                        (t.tool.id(), t.drag.as_ref().map(|d| d.tool.id())),
                        (t.local, t.snapping, t.move_step, t.turn_step),
                        format!("{:?}", t.snap),
                        (sym.count, sym.mirror),
                        (ed.selected, dock::space(ui.tab), ed.brush),
                        ed.painting.then_some([
                            ed.design.livery.primary,
                            ed.design.livery.secondary,
                            ed.design.livery.accent,
                            ed.design.livery.trim,
                        ]),
                    )),
                    false,
                ),
                (
                    "vc_views",
                    hash((ed.show_markers, ed.cutaway, format!("{view:?}"))),
                    false,
                ),
                ("vc_vitals", hash((ed.version, ed.solo())), false),
                ("vc_right", right, dragging),
                ("vc_stages", hash((craft, ed.solo(), ed.painting)), dragging),
                ("vc_pop", hash((ui.pop, fly, ui.saved.len())), false),
                ("vc_report", hash(&f.report), false),
            ],
            ui.tab,
        )
    };
    for (slot, key, wait) in keys {
        let (node, built) = {
            let ui = world.resource::<CreatorUi>();
            (ui.slots.get(slot).copied(), ui.built.get(slot).copied())
        };
        let Some(node) = node else { continue };
        if wait || built == Some(key) {
            continue;
        }
        if slot == "vc_right" {
            // The selection's values, for the sliders.
            let (vals, attach, sym) = part_values(world.resource::<Editor>());
            let shape = shape_values(world.resource::<Editor>());
            let mut data = world.resource_mut::<UiData>();
            data.set("vc_part", vals);
            data.set("vc_attach", attach);
            data.set("vc_shape", shape);
            data.set("vc_sym", sym);
            let v = data.version;
            world.resource_mut::<CreatorUi>().data_version = v;
        }
        if slot == "vc_left" {
            if TABS[tab] == "Mission" {
                world.resource_mut::<CreatorUi>().mission.plan();
            }
            let panel = world.resource::<CreatorUi>().left_panel;
            if let Some(mut n) = panel.and_then(|e| world.get_mut::<engine_ui::Node>(e)) {
                n.style.width = Some(Val::Px(dock::left_width(tab)));
            }
            for e in world.resource::<CreatorUi>().beside.clone() {
                if let Some(mut n) = world.get_mut::<engine_ui::Node>(e) {
                    n.style.left = Some(Val::Px(dock::beside(tab)));
                }
            }
        }
        let kids = {
            let ed = world.resource::<Editor>();
            let ui = world.resource::<CreatorUi>();
            let f = world.resource::<crate::flight::Flight>();
            match slot {
                "vc_top" => dock::top_bar(ui, ed, f),
                "vc_left" => match dock::space(ui.tab) {
                    Space::Build => dock::build_dock(ui, ed, world.resource()),
                    Space::Paint => {
                        dock::paint_dock(ui, ed, world.resource::<Tools>().mark.is_some())
                    }
                    Space::Analyse => {
                        dock::analyse_dock(ui.tab, study(ui, ed, world.resource::<TunnelLab>()))
                    }
                },
                "vc_bar" => dock::tool_bar(
                    ed,
                    world.resource::<Tools>(),
                    dock::space(ui.tab) == Space::Analyse,
                ),
                "vc_views" => dock::view_bar(ed, view),
                "vc_vitals" => dock::vitals(ed, dock::staged(&ed.design)),
                "vc_right" => crate::partui::inspector(ui, ed),
                "vc_stages" => dock::stages(ed),
                "vc_pop" => dock::pop(ui, ed, f, sky),
                _ => dock::report(f),
            }
        };
        if let Err(e) = el::replace_children(world, node, &kids) {
            tracing::warn!("creator screens, {slot}: {e}");
        }
        world.resource_mut::<CreatorUi>().built.insert(slot, key);
    }
}

/// Keep the screens showing the design, and carry the sliders into it. While a craft flies
/// all of it is hidden.
pub fn sync(world: &mut World) {
    let flying = world.resource::<crate::flight::Flight>().active();
    if world.resource::<CreatorUi>().hidden != flying {
        let (root, bar) = {
            let mut ui = world.resource_mut::<CreatorUi>();
            ui.hidden = flying;
            ui.typing = false;
            ui.typing_mark = false;
            ui.typing_name = None;
            ui.pop = Pop::None;
            ui.bump();
            (ui.root, ui.flying)
        };
        for (e, show) in [(root, !flying), (bar, flying)] {
            if let Some(mut n) = e.and_then(|e| world.get_mut::<engine_ui::Node>(e)) {
                n.style.display = Some(if show { Display::Flex } else { Display::None });
            }
        }
    }
    let painting = !flying && dock::space(world.resource::<CreatorUi>().tab) == Space::Paint;
    world.resource_mut::<Editor>().painting = painting;
    let status = {
        let ed = world.resource::<Editor>();
        if ed.note.is_empty() && painting {
            "Click a marking or a part to change it · drag a marking to move it · F looks straight at it"
                .to_string()
        } else if ed.note.is_empty() {
            "Click a part to select it · drag to look round · wheel to come closer · F1 for the keys"
                .to_string()
        } else {
            ed.note.clone()
        }
    };
    let flight = {
        let f = world.resource::<crate::flight::Flight>();
        if flying {
            f.readout.clone()
        } else {
            String::new()
        }
    };
    let tunnel_line = world.resource::<TunnelLab>().line.clone();
    {
        // Only on change: every set bumps the data version the sliders are watched by.
        let seen = world.resource::<CreatorUi>().data_version;
        let mut data = world.resource_mut::<UiData>();
        let before = data.version;
        for (k, v) in [
            ("vc_status", status),
            ("vc_flight", flight),
            ("vc_tunnel", tunnel_line),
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
    if flying {
        return;
    }
    build_slots(world);
    let data_version = world.resource::<UiData>().version;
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
    // The inspector stays as it is: its sliders already show the values.
    let key = right_key(world);
    world
        .resource_mut::<CreatorUi>()
        .built
        .insert("vc_right", key);
}

/// Type into `text`; true when a key ended it.
fn type_keys(pressed: &[KeyCode], shift: bool, most: usize, text: &mut String) -> bool {
    let mut done = false;
    for key in pressed {
        let c = match key {
            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => {
                done = true;
                None
            }
            KeyCode::Backspace => {
                text.pop();
                None
            }
            KeyCode::Space => Some(' '),
            KeyCode::Minus => Some('-'),
            KeyCode::Period => Some('.'),
            KeyCode::Slash => Some('/'),
            other => key_char(*other).map(|c| if shift { c.to_ascii_uppercase() } else { c }),
        };
        if let Some(c) = c
            && text.chars().count() < most
        {
            text.push(c);
        }
    }
    done
}

/// Keys: into a text box while one is typed in; else for the part in hand, the drag under
/// way, or the selection and the tools. All of them are the pilot's while a craft flies.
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
    let shift = k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight);
    if world.get_resource::<CreatorUi>().is_none() {
        return;
    }
    if world.resource::<CreatorUi>().typing_mark {
        let mut text = world.resource::<Editor>().mark.text.clone();
        let done = type_keys(&pressed, true, 24, &mut text);
        let mut ed = world.resource_mut::<Editor>();
        if ed.mark.text != text {
            ed.set_mark(|d| {
                d.shape = 0;
                d.text = text.clone();
            });
        }
        let mut ui = world.resource_mut::<CreatorUi>();
        ui.typing_mark &= !done;
        ui.bump();
        return;
    }
    if let Some(mut text) = world.resource::<CreatorUi>().typing_name.clone() {
        let done = type_keys(&pressed, shift, 32, &mut text);
        let gave_up = pressed.contains(&KeyCode::Escape);
        if done && !gave_up && !text.trim().is_empty() {
            let name = text.trim().to_string();
            world.resource_mut::<Editor>().edit(|d| d.name = name);
        }
        world.resource_mut::<CreatorUi>().typing_name = (!done).then_some(text);
        return;
    }
    if world.resource::<CreatorUi>().typing {
        let mut ui = world.resource_mut::<CreatorUi>();
        let mut text = ui.search.clone();
        let done = type_keys(&pressed, false, 40, &mut text);
        ui.typing = !done;
        ui.search = if pressed.contains(&KeyCode::Escape) {
            String::new()
        } else {
            text
        };
        ui.bump();
        return;
    }
    let (held, drag) = {
        let t = world.resource::<Tools>();
        (t.held.is_some(), t.drag.is_some())
    };
    for key in pressed {
        if held && !ctrl && held_key(world, key) || drag && drag_key(world, key, shift) {
            continue;
        }
        if drag {
            continue;
        }
        // The marking in hand or picked out, before the part under it.
        let (hand, on) = {
            let ed = world.resource::<Editor>();
            let hand = world.resource::<Tools>().mark.is_some();
            (hand, ed.painting && ed.mark_sel.is_some())
        };
        if hand || on {
            if ctrl && on && key == KeyCode::D {
                act(world, "vc.mtake");
                continue;
            }
            let took = !ctrl
                && world.resource_scope(|world, mut ed: Mut<Editor>| {
                    mark::key(&mut ed, &mut world.resource_mut::<Tools>(), key)
                });
            if took || hand {
                world.resource_mut::<CreatorUi>().bump();
                continue;
            }
        }
        let action = match (ctrl, key) {
            (true, KeyCode::C) => "vc.copy",
            (true, KeyCode::X) => "vc.cut",
            (true, KeyCode::V) => "vc.pastehand",
            (true, KeyCode::D) => "vc.dup",
            (true, KeyCode::Z) if shift => "vc.redo",
            (true, KeyCode::Z) => "vc.undo",
            (true, KeyCode::Y) => "vc.redo",
            (true, KeyCode::G) => "vc.groupnew",
            (true, KeyCode::A) => "vc.scope:craft",
            (true, KeyCode::S) => "vc.save",
            (true, KeyCode::O) => "vc.pop:open",
            (true, KeyCode::N) => "vc.pop:new",
            (true, KeyCode::F) | (false, KeyCode::Slash) => {
                let mut ui = world.resource_mut::<CreatorUi>();
                ui.tab = 0;
                ui.tree = false;
                ui.typing = true;
                ui.bump();
                continue;
            }
            (true, _) => continue,
            (false, KeyCode::Digit1) => "vc.tool:place",
            (false, KeyCode::Digit2) => "vc.tool:move",
            (false, KeyCode::Digit3) => "vc.tool:turn",
            (false, KeyCode::Digit4) => "vc.tool:size",
            (false, KeyCode::Digit5) => "vc.tool:shape",
            (false, KeyCode::G) => {
                start_modal(world, Tool::Move);
                continue;
            }
            (false, KeyCode::R) => {
                start_modal(world, Tool::Turn);
                continue;
            }
            (false, KeyCode::S) => {
                start_modal(world, Tool::Size);
                continue;
            }
            (false, KeyCode::X) => "vc.symstep:x",
            (false, KeyCode::M) => "vc.mirror",
            (false, KeyCode::L) => "vc.local",
            (false, KeyCode::N) => "vc.snapping",
            (false, KeyCode::B) => "vc.markers",
            (false, KeyCode::H) => "vc.bare",
            (false, KeyCode::F) => "vc.frame",
            (false, KeyCode::Home) => "vc.frame:craft",
            (false, KeyCode::Numpad1) => "vc.view:front",
            (false, KeyCode::Numpad3) => "vc.view:side",
            (false, KeyCode::Numpad7) => "vc.view:top",
            (false, KeyCode::Numpad5) => "vc.view:free",
            (false, KeyCode::F1) => "vc.pop:keys",
            (false, KeyCode::Delete) => "vc.delete",
            (false, KeyCode::Escape) => {
                if world.resource::<CreatorUi>().pop != Pop::None {
                    "vc.pop:none"
                } else {
                    let mut ed = world.resource_mut::<Editor>();
                    if ed.brush.take().is_some() {
                        ed.note.clear();
                    } else {
                        ed.selected = None;
                        ed.extra.clear();
                    }
                    world.resource_mut::<CreatorUi>().bump();
                    continue;
                }
            }
            _ => continue,
        };
        act(world, action);
    }
}

/// A key while a part is in hand; true when it meant something to it.
fn held_key(world: &mut World, key: KeyCode) -> bool {
    let deg = world.resource::<Tools>().turn_deg();
    let turn = match key {
        KeyCode::W => Some((0, -deg)),
        KeyCode::S => Some((0, deg)),
        KeyCode::A => Some((1, deg)),
        KeyCode::D => Some((1, -deg)),
        KeyCode::Q => Some((2, deg)),
        KeyCode::E => Some((2, -deg)),
        _ => None,
    };
    if let Some((k, d)) = turn {
        hold::turn(&mut world.resource_mut::<Tools>(), k, d);
        return true;
    }
    match key {
        KeyCode::F => hold::flip(&mut world.resource_mut::<Tools>()),
        KeyCode::Escape => world.resource_scope(|world, mut ed: Mut<Editor>| {
            hold::put_back(&mut ed, &mut world.resource_mut::<Tools>());
            ed.note.clear();
        }),
        // These would work on what is selected behind it.
        KeyCode::G | KeyCode::R | KeyCode::Delete => {}
        _ => return false,
    }
    true
}

/// A key while a handle is dragged (or G, R, S is under way).
fn drag_key(world: &mut World, key: KeyCode, shift: bool) -> bool {
    match key {
        KeyCode::Escape => {
            world.resource_scope(|world, mut ed: Mut<Editor>| {
                tools::drop_drag(&mut ed, &mut world.resource_mut::<Tools>());
            });
            return true;
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            tools::keep(&mut world.resource_mut::<Tools>());
            return true;
        }
        _ => {}
    }
    let mut t = world.resource_mut::<Tools>();
    if let Some(k) = [KeyCode::X, KeyCode::Y, KeyCode::Z]
        .iter()
        .position(|x| *x == key)
    {
        tools::to_axis(&mut t, k, shift);
        return true;
    }
    let Some(d) = t.drag.as_mut() else {
        return false;
    };
    match key {
        KeyCode::Backspace => {
            d.typed.pop();
        }
        KeyCode::Minus => {
            // Either way round, wherever it is typed.
            if let Some(rest) = d.typed.strip_prefix('-') {
                d.typed = rest.to_string();
            } else {
                d.typed.insert(0, '-');
            }
        }
        KeyCode::Period if !d.typed.contains('.') => d.typed.push('.'),
        other => match key_char(other) {
            Some(c) if c.is_ascii_digit() && d.typed.len() < 9 => d.typed.push(c),
            _ => return false,
        },
    }
    true
}

/// G, R or S: change the selection with the mouse alone.
fn start_modal(world: &mut World, tool: Tool) {
    let Some(lens) = world
        .get_resource::<crate::overlay::Seen>()
        .and_then(|s| s.0)
    else {
        return;
    };
    let scale = world
        .get_resource::<engine_ui::UiViewport>()
        .map_or(1.0, |v| v.scale);
    world.resource_scope(|world, ed: Mut<Editor>| {
        let mut t = world.resource_mut::<Tools>();
        let Some(px) = t.cursor else { return };
        tools::modal(&ed, &mut t, &lens, scale, tool, px);
    });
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
