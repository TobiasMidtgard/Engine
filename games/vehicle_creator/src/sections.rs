//! Panel sections for round-12 tabs and the Part tab's new controls: the material picker
//! with its property card, the selected part's own readout, the Systems tab (power, crew and
//! air, links, heat, re-entry, floating, exotic lift) and the Mission tab (delta-v ladder
//! against the craft's stages, porkchop plot and launch windows).

use engine_space::orbit::DAY;
use engine_ui::style::{Align, Val};
use engine_ui::widgets;
use engine_ui::{Color, El};
use engine_vehicles::craft::catalog::PartKind;
use engine_vehicles::craft::materials::{self, MaterialClass};
use engine_vehicles::craft::systems::{self, LINK_RANGES, fmt_power, fmt_rate};
use engine_vehicles::craft::{Params, Part, physics};

use crate::editor::Editor;
use crate::mission::{self, Plan, TARGETS};
use crate::panel::{chips, heading};

/// Bar colours.
const GOOD: u32 = 0x3ccf91;
const BAD: u32 = 0xd8513a;
const STEP_COLORS: [u32; 5] = [0x4f9ad8, 0x6fc0e8, 0xb48ae0, 0xe38b2c, 0x3ccf91];

/// Sun distances the Systems tab offers, AU.
pub const SUNLIGHT: [(&str, f32); 5] = [
    ("Venus 0.72 AU", 0.723),
    ("Earth 1 AU", 1.0),
    ("Mars 1.52 AU", 1.524),
    ("Jupiter 5.2 AU", 5.203),
    ("Saturn 9.5 AU", 9.537),
];

/// The Mission tab's settings.
#[derive(Debug, Clone, Default)]
pub struct MissionUi {
    pub target: usize,
    pub year: i32,
    /// The craft starts in low Earth orbit (assembled or launched separately).
    pub from_orbit: bool,
    pub plan: Option<Plan>,
}

impl MissionUi {
    pub fn new() -> Self {
        Self {
            target: 1,
            year: 2026,
            from_orbit: false,
            plan: None,
        }
    }

    /// The plan for the current settings (planned once per change).
    pub fn plan(&mut self) -> &Plan {
        let from = mission::year_start(self.year) + 150.0 * DAY;
        let stale = self
            .plan
            .as_ref()
            .is_none_or(|p| p.target != self.target || p.departures.first().copied() != Some(from));
        if stale {
            self.plan = Some(mission::plan(self.target, from));
        }
        self.plan.as_ref().unwrap()
    }
}

pub(crate) fn caption(text: impl Into<String>) -> El {
    El::text(text.into())
        .class("caption")
        .with_style(|s| s.margin([2.0, 4.0, 0.0, 4.0]))
}

pub(crate) fn row(label: &str, value: impl Into<String>) -> El {
    widgets::stat_row(label, &value.into(), None)
}

/// A horizontal bar of coloured segments (px wide).
fn bar(segments: &[(f32, u32)], h: f32) -> El {
    El::new()
        .with_style(|s| {
            s.row()
                .size(Val::Auto, Val::Px(h))
                .margin([3.0, 4.0, 3.0, 4.0])
        })
        .children(segments.iter().map(|&(w, c)| {
            El::new().with_style(move |s| {
                s.size(Val::Px(w.max(1.0)), Val::Px(h))
                    .bg(Color::hex(c))
                    .margin([0.0, 1.0, 0.0, 0.0])
            })
        }))
}

/// A labelled meter: `value` of `full` as a bar, green when it covers `need`.
fn meter(label: &str, text: String, value: f32, full: f32, ok: bool) -> Vec<El> {
    const W: f32 = 400.0;
    let f = (value / full.max(1e-6)).clamp(0.0, 1.0);
    vec![
        row(label, text),
        bar(
            &[
                (W * f, if ok { GOOD } else { BAD }),
                (W * (1.0 - f), 0x2a2f37),
            ],
            6.0,
        ),
    ]
}

