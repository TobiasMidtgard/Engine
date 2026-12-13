//! The Orbit tab: the craft flown round an orbit ([`engine_vehicles::craft::orbit_day`]),
//! with its power and its heat minute by minute, and the thermal camera, every part painted
//! with its temperature at orbit noon or at the end of the night.

use std::collections::BTreeMap;

use engine::prelude::*;
use engine_ui::style::{Position, Val};
use engine_ui::{Color, El};
use engine_vehicles::craft::mesh::CraftVisual;
use engine_vehicles::craft::orbit_day::{self, BETAS, ORBITS, OrbitDay, Pointing, Role};

use crate::editor::Editor;
use crate::entry::{axis, chart, legend, strip};
use crate::panel::{CreatorUi, chips, heading};
use crate::sections::{caption, row};

/// The thermal camera's scale, K.
pub const COLD_K: f32 = 153.15;
pub const HOT_K: f32 = 393.15;

/// The Orbit tab's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct OrbitUi {
    pub case: usize,
    pub beta: f32,
    pub pointing: Pointing,
}

impl Default for OrbitUi {
    fn default() -> Self {
        Self {
            case: 0,
            beta: ORBITS[0].beta_deg,
            pointing: Pointing::Tracking,
        }
    }
}

impl OrbitUi {
    /// `--orbit 2 --beta 55 --pointing fixed`: the choices to start with (shots).
    pub fn from_args() -> Self {
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        let mut ui = Self::default();
        if let Some(i) = arg("--orbit").and_then(|a| a.parse().ok()) {
            ui.set_case(i);
        }
        if let Some(b) = arg("--beta").and_then(|a| a.parse().ok()) {
            ui.beta = b;
        }
        if let Some(p) = arg("--pointing") {
            ui.pointing = match p.as_str() {
                "fixed" => Pointing::Fixed,
                "one" => Pointing::OneAxis,
                _ => Pointing::Tracking,
            };
        }
        ui
    }

    /// A new orbit, at the beta angle it usually sees.
    pub fn set_case(&mut self, i: usize) {
        self.case = i.min(ORBITS.len() - 1);
        self.beta = ORBITS[self.case].beta_deg;
    }
}

pub fn run(ed: &Editor, ui: &OrbitUi) -> OrbitDay {
    orbit_day::simulate(
        &ed.design,
        &ed.placed,
        &ORBITS[ui.case.min(ORBITS.len() - 1)],
        ui.beta,
        ui.pointing,
    )
}

fn c(k: f32) -> f32 {
    k - 273.15
}

fn minutes(s: f32) -> String {
    if s >= 5_400.0 {
        format!("{:.1} h", s / 3_600.0)
    } else {
        format!("{:.0} min", s / 60.0)
    }
}

fn kwh(wh: f32) -> String {
    if wh >= 1_000.0 {
        format!("{:.1} kWh", wh / 1_000.0)
    } else {
        format!("{wh:.0} Wh")
    }
}

