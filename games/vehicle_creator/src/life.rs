//! The Life tab: the crew's air, water and food ([`engine_vehicles::craft::life_support`]).
//! A flow diagram shows a day's oxygen, CO₂, water and food moving between the stores, the
//! crew and the machines that recycle them; charts show the cabin's CO₂ and oxygen over two
//! days aboard, and the supplies over the whole mission, with a breakdown if asked for.

use engine::prelude::*;
use engine_ui::draw::DrawCtx;
use engine_ui::node::Rect;
use engine_ui::style::Val;
use engine_ui::{Color, El};
use engine_vehicles::craft::life_support::{
    self, Activity, CO2_HEADACHE_PPM, CO2_LIMIT_PPM, FAULT_DAY, Fault, Flows, MISSIONS,
    REPAIR_DAYS, Setup,
};

use crate::editor::Editor;
use crate::entry::{axis, chart, legend, strip};
use crate::panel::{CreatorUi, chips, heading};
use crate::sections::{caption, row};

const O2: u32 = 0x7fd3ff;
const CO2: u32 = 0x9aa3b5;
const WATER: u32 = 0x3f8fe0;
const WASTE: u32 = 0xb08a4a;
const FOOD: u32 = 0xf2c14e;
const H2: u32 = 0xeef2f7;
const VENT: u32 = 0xe0884a;
const OK: u32 = 0x2f9e5b;
const WARN: u32 = 0xd98a1b;
const BAD: u32 = 0xc8452c;
const W: f32 = 380.0;
const H: f32 = 260.0;

/// The Life tab's choices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifeUi {
    pub mission: usize,
    pub fault: Fault,
}

impl LifeUi {
    /// `--mission 2 --fault water|oxygen`: the choices to start with (shots).
    pub fn from_args() -> Self {
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        Self {
            mission: arg("--mission")
                .and_then(|a| a.parse().ok())
                .unwrap_or(1usize)
                .min(MISSIONS.len() - 1),
            fault: match arg("--fault").as_deref() {
                Some("water") => Fault::Water,
                Some("oxygen") => Fault::Oxygen,
                _ => Fault::None,
            },
        }
    }
}

fn mission_name(days: f32) -> String {
    match days as u32 {
        365 => "1 year".into(),
        900 => "900 days (Mars and back)".into(),
        d => format!("{d} days"),
    }
}

/// Minutes as hours in words.
fn hours(min: f32) -> String {
    let h = min / 60.0;
    if h < 0.75 {
        format!("{min:.0} minutes")
    } else if h < 1.5 {
        "about an hour".into()
    } else {
        format!("{h:.0} hours")
    }
}

fn kg(v: f32) -> String {
    if v >= 1_000.0 {
        format!("{:.1} t", v / 1_000.0)
    } else if v >= 10.0 {
        format!("{v:.0} kg")
    } else {
        format!("{v:.1} kg")
    }
}

/// The flows on the day shown: broken from the fault day if a fault is chosen.
fn day_flows(s: &Setup, fault: Fault) -> Flows {
    life_support::flows(
        s.kind,
        s.crew,
        fault != Fault::Water,
        fault != Fault::Oxygen,
    )
}

