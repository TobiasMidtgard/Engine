//! Power and heat around an orbit: the craft flown round a few orbits of a planet or moon,
//! minute by minute, in and out of the planet's shadow.
//!
//! - **Sunlight**: the orbit seen edge-on to the Sun at a beta angle β (the Sun's height
//!   above the orbit plane); the craft is in shadow where it is behind the planet and within
//!   a planet radius of the Sun line (cylindrical shadow). A 420 km orbit at β = 0 spends
//!   about 36 of its 92 minutes in shadow; above β ≈ 70° none.
//! - **Electricity**: solar wings pointed at the Sun on two joints, on one (losing cos β), or
//!   fixed facing away from the planet; cells lose about 0.45 % per kelvin above 28 °C. The
//!   batteries take the surplus and carry the load in shadow (95 % each way).
//! - **Heat**: every part is a thermal node: sunlight, light reflected off the planet
//!   (albedo) and its infrared, absorbed by the part's paint, radiated away from its surface
//!   (εσT⁴), joined to its parent by its mounting. Pressurised modules hold a cabin: crew and
//!   equipment heat it, the walls leak a little through their blankets, a pumped loop carries
//!   the rest to the radiators when it passes 21 °C, heaters keep it above 18 °C and draw on
//!   the batteries to do it.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use super::catalog::PartKind;
use super::geometry::Form;
use super::resolve::Placed;
use super::systems::{self, SOLAR_CONSTANT};
use super::{CraftDesign, physics};

const SIGMA: f32 = 5.670_374e-8;
/// Cabin set points, K: the loop starts cooling above, the heaters start below.
pub const COOL_K: f32 = 294.15;
pub const HEAT_K: f32 = 291.15;

/// Something to orbit.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub name: &'static str,
    pub radius_m: f32,
    pub mu: f64,
    /// Sunlight there, W/m².
    pub flux: f32,
    /// Share of sunlight its surface sends back.
    pub albedo: f32,
    /// Infrared from its surface under the Sun and on its night side, W/m².
    pub ir_day: f32,
    pub ir_night: f32,
}

pub const BODIES: [Body; 3] = [
    Body {
        name: "Earth",
        radius_m: 6_371_000.0,
        mu: 3.986_004e14,
        flux: SOLAR_CONSTANT,
        albedo: 0.30,
        // Clouds and air even it out, day and night.
        ir_day: 237.0,
        ir_night: 237.0,
    },
    Body {
        name: "Moon",
        radius_m: 1_737_400.0,
        mu: 4.904_9e12,
        flux: SOLAR_CONSTANT,
        albedo: 0.12,
        // Bare rock: 390 K under the Sun, 100 K at night.
        ir_day: 1_200.0,
        ir_night: 5.0,
    },
    Body {
        name: "Mars",
        radius_m: 3_389_500.0,
        mu: 4.282_8e13,
        flux: 589.0,
        albedo: 0.25,
        ir_day: 400.0,
        ir_night: 40.0,
    },
];

/// An orbit to fly: a name, the body, its height (m) and the beta angle it usually sees.
#[derive(Debug, Clone, Copy)]
pub struct OrbitCase {
    pub name: &'static str,
    pub body: usize,
    pub alt_m: f32,
    pub beta_deg: f32,
}

pub const ORBITS: [OrbitCase; 5] = [
    OrbitCase {
        name: "Station orbit · 420 km",
        body: 0,
        alt_m: 420e3,
        beta_deg: 0.0,
    },
    OrbitCase {
        name: "Dawn-dusk · 700 km",
        body: 0,
        alt_m: 700e3,
        beta_deg: 85.0,
    },
    OrbitCase {
        name: "Geostationary",
        body: 0,
        alt_m: 35_786e3,
        beta_deg: 0.0,
    },
    OrbitCase {
        name: "Low lunar · 100 km",
        body: 1,
        alt_m: 100e3,
        beta_deg: 0.0,
    },
    OrbitCase {
        name: "Low Mars · 300 km",
        body: 2,
        alt_m: 300e3,
        beta_deg: 0.0,
    },
];

/// Beta angles offered, degrees.
pub const BETAS: [f32; 7] = [0.0, 20.0, 40.0, 55.0, 65.0, 75.0, 85.0];

