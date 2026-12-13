//! The electrical network: a main bus at one voltage, and a cable from it to every part that
//! makes, stores or uses power, sized the way an electrical engineer sizes it.
//!
//! - The bus sits at the biggest battery (else the biggest power source, else the root part).
//!   Each cable runs from its part to the bus along the structure (part to parent, up to the
//!   part both hang on, and down again), with 15 % slack for routing.
//! - Current is power over voltage. A cable must carry it without overheating (4 A/mm² in
//!   vacuum or a sealed bundle, 6 A/mm² in air) and without dropping more than 3 % of the
//!   bus voltage on the way (2 % from a power source). The bigger of the two sets its size,
//!   rounded up to a standard metric size; past 240 mm² cables run in parallel.
//! - Spacecraft run a separate return wire for every feed (so the current loop is twice the
//!   length); cars, boats and planes return through their metal frame.
//! - Copper weighs 8.96 t/m³ and resists 1.72 × 10⁻⁸ Ω·m (×1.2 warm); aluminium 2.7 t/m³ and
//!   2.82 × 10⁻⁸; insulation, connectors and clamps add 40 % to the metal. Loss is I²R.
//!
//! So power at low voltage costs copper: the ISS's 120 V secondary bus moves about 80 kW,
//! which at a car's 12 V would need ten times the current, a hundred times the cable mass for
//! the same drop. That is why electric cars went to 400 and 800 V.

use engine_core::math::Vec3;

use super::catalog::PartKind;
use super::engine::{self, Family};
use super::resolve::Placed;
use super::systems::part_systems;
use super::{CraftDesign, CraftKind};

/// Bus voltages to choose from: (volts, what uses it).
pub const VOLTAGES: [(f32, &str); 6] = [
    (12.0, "classic car"),
    (28.0, "aircraft and spacecraft"),
    (48.0, "mild hybrid"),
    (120.0, "ISS secondary bus"),
    (400.0, "electric car"),
    (800.0, "fast-charging car"),
];

/// Standard metric cable sizes, mm².
const SIZES: [f32; 19] = [
    0.35, 0.5, 0.75, 1.0, 1.5, 2.5, 4.0, 6.0, 10.0, 16.0, 25.0, 35.0, 50.0, 70.0, 95.0, 120.0,
    150.0, 185.0, 240.0,
];
/// Insulation, connectors and clamps over the metal.
const HARNESS: f32 = 1.4;
/// Routing slack over the straight path along the structure.
const SLACK: f32 = 1.15;

/// A conductor metal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conductor {
    pub name: &'static str,
    /// kg/m³.
    pub density: f32,
    /// Ω·m, warm.
    pub resistivity: f32,
    /// Most current it carries per mm² without overheating, in air (vacuum takes 2/3).
    pub amps_mm2: f32,
}

pub const CONDUCTORS: [Conductor; 3] = [
    Conductor {
        name: "Copper",
        density: 8_960.0,
        resistivity: 1.72e-8 * 1.2,
        amps_mm2: 6.0,
    },
    Conductor {
        name: "Aluminium",
        density: 2_700.0,
        resistivity: 2.82e-8 * 1.2,
        amps_mm2: 4.7,
    },
    // The exotic room-temperature superconductor: no resistance, so no drop and no loss; it
    // is sized only by the critical current of its tape, and it is mostly insulation.
    Conductor {
        name: "Cryocore",
        density: 5_100.0,
        resistivity: 0.0,
        amps_mm2: 150.0,
    },
];

/// What a cable feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Solar wings, a power plant, an alternator.
    Source,
    /// Batteries.
    Store,
    /// Everything that uses power.
    Load,
    /// An electric drive motor.
    Drive,
}