/// The orbit seen from above its plane, the Sun to the left: the planet, its shadow, and
/// the craft's path dotted yellow in sunlight and grey in shadow.
fn picture(o: &OrbitDay, radius_ratio: f32) -> El {
    const W: f32 = 380.0;
    const H: f32 = 210.0;
    let (cx, cy) = (W * 0.55, H * 0.5);
    let ro = 88.0;
    let rp = (ro * radius_ratio).max(6.0);
    let mut kids = vec![
        // The shadow behind the planet.
        El::new().with_style(move |s| {
            s.position(Position::Absolute)
                .left(cx)
                .top(cy - rp)
                .size(Val::Px(W - cx), Val::Px(2.0 * rp))
                .bg(Color::hex(0x0c0e13))
        }),
        // The planet.
        El::new().with_style(move |s| {
            s.position(Position::Absolute)
                .left(cx - rp)
                .top(cy - rp)
                .size(Val::Px(2.0 * rp), Val::Px(2.0 * rp))
                .radius(rp)
                .bg(Color::hex(match o.body {
                    "Earth" => 0x2c5d8f,
                    "Mars" => 0x9a5236,
                    _ => 0x8c8a86,
                }))
        }),
        // The Sun.
        El::new().with_style(|s| {
            s.position(Position::Absolute)
                .left(6.0)
                .top(cy - 14.0)
                .size(Val::Px(28.0), Val::Px(28.0))
                .radius(14.0)
                .bg(Color::hex(0xf6d36b))
        }),
    ];
    let first: Vec<_> = o.samples.iter().take_while(|s| s.t < o.period_s).collect();
    for s in first {
        let th = std::f32::consts::TAU * s.t / o.period_s;
        let (x, y) = (cx - ro * th.cos(), cy - ro * th.sin());
        let col = if s.sunlit { 0xf2c14e } else { 0x58606e };
        kids.push(El::new().with_style(move |st| {
            st.position(Position::Absolute)
                .left(x - 2.5)
                .top(y - 2.5)
                .size(Val::Px(5.0), Val::Px(5.0))
                .radius(2.5)
                .bg(Color::hex(col))
        }));
    }
    El::new()
        .with_style(|s| {
            s.size(Val::Px(W), Val::Px(H))
                .shrink(0.0)
                .margin([4.0, 4.0, 2.0, 4.0])
                .bg(Color::hex(0x14171c))
        })
        .children(kids)
}