pub fn section(ed: &Editor, ui: &LifeUi) -> Vec<El> {
    let mut out = Vec::new();
    let Some(s) = Setup::of(&ed.placed) else {
        out.push(caption(
            "No crew aboard. Add a capsule, a cockpit or a habitat with crew, then life \
             support to keep them.",
        ));
        return out;
    };
    out.push(heading("Mission length"));
    out.extend(chips(MISSIONS.iter().enumerate().map(|(i, &d)| {
        (mission_name(d), format!("vc.lmission:{i}"), i == ui.mission)
    })));
    out.push(heading("Breakdown"));
    out.extend(chips(Fault::ALL.iter().map(|&f| {
        (
            f.name().to_string(),
            format!("vc.lfault:{f:?}"),
            f == ui.fault,
        )
    })));

    out.push(heading("A day's air, water and food (kg)"));
    out.push(El::new().paint("vc.life_flow").with_style(|st| {
        st.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(W / H)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    let fl = day_flows(&s, Fault::None);
    let mut text = match s.kind {
        0 => format!(
            "Open loop: everything the {:.0} crew use comes out of the stores and nothing \
             comes back. {} a day, {} a person.",
            s.crew,
            kg(fl.makeup_kg()),
            kg(fl.makeup_kg() / s.crew)
        ),
        1 => format!(
            "ISS-like: water is recycled from urine, sweat and wash water, split into oxygen, \
             and a Sabatier reactor makes more water from half the CO₂. Only food and a \
             little water come from the stores: {} a day, {} a person.",
            kg(fl.makeup_kg()),
            kg(fl.makeup_kg() / s.crew)
        ),
        _ => format!(
            "A greenhouse: plants take the CO₂, give back oxygen and grow half the food. \
             {} a day from the stores, {} a person.",
            kg(fl.makeup_kg()),
            kg(fl.makeup_kg() / s.crew)
        ),
    };
    if ui.fault != Fault::None && s.kind != 0 {
        let broken = day_flows(&s, ui.fault);
        text.push_str(&format!(
            " With the {} down, {} a day.",
            if ui.fault == Fault::Water {
                "water processor"
            } else if s.kind == 2 {
                "greenhouse lights"
            } else {
                "oxygen maker"
            },
            kg(broken.makeup_kg())
        ));
    }
    out.push(caption(text));

    // The cabin.
    let air = life_support::cabin_air(&s);
    let (lo, hi) = air.co2_range;
    let crowded = s.crew > s.rated * 1.05;
    out.push(verdict(
        if hi > CO2_LIMIT_PPM {
            format!(
                "CO₂ climbs to {hi:.0} ppm, past the 5,000 ppm limit for {} a day. \
                 {}",
                hours(air.over_limit_min / 2.0),
                if crowded {
                    format!(
                        "The system is sized for {:.0} but {:.0} are aboard.",
                        s.rated, s.crew
                    )
                } else {
                    "More scrubbing.".into()
                }
            )
        } else if hi > CO2_HEADACHE_PPM {
            format!(
                "CO₂ between {lo:.0} and {hi:.0} ppm: livable, but over 3,000 ppm the crew \
                 get headaches ({} a day).",
                hours(air.over_headache_min / 2.0)
            )
        } else {
            format!("CO₂ stays between {lo:.0} and {hi:.0} ppm. The air is good.")
        },
        hi <= CO2_HEADACHE_PPM * 1.1,
        hi > CO2_LIMIT_PPM,
    ));
    let days = MISSIONS[ui.mission.min(MISSIONS.len() - 1)];
    let sup = life_support::supplies(&s, days, ui.fault);
    let names = ["water", "oxygen", "food"];
    let first = sup
        .out_day
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.map(|d| (i, d)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    out.push(verdict(
        match first {
            None => {
                let last = sup.samples.last().map_or(0.0, |s| s.3);
                if last < 0.05 {
                    format!("The supplies just last the whole {}.", mission_name(days))
                } else {
                    format!(
                        "The supplies last the whole {}, with {:.0}% of the food left.",
                        mission_name(days),
                        last * 100.0
                    )
                }
            }
            Some((i, d)) => format!(
                "The {} runs out on day {:.0} of {:.0}.{}",
                names[i],
                d,
                days,
                match (ui.fault, i) {
                    (Fault::Water, 0) => " The broken water processor drains the tanks.",
                    (Fault::Oxygen, 1) => " The backup oxygen runs dry before the repair.",
                    _ => " Load more supplies or recycle more.",
                }
            ),
        },
        first.is_none(),
        first.is_some_and(|(_, d)| d < days * 0.5),
    ));

    // Over two days.
    const N: usize = 108;
    let n = air.samples.len().max(1);
    let at = |i: usize| &air.samples[(i * n / N).min(n - 1)];
    out.push(heading("Cabin CO₂ over two days (to 8,000 ppm)"));
    out.push(chart(
        &(0..N)
            .map(|i| {
                let p = at(i).co2_ppm;
                let c = if p > CO2_LIMIT_PPM {
                    BAD
                } else if p > CO2_HEADACHE_PPM {
                    WARN
                } else {
                    OK
                };
                (p, c)
            })
            .collect::<Vec<_>>(),
        8_000.0,
        44.0,
    ));
    out.push(heading("Oxygen (19 to 23 kPa)"));
    out.push(chart(
        &(0..N)
            .map(|i| {
                let s = at(i);
                (
                    (s.o2_kpa - 19.0).max(0.05),
                    if s.o2_on { O2 } else { 0x3d6f8a },
                )
            })
            .collect::<Vec<_>>(),
        4.0,
        30.0,
    ));
    out.push(strip(
        &(0..N)
            .map(|i| {
                let s = at(i);
                let c = match s.activity {
                    Activity::Sleep => 0x2b3550,
                    Activity::Work => 0x4f6a8a,
                    Activity::Exercise => 0xe0679a,
                };
                (
                    4.0,
                    if s.lights && s.activity == Activity::Sleep {
                        0x5a3f73
                    } else {
                        c
                    },
                )
            })
            .collect::<Vec<_>>(),
        8.0,
    ));
    out.push(axis("0 h".into(), "48 h".into()));
    let mut keys = vec![
        ("asleep", 0x2b3550),
        ("working", 0x4f6a8a),
        ("exercise", 0xe0679a),
    ];
    keys.push((
        if s.kind == 2 {
            "plants lit"
        } else {
            "oxygen made"
        },
        O2,
    ));
    out.push(legend(&keys));

    // Over the mission.
    out.push(heading(&format!(
        "Supplies over {} (share left)",
        mission_name(days)
    )));
    let m = sup.samples.len().max(1);
    let pick = |i: usize| sup.samples[(i * m / N).min(m - 1)];
    let broken =
        |d: f32| ui.fault != Fault::None && (FAULT_DAY..FAULT_DAY + REPAIR_DAYS).contains(&d);
    for (label, idx, col) in [
        ("Water", 1usize, WATER),
        ("Oxygen", 2, O2),
        ("Food", 3, FOOD),
    ] {
        let vals: Vec<(f32, u32)> = (0..N)
            .map(|i| {
                let s = pick(i);
                let v = [s.1, s.1, s.2, s.3][idx];
                let c = if broken(s.0) {
                    BAD
                } else if v <= 0.0 {
                    0x2a2f38
                } else {
                    col
                };
                (v.max(0.02), c)
            })
            .collect();
        out.push(caption(label));
        out.push(chart(&vals, 1.0, 22.0));
    }
    out.push(axis("day 0".into(), format!("day {days:.0}")));
    out.push(row(
        "Crew aboard / sized for",
        format!("{:.0} / {:.0}", s.crew, s.rated),
    ));
    out.push(row(
        "Supplies loaded",
        format!("{} for {:.0} days", kg(sup.loaded_kg), s.days),
    ));
    out.push(row("Free air", format!("{:.0} m³", s.air_m3)));
    out
}

fn verdict(text: String, ok: bool, bad: bool) -> El {
    El::text(text).class("caption").with_style(move |s| {
        s.margin([6.0, 4.0, 2.0, 4.0]).bg(Color::hex(if ok {
            0x173524
        } else if bad {
            0x3d1a16
        } else {
            0x3a2c12
        }))
    })
}

/// A box in the flow diagram: where (0..1 of the picture), its name and a line under it.
struct Node {
    at: (f32, f32),
    name: &'static str,
    note: String,
    broken: bool,
}

/// A flow: from, to, kg a day, colour, label, bend (share of the length, + to the left).
struct Edge {
    from: usize,
    to: usize,
    kg: f32,
    col: u32,
    label: &'static str,
    bend: f32,
    /// Where along the flow its label sits.
    label_t: f32,
}

fn diagram(kind: usize, f: &Flows, fault: Fault) -> (Vec<Node>, Vec<Edge>) {
    let e = |from, to, kg, col, label, bend| Edge {
        from,
        to,
        kg,
        col,
        label,
        bend,
        label_t: 0.5,
    };
    let at_t = |mut e: Edge, t: f32| {
        e.label_t = t;
        e
    };
    let node = |at, name, note: String, broken| Node {
        at,
        name,
        note,
        broken,
    };
    match kind {
        0 => (
            vec![
                node((0.13, 0.5), "Stores", "tanks and packs".into(), false),
                node((0.55, 0.5), "Crew", String::new(), false),
                node((0.87, 0.18), "LiOH canisters", "used once".into(), false),
                node((0.87, 0.82), "Waste tank", "stored or vented".into(), false),
            ],
            vec![
                e(0, 1, f.stored_o2, O2, "oxygen", 0.45),
                e(0, 1, f.makeup_water, WATER, "water", 0.001),
                e(0, 1, f.food, FOOD, "food", -0.45),
                e(1, 2, f.co2_out, CO2, "CO₂", 0.0),
                e(1, 3, f.wastewater, WASTE, "waste water", 0.0),
            ],
        ),
        1 => {
            let water_down = fault == Fault::Water;
            let o2_down = fault == Fault::Oxygen;
            (
                vec![
                    node((0.13, 0.17), "Stores", "food, top-up".into(), false),
                    node((0.5, 0.17), "Crew", String::new(), false),
                    node((0.87, 0.17), "Overboard", "vented".into(), false),
                    node(
                        (0.13, 0.77),
                        "Oxygen maker",
                        if o2_down {
                            "DOWN: backup tanks".into()
                        } else {
                            "splits water".into()
                        },
                        o2_down,
                    ),
                    node(
                        (0.5, 0.77),
                        "Water processor",
                        if water_down {
                            "DOWN".into()
                        } else {
                            "98% back".into()
                        },
                        water_down,
                    ),
                    node(
                        (0.87, 0.77),
                        "CO₂ + Sabatier",
                        "makes water".into(),
                        o2_down,
                    ),
                ],
                vec![
                    e(0, 1, f.food, FOOD, "food", 0.0),
                    at_t(e(0, 4, f.makeup_water, WATER, "top-up", 0.2), 0.3),
                    e(0, 1, f.stored_o2, O2, "oxygen", 0.25),
                    at_t(e(1, 5, f.co2_out, CO2, "CO₂", 0.12), 0.62),
                    e(
                        5,
                        2,
                        f.co2_vented + f.methane_vented,
                        VENT,
                        "CO₂ + CH₄",
                        0.0,
                    ),
                    e(5, 4, f.sabatier_water, WATER, "water", 0.0),
                    at_t(e(1, 4, f.wastewater, WASTE, "waste water", 0.3), 0.25),
                    at_t(
                        e(
                            4,
                            1,
                            f.recovered.min(f.water_to_crew),
                            WATER,
                            "clean water",
                            0.3,
                        ),
                        0.3,
                    ),
                    e(4, 3, f.electrolysis_water, WATER, "water", 0.0),
                    at_t(e(3, 1, f.o2_to_crew - f.stored_o2, O2, "oxygen", 0.12), 0.3),
                    e(3, 5, f.hydrogen, H2, "H₂", 0.2),
                ],
            )
        }
        _ => (
            vec![
                node((0.13, 0.17), "Stores", "half the food".into(), false),
                node((0.5, 0.17), "Crew", String::new(), false),
                node(
                    (0.84, 0.74),
                    "Greenhouse",
                    if fault == Fault::Oxygen {
                        "lights DOWN".into()
                    } else {
                        "16 h of light".into()
                    },
                    fault == Fault::Oxygen,
                ),
                node(
                    (0.2, 0.77),
                    "Water processor",
                    if fault == Fault::Water {
                        "DOWN".into()
                    } else {
                        "98% back".into()
                    },
                    fault == Fault::Water,
                ),
            ],
            vec![
                e(0, 1, f.food + f.makeup_water, FOOD, "food", 0.0),
                e(1, 2, f.co2_plants, CO2, "CO₂", 0.18),
                e(2, 1, f.o2_to_crew - f.stored_o2, O2, "oxygen", 0.18),
                e(2, 1, f.food_grown, FOOD, "food grown", 0.5),
                at_t(e(1, 3, f.wastewater, WASTE, "waste water", 0.3), 0.3),
                at_t(
                    e(
                        3,
                        1,
                        f.recovered.min(f.water_to_crew),
                        WATER,
                        "clean water",
                        0.3,
                    ),
                    0.3,
                ),
            ],
        ),
    }
}

/// Paints the Life tab's flow diagram.
pub fn paint_flow(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let Some(ui) = world.get_resource::<CreatorUi>().map(|u| u.life) else {
        return;
    };
    let Some(s) = Setup::of(&world.resource::<Editor>().placed) else {
        return;
    };
    let f = day_flows(&s, ui.fault);
    let (nodes, edges) = diagram(s.kind, &f, ui.fault);
    let r = ctx.rect;
    let px = ctx.px;
    ctx.rect(r, Color::hex(0x14171c), 4.0 * px, 0.0, Color::TRANSPARENT);
    let at = |n: &Node| Vec2::new(r.x + n.at.0 * r.w, r.y + n.at.1 * r.h);
    let (bw, bh) = (108.0 * px, 36.0 * px);
    let per = s.crew.max(1.0);
    // Flows under the boxes.
    let mut labels: Vec<(String, Vec2, Color)> = Vec::new();
    for e in &edges {
        if e.kg <= 0.005 {
            continue;
        }
        let (a, b) = (at(&nodes[e.from]), at(&nodes[e.to]));
        let d = b - a;
        let normal = Vec2::new(-d.y, d.x);
        let ctrl = (a + b) * 0.5 + normal * e.bend;
        let width = (1.5 + 3.5 * (e.kg / per / 4.0).sqrt()).min(7.0) * px;
        let col = Color::hex(e.col);
        let point = |t: f32| a * (1.0 - t) * (1.0 - t) + ctrl * 2.0 * t * (1.0 - t) + b * t * t;
        // Clip the ends at the boxes.
        let inside = |p: Vec2, c: Vec2| {
            (p.x - c.x).abs() < bw * 0.5 + 2.0 * px && (p.y - c.y).abs() < bh * 0.5 + 2.0 * px
        };
        let mut prev: Option<Vec2> = None;
        let mut last = (a, a);
        for k in 0..=32 {
            let p = point(k as f32 / 32.0);
            if inside(p, a) || inside(p, b) {
                prev = None;
                continue;
            }
            if let Some(q) = prev {
                ctx.line(q, p, width, col, 0.0);
                last = (q, p);
            }
            prev = Some(p);
        }
        // An arrowhead where it meets the box.
        let dir = (last.1 - last.0).normalize_or_zero();
        if dir != Vec2::ZERO {
            let side = Vec2::new(-dir.y, dir.x);
            let tip = last.1;
            let back = tip - dir * (6.0 * px + width);
            ctx.line(
                tip,
                back + side * (4.0 * px + width * 0.6),
                1.6 * px,
                col,
                0.0,
            );
            ctx.line(
                tip,
                back - side * (4.0 * px + width * 0.6),
                1.6 * px,
                col,
                0.0,
            );
        }
        // The label, drawn over the boxes later. On a short flow between neighbours it sits
        // beside the line, clear of the boxes.
        let mut mid = point(e.label_t);
        if d.length() < 200.0 * px && e.bend.abs() < 1e-6 {
            mid += normal.normalize_or_zero() * -(bh * 0.5 + 9.0 * px);
        }
        labels.push((format!("{} {}", e.label, kg(e.kg)), mid, col));
    }
    // The boxes.
    for n in &nodes {
        let c = at(n);
        let box_ = Rect::new(c.x - bw * 0.5, c.y - bh * 0.5, bw, bh);
        ctx.rect(
            box_,
            Color::hex(if n.broken { 0x3d1a16 } else { 0x222833 }),
            5.0 * px,
            1.5 * px,
            Color::hex(if n.broken { BAD } else { 0x55606e }),
        );
        let title_y = if n.note.is_empty() {
            c.y
        } else {
            c.y - 6.0 * px
        };
        ctx.text(
            n.name,
            11.0 * px,
            700,
            Color::hex(0xe8ecf2),
            Vec2::new(c.x, title_y),
            Vec2::new(0.5, 0.5),
        );
        if !n.note.is_empty() {
            ctx.text(
                &n.note,
                9.0 * px,
                500,
                Color::hex(if n.broken { 0xff8c7a } else { 0x9aa3b5 }),
                Vec2::new(c.x, c.y + 8.0 * px),
                Vec2::new(0.5, 0.5),
            );
        }
    }
    for (text, mid, col) in labels {
        let size = 9.5 * px;
        let est = text.chars().count() as f32 * size * 0.52;
        ctx.rect(
            Rect::new(
                mid.x - est * 0.5 - 3.0 * px,
                mid.y - size * 0.7,
                est + 6.0 * px,
                size * 1.4,
            ),
            Color::hex(0x14171c).with_alpha(0.85),
            3.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.text(&text, size, 600, col, mid, Vec2::new(0.5, 0.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_diagram_balances_its_oxygen() {
        let ed = Editor::new("orbital_station");
        let s = Setup::of(&ed.placed).expect("crewed");
        assert_eq!(s.kind, 1);
        let f = day_flows(&s, Fault::None);
        let (nodes, edges) = diagram(s.kind, &f, Fault::None);
        assert_eq!(nodes.len(), 6);
        // What reaches the crew as oxygen is what they breathe.
        let o2: f32 = edges
            .iter()
            .filter(|e| e.to == 1 && e.col == O2)
            .map(|e| e.kg)
            .sum();
        assert!((o2 - f.o2_to_crew).abs() < 1e-3);
        assert!(!section(&ed, &LifeUi::from_args()).is_empty());
    }
}