/// One cable.
#[derive(Debug, Clone, PartialEq)]
pub struct Cable {
    /// Index of its part in the placed list.
    pub part: usize,
    pub name: String,
    pub role: Role,
    pub power_w: f32,
    pub current_a: f32,
    /// One way, m.
    pub length_m: f32,
    /// Feed and return wires (1 with a frame return).
    pub wires: u32,
    /// Size of each run, mm², and runs in parallel.
    pub area_mm2: f32,
    pub runs: u32,
    pub mass_kg: f32,
    pub loss_w: f32,
    /// Share of the bus voltage lost on the way.
    pub drop: f32,
    /// Its route along the structure, craft frame, from the part to the bus.
    pub path: Vec<Vec3>,
}

/// The whole network.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Net {
    pub volts: f32,
    pub conductor: usize,
    /// Placed index of the part the bus sits in.
    pub hub: usize,
    pub hub_name: String,
    /// The bus's position, craft frame.
    pub hub_at: Vec3,
    pub cables: Vec<Cable>,
    pub mass_kg: f32,
    pub loss_w: f32,
    pub load_w: f32,
    pub source_w: f32,
}

impl Net {
    /// The heaviest current on any cable, A.
    pub fn peak_a(&self) -> f32 {
        self.cables.iter().map(|c| c.current_a).fold(0.0, f32::max)
    }

    /// Loss as a share of the power moved.
    pub fn loss_share(&self) -> f32 {
        self.loss_w / self.load_w.max(self.source_w).max(1.0)
    }
}

/// A part's name for the diagram.
fn name_of(p: &Placed) -> String {
    let def = p.kind.def().name;
    match p.kind {
        PartKind::SolarPanel => "Solar wing".into(),
        PartKind::Habitat => super::catalog::HABITATS
            .get(p.params.choice("kind"))
            .map_or(def.to_string(), |h| {
                let mut s = h.to_string();
                s[..1].make_ascii_uppercase();
                s
            }),
        _ => def.to_string(),
    }
}

/// An electric engine's power, W.
fn electric_w(p: &Placed) -> Option<(f32, f32)> {
    if !matches!(
        p.kind,
        PartKind::Motor | PartKind::Propeller | PartKind::Screw
    ) {
        return None;
    }
    let m = engine::model(p.kind, &p.params);
    (m.family == Family::Electric).then_some((m.peak_power_w, m.battery_kwh))
}

/// The voltage a craft would usually have: its electric drive's, else by its kind (a station
/// with real power gets the ISS's 120 V).
pub fn usual_voltage(design: &CraftDesign, placed: &[Placed]) -> f32 {
    if placed.iter().any(|p| electric_w(p).is_some()) {
        return placed
            .iter()
            .filter(|p| electric_w(p).is_some())
            .map(|p| p.params.get("voltage"))
            .fold(0.0, f32::max)
            .max(48.0);
    }
    let made: f32 = placed
        .iter()
        .map(|p| {
            let s = part_systems(p.kind, &p.params);
            s.solar_w + s.plant_w
        })
        .sum();
    match design.kind {
        CraftKind::Car => 12.0,
        CraftKind::Spaceship if made > 20_000.0 => 120.0,
        _ => 28.0,
    }
}

/// Size one cable.
fn size(
    current: f32,
    length: f32,
    wires: u32,
    volts: f32,
    allowed: f32,
    c: &Conductor,
    vacuum: bool,
) -> (f32, u32, f32, f32, f32) {
    let loop_m = length * wires as f32;
    let amps = c.amps_mm2 * if vacuum { 2.0 / 3.0 } else { 1.0 };
    let by_heat = current / amps;
    let by_drop = if c.resistivity > 0.0 {
        c.resistivity * loop_m * current / (allowed * volts) * 1.0e6
    } else {
        0.0
    };
    let need = by_heat.max(by_drop).max(SIZES[0]);
    let runs = (need / SIZES[SIZES.len() - 1]).ceil().max(1.0) as u32;
    let each = need / runs as f32;
    let area = SIZES
        .iter()
        .copied()
        .find(|s| *s >= each - 1e-4)
        .unwrap_or(SIZES[SIZES.len() - 1]);
    let total_m2 = area * runs as f32 * 1.0e-6;
    let r = c.resistivity * loop_m / total_m2;
    let loss = current * current * r;
    let drop = current * r / volts.max(1.0);
    let mass = c.density * total_m2 * loop_m * HARNESS;
    (area, runs, mass, loss, drop)
}