pub fn section(ed: &Editor, ui: &OrbitUi) -> Vec<El> {
    let mut out = Vec::new();
    out.push(heading("Orbit"));
    out.extend(chips(ORBITS.iter().enumerate().map(|(i, o)| {
        (o.name.to_string(), format!("vc.ocase:{i}"), i == ui.case)
    })));
    out.push(heading("Sun above the orbit plane (beta angle)"));
    out.extend(chips(BETAS.iter().map(|&b| {
        (
            format!("{b:.0}°"),
            format!("vc.obeta:{b}"),
            (b - ui.beta).abs() < 0.5,
        )
    })));
    out.push(heading("Solar wings"));
    out.extend(chips(Pointing::ALL.iter().map(|&p| {
        (
            p.name().to_string(),
            format!("vc.opoint:{p:?}"),
            p == ui.pointing,
        )
    })));

    let o = run(ed, ui);
    let case = &ORBITS[ui.case.min(ORBITS.len() - 1)];
    let body = &orbit_day::BODIES[case.body];
    out.push(picture(&o, body.radius_m / (body.radius_m + case.alt_m)));
    out.push(caption(format!(
        "{} round {} in {}, {} of it in the planet's shadow.",
        case.name,
        o.body,
        minutes(o.period_s),
        minutes(o.shadow_s)
    )));

    // Verdicts.
    let power = if o.used_wh <= 0.0 {
        ("Nothing aboard uses power.".to_string(), true)
    } else if let Some(t) = o.flat_at {
        (
            format!(
                "The batteries run flat {} into the flight: loads are shed until sunrise. \
                 More batteries or more wing.",
                minutes(t)
            ),
            false,
        )
    } else if o.made_wh < o.used_wh {
        (
            format!(
                "Makes {} an orbit but uses {}: the batteries drain orbit by orbit.",
                kwh(o.made_wh),
                kwh(o.used_wh)
            ),
            false,
        )
    } else {
        (
            format!(
                "Power holds: {} made and {} used an orbit, the batteries never below {:.0}%.",
                kwh(o.made_wh),
                kwh(o.used_wh),
                o.min_soc * 100.0
            ),
            o.min_soc > 0.2,
        )
    };
    out.push(verdict(power.0, power.1));
    if let Some((lo, hi)) = o.cabin {
        let ok = lo > 289.0 && hi < 300.0;
        let text = if hi >= 300.0 {
            format!(
                "The cabin overheats to {:.0} °C: the radiators can't carry the heat away. \
                 More radiator.",
                c(hi)
            )
        } else if lo <= 289.0 {
            format!(
                "The cabin falls to {:.0} °C even with the heaters on: more blanket or more \
                 power.",
                c(lo)
            )
        } else if o.heater_wh > 1.0 {
            format!(
                "The cabin stays {:.0} to {:.0} °C; heaters use {} an orbit to keep it warm.",
                c(lo),
                c(hi),
                kwh(o.heater_wh)
            )
        } else {
            format!(
                "The cabin stays {:.0} to {:.0} °C: the loop carries the crew's and the \
                 equipment's heat to the radiators.",
                c(lo),
                c(hi)
            )
        };
        out.push(verdict(text, ok));
    }

    // The thermal camera.
    out.push(heading("Thermal camera"));
    out.extend(chips(
        [
            ("Off", "vc.othermal:off", ed.thermal.is_none()),
            ("Orbit noon", "vc.othermal:noon", ed.thermal == Some(true)),
            (
                "End of the night",
                "vc.othermal:dawn",
                ed.thermal == Some(false),
            ),
        ]
        .into_iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c)),
    ));
    out.push(strip(
        &(0..32)
            .map(|i| {
                let k = COLD_K + (HOT_K - COLD_K) * i as f32 / 31.0;
                (11.0, orbit_day::iron(k, COLD_K, HOT_K))
            })
            .collect::<Vec<_>>(),
        10.0,
    ));
    out.push(axis(
        format!("{:.0} °C", c(COLD_K)),
        format!("+{:.0} °C", c(HOT_K)),
    ));

    // Over the orbits.
    const N: usize = 108;
    let cols = |f: &dyn Fn(&orbit_day::Sample) -> (f32, u32)| -> Vec<(f32, u32)> {
        let n = o.samples.len().max(1);
        (0..N)
            .map(|i| f(&o.samples[(i * n / N).min(n - 1)]))
            .collect()
    };
    out.push(heading("Sunlight and solar power"));
    let peak = o
        .samples
        .iter()
        .map(|s| s.solar_w.max(s.load_w))
        .fold(1.0f32, f32::max);
    out.push(chart(
        &cols(&|s| {
            if s.sunlit {
                (s.solar_w.max(peak * 0.02), 0xf2c14e)
            } else {
                (peak * 0.02, 0x3a4150)
            }
        }),
        peak,
        34.0,
    ));
    out.push(heading("Battery"));
    out.push(chart(
        &cols(&|s| {
            let col = if s.soc > 0.5 {
                0x2f9e5b
            } else if s.soc > 0.2 {
                0xd98a1b
            } else {
                0xc8452c
            };
            (s.soc.max(0.01), col)
        }),
        1.0,
        34.0,
    ));
    if o.cabin.is_some() {
        out.push(heading("Cabin temperature"));
        out.push(chart(
            &cols(&|s| {
                let col = if s.heater_w > 1.0 {
                    0x4f8fd0
                } else if s.cabin_k > 300.0 {
                    0xe0533a
                } else {
                    0x2f9e5b
                };
                // 10 °C at the bottom, 30 °C at the top.
                ((s.cabin_k - 283.15).max(0.3), col)
            }),
            20.0,
            28.0,
        ));
    }
    out.push(axis(
        "0".into(),
        format!("{} (3 orbits)", minutes(o.period_s * 3.0)),
    ));
    out.push(legend(&[
        ("sunlight", 0xf2c14e),
        ("shadow", 0x3a4150),
        ("heaters on", 0x4f8fd0),
    ]));

    // Parts.
    out.push(heading("Coldest and hottest"));
    let mut seen = Vec::new();
    for role in [Role::Panel, Role::Radiator, Role::Wall] {
        let (mut lo, mut hi, mut any) = (f32::MAX, f32::MIN, false);
        for (n, r) in o.nodes.iter().zip(&o.range) {
            if n.role == role {
                lo = lo.min(r.0);
                hi = hi.max(r.1);
                any = true;
            }
        }
        if any {
            let name = match role {
                Role::Panel => "Solar wings",
                Role::Radiator => "Radiators",
                _ => "Module skins",
            };
            out.push(row(name, format!("{:.0} to {:.0} °C", c(lo), c(hi))));
            seen.push(role);
        }
    }
    let mut plain: Vec<(usize, f32)> = o
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.role == Role::Plain)
        .map(|(i, _)| (i, o.range[i].1 - o.range[i].0))
        .collect();
    plain.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, _) in plain.into_iter().take(3) {
        let n = &o.nodes[i];
        out.push(row(
            n.kind.name(),
            format!("{:.0} to {:.0} °C", c(o.range[i].0), c(o.range[i].1)),
        ));
    }
    out.push(caption(
        "Sunlit parts bake and shaded ones freeze within minutes: a thin solar wing swings \
         over 100 °C each orbit, a heavy module barely moves.",
    ));
    out
}