/// Which of a part's parameters matter for what it is now (a custom box has no radius, a
/// rigid module no spin).
pub fn shown_param(kind: PartKind, p: &Params, key: &str) -> bool {
    let shape = p.choice("shape");
    match (kind, key) {
        (PartKind::Custom, "radius_top") => matches!(shape, 0 | 1 | 5),
        (PartKind::Custom, "radius_bottom") => !matches!(shape, 4 | 7),
        (PartKind::Custom, "width" | "depth") => matches!(shape, 4 | 7),
        (PartKind::Custom, "length") => !matches!(shape, 2 | 5),
        (PartKind::Custom, "propellant") => p.choice("function") == 1,
        (PartKind::Custom, "crew") => p.choice("function") == 2,
        (PartKind::Habitat, "spin_rpm") => p.choice("kind") == 3,
        (PartKind::Habitat, "length") => true,
        (PartKind::Antenna, "band") => p.choice("kind") != 3,
        (PartKind::PowerPlant, _) | (PartKind::Float, _) => true,
        _ => true,
    }
}

/// The selected part's switch, material picker and own numbers.
pub fn part_controls(part: &Part, params: &Params, copies: usize) -> Vec<El> {
    let mut out = Vec::new();
    out.push(
        El::new().class("row").children([
            El::button(
                if part.enabled {
                    "Switched on"
                } else {
                    "Switched off"
                },
                "vc.enable",
            )
            .class("chip")
            .selected(part.enabled),
            El::text(if part.enabled {
                "Click to switch it off: it stays aboard as dead weight."
            } else {
                "Off: no power, no link, no lift from it."
            })
            .class("caption"),
        ]),
    );
    // This part on its own.
    let mi = physics::mass(part.part, params);
    let copies = copies.max(1) as f32;
    out.push(row(
        "Mass (each)",
        if mi.propellant_kg > 0.5 {
            format!(
                "{} dry + {} {}",
                kg(mi.dry_kg),
                kg(mi.propellant_kg),
                mi.propellant
                    .map_or("load".to_string(), |p| format!("{p:?}").to_lowercase())
            )
        } else {
            kg(mi.dry_kg)
        },
    ));
    if copies > 1.0 {
        out.push(row(
            "All copies",
            kg((mi.dry_kg + mi.propellant_kg) * copies),
        ));
    }
    let s = systems::part_systems(part.part, params);
    if s.solar_w > 0.0 || s.plant_w > 0.0 {
        out.push(row("Makes (at Earth)", fmt_power(s.solar_w + s.plant_w)));
    }
    if s.draw_w > 0.0 {
        out.push(row("Draws", fmt_power(s.draw_w)));
    }
    if s.battery_wh > 0.0 {
        out.push(row("Stores", format!("{:.1} kWh", s.battery_wh / 1000.0)));
    }
    if s.radiator_w > 0.0 {
        out.push(row("Sheds heat", fmt_power(s.radiator_w)));
    }
    if s.pressurized_m3 > 0.0 {
        out.push(row(
            "Living space",
            format!("{:.0} m³ for {:.0}", s.pressurized_m3, s.crew),
        ));
    }
    if let Some(g) = s.spin_g {
        out.push(row("Spin gravity", format!("{g:.2} g")));
    }
    if let Some((_, crew, days)) = s.eclss {
        out.push(row(
            "Keeps alive",
            format!("{crew:.0} crew for {days:.0} days"),
        ));
    }
    if let Some(a) = s.antenna {
        out.push(row("Link from Mars", fmt_rate(a.rate_at(LINK_RANGES[2].1))));
    }
    if s.float_m3 > 0.0 {
        out.push(row(
            "Floats",
            format!("{:.1} t in sea water", s.float_m3 * 1.025),
        ));
    }
    if let Some((area, j)) = s.shield {
        out.push(row(
            "Heat it soaks",
            format!("{:.2} GJ/m² over {area:.1} m²", j / 1e9),
        ));
    }
    let ag = systems::antigravity_kg(part.part, params);
    if ag > 0.0 {
        out.push(row("Weight it cancels", kg(ag * copies)));
    }
    out
}