/// The lights, pumps, fans and electronics of a car, boat or plane that are not parts of
/// their own: (name, where, W), craft frame.
fn vehicle_loads(design: &CraftDesign, placed: &[Placed]) -> Vec<(&'static str, Vec3, f32)> {
    let Some(root) = placed.iter().position(|p| p.parent.is_none()) else {
        return Vec::new();
    };
    let (lo, hi) = placed[root].craft_bounds();
    let mid = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let at = |x: f32, y: f32, z: f32| mid + Vec3::new(x * half.x, y * half.y, z * half.z);
    match design.kind {
        CraftKind::Car => vec![
            ("Headlight", at(-0.7, 0.0, -0.95), 110.0),
            ("Headlight", at(0.7, 0.0, -0.95), 110.0),
            ("Engine bay", at(0.0, -0.1, -0.7), 420.0),
            ("Cabin", at(0.0, 0.2, 0.0), 480.0),
            ("Tail light", at(-0.75, 0.1, 0.97), 40.0),
            ("Tail light", at(0.75, 0.1, 0.97), 40.0),
        ],
        // A boat with a hull (a capsule afloat has its own systems).
        CraftKind::Boat if placed.iter().any(|p| p.kind == PartKind::Hull) => vec![
            ("Navigation lights", at(0.0, 0.8, -0.9), 75.0),
            ("Helm", at(0.0, 0.6, 0.0), 350.0),
            ("Bilge pump", at(0.0, -0.8, 0.8), 180.0),
            ("Cabin and pumps", at(0.0, 0.3, 0.3), 600.0),
        ],
        CraftKind::Plane | CraftKind::Airship => {
            let (alo, ahi) = super::resolve::bounds(placed);
            let tip_y = mid.y;
            vec![
                ("Avionics", at(0.0, 0.2, -0.45), 450.0),
                ("Landing light, pitot", at(0.0, -0.4, -0.85), 400.0),
                ("Navigation light", Vec3::new(alo.x, tip_y, mid.z), 60.0),
                ("Navigation light", Vec3::new(ahi.x, tip_y, mid.z), 60.0),
                ("Cabin and pumps", at(0.0, 0.0, 0.1), 350.0),
            ]
        }
        _ => Vec::new(),
    }
}