/// How the solar wings point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointing {
    /// Two joints: always square to the Sun.
    #[default]
    Tracking,
    /// One joint turning with the orbit: off by the beta angle.
    OneAxis,
    /// Fixed, facing away from the planet.
    Fixed,
}

impl Pointing {
    pub const ALL: [Pointing; 3] = [Pointing::Tracking, Pointing::OneAxis, Pointing::Fixed];
    pub fn name(self) -> &'static str {
        match self {
            Pointing::Tracking => "Track the Sun",
            Pointing::OneAxis => "One joint",
            Pointing::Fixed => "Fixed",
        }
    }
}

/// What a part does thermally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Solar wing: sunlit on its cells, radiating from both faces.
    Panel,
    /// Radiator: edge-on to the Sun, both faces radiating the loop's heat.
    Radiator,
    /// Pressurised module's outer blanket, over the cabin.
    Wall,
    Plain,
}

/// One part (all its copies) as a thermal node.
#[derive(Debug, Clone)]
pub struct Node {
    pub part: u32,
    pub kind: PartKind,
    pub role: Role,
    pub copies: u32,
    /// Area it radiates from, m² (all copies).
    pub emit_m2: f32,
    /// Area it shows the Sun when not pointed, m².
    pub sun_m2: f32,
    pub cap_j_k: f32,
    pub alpha: f32,
    pub eps: f32,
    /// Parent node index and the conductance of the mounting, W/K.
    pub parent: Option<(usize, f32)>,
    /// Electric power at 1 AU square to the Sun (solar wings), W.
    pub solar_w: f32,
}

/// One moment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sample {
    pub t: f32,
    pub sunlit: bool,
    pub solar_w: f32,
    pub load_w: f32,
    pub heater_w: f32,
    /// Battery charge, 0..1.
    pub soc: f32,
    pub cabin_k: f32,
    pub panel_k: f32,
    pub radiator_k: f32,
}

/// The flight round the orbits.
#[derive(Debug, Clone)]
pub struct OrbitDay {
    pub body: &'static str,
    pub period_s: f32,
    /// Shadow per orbit, s.
    pub shadow_s: f32,
    pub samples: Vec<Sample>,
    pub battery_wh: f32,
    pub min_soc: f32,
    /// When the batteries ran flat, s from the start (loads shed).
    pub flat_at: Option<f32>,
    /// Energy made and used per orbit, Wh.
    pub made_wh: f32,
    pub used_wh: f32,
    pub heater_wh: f32,
    /// Cabin temperature range, K (`None`: no cabin).
    pub cabin: Option<(f32, f32)>,
    pub nodes: Vec<Node>,
    /// Each node's coldest and hottest, K.
    pub range: Vec<(f32, f32)>,
    /// Each node at orbit noon and at the end of the night, K.
    pub noon: Vec<f32>,
    pub dawn: Vec<f32>,
}

impl OrbitDay {
    /// Every part's temperature at a moment (noon or the end of the night), by part id.
    pub fn temps(&self, noon: bool) -> BTreeMap<u32, f32> {
        let t = if noon { &self.noon } else { &self.dawn };
        self.nodes
            .iter()
            .zip(t)
            .map(|(n, &k)| (n.part, k))
            .collect()
    }
    /// Whether the power holds up.
    pub fn power_ok(&self) -> bool {
        self.flat_at.is_none() && self.min_soc > 0.2
    }
}