pub(crate) fn kg(m: f32) -> String {
    if m >= 10_000.0 {
        format!("{:.1} t", m / 1000.0)
    } else {
        format!("{m:.0} kg")
    }
}

/// The material picker: the chosen material's card, then every material by class.
pub fn material_picker(part: &Part, params: &Params) -> Vec<El> {
    let mut out = vec![heading("Material")];
    match &params.material {
        Some(m) => {
            out.push(
                El::text(format!("{} · {}", m.name, m.class.name()))
                    .with_style(|s| s.margin([2.0, 4.0, 0.0, 4.0])),
            );
            out.push(caption(m.blurb.clone()));
            out.push(row("Density", format!("{:.0} kg/m³", m.density)));
            out.push(row(
                "Strength / stiffness",
                format!("{:.0} MPa / {:.0} GPa", m.strength_mpa, m.modulus_gpa),
            ));
            out.push(row("Runs up to", format!("{:.0} K", m.max_temp_k)));
            if m.ablation_mj_kg > 0.0 {
                out.push(row(
                    "Heat of ablation",
                    format!("{:.0} MJ/kg", m.ablation_mj_kg),
                ));
            }
            out.push(row(
                "Structure mass",
                format!("×{:.2} of aluminium", m.structure_factor()),
            ));
            out.push(row("Radiation stopping", format!("×{:.1}", m.shielding)));
            let mut traits = Vec::new();
            if m.traits.antigravity != 0.0 {
                traits.push(format!(
                    "pushes against gravity with {:.0}% of its weight",
                    m.traits.antigravity * 100.0
                ));
            }
            if m.traits.superconductor {
                traits.push("superconducts at any temperature".to_string());
            }
            if m.traits.self_healing > 0.0 {
                traits.push(format!(
                    "regrows {:.0}% of its char an hour",
                    m.traits.self_healing * 100.0
                ));
            }
            if m.traits.transparent {
                traits.push("lets light through".to_string());
            }
            if !traits.is_empty() {
                out.push(caption(format!("Unearthly: {}.", traits.join(", "))));
            }
        }
        None => out.push(caption(
            "The part's usual build (aluminium alloy structure). Pick a material to build \
             it from; its mass, strength and heat limits follow.",
        )),
    }
    let all = materials::all();
    for class in [
        MaterialClass::Metal,
        MaterialClass::Composite,
        MaterialClass::Ablator,
        MaterialClass::Ceramic,
        MaterialClass::Polymer,
        MaterialClass::Glass,
        MaterialClass::Exotic,
    ] {
        let list: Vec<_> = all.iter().filter(|m| m.class == class).collect();
        if list.is_empty() {
            continue;
        }
        out.push(caption(class.name()));
        let mut items = Vec::new();
        if class == MaterialClass::Metal {
            items.push((
                "Usual".to_string(),
                "vc.material:".to_string(),
                part.material.is_empty(),
            ));
        }
        items.extend(list.iter().map(|m| {
            (
                m.name.clone(),
                format!("vc.material:{}", m.id),
                part.material == m.id,
            )
        }));
        out.extend(chips(items.into_iter()));
    }
    out
}