/// Wire the craft at `volts` in conductor `conductor` ([`CONDUCTORS`]).
pub fn wire(design: &CraftDesign, placed: &[Placed], volts: f32, conductor: usize) -> Net {
    let c = CONDUCTORS[conductor.min(CONDUCTORS.len() - 1)];
    let space = matches!(
        design.kind,
        CraftKind::Spaceship | CraftKind::Rocket | CraftKind::Missile
    );
    let wires = if space { 2 } else { 1 };
    // What every part makes, stores and uses (payload satellites have their own power).
    struct Node {
        part: usize,
        /// Where its cable starts if not at its part's centre.
        at: Option<Vec3>,
        name: String,
        role: Role,
        w: f32,
        store_wh: f32,
    }
    let mut nodes: Vec<Node> = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        let node = |role, w, store_wh| Node {
            part: i,
            at: None,
            name: name_of(p),
            role,
            w,
            store_wh,
        };
        if p.kind == PartKind::Satellite {
            continue;
        }
        if let Some((w, kwh)) = electric_w(p) {
            nodes.push(node(Role::Drive, w, kwh * 1000.0));
            continue;
        }
        let s = part_systems(p.kind, &p.params);
        if s.solar_w + s.plant_w > 0.0 {
            nodes.push(node(Role::Source, s.solar_w + s.plant_w, s.battery_wh));
        } else if p.kind == PartKind::Battery && s.battery_wh > 0.0 {
            nodes.push(node(Role::Store, 0.0, s.battery_wh));
        } else if s.draw_w > 0.0 {
            nodes.push(node(Role::Load, s.draw_w, s.battery_wh));
        }
    }
    // Cars, boats and planes: their lights, pumps and electronics, a starter battery, and an
    // alternator on a combustion engine to feed them.
    let extra = vehicle_loads(design, placed);
    if !extra.is_empty() {
        let root = placed.iter().position(|p| p.parent.is_none()).unwrap_or(0);
        let body: f32 = extra.iter().map(|e| e.2).sum();
        for (name, at, w) in &extra {
            nodes.push(Node {
                part: root,
                at: Some(*at),
                name: name.to_string(),
                role: Role::Load,
                w: *w,
                store_wh: 0.0,
            });
        }
        let has_source = nodes
            .iter()
            .any(|n| matches!(n.role, Role::Source | Role::Drive));
        let engine = placed.iter().position(|p| {
            matches!(
                p.kind,
                PartKind::Motor | PartKind::Propeller | PartKind::Jet | PartKind::Screw
            )
        });
        if !has_source && let Some(i) = engine {
            nodes.push(Node {
                part: i,
                at: None,
                name: "Alternator".into(),
                role: Role::Source,
                w: body * 1.3,
                store_wh: 0.0,
            });
            let (lo, hi) = placed[i].craft_bounds();
            nodes.push(Node {
                part: i,
                at: Some((lo + hi) * 0.5 + Vec3::new((hi.x - lo.x) * 0.3, 0.0, 0.0)),
                name: "Starter battery".into(),
                role: Role::Store,
                w: 0.0,
                store_wh: 0.7 * 12.0 * 60.0,
            });
        }
    }
    // The bus: at the biggest store, else the biggest source, else the root.
    let center = |i: usize| {
        let (lo, hi) = placed[i].craft_bounds();
        (lo + hi) * 0.5
    };
    let start = |n: &Node| n.at.unwrap_or_else(|| center(n.part));
    let hub_node = nodes
        .iter()
        .enumerate()
        .max_by(|a, b| {
            (a.1.store_wh, a.1.role == Role::Source, a.1.w)
                .partial_cmp(&(b.1.store_wh, b.1.role == Role::Source, b.1.w))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(k, _)| k);
    let hub = hub_node.map_or(0, |k| nodes[k].part);
    let chain = |mut i: usize| {
        let mut v = vec![i];
        while let Some(p) = placed[i].parent {
            v.push(p);
            i = p;
        }
        v
    };
    let mut net = Net {
        volts,
        conductor,
        hub,
        hub_name: hub_node.map(|k| nodes[k].name.clone()).unwrap_or_default(),
        hub_at: hub_node.map_or(Vec3::ZERO, |k| start(&nodes[k])),
        ..Default::default()
    };
    if placed.is_empty() {
        return net;
    }
    let hub_chain = chain(hub);
    let load_w: f32 = nodes
        .iter()
        .filter(|n| matches!(n.role, Role::Load | Role::Drive))
        .map(|n| n.w)
        .sum();
    for (k, n) in nodes.iter().enumerate() {
        // Along the structure to the part both hang on, then down to the bus.
        let up = chain(n.part);
        let meet = up.iter().position(|a| hub_chain.contains(a)).unwrap_or(0);
        let down = hub_chain.iter().position(|a| *a == up[meet]).unwrap_or(0);
        let mut path = vec![start(n)];
        path.extend(up[..=meet].iter().map(|&a| center(a)));
        path.extend(hub_chain[..down].iter().rev().map(|&a| center(a)));
        path.push(net.hub_at);
        path.dedup_by(|a, b| a.distance(*b) < 1e-3);
        if path.len() < 2 {
            path.push(net.hub_at + Vec3::Y * 0.01);
        }
        let straight: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let length = (straight * SLACK).max(if Some(k) == hub_node { 1.5 } else { 0.5 });
        // A store carries the whole load when nothing else makes power.
        let w = match n.role {
            Role::Store => load_w,
            _ => n.w,
        };
        let current = w / volts.max(1.0);
        let allowed = if n.role == Role::Source { 0.02 } else { 0.03 };
        let (area, runs, mass, loss, drop) =
            size(current, length, wires, volts, allowed, &c, space);
        net.mass_kg += mass;
        net.loss_w += loss;
        match n.role {
            Role::Source => net.source_w += w,
            Role::Load | Role::Drive => net.load_w += w,
            Role::Store => {}
        }
        net.cables.push(Cable {
            part: n.part,
            name: n.name.clone(),
            role: n.role,
            power_w: w,
            current_a: current,
            length_m: length,
            wires,
            area_mm2: area,
            runs,
            mass_kg: mass,
            loss_w: loss,
            drop,
            path,
        });
    }
    net
}