fn verdict(text: String, ok: bool) -> El {
    El::text(text).class("caption").with_style(move |s| {
        s.margin([6.0, 4.0, 2.0, 4.0])
            .bg(Color::hex(if ok { 0x173524 } else { 0x3d1a16 }))
    })
}

/// Paints every part with its temperature while the thermal camera is on (after each
/// rebuild; the next rebuild brings the paint back).
pub fn thermal_paint(
    editor: Res<Editor>,
    ui: Option<Res<CreatorUi>>,
    cams: Query<&Camera>,
    mut parts: Query<(&CraftVisual, &mut MeshRenderer)>,
    mut last: Local<Option<(u64, OrbitUi, Option<bool>)>>,
) {
    let orbit = ui.map_or_else(OrbitUi::from_args, |u| u.orbit.clone());
    let key = (editor.built, orbit.clone(), editor.thermal);
    if last.as_ref() == Some(&key) {
        return;
    }
    let Some(noon) = editor.thermal else {
        *last = Some(key);
        return;
    };
    if editor.solo() || parts.is_empty() {
        return;
    }
    *last = Some(key);
    let o = run(&editor, &orbit);
    let temps: BTreeMap<u32, f32> = o.temps(noon);
    let lum = crate::entry::mid_grey(&cams);
    for (tag, mut r) in &mut parts {
        let Some(&k) = temps.get(&tag.source) else {
            continue;
        };
        let hex = orbit_day::iron(k, COLD_K, HOT_K);
        let rgb = [(hex >> 16) & 0xff, (hex >> 8) & 0xff, hex & 0xff].map(|v| v as f32 / 255.0);
        let lin = rgb.map(|v| v.powf(2.2));
        let mut m = StandardMaterial::hex(hex).with_roughness(0.8);
        m.metallic = 0.0;
        r.material = m.with_emissive(lin, lum * 2.5).into();
    }
    tracing::info!(
        "thermal camera ({}): {} parts, {:.0}..{:.0} K",
        if noon { "noon" } else { "end of night" },
        temps.len(),
        temps.values().fold(f32::MAX, |a, &b| a.min(b)),
        temps.values().fold(f32::MIN, |a, &b| a.max(b))
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_tab_reads_its_orbit() {
        let ed = Editor::new("orbital_station");
        let o = run(&ed, &OrbitUi::default());
        assert!(o.power_ok());
        assert!(o.samples.len() >= 300, "{} samples", o.samples.len());
        let noon = o.temps(true);
        let dawn = o.temps(false);
        let wing = o.nodes.iter().find(|n| n.role == Role::Panel).unwrap().part;
        assert!(
            noon[&wing] > dawn[&wing] + 80.0,
            "{} vs {}",
            noon[&wing],
            dawn[&wing]
        );
    }
}