/// The Systems tab.
pub fn systems_section(ed: &Editor, sun: usize) -> Vec<El> {
    let mut out = Vec::new();
    let (label, au) = SUNLIGHT[sun.min(SUNLIGHT.len() - 1)];
    let r = systems::report(&ed.design, &ed.placed, au);
    let mass = ed.stats.mass_kg;
    out.push(caption(
        "Everything aboard added up: power, air, links, heat. Switch parts off in the Part \
         tab to see what each one does.",
    ));
    out.push(heading("Sunlight"));
    out.extend(chips(SUNLIGHT.iter().enumerate().map(|(i, (n, _))| {
        (n.to_string(), format!("vc.sun:{i}"), i == sun)
    })));

    out.push(heading("Power"));
    let full = r.power_sun_w.max(r.draw_w).max(1.0);
    out.extend(meter(
        &format!("Makes ({label})"),
        fmt_power(r.power_sun_w),
        r.power_sun_w,
        full,
        r.power_sun_w >= r.draw_w,
    ));
    out.extend(meter(
        "Uses",
        fmt_power(r.draw_w),
        r.draw_w,
        full,
        r.power_sun_w >= r.draw_w,
    ));
    out.push(row("In shadow", fmt_power(r.power_shade_w)));
    out.push(row(
        "Batteries",
        format!("{:.1} kWh", r.battery_wh / 1000.0),
    ));
    out.push(row(
        "Last in shadow",
        if r.shade_hours.is_infinite() {
            "no need".to_string()
        } else if r.shade_hours > 48.0 {
            format!("{:.1} days", r.shade_hours / 24.0)
        } else {
            format!("{:.0} min", r.shade_hours * 60.0)
        },
    ));

    out.push(heading("Crew and air"));
    out.push(row("Crew aboard", format!("{:.0}", r.crew_seats)));
    if r.crew_seats > 0.0 {
        out.push(row(
            "Living space",
            format!(
                "{:.0} m³ ({:.0} each)",
                r.pressurized_m3,
                r.pressurized_m3 / r.crew_seats.max(1.0)
            ),
        ));
        out.push(row(
            "Air and water for",
            if r.endurance_days > 3_000.0 {
                "years".into()
            } else {
                format!("{:.0} days", r.endurance_days)
            },
        ));
        out.push(row(
            "Oxygen recovered",
            format!("{:.0}%", r.air_closure * 100.0),
        ));
        out.push(row(
            "Water recycled",
            format!("{:.0}%", r.water_recovery * 100.0),
        ));
        out.push(row(
            "Supplies used",
            format!("{:.1} kg a day", r.makeup_kg_day),
        ));
        out.push(row(
            "Radiation wall",
            format!("{:.0} g/cm² (aluminium equiv.)", r.shielding_g_cm2),
        ));
    }
    if let Some(g) = r.spin_g {
        out.extend(meter("Spin gravity", format!("{g:.2} g"), g, 1.0, g >= 0.3));
    }

    out.push(heading("Link to Earth (34 m dish)"));
    let best = r.link_bps.iter().copied().fold(1.0, f64::max);
    for (i, (name, _)) in LINK_RANGES.iter().enumerate() {
        let bps = r.link_bps.get(i).copied().unwrap_or(0.0);
        // Log scale: 1 b/s to the best link.
        let f = if bps <= 1.0 {
            0.0
        } else {
            (bps.log10() / best.log10().max(1.0)) as f32
        };
        out.extend(meter(name, fmt_rate(bps), f, 1.0, bps >= 1_000.0));
    }

    out.push(heading("Heat"));
    let full = r.heat_w.max(r.heat_shed_w).max(1.0);
    out.extend(meter(
        "Waste heat",
        fmt_power(r.heat_w),
        r.heat_w,
        full,
        r.heat_shed_w >= r.heat_w,
    ));
    out.extend(meter(
        "Radiators shed",
        fmt_power(r.heat_shed_w),
        r.heat_shed_w,
        full,
        r.heat_shed_w >= r.heat_w,
    ));

    if let Some((area, j)) = r.shield {
        out.push(heading("Re-entry"));
        let gj = j / 1e9;
        out.extend(meter(
            "Shield soaks",
            format!("{gj:.2} GJ/m² over {area:.1} m²"),
            gj,
            1.2,
            gj >= 0.4,
        ));
        out.push(caption(format!(
            "Low orbit return ≈ 0.1 GJ/m², from the Moon ≈ 0.4, straight in from Mars ≈ 1. \
             This shield: {}. Fly the entry itself in the Entry tab.",
            if gj >= 1.0 {
                "Mars direct"
            } else if gj >= 0.4 {
                "lunar return"
            } else if gj >= 0.1 {
                "low orbit only"
            } else {
                "too thin to come home"
            }
        )));
    }

    if r.float_m3 > 0.0 {
        out.push(heading("Floating"));
        let lift = r.float_m3 * 1_025.0;
        out.extend(meter(
            "Buoyancy",
            format!("{:.1} t of {:.1} t", lift / 1000.0, mass / 1000.0),
            lift,
            lift.max(mass),
            lift >= mass * 1.2,
        ));
        out.push(caption(format!(
            "Floats sit {:.0}% under (needs at least 20% spare to ride out waves).",
            (mass / lift * 100.0).min(999.0)
        )));
    }

    if r.antigravity_n > 0.0 {
        out.push(heading("Exotic lift"));
        let w = mass * 9.806_65;
        out.extend(meter(
            "Antigravity",
            format!(
                "{:.1} kN of {:.1} kN weight",
                r.antigravity_n / 1000.0,
                w / 1000.0
            ),
            r.antigravity_n,
            r.antigravity_n.max(w),
            r.antigravity_n >= w,
        ));
    }

    if !r.problems.is_empty() {
        out.push(heading("Check"));
        for p in &r.problems {
            out.push(caption(format!("• {p}")));
        }
    }
    out
}