/// Solar absorptivity of a paint colour: white about 0.25, black 0.95.
pub fn absorptivity(rgb: u32) -> f32 {
    let c = [(rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff].map(|v| v as f32 / 255.0);
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    0.95 - 0.72 * lum
}

/// The thermal nodes of a design, one per part.
pub fn nodes(design: &CraftDesign, placed: &[Placed]) -> Vec<Node> {
    let mut order: Vec<u32> = Vec::new();
    let mut by_part: BTreeMap<u32, Vec<&Placed>> = BTreeMap::new();
    for p in placed {
        if !by_part.contains_key(&p.source) {
            order.push(p.source);
        }
        by_part.entry(p.source).or_default().push(p);
    }
    let index: BTreeMap<u32, usize> = order.iter().enumerate().map(|(i, &s)| (s, i)).collect();
    order
        .iter()
        .map(|id| {
            let copies = &by_part[id];
            let p = copies[0];
            let n = copies.len() as f32;
            let s = systems::part_systems(p.kind, &p.params);
            let mat = p.params.material.as_ref();
            let colour = p.color.unwrap_or_else(|| design.livery.slot(p.paint));
            let mass = physics::mass(p.kind, &p.params).dry_kg.max(1.0);
            let c = mat.map_or(900.0, |m| m.specific_heat.max(100.0));
            let (role, emit, sun, alpha, eps) = match p.kind {
                PartKind::SolarPanel => {
                    let a = p.params.get("area");
                    (Role::Panel, 2.0 * a, a, 0.92, 0.82)
                }
                PartKind::Radiator => {
                    let a = p.params.get("area");
                    (Role::Radiator, 2.0 * a, 0.05 * a, 0.2, 0.9)
                }
                _ => {
                    let a = Form::of(p.kind, &p.params).area().max(0.05);
                    let role = if s.pressurized_m3 > 0.0 {
                        Role::Wall
                    } else {
                        Role::Plain
                    };
                    // Pressurised modules wear white blankets; the rest their paint.
                    let alpha = if role == Role::Wall {
                        absorptivity(colour).min(0.35)
                    } else {
                        absorptivity(colour)
                    };
                    (role, a, a * 0.25, alpha, mat.map_or(0.85, |m| m.emissivity))
                }
            };
            let parent = p.parent.and_then(|pi| {
                let src = placed.get(pi)?.source;
                // Bolted joints: a couple of watts per kelvin per copy.
                index.get(&src).map(|&i| (i, 2.0 * n))
            });
            Node {
                part: *id,
                kind: p.kind,
                role,
                copies: copies.len() as u32,
                emit_m2: emit * n,
                sun_m2: sun * n,
                cap_j_k: mass * c * n,
                alpha,
                eps: eps.clamp(0.02, 1.0),
                parent,
                solar_w: s.solar_w * n,
            }
        })
        .collect()
}

/// Fly `orbits` orbits (after one to settle) and report.
pub fn simulate(
    design: &CraftDesign,
    placed: &[Placed],
    case: &OrbitCase,
    beta_deg: f32,
    pointing: Pointing,
) -> OrbitDay {
    let body = &BODIES[case.body.min(BODIES.len() - 1)];
    let rep = systems::report(design, placed, 1.0);
    let nodes = nodes(design, placed);
    let rr = body.radius_m + case.alt_m;
    let period = (TAU as f64 * ((rr as f64).powi(3) / body.mu).sqrt()) as f32;
    let beta = beta_deg.to_radians();
    let sun = [beta.cos(), 0.0, beta.sin()];
    // Average view of the planet from a body's surface.
    let view = 0.5 * (1.0 - (1.0 - (body.radius_m / rr).powi(2)).max(0.0).sqrt());
    let flux = body.flux;

    let crew = rep.crew_seats;
    let volume = rep.pressurized_m3;
    let cabin_cap = volume * (1.2 * 1_005.0 + 40.0 * 900.0);
    let has_cabin = volume > 0.5;
    let radiator_w: f32 = placed
        .iter()
        .map(|p| systems::part_systems(p.kind, &p.params).radiator_w)
        .sum();
    // The loop carries the radiators' rating at a 20 K difference.
    let loop_ua = radiator_w / 20.0;
    let rad_area: f32 = nodes
        .iter()
        .filter(|n| n.role == Role::Radiator)
        .map(|n| n.emit_m2)
        .sum();
    let wall_area: f32 = nodes
        .iter()
        .filter(|n| n.role == Role::Wall)
        .map(|n| n.emit_m2)
        .sum();
    // Multi-layer blankets let about 0.05 W/m²K through, seams and fittings included.
    let wall_g = 0.05;
    let heater_max = (60.0 * volume).max(500.0);
    let plant_heat: f32 = placed
        .iter()
        .map(|p| systems::part_systems(p.kind, &p.params).plant_heat_w)
        .sum();
    let other_solar =
        (rep.power_sun_w - rep.power_shade_w - nodes.iter().map(|n| n.solar_w).sum::<f32>())
            .max(0.0);

    // Start each node near its orbit-average balance.
    let mut temp: Vec<f32> = nodes
        .iter()
        .map(|n| {
            let absorbed = n.alpha * flux * n.sun_m2 * 0.65
                + n.emit_m2
                    * view
                    * (n.eps * body.ir_night.max(body.ir_day * 0.3)
                        + n.alpha * flux * body.albedo * 0.3);
            (absorbed / (n.eps * SIGMA * n.emit_m2).max(1e-6))
                .powf(0.25)
                .clamp(120.0, 400.0)
        })
        .collect();
    let mut cabin = 295.0f32;
    let mut soc = 1.0f32;
    let battery = rep.battery_wh.max(0.0);

    let dt = (period / 600.0).min(10.0);
    let settle = 1.0;
    let orbits = 3.0;
    let end = period * (settle + orbits);
    let record_every = period / 120.0;
    let mut next_record = period * settle;
    let mut t = 0.0f32;
    let mut out = OrbitDay {
        body: body.name,
        period_s: period,
        shadow_s: 0.0,
        samples: Vec::new(),
        battery_wh: battery,
        min_soc: 1.0,
        flat_at: None,
        made_wh: 0.0,
        used_wh: 0.0,
        heater_wh: 0.0,
        cabin: has_cabin.then_some((f32::MAX, f32::MIN)),
        range: vec![(f32::MAX, f32::MIN); nodes.len()],
        noon: temp.clone(),
        dawn: temp.clone(),
        nodes: Vec::new(),
    };
    let mut was_lit = true;
    let mut dq = vec![0.0f32; nodes.len()];
    while t < end {
        let theta = TAU * t / period;
        let pos = [theta.cos(), theta.sin(), 0.0];
        let along = pos[0] * sun[0] + pos[1] * sun[1] + pos[2] * sun[2];
        let off = ((1.0 - along * along).max(0.0)).sqrt() * rr;
        let lit = !(along < 0.0 && off < body.radius_m);
        let day = along.max(0.0);
        let ir = body.ir_night + (body.ir_day - body.ir_night) * day;
        let recording = t >= period * settle;

        // Electricity.
        let point = match pointing {
            Pointing::Tracking => 1.0,
            Pointing::OneAxis => beta.cos().abs(),
            Pointing::Fixed => along.max(0.0),
        };
        let mut solar = 0.0;
        let mut panel_k = 0.0;
        let mut panel_n = 0.0;
        for (i, n) in nodes.iter().enumerate() {
            if n.role == Role::Panel {
                panel_k += temp[i] * n.emit_m2;
                panel_n += n.emit_m2;
                if lit {
                    let derate = (1.0 - 0.0045 * (temp[i] - 301.0)).clamp(0.5, 1.15);
                    solar += n.solar_w * flux / SOLAR_CONSTANT * point * derate;
                }
            }
        }
        if lit {
            solar += other_solar * flux / SOLAR_CONSTANT * 0.5;
        }
        let made = solar + rep.power_shade_w;

        // The cabin.
        let mut heater = 0.0;
        let mut to_loop = 0.0;
        let mut wall_flow = 0.0;
        if has_cabin {
            let wall_k = mean(&nodes, &temp, Role::Wall).unwrap_or(250.0);
            wall_flow = wall_g * wall_area * (cabin - wall_k);
            let rad_k = mean(&nodes, &temp, Role::Radiator).unwrap_or(250.0);
            let valve = ((cabin - COOL_K) / 1.5).clamp(0.0, 1.0);
            to_loop = (valve * loop_ua * (cabin - rad_k)).max(0.0);
            if cabin < HEAT_K {
                heater = ((HEAT_K - cabin) * 2_000.0).min(heater_max);
            }
        }
        let flat = battery <= 0.0 || soc <= 0.0;
        // Flat batteries in shadow: everything not essential is shed.
        let shed = if flat && made < rep.draw_w + heater {
            (made / (rep.draw_w + heater).max(1.0)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let load = (rep.draw_w + heater) * shed;
        heater *= shed;
        let net = made - load;
        if battery > 0.0 {
            let dsoc = if net > 0.0 { net * 0.95 } else { net / 0.95 } * dt / 3_600.0 / battery;
            soc = (soc + dsoc).clamp(0.0, 1.0);
        }
        if recording && shed < 0.999 && out.flat_at.is_none() {
            out.flat_at = Some(t - period * settle);
        }
        let internal = load + crew * 100.0;
        if has_cabin {
            cabin += (internal - to_loop - wall_flow) * dt / cabin_cap.max(1.0);
        }

        // Every node's heat.
        for (i, n) in nodes.iter().enumerate() {
            let sun_area = match n.role {
                Role::Panel => n.sun_m2 * point,
                _ => n.sun_m2,
            };
            let mut q = 0.0;
            if lit {
                q += n.alpha * flux * sun_area;
            }
            q += n.emit_m2 * view * (n.eps * ir + n.alpha * flux * body.albedo * day);
            q -= n.eps * SIGMA * n.emit_m2 * temp[i].powi(4);
            match n.role {
                // What the cells turn into electricity leaves as power.
                Role::Panel if lit => {
                    let derate = (1.0 - 0.0045 * (temp[i] - 301.0)).clamp(0.5, 1.15);
                    q -= n.solar_w * flux / SOLAR_CONSTANT * point * derate;
                }
                Role::Radiator if rad_area > 0.0 => {
                    q += (to_loop + plant_heat) * n.emit_m2 / rad_area;
                }
                Role::Wall if wall_area > 0.0 => q += wall_flow * n.emit_m2 / wall_area,
                _ => {}
            }
            // With no cabin, the electronics warm the first part (the bus).
            if !has_cabin && i == 0 {
                q += internal + if rad_area > 0.0 { 0.0 } else { plant_heat };
            }
            dq[i] = q;
        }
        for (i, n) in nodes.iter().enumerate() {
            if let Some((p, g)) = n.parent {
                let f = g * (temp[p] - temp[i]);
                dq[i] += f;
                dq[p] -= f;
            }
        }
        for (i, n) in nodes.iter().enumerate() {
            temp[i] = (temp[i] + dq[i] * dt / n.cap_j_k.max(1.0)).clamp(3.0, 3_000.0);
        }

        if recording {
            if !lit {
                out.shadow_s += dt / orbits;
            }
            out.made_wh += made * dt / 3_600.0 / orbits;
            out.used_wh += load * dt / 3_600.0 / orbits;
            out.heater_wh += heater * dt / 3_600.0 / orbits;
            out.min_soc = out.min_soc.min(if battery > 0.0 { soc } else { 0.0 });
            if let Some((lo, hi)) = &mut out.cabin {
                *lo = lo.min(cabin);
                *hi = hi.max(cabin);
            }
            for (i, r) in out.range.iter_mut().enumerate() {
                r.0 = r.0.min(temp[i]);
                r.1 = r.1.max(temp[i]);
            }
            let last = t >= end - period;
            let phase = theta.rem_euclid(TAU);
            // Noon of the last orbit, and the moment it comes out of shadow (or midnight).
            if last && (phase < TAU * dt / period) {
                out.noon = temp.clone();
            }
            if last
                && ((!was_lit && lit)
                    || (out.shadow_s == 0.0 && (phase - PI).abs() < PI * dt / period))
            {
                out.dawn = temp.clone();
            }
            if t >= next_record {
                next_record += record_every;
                out.samples.push(Sample {
                    t: t - period * settle,
                    sunlit: lit,
                    solar_w: solar,
                    load_w: load,
                    heater_w: heater,
                    soc,
                    cabin_k: cabin,
                    panel_k: if panel_n > 0.0 {
                        panel_k / panel_n
                    } else {
                        0.0
                    },
                    radiator_k: mean(&nodes, &temp, Role::Radiator).unwrap_or(0.0),
                });
            }
        }
        was_lit = lit;
        t += dt;
    }
    if out.cabin.is_some_and(|c| c.0 > c.1) {
        out.cabin = None;
    }
    out.nodes = nodes;
    out
}

fn mean(nodes: &[Node], temp: &[f32], role: Role) -> Option<f32> {
    let (mut s, mut w) = (0.0, 0.0);
    for (n, t) in nodes.iter().zip(temp) {
        if n.role == role {
            s += t * n.emit_m2;
            w += n.emit_m2;
        }
    }
    (w > 0.0).then(|| s / w)
}

/// The colour a thermal camera shows for `k` (iron: black, purple, red, orange, yellow,
/// white) between `lo` and `hi`.
pub fn iron(k: f32, lo: f32, hi: f32) -> u32 {
    let f = ((k - lo) / (hi - lo)).clamp(0.0, 1.0);
    const STOPS: [(f32, [f32; 3]); 7] = [
        (0.0, [0.02, 0.02, 0.08]),
        (0.18, [0.22, 0.05, 0.45]),
        (0.36, [0.62, 0.05, 0.55]),
        (0.55, [0.92, 0.22, 0.12]),
        (0.72, [0.98, 0.55, 0.05]),
        (0.88, [1.0, 0.86, 0.2]),
        (1.0, [1.0, 1.0, 0.92]),
    ];
    let mut c = STOPS[6].1;
    for w in STOPS.windows(2) {
        if f <= w[1].0 {
            let t = (f - w[0].0) / (w[1].0 - w[0].0);
            c = [0, 1, 2].map(|i| w[0].1[i] + (w[1].1[i] - w[0].1[i]) * t);
            break;
        }
    }
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u32);
    (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{presets, resolve};

    fn station(case: usize, beta: f32, pointing: Pointing) -> OrbitDay {
        let d = presets::orbital_station();
        let placed = resolve(&d);
        simulate(&d, &placed, &ORBITS[case], beta, pointing)
    }

    #[test]
    fn a_station_orbit_is_92_minutes_with_36_in_shadow() {
        let o = station(0, 0.0, Pointing::Tracking);
        let min = o.period_s / 60.0;
        assert!((91.0..94.5).contains(&min), "period {min:.1} min");
        let shadow = o.shadow_s / 60.0;
        assert!((33.0..38.0).contains(&shadow), "shadow {shadow:.1} min");
        // High beta: the orbit rides the terminator in sunlight.
        let o = station(0, 75.0, Pointing::Tracking);
        assert!(o.shadow_s < 1.0, "shadow {} s at β 75°", o.shadow_s);
    }

    #[test]
    fn solar_wings_bake_in_sun_and_freeze_in_shadow() {
        let o = station(0, 0.0, Pointing::Tracking);
        let (i, _) = o
            .nodes
            .iter()
            .enumerate()
            .find(|(_, n)| n.role == Role::Panel)
            .unwrap();
        let (lo, hi) = o.range[i];
        // ISS arrays run about +60 to +80 °C in sun and fall below −70 °C in shadow.
        assert!((310.0..380.0).contains(&hi), "wing hottest {hi:.0} K");
        assert!(lo < 220.0, "wing coldest {lo:.0} K");
    }

    #[test]
    fn the_station_keeps_its_power_and_its_cabin() {
        let o = station(0, 0.0, Pointing::Tracking);
        assert!(o.power_ok(), "battery down to {:.0}%", o.min_soc * 100.0);
        let (lo, hi) = o.cabin.expect("a cabin");
        assert!(lo > 289.0 && hi < 300.0, "cabin {lo:.1}..{hi:.1} K");
        eprintln!(
            "cabin {lo:.1}..{hi:.1} heaters {:.0} Wh made {:.0} used {:.0} soc {:.2}",
            o.heater_wh, o.made_wh, o.used_wh, o.min_soc
        );
    }

    #[test]
    fn fixed_wings_make_less_than_tracking_ones() {
        let a = station(0, 0.0, Pointing::Tracking);
        let b = station(0, 0.0, Pointing::Fixed);
        let c = station(0, 55.0, Pointing::OneAxis);
        // Facing straight up they see the Sun square on only at noon: about half.
        assert!(
            b.made_wh < 0.65 * a.made_wh,
            "{} vs {}",
            b.made_wh,
            a.made_wh
        );
        assert!(c.made_wh < a.made_wh, "one joint at β 55° loses cos β");
    }

    #[test]
    fn without_batteries_the_lights_go_out() {
        let mut d = presets::orbital_station();
        d.parts.retain(|p| p.part != PartKind::Battery);
        let placed = resolve(&d);
        let o = simulate(&d, &placed, &ORBITS[0], 0.0, Pointing::Tracking);
        assert!(!o.power_ok());
        let _ = resolve::bounds(&placed);
    }
}