/// Wire the craft with its own choices ([`CraftDesign::power`]).
pub fn wire_design(design: &CraftDesign, placed: &[Placed]) -> Net {
    let v = if design.power.bus_v > 0.0 {
        design.power.bus_v
    } else {
        usual_voltage(design, placed)
    };
    wire(design, placed, v, design.power.conductor as usize)
}

/// Cable mass and loss at every bus voltage: (volts, kg, W).
pub fn sweep(design: &CraftDesign, placed: &[Placed], conductor: usize) -> Vec<(f32, f32, f32)> {
    VOLTAGES
        .iter()
        .map(|(v, _)| {
            let n = wire(design, placed, *v, conductor);
            (*v, n.mass_kg, n.loss_w)
        })
        .collect()
}

/// Fixed format for a cable size.
pub fn fmt_area(area: f32, runs: u32) -> String {
    let a = if area < 1.0 {
        format!("{area:.2} mm²")
    } else {
        format!("{area:.0} mm²")
    };
    if runs > 1 {
        format!("{runs} × {a}")
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{presets, resolve};

    #[test]
    fn a_cable_is_sized_by_heat_or_by_drop() {
        let cu = &CONDUCTORS[0];
        // 2 kW at 28 V over 2 m: 71 A, sized by heat (12 mm² → 16 mm²).
        let (a, runs, _, _, drop) = size(71.4, 2.0, 1, 28.0, 0.03, cu, false);
        assert_eq!((a, runs), (16.0, 1));
        assert!(drop < 0.03);
        // The same over 20 m: the drop sets it.
        let (a, _, _, _, drop) = size(71.4, 20.0, 1, 28.0, 0.03, cu, false);
        assert!(a >= 35.0 && drop <= 0.03, "{a} mm², {drop}");
        // A superconductor drops nothing and loses nothing.
        let (_, _, _, loss, drop) = size(71.4, 20.0, 2, 28.0, 0.03, &CONDUCTORS[2], true);
        assert_eq!((loss, drop), (0.0, 0.0));
    }

    #[test]
    fn the_station_needs_its_high_voltage_bus() {
        let d = presets::orbital_station();
        let placed = resolve(&d);
        assert_eq!(usual_voltage(&d, &placed), 120.0);
        let sw = sweep(&d, &placed, 0);
        let at = |v: f32| sw.iter().find(|s| s.0 == v).unwrap().1;
        // Ten times the voltage, much less copper (the drop goes with I·L/A).
        assert!(at(12.0) > 20.0 * at(120.0), "{} vs {}", at(12.0), at(120.0));
        let net = wire(&d, &placed, 120.0, 0);
        assert!(net.cables.len() >= 6, "{} cables", net.cables.len());
        assert!(net.loss_share() < 0.05, "{}", net.loss_share());
        assert!(net.cables.iter().all(|c| c.drop <= 0.031), "drop over 3%");
        assert!(net.cables.iter().all(|c| c.path.len() >= 2));
    }

    #[test]
    fn every_preset_wires_up() {
        for (name, d) in presets::all() {
            let placed = resolve(&d);
            let v = usual_voltage(&d, &placed);
            let net = wire(&d, &placed, v, 0);
            assert!(net.mass_kg.is_finite() && net.loss_w.is_finite(), "{name}");
            if matches!(d.kind, CraftKind::Car | CraftKind::Plane | CraftKind::Boat) {
                assert!(!net.cables.is_empty(), "{name}: no cables");
            }
        }
    }
}