/// The Mission tab.
pub fn mission_section(ed: &Editor, m: &MissionUi) -> Vec<El> {
    let mut out = Vec::new();
    out.push(heading("Where to"));
    out.extend(chips(TARGETS.iter().enumerate().map(|(i, t)| {
        (t.name.to_string(), format!("vc.target:{i}"), i == m.target)
    })));
    out.push(heading("Leaving after"));
    out.extend(chips((2026..2034).map(|y| {
        (format!("mid {y}"), format!("vc.year:{y}"), y == m.year)
    })));
    out.extend(chips(
        [
            ("From the ground", "vc.from:ground", !m.from_orbit),
            ("From low orbit", "vc.from:orbit", m.from_orbit),
        ]
        .into_iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c)),
    ));
    let from_orbit = m.from_orbit;
    let plan = m
        .plan
        .clone()
        .unwrap_or_else(|| mission::plan(m.target, mission::year_start(m.year) + 150.0 * DAY));
    let target = TARGETS[plan.target];

    // The ladder against what the craft carries.
    out.push(heading("Delta-v ladder"));
    let steps: Vec<_> = plan
        .steps
        .iter()
        .filter(|s| !(from_orbit && s.name == "Earth orbit"))
        .collect();
    let need: f64 = steps.iter().map(|s| s.dv).sum();
    let have = ed.stats.delta_v_vac as f64;
    let scale = 400.0 / need.max(have).max(1.0);
    out.push(caption("Needed, step by step:"));
    out.push(bar(
        &steps
            .iter()
            .enumerate()
            .map(|(i, s)| ((s.dv * scale) as f32, STEP_COLORS[i % STEP_COLORS.len()]))
            .collect::<Vec<_>>(),
        14.0,
    ));
    out.push(caption("This craft's stages (vacuum):"));
    let mut stage_bars: Vec<(f32, u32)> = ed
        .stats
        .stages
        .iter()
        .enumerate()
        .map(|(i, s)| {
            (
                (s.delta_v_vac as f64 * scale) as f32,
                if i % 2 == 0 { 0xc9ccd2 } else { 0x8d939c },
            )
        })
        .collect();
    if stage_bars.is_empty() {
        stage_bars.push((1.0, 0x8d939c));
    }
    out.push(bar(&stage_bars, 14.0));
    let mut sum = 0.0;
    let mut reached = None;
    for (i, s) in steps.iter().enumerate() {
        sum += s.dv;
        let ok = have >= sum;
        if ok {
            reached = Some(s.name.clone());
        }
        out.push(
            El::new()
                .class("row")
                .with_style(|st| st.align_items(Align::Center))
                .children([
                    El::new().with_style(move |st| {
                        st.size(Val::Px(10.0), Val::Px(10.0))
                            .bg(Color::hex(STEP_COLORS[i % STEP_COLORS.len()]))
                            .margin([0.0, 6.0, 0.0, 4.0])
                    }),
                    widgets::stat_row(
                        &s.name,
                        &format!("{:.2} km/s  {}", s.dv / 1000.0, if ok { "✓" } else { "✗" }),
                        None,
                    )
                    .with_style(|st| st.grow(1.0)),
                ]),
        );
    }
    let verdict = if have >= need {
        format!(
            "{:.1} km/s aboard: enough for the whole trip with {:.1} km/s to spare.",
            have / 1000.0,
            (have - need) / 1000.0
        )
    } else {
        format!(
            "{:.1} km/s aboard of {:.1} needed: {} short by {:.1} km/s.",
            have / 1000.0,
            need / 1000.0,
            reached.map_or("it can't reach orbit,".to_string(), |r| format!(
                "it gets through \"{r}\", then falls"
            )),
            (need - have) / 1000.0
        )
    };
    out.push(
        El::text(verdict)
            .class("caption")
            .with_style(|s| s.margin([4.0, 4.0, 2.0, 4.0])),
    );

    // Windows.
    out.push(heading("Launch windows"));
    if target.name == "Moon" {
        let tof = plan.flight_times.first().copied().unwrap_or(0.0);
        out.push(caption(format!(
            "The Moon goes round every 27 days: a launch window opens every day the \
             launch site passes under the Moon's orbit plane. Coast {:.1} days on the \
             transfer ellipse.",
            tof / DAY
        )));
        return out;
    }
    out.push(porkchop(&plan));
    let first = plan.departures.first().copied().unwrap_or(0.0);
    let last = plan.departures.last().copied().unwrap_or(0.0);
    out.push(El::new().class("row").children([
        El::text(mission::date(first)).class("caption"),
        El::new().with_style(|s| s.grow(1.0)),
        El::text(mission::date(last)).class("caption"),
    ]));
    out.push(caption(format!(
        "Departure date across, flight time up ({:.0} to {:.0} days). Bright cells are \
         cheap: each bright island is a launch window.",
        target.tof_days.0, target.tof_days.1
    )));
    for (w, c) in plan.windows.iter().take(3) {
        out.push(row(
            &format!("Leave {}", mission::date(w.depart)),
            format!(
                "{:.0} d · arrive {} · {:.2} km/s",
                w.tof / DAY,
                mission::date(w.depart + w.tof),
                c / 1000.0
            ),
        ));
    }
    out
}

/// Colour for a cell's cost between the plan's cheapest and a ceiling.
fn heat(c: f64, lo: f64, hi: f64) -> u32 {
    let f = ((c - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
    let stops: [(f32, [f32; 3]); 5] = [
        (0.0, [0.95, 0.97, 0.75]),
        (0.12, [0.25, 0.85, 0.65]),
        (0.35, [0.18, 0.5, 0.78]),
        (0.7, [0.32, 0.22, 0.5]),
        (1.0, [0.12, 0.1, 0.16]),
    ];
    let mut col = stops[4].1;
    for k in 0..4 {
        let (a, b) = (stops[k], stops[k + 1]);
        if f <= b.0 {
            let t = (f - a.0) / (b.0 - a.0);
            col = [0, 1, 2].map(|i| a.1[i] + (b.1[i] - a.1[i]) * t);
            break;
        }
    }
    let [r, g, b] = col.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u32);
    (r << 16) | (g << 8) | b
}

/// The porkchop plot: departures across, flight time up.
fn porkchop(plan: &Plan) -> El {
    const CW: f32 = 9.0;
    const CH: f32 = 7.0;
    let (lo, hi) = mission::range(plan);
    let hi = hi.min(lo * 2.4);
    let nt = plan.flight_times.len();
    let rows: Vec<El> = (0..nt)
        .rev()
        .map(|j| {
            El::new()
                .with_style(|s| s.row().size(Val::Auto, Val::Px(CH)))
                .children(plan.grid.iter().map(|col| {
                    let c = col.get(j).copied().flatten();
                    let color = c.map_or(0x0d0e12, |c| heat(c, lo, hi));
                    El::new()
                        .with_style(move |s| s.size(Val::Px(CW), Val::Px(CH)).bg(Color::hex(color)))
                }))
        })
        .collect();
    El::new()
        .with_style(|s| s.column().margin([4.0, 4.0, 2.0, 4.0]))
        .children(rows)
}
