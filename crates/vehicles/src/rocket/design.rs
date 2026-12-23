//! A rocket as plain data: its parts, how they hang together and what each staging press
//! does. A vehicle creator (or a hand-written preset) fills a [`RocketDesign`];
//! [`super::spawn`] turns it into a flying body, and [`stage_stats`] gives the numbers a
//! builder shows (delta-v, thrust-to-weight, burn time per stage), computed with the same
//! engine model the flight uses.
//!
//! Craft axes: Y up (the nose, a rocket standing on its pad), metres, kilograms, newtons,
//! seconds. Every part is a body of revolution about its own Y axis (`radius_m`,
//! `top_radius_m`, `length_m`) for mass, drag and collision; the drawn model can be anything.
//!
//! # Structure and staging
//!
//! Parts form a tree through `parent` (the root is the part without one, normally the
//! command pod or probe core at the top). A decoupler holds the two sides of the stack
//! together until it fires; firing cuts its link to its children (or, with
//! [`DecouplerSpec::cut_parent`], to its parent), and everything on the side without the
//! root flies away as a body of its own. Decouplers also stop propellant: an engine burns
//! only the tanks of its propellant in its *section* (the parts it reaches without crossing
//! a decoupler), so side boosters burn their own tanks and a core stage its own.
//!
//! `stages` lists what each press of the staging key activates, first press first: engines
//! ignite, decouplers fire, fairings and launch clamps let go, parachutes open. When
//! `stages` is empty it is made from the parts' `stage` numbers (all parts numbered 0 on the
//! first press, then 1, and so on).

use std::collections::BTreeMap;

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;

/// Sea-level pressure the engine numbers are given at, Pa.
pub const SEA_LEVEL_PA: f32 = 101_325.0;
/// Standard gravity for specific impulse, m/s².
pub const G0: f32 = 9.80665;

/// What an engine burns (a tank and an engine match when their propellants are the same).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub enum Propellant {
    /// Kerosene and liquid oxygen.
    #[default]
    Kerolox,
    /// Liquid hydrogen and liquid oxygen.
    Hydrolox,
    /// Liquid methane and liquid oxygen.
    Methalox,
    /// Storable hypergolics (nitrogen tetroxide and a hydrazine).
    Hypergolic,
    /// Solid motor grain (an engine and its tank are one part).
    Solid,
    /// Hydrazine monopropellant (thrusters, RCS).
    Monoprop,
    /// Xenon for electric thrusters.
    Xenon,
}

impl Propellant {
    /// Bulk density of the loaded mixture at its usual mixture ratio, kg/m³ (for sizing
    /// tanks from their volume: `volume × density`).
    pub fn density_kg_m3(self) -> f32 {
        match self {
            // RP-1 820, LOX 1141, O/F 2.56.
            Propellant::Kerolox => 1_030.0,
            // LH2 71, LOX 1141, O/F 6.
            Propellant::Hydrolox => 362.0,
            // CH4 422, LOX 1141, O/F 3.6.
            Propellant::Methalox => 833.0,
            // NTO 1440 and UDMH 791 at O/F 2.
            Propellant::Hypergolic => 1_160.0,
            // HTPB/AP composite grain.
            Propellant::Solid => 1_800.0,
            Propellant::Monoprop => 1_004.0,
            // Supercritical xenon in a pressure vessel.
            Propellant::Xenon => 1_600.0,
        }
    }
}

/// What a part is (drawing, staging and drag; its numbers live in the optional blocks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PartKind {
    /// Struts, adapters, interstages: mass and drag only.
    #[default]
    Structure,
    /// Crewed pod: the root a pilot flies from.
    Command,
    /// Uncrewed control core.
    Probe,
    Tank,
    Engine,
    /// Solid rocket motor: engine and propellant in one part.
    Booster,
    /// Stack decoupler (between stages).
    Decoupler,
    /// Radial decoupler (side boosters).
    RadialDecoupler,
    /// Payload fairing half or shell: jettisoned when activated.
    Fairing,
    NoseCone,
    Fin,
    Rcs,
    ReactionWheel,
    HeatShield,
    Parachute,
    Legs,
    /// Holds the rocket on its pad until activated.
    LaunchClamp,
    Warhead,
    Seeker,
}

impl PartKind {
    /// Pointed or rounded tops that take the air first (lower drag than a flat top).
    pub fn is_nose(self) -> bool {
        matches!(
            self,
            PartKind::NoseCone | PartKind::Command | PartKind::Fairing | PartKind::Seeker
        )
    }

    /// What a rocket is flown to deliver (a capsule, a satellite): the press that lets one go
    /// is the flight plan's to make, never the ascent's, and stage numbers count it aboard
    /// for every burn before it.
    pub fn is_payload(self) -> bool {
        matches!(self, PartKind::Command | PartKind::Probe)
    }
}

/// A rocket engine. Mass flow comes from the vacuum numbers (`thrust_vac_n / (isp_vac_s ·
/// g0)`); at ambient pressure `p` thrust is `thrust_vac_n + (thrust_sl_n − thrust_vac_n) ·
/// p / 101 325` (the nozzle's exit area pushing against the air), and Isp follows thrust.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineSpec {
    /// Thrust in vacuum at full throttle, N.
    pub thrust_vac_n: f32,
    /// Thrust at sea level (101 325 Pa) at full throttle, N.
    pub thrust_sl_n: f32,
    /// Specific impulse in vacuum, s.
    pub isp_vac_s: f32,
    /// Specific impulse at sea level, s.
    pub isp_sl_s: f32,
    /// How far the nozzle swivels to steer, degrees (0 = fixed).
    pub gimbal_deg: f32,
    /// Lowest throttle once lit, 0..1 (1 = it cannot throttle, like a solid motor).
    pub throttle_min: f32,
    pub propellant: Propellant,
    /// How many times it can light (0 = as often as you like).
    pub ignitions: u32,
    /// Seconds from lighting to full thrust (and from cut-off to none).
    pub spool_s: f32,
    /// Direction the engine pushes the craft, in the part's axes (its exhaust leaves the
    /// other way). +Y pushes the nose ahead.
    pub axis: Vec3,
    /// Nozzle exit radius, m (plume size).
    pub nozzle_radius_m: f32,
    /// A cluster's nozzle exits, from the part's centre in its own axes, m (empty: one nozzle
    /// on the axis at the part's base). The thrust numbers are the whole cluster's. Listed
    /// in the order they stay lit when only some burn ([`super::flight::EngineRun::nozzles`]):
    /// the centre one first, then pairs across it, as a booster comes home on three of its
    /// nine engines and lands on one.
    pub nozzles: Vec<Vec3>,
}

impl Default for EngineSpec {
    fn default() -> Self {
        Self {
            thrust_vac_n: 200_000.0,
            thrust_sl_n: 180_000.0,
            isp_vac_s: 320.0,
            isp_sl_s: 288.0,
            gimbal_deg: 5.0,
            throttle_min: 0.4,
            propellant: Propellant::Kerolox,
            ignitions: 0,
            spool_s: 1.5,
            axis: Vec3::Y,
            nozzle_radius_m: 0.5,
            nozzles: Vec::new(),
        }
    }
}

impl EngineSpec {
    /// Nozzles in the cluster (at least one).
    pub fn nozzle_count(&self) -> u32 {
        self.nozzles.len().max(1) as u32
    }

    /// The share of the cluster's thrust that `burning` of its nozzles give (0 = all burn).
    pub fn share(&self, burning: u32) -> f32 {
        let n = self.nozzle_count();
        if burning == 0 || burning >= n {
            1.0
        } else {
            burning as f32 / n as f32
        }
    }

    /// Propellant burned per second at full throttle, kg/s.
    pub fn mass_flow(&self) -> f32 {
        self.thrust_vac_n / (self.isp_vac_s.max(1.0) * G0)
    }

    /// Thrust at full throttle at ambient pressure `pressure_pa`, N (never negative: a
    /// vacuum nozzle at sea level separates its flow and gives nothing useful).
    pub fn thrust_at(&self, pressure_pa: f32) -> f32 {
        let sl = self.sea_level_thrust();
        (self.thrust_vac_n + (sl - self.thrust_vac_n) * pressure_pa / SEA_LEVEL_PA).max(0.0)
    }

    /// Specific impulse at ambient pressure `pressure_pa`, s.
    pub fn isp_at(&self, pressure_pa: f32) -> f32 {
        self.thrust_at(pressure_pa) / (self.mass_flow().max(1e-9) * G0)
    }

    /// Sea-level thrust: `thrust_sl_n`, or from the sea-level Isp when it is left at 0.
    fn sea_level_thrust(&self) -> f32 {
        if self.thrust_sl_n > 0.0 || self.isp_sl_s <= 0.0 {
            self.thrust_sl_n
        } else {
            self.mass_flow() * self.isp_sl_s * G0
        }
    }
}

/// Propellant a part holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TankSpec {
    pub propellant: Propellant,
    /// What it holds when full, kg.
    pub capacity_kg: f32,
    /// What it holds at launch, kg (at most `capacity_kg`).
    pub loaded_kg: f32,
}

impl Default for TankSpec {
    fn default() -> Self {
        Self {
            propellant: Propellant::Kerolox,
            capacity_kg: 10_000.0,
            loaded_kg: 10_000.0,
        }
    }
}

impl TankSpec {
    /// A full tank.
    pub fn full(propellant: Propellant, kg: f32) -> Self {
        Self {
            propellant,
            capacity_kg: kg,
            loaded_kg: kg,
        }
    }
}

/// Reaction control thrusters on this part (a ring of quads): attitude torque and small
/// translations, burning monopropellant from the stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RcsSpec {
    /// Thrust of one nozzle, N.
    pub thrust_n: f32,
    /// Nozzles on the part.
    pub nozzles: u32,
    pub isp_s: f32,
    pub propellant: Propellant,
}

impl Default for RcsSpec {
    fn default() -> Self {
        Self {
            thrust_n: 450.0,
            nozzles: 16,
            isp_s: 220.0,
            propellant: Propellant::Monoprop,
        }
    }
}

/// Reaction wheels (control moment gyros): attitude torque without propellant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactionWheelSpec {
    /// Torque about each axis, N·m.
    pub torque_nm: f32,
}

impl Default for ReactionWheelSpec {
    fn default() -> Self {
        Self { torque_nm: 2_000.0 }
    }
}

/// A heat shield on this part (it faces the part's −Y, the way a capsule comes home).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeatShieldSpec {
    /// The hottest the shield can take, K.
    pub max_temperature_k: f32,
    /// Heat capacity of the heated face, J/K: the outer layer that glows (an ablator's char).
    /// Small enough that the face nears radiative equilibrium at peak heating, as real
    /// shields do (Apollo's ran 1 500 to 2 700 K at the surface, cool behind it).
    pub heat_capacity_j_k: f32,
    /// Radius of curvature of the shield's face, m (blunter heats less).
    pub nose_radius_m: f32,
    pub emissivity: f32,
}

impl Default for HeatShieldSpec {
    fn default() -> Self {
        Self {
            max_temperature_k: 3_000.0,
            heat_capacity_j_k: 2.0e5,
            nose_radius_m: 4.7,
            emissivity: 0.85,
        }
    }
}

/// A parachute packed in this part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParachuteSpec {
    /// Canopy area when open, m².
    pub area_m2: f32,
    /// Drag coefficient of the open canopy (round ≈ 0.8, drogue ≈ 0.6).
    pub cd: f32,
    /// Once armed it opens below this altitude, m …
    pub deploy_altitude_m: f32,
    /// … and only when the dynamic pressure is below this, Pa (above it the canopy would
    /// tear).
    pub max_q_pa: f32,
    /// Seconds from the canopy leaving its pack to fully open (its area grows as the square
    /// of the time): a few for a small canopy, longer for a big main held reefed as it fills.
    pub open_s: f32,
}

impl Default for ParachuteSpec {
    fn default() -> Self {
        Self {
            area_m2: 800.0,
            cd: 0.8,
            deploy_altitude_m: 3_000.0,
            max_q_pa: 6_000.0,
            open_s: 4.0,
        }
    }
}

/// A set of fins on this part (all of them; symmetry is the creator's business).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FinSpec {
    /// Planform area of one fin, m².
    pub area_m2: f32,
    pub count: u32,
    /// Fin span from the body, m.
    pub span_m: f32,
    /// Fins swivel to steer (grid fins, missile canards).
    pub steerable: bool,
    pub max_deflection_deg: f32,
    /// Folded against the body until [`super::flight::Rocket::fins_out`] (a booster's grid
    /// fins): they meet no air while stowed.
    pub deploys: bool,
}

impl Default for FinSpec {
    fn default() -> Self {
        Self {
            area_m2: 2.0,
            count: 4,
            span_m: 1.5,
            steerable: false,
            max_deflection_deg: 15.0,
            deploys: false,
        }
    }
}

/// A landing leg on this part: where its foot stands, and whether it folds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LegSpec {
    /// The middle of the foot pad's underside once the leg is down, from the part's centre
    /// in its own axes, m.
    pub foot_m: Vec3,
    /// Radius of the foot pad, m.
    pub pad_radius_m: f32,
    /// Folded against the body until [`super::flight::Rocket::legs_down`] (false: a fixed
    /// leg, always down).
    pub folds: bool,
    /// Seconds to swing down and lock.
    pub deploy_s: f32,
}

impl Default for LegSpec {
    fn default() -> Self {
        Self {
            foot_m: Vec3::new(1.0, -1.0, 0.0),
            pad_radius_m: 0.3,
            folds: false,
            deploy_s: 3.0,
        }
    }
}

/// A missile's homing head on this part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuidanceSpec {
    /// Half-angle of the seeker's view about the nose, degrees.
    pub seeker_cone_deg: f32,
    /// Proportional navigation constant (3–5).
    pub nav_gain: f32,
    /// Most sideways acceleration it will command, g.
    pub max_g: f32,
    /// Range at which the seeker locks, m.
    pub lock_range_m: f32,
}

impl Default for GuidanceSpec {
    fn default() -> Self {
        Self {
            seeker_cone_deg: 30.0,
            nav_gain: 4.0,
            max_g: 25.0,
            lock_range_m: 8_000.0,
        }
    }
}

/// How a decoupler lets go.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DecouplerSpec {
    /// Push the two sides get apart, N·s.
    pub impulse_ns: f32,
    /// Cut the link to the parent instead of the children (the decoupler leaves with the
    /// lower side, like an interstage).
    pub cut_parent: bool,
}

impl Default for DecouplerSpec {
    fn default() -> Self {
        Self {
            impulse_ns: 4_000.0,
            cut_parent: false,
        }
    }
}

/// One part of a rocket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartSpec {
    /// Stable index the creator sets (unique within the design); `RocketPart::index`.
    pub part: u32,
    /// The creator's catalogue id (which model to draw).
    pub catalog: String,
    pub name: String,
    pub kind: PartKind,
    /// The part this one is attached to (`None` for the root).
    pub parent: Option<u32>,
    /// Craft-local, metres (the part's center).
    pub position: Vec3,
    pub rotation: Quat,
    /// Radius at the part's bottom (and the whole part, unless `top_radius_m` differs), m.
    pub radius_m: f32,
    /// Radius at the top, m (0 = same as `radius_m`; smaller for cones and capsules).
    pub top_radius_m: f32,
    pub length_m: f32,
    /// Where the part's mass sits from its centre, in its own axes, m (zero: at the centre).
    /// A capsule carries its mass low and off its axis, so it trims at an angle to the air
    /// and flies with lift ([`super::shield`]).
    pub mass_offset_m: Vec3,
    /// Mass without propellant, kg.
    pub dry_mass_kg: f32,
    /// Staging press that activates it when the design's `stages` is empty.
    pub stage: u32,
    pub engine: Option<EngineSpec>,
    pub tank: Option<TankSpec>,
    pub rcs: Option<RcsSpec>,
    pub wheel: Option<ReactionWheelSpec>,
    pub heat_shield: Option<HeatShieldSpec>,
    pub parachute: Option<ParachuteSpec>,
    pub fins: Option<FinSpec>,
    pub legs: Option<LegSpec>,
    pub guidance: Option<GuidanceSpec>,
    pub decoupler: Option<DecouplerSpec>,
    /// A winged craft's wing and landing gear (an orbiter's), see [`super::glide`].
    pub wing: Option<super::glide::WingSpec>,
    /// A decoupler that passes propellant while it holds, as the Shuttle's 17-inch
    /// disconnects fed the orbiter's main engines from the external tank: the parts either
    /// side share one supply until it fires.
    pub umbilical: bool,
}

impl Default for PartSpec {
    fn default() -> Self {
        Self {
            part: 0,
            catalog: String::new(),
            name: "part".into(),
            kind: PartKind::Structure,
            parent: None,
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            radius_m: 1.0,
            top_radius_m: 0.0,
            length_m: 1.0,
            mass_offset_m: Vec3::ZERO,
            dry_mass_kg: 100.0,
            stage: 0,
            engine: None,
            tank: None,
            rcs: None,
            wheel: None,
            heat_shield: None,
            parachute: None,
            fins: None,
            legs: None,
            guidance: None,
            decoupler: None,
            wing: None,
            umbilical: false,
        }
    }
}

impl PartSpec {
    /// Where the part's mass sits, craft axes, m.
    pub fn mass_center(&self) -> Vec3 {
        self.position + self.rotation * self.mass_offset_m
    }

    /// Radius at the top, m.
    pub fn top_radius(&self) -> f32 {
        if self.top_radius_m > 0.0 {
            self.top_radius_m
        } else {
            self.radius_m
        }
    }

    /// Something a staging press does to this part.
    pub fn activatable(&self) -> bool {
        self.engine.is_some()
            || self.decoupler.is_some()
            || self.parachute.is_some()
            || matches!(self.kind, PartKind::Fairing | PartKind::LaunchClamp)
    }

    /// Propellant loaded at launch, kg.
    pub fn loaded_kg(&self) -> f32 {
        self.tank
            .as_ref()
            .map_or(0.0, |t| t.loaded_kg.min(t.capacity_kg))
    }
}

/// What one press of the staging key activates.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StageEvent {
    pub name: String,
    /// `PartSpec::part` indices.
    pub activate: Vec<u32>,
}

/// A whole rocket (or missile, or lander).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RocketDesign {
    pub name: String,
    pub parts: Vec<PartSpec>,
    /// Staging presses in order; empty = from the parts' `stage` numbers.
    pub stages: Vec<StageEvent>,
}

impl RocketDesign {
    /// The staging sequence: `stages`, or one press per distinct part `stage` number.
    pub fn sequence(&self) -> Vec<StageEvent> {
        if !self.stages.is_empty() {
            return self.stages.clone();
        }
        let mut by: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for p in self.parts.iter().filter(|p| p.activatable()) {
            by.entry(p.stage).or_default().push(p.part);
        }
        by.into_iter()
            .map(|(n, activate)| StageEvent {
                name: format!("Stage {}", n + 1),
                activate,
            })
            .collect()
    }

    /// Position of a part in `parts` by its index.
    pub fn slot(&self, part: u32) -> Option<usize> {
        self.parts.iter().position(|p| p.part == part)
    }

    /// The root part's slot: the first part without a parent (or whose parent is missing).
    pub fn root(&self) -> usize {
        self.parts
            .iter()
            .position(|p| p.parent.is_none_or(|q| self.slot(q).is_none()))
            .unwrap_or(0)
    }

    /// Mass at launch, kg.
    pub fn launch_mass_kg(&self) -> f32 {
        self.parts
            .iter()
            .map(|p| p.dry_mass_kg + p.loaded_kg())
            .sum()
    }

    /// Problems that would stop it flying as built, as sentences (empty when it is fine).
    pub fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for p in &self.parts {
            if !seen.insert(p.part) {
                out.push(format!(
                    "Two parts share the index {}; give each its own.",
                    p.part
                ));
            }
            if let Some(q) = p.parent
                && self.slot(q).is_none()
            {
                out.push(format!(
                    "Part {} ({}) hangs from part {q}, which is not in the design.",
                    p.part, p.name
                ));
            }
        }
        let roots = self
            .parts
            .iter()
            .filter(|p| p.parent.is_none_or(|q| self.slot(q).is_none()))
            .count();
        if roots != 1 && !self.parts.is_empty() {
            out.push(format!(
                "The design has {roots} loose parts at its top; attach all but one to another part."
            ));
        }
        for e in &self.stages {
            for i in &e.activate {
                if self.slot(*i).is_none() {
                    out.push(format!(
                        "Stage \"{}\" activates part {i}, which is not in the design.",
                        e.name
                    ));
                }
            }
        }
        out
    }
}

/// Which parts are still attached to which: the links between a part and its parent, with
/// fired decouplers cut.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Assembly {
    /// Per part slot: its parent's slot while the link holds.
    pub link: Vec<Option<usize>>,
}

impl Assembly {
    pub fn new(design: &RocketDesign) -> Self {
        Self {
            link: design
                .parts
                .iter()
                .map(|p| p.parent.and_then(|q| design.slot(q)))
                .collect(),
        }
    }

    /// Cut what firing part `slot` cuts (a decoupler, a fairing, a clamp).
    pub fn fire(&mut self, design: &RocketDesign, slot: usize) {
        let p = &design.parts[slot];
        let cut_parent = match (&p.decoupler, p.kind) {
            (Some(d), _) => d.cut_parent,
            (None, PartKind::Fairing | PartKind::LaunchClamp) => true,
            _ => return,
        };
        if cut_parent {
            self.link[slot] = None;
        } else {
            for l in self.link.iter_mut() {
                if *l == Some(slot) {
                    *l = None;
                }
            }
        }
    }

    /// Groups of part slots still connected to each other (by any held link). The group
    /// holding `root` comes first.
    pub fn pieces(&self, root: usize) -> Vec<Vec<usize>> {
        let n = self.link.len();
        let mut group: Vec<usize> = (0..n).collect();
        fn find(g: &mut [usize], i: usize) -> usize {
            let mut i = i;
            while g[i] != i {
                g[i] = g[g[i]];
                i = g[i];
            }
            i
        }
        for (i, l) in self.link.iter().enumerate() {
            if let Some(p) = *l {
                let (a, b) = (find(&mut group, i), find(&mut group, p));
                group[a] = b;
            }
        }
        let mut by: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..n {
            let g = find(&mut group, i);
            by.entry(g).or_default().push(i);
        }
        let mut out: Vec<Vec<usize>> = by.into_values().collect();
        if let Some(k) = out.iter().position(|g| g.contains(&root)) {
            let first = out.remove(k);
            out.insert(0, first);
        }
        out
    }

    /// Fuel sections: parts connected without crossing a decoupler (held or not). Returns
    /// a section id per part slot.
    pub fn sections(&self, design: &RocketDesign) -> Vec<usize> {
        let n = self.link.len();
        let mut group: Vec<usize> = (0..n).collect();
        fn find(g: &mut [usize], i: usize) -> usize {
            let mut i = i;
            while g[i] != i {
                g[i] = g[g[i]];
                i = g[i];
            }
            i
        }
        for (i, l) in self.link.iter().enumerate() {
            let Some(p) = *l else { continue };
            // A decoupler passes no propellant to either side (an umbilical does, while it
            // holds; once fired the link is gone anyway).
            let blocks =
                |k: usize| design.parts[k].decoupler.is_some() && !design.parts[k].umbilical;
            if blocks(i) || blocks(p) {
                continue;
            }
            let (a, b) = (find(&mut group, i), find(&mut group, p));
            group[a] = b;
        }
        (0..n).map(|i| find(&mut group, i)).collect()
    }
}

/// The numbers for one staging press, as [`stage_stats`] works them out.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StageStats {
    /// Index into [`RocketDesign::sequence`].
    pub stage: usize,
    /// Mass of the flying stack right after the press, kg.
    pub mass_start_kg: f32,
    /// Mass when the stage's burn ends (before the next press), kg.
    pub mass_end_kg: f32,
    /// Seconds of burning until the next press is due.
    pub burn_time_s: f32,
    /// Thrust of what burns right after the press, at the given pressure, N.
    pub thrust_n: f32,
    /// Delta-v at the given pressure and in vacuum, m/s.
    pub delta_v_mps: f32,
    pub delta_v_vac_mps: f32,
    /// Thrust-to-weight at the start and end of the burn, at the given gravity.
    pub twr_start: f32,
    pub twr_end: f32,
}

/// Delta-v, thrust-to-weight and burn time for every staging press, at full throttle with
/// gravity `gravity_mps2` (for thrust-to-weight) and ambient pressure `pressure_pa` (Earth's
/// sea level 101 325, vacuum 0). The next press is taken to come when the engines it would
/// drop have burned out, or, if it drops none that burn, when everything burning has.
/// The flight uses the same engine model and fuel sections, so these are the numbers it
/// flies.
pub fn stage_stats(design: &RocketDesign, gravity_mps2: f32, pressure_pa: f32) -> Vec<StageStats> {
    let n = design.parts.len();
    let fuel: Vec<f32> = design.parts.iter().map(|p| p.loaded_kg()).collect();
    burn_plan(
        design,
        Assembly::new(design),
        fuel,
        vec![false; n],
        0,
        false,
        gravity_mps2,
        pressure_pa,
    )
}

/// [`stage_stats`] from a rocket's state in flight: what is attached (`asm`), the
/// propellant left per part slot, which engines are lit and the next staging press. With
/// `from_now` the first entry is what the engines lit now still give before that press
/// (its `stage` is the last press made).
#[allow(clippy::too_many_arguments)]
pub fn burn_plan(
    design: &RocketDesign,
    mut asm: Assembly,
    mut fuel: Vec<f32>,
    mut lit: Vec<bool>,
    next: usize,
    from_now: bool,
    gravity_mps2: f32,
    pressure_pa: f32,
) -> Vec<StageStats> {
    let seq = design.sequence();
    let root = design.root();
    let sections = asm.sections(design);
    let mut out = Vec::with_capacity(seq.len() + 1);
    let env = (gravity_mps2, pressure_pa);
    if from_now {
        let stage = next.saturating_sub(1);
        out.push(burn_phase(
            design,
            &asm,
            &sections,
            &mut fuel,
            &lit,
            root,
            seq.get(next),
            stage,
            env,
        ));
    }
    for k in next..seq.len() {
        for i in seq[k].activate.iter().filter_map(|i| design.slot(*i)) {
            if design.parts[i].engine.is_some() {
                lit[i] = true;
            }
            asm.fire(design, i);
        }
        out.push(burn_phase(
            design,
            &asm,
            &sections,
            &mut fuel,
            &lit,
            root,
            seq.get(k + 1),
            k,
            env,
        ));
    }
    out
}

/// One stage's burn: from the state after a press until the next press is due.
#[allow(clippy::too_many_arguments)]
fn burn_phase(
    design: &RocketDesign,
    asm: &Assembly,
    sections: &[usize],
    fuel: &mut [f32],
    lit: &[bool],
    root: usize,
    next_event: Option<&StageEvent>,
    stage: usize,
    (gravity_mps2, pressure_pa): (f32, f32),
) -> StageStats {
    let n = design.parts.len();
    let attached = attached_mask(asm, root, n);
    // Engines the next press would drop.
    let dropped_next = next_event.map(|next| {
        let mut a = asm.clone();
        for i in next.activate.iter().filter_map(|i| design.slot(*i)) {
            a.fire(design, i);
        }
        let after = attached_mask(&a, root, n);
        (0..n)
            .map(|i| attached[i] && !after[i])
            .collect::<Vec<bool>>()
    });
    let mass = |fuel: &[f32]| -> f32 {
        (0..n)
            .filter(|&i| attached[i])
            .map(|i| design.parts[i].dry_mass_kg + fuel[i])
            .sum()
    };
    let engine = |i: usize| design.parts[i].engine.as_ref().unwrap();
    // A press that neither lights nor drops an engine (clamps, fairings, an escape tower)
    // is taken to come at once: the burn goes on after it.
    if let (Some(next), Some(drop)) = (next_event, &dropped_next) {
        let lights = next
            .activate
            .iter()
            .filter_map(|i| design.slot(*i))
            .any(|i| design.parts[i].engine.is_some() && attached[i]);
        let drops = (0..n).any(|i| drop[i] && design.parts[i].engine.is_some());
        // A payload stays on until the burn is over.
        let payload = (0..n).any(|i| drop[i] && design.parts[i].kind.is_payload());
        // Nor does a tank still holding propellant (the Shuttle's external tank feeds the
        // orbiter's engines through its umbilical until it is let go): planned as coming at
        // once, the orbit solver saw only the orbiter's 53 kN manoeuvring engines left, never
        // converged and steered the stack into the sea.
        let full_tank = (0..n).any(|i| drop[i] && design.parts[i].tank.is_some() && fuel[i] > 1.0);
        if !lights && !drops && !payload && !full_tank {
            let m = mass(fuel);
            let thrust: f32 = (0..n)
                .filter(|&i| attached[i] && lit[i] && design.parts[i].engine.is_some())
                .map(|i| engine(i).thrust_at(pressure_pa))
                .sum();
            let twr = thrust / (m * gravity_mps2).max(1e-6);
            return StageStats {
                stage,
                mass_start_kg: m,
                mass_end_kg: m,
                thrust_n: thrust,
                twr_start: twr,
                twr_end: twr,
                ..Default::default()
            };
        }
    }
    let mut stats = StageStats {
        stage,
        mass_start_kg: mass(fuel),
        ..Default::default()
    };
    let (mut first, mut waits_on_drop) = (true, false);
    // Burn in pieces: each ends when one section runs dry of what its engines burn.
    for _ in 0..(4 * n + 4) {
        let burning: Vec<usize> = (0..n)
            .filter(|&i| attached[i] && lit[i] && design.parts[i].engine.is_some())
            .filter(|&i| {
                section_fuel(
                    design,
                    sections,
                    &attached,
                    fuel,
                    sections[i],
                    engine(i).propellant,
                ) > 0.0
            })
            .collect();
        let m0 = mass(fuel);
        let drops_burning = dropped_next
            .as_ref()
            .is_some_and(|drop| burning.iter().any(|&i| drop[i]));
        if first {
            stats.thrust_n = burning
                .iter()
                .map(|&i| engine(i).thrust_at(pressure_pa))
                .sum();
            stats.twr_start = stats.thrust_n / (m0 * gravity_mps2).max(1e-6);
            waits_on_drop = drops_burning;
            first = false;
        }
        let wait_for: Vec<usize> = match &dropped_next {
            Some(drop) if waits_on_drop => burning.iter().copied().filter(|&i| drop[i]).collect(),
            _ => burning.clone(),
        };
        if wait_for.is_empty() {
            break;
        }
        // Flow out of each (section, propellant) pool.
        let mut pools: BTreeMap<(usize, Propellant), f32> = BTreeMap::new();
        for &i in &burning {
            *pools
                .entry((sections[i], engine(i).propellant))
                .or_default() += engine(i).mass_flow();
        }
        let dt = pools
            .iter()
            .filter(|((s, prop), _)| {
                wait_for
                    .iter()
                    .any(|&i| sections[i] == *s && engine(i).propellant == *prop)
            })
            .map(|((s, prop), flow)| {
                section_fuel(design, sections, &attached, fuel, *s, *prop) / flow.max(1e-9)
            })
            .fold(f32::INFINITY, f32::min);
        if !dt.is_finite() || dt <= 0.0 {
            break;
        }
        let (mut thrust, mut thrust_vac, mut flow) = (0.0, 0.0, 0.0);
        for &i in &burning {
            thrust += engine(i).thrust_at(pressure_pa);
            thrust_vac += engine(i).thrust_vac_n;
            flow += engine(i).mass_flow();
        }
        for ((s, prop), f) in &pools {
            drain(design, sections, &attached, fuel, *s, *prop, f * dt);
        }
        let m1 = mass(fuel);
        let ln = (m0 / m1.max(1e-6)).ln();
        stats.delta_v_mps += thrust / flow * ln;
        stats.delta_v_vac_mps += thrust_vac / flow * ln;
        stats.burn_time_s += dt;
        stats.twr_end = thrust / (m1 * gravity_mps2).max(1e-6);
    }
    stats.mass_end_kg = mass(fuel);
    if stats.burn_time_s == 0.0 {
        stats.twr_end = stats.twr_start;
    }
    stats
}

/// Which part slots are attached to `root`.
pub fn attached_mask(asm: &Assembly, root: usize, n: usize) -> Vec<bool> {
    let pieces = asm.pieces(root);
    let mut m = vec![false; n];
    if let Some(first) = pieces.first() {
        for &i in first {
            m[i] = true;
        }
    }
    m
}

/// Propellant of one kind left in a section (attached parts only), kg.
pub fn section_fuel(
    design: &RocketDesign,
    sections: &[usize],
    attached: &[bool],
    fuel: &[f32],
    section: usize,
    prop: Propellant,
) -> f32 {
    (0..fuel.len())
        .filter(|&i| attached[i] && sections[i] == section)
        .filter(|&i| {
            design.parts[i]
                .tank
                .as_ref()
                .is_some_and(|t| t.propellant == prop)
        })
        .map(|i| fuel[i])
        .sum()
}

/// Take `kg` of a propellant from a section's tanks, each in proportion to what it holds
/// (so they empty together).
pub fn drain(
    design: &RocketDesign,
    sections: &[usize],
    attached: &[bool],
    fuel: &mut [f32],
    section: usize,
    prop: Propellant,
    kg: f32,
) {
    let total = section_fuel(design, sections, attached, fuel, section, prop);
    if total <= 0.0 {
        return;
    }
    let share = (kg / total).min(1.0);
    for i in 0..fuel.len() {
        if attached[i]
            && sections[i] == section
            && design.parts[i]
                .tank
                .as_ref()
                .is_some_and(|t| t.propellant == prop)
        {
            fuel[i] = (fuel[i] - fuel[i] * share).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(thrust: f32, isp: f32) -> EngineSpec {
        EngineSpec {
            thrust_vac_n: thrust,
            thrust_sl_n: thrust * 0.9,
            isp_vac_s: isp,
            isp_sl_s: isp * 0.9,
            ..Default::default()
        }
    }

    /// One tank and one engine: delta-v is Tsiolkovsky's.
    #[test]
    fn single_stage_delta_v_is_the_rocket_equation() {
        let d = RocketDesign {
            name: "test".into(),
            parts: vec![
                PartSpec {
                    part: 0,
                    kind: PartKind::Probe,
                    dry_mass_kg: 500.0,
                    ..Default::default()
                },
                PartSpec {
                    part: 1,
                    parent: Some(0),
                    kind: PartKind::Tank,
                    dry_mass_kg: 1_000.0,
                    tank: Some(TankSpec::full(Propellant::Kerolox, 10_000.0)),
                    ..Default::default()
                },
                PartSpec {
                    part: 2,
                    parent: Some(1),
                    kind: PartKind::Engine,
                    dry_mass_kg: 500.0,
                    engine: Some(engine(300_000.0, 320.0)),
                    ..Default::default()
                },
            ],
            stages: vec![],
        };
        let s = stage_stats(&d, G0, 0.0);
        assert_eq!(s.len(), 1);
        let want = 320.0 * G0 * (12_000.0f32 / 2_000.0).ln();
        assert!(
            (s[0].delta_v_vac_mps - want).abs() < 0.5,
            "{} vs {want}",
            s[0].delta_v_vac_mps
        );
        assert!((s[0].delta_v_mps - want).abs() < 0.5);
        let flow = 300_000.0 / (320.0 * G0);
        assert!((s[0].burn_time_s - 10_000.0 / flow).abs() < 0.05);
        assert!((s[0].twr_start - 300_000.0 / (12_000.0 * G0)).abs() < 1e-3);
        let sl = stage_stats(&d, G0, SEA_LEVEL_PA);
        assert!(
            (sl[0].delta_v_mps - want * 0.9).abs() < 1.0,
            "{}",
            sl[0].delta_v_mps
        );
    }

    /// Two stages: the lower stage's dry mass leaves at the decoupler, and each stage's
    /// delta-v is its own Tsiolkovsky over the mass it pushes.
    #[test]
    fn two_stages_drop_the_spent_stage() {
        let mut parts = vec![
            PartSpec {
                part: 0,
                kind: PartKind::Probe,
                dry_mass_kg: 1_000.0,
                ..Default::default()
            },
            PartSpec {
                part: 1,
                parent: Some(0),
                kind: PartKind::Tank,
                dry_mass_kg: 500.0,
                tank: Some(TankSpec::full(Propellant::Hydrolox, 5_000.0)),
                ..Default::default()
            },
            PartSpec {
                part: 2,
                parent: Some(1),
                kind: PartKind::Engine,
                dry_mass_kg: 300.0,
                stage: 1,
                engine: Some(EngineSpec {
                    propellant: Propellant::Hydrolox,
                    ..engine(100_000.0, 450.0)
                }),
                ..Default::default()
            },
            PartSpec {
                part: 3,
                parent: Some(2),
                kind: PartKind::Decoupler,
                dry_mass_kg: 200.0,
                stage: 1,
                decoupler: Some(DecouplerSpec::default()),
                ..Default::default()
            },
            PartSpec {
                part: 4,
                parent: Some(3),
                kind: PartKind::Tank,
                dry_mass_kg: 2_000.0,
                tank: Some(TankSpec::full(Propellant::Kerolox, 30_000.0)),
                ..Default::default()
            },
            PartSpec {
                part: 5,
                parent: Some(4),
                kind: PartKind::Engine,
                dry_mass_kg: 1_000.0,
                stage: 0,
                engine: Some(engine(800_000.0, 300.0)),
                ..Default::default()
            },
        ];
        // The upper engine must not light on the first press.
        parts[2].stage = 1;
        let d = RocketDesign {
            name: "two".into(),
            parts,
            stages: vec![],
        };
        assert!(d.check().is_empty(), "{:?}", d.check());
        let s = stage_stats(&d, G0, 0.0);
        assert_eq!(s.len(), 2);
        let m0: f32 = 1_000.0 + 5_500.0 + 300.0 + 200.0 + 33_000.0;
        let dv1 = 300.0 * G0 * (m0 / (m0 - 30_000.0)).ln();
        assert!(
            (s[0].delta_v_vac_mps - dv1).abs() < 1.0,
            "{} vs {dv1}",
            s[0].delta_v_vac_mps
        );
        // The decoupler stays with the upper stage (it cuts its children).
        let m2 = 1_000.0f32 + 5_500.0 + 300.0 + 200.0;
        assert!(
            (s[1].mass_start_kg - m2).abs() < 1.0,
            "{}",
            s[1].mass_start_kg
        );
        let dv2 = 450.0 * G0 * (m2 / (m2 - 5_000.0)).ln();
        assert!(
            (s[1].delta_v_vac_mps - dv2).abs() < 1.0,
            "{} vs {dv2}",
            s[1].delta_v_vac_mps
        );
    }

    /// Side boosters burn their own propellant, not the core's, and the press that drops
    /// them is due when they burn out while the core keeps going.
    #[test]
    fn boosters_burn_their_own_tanks() {
        let mut parts = vec![
            PartSpec {
                part: 0,
                kind: PartKind::Probe,
                dry_mass_kg: 1_000.0,
                ..Default::default()
            },
            PartSpec {
                part: 1,
                parent: Some(0),
                kind: PartKind::Tank,
                dry_mass_kg: 2_000.0,
                tank: Some(TankSpec::full(Propellant::Kerolox, 40_000.0)),
                ..Default::default()
            },
            PartSpec {
                part: 2,
                parent: Some(1),
                kind: PartKind::Engine,
                dry_mass_kg: 1_000.0,
                engine: Some(engine(600_000.0, 310.0)),
                ..Default::default()
            },
        ];
        for side in 0..2 {
            let base = 10 + side * 2;
            parts.push(PartSpec {
                part: base,
                parent: Some(1),
                kind: PartKind::RadialDecoupler,
                dry_mass_kg: 50.0,
                stage: 1,
                decoupler: Some(DecouplerSpec::default()),
                ..Default::default()
            });
            parts.push(PartSpec {
                part: base + 1,
                parent: Some(base),
                kind: PartKind::Booster,
                dry_mass_kg: 1_500.0,
                stage: 0,
                tank: Some(TankSpec::full(Propellant::Solid, 10_000.0)),
                engine: Some(EngineSpec {
                    propellant: Propellant::Solid,
                    throttle_min: 1.0,
                    ..engine(500_000.0, 250.0)
                }),
                ..Default::default()
            });
        }
        let d = RocketDesign {
            name: "boosted".into(),
            parts,
            stages: vec![],
        };
        let s = stage_stats(&d, G0, 0.0);
        assert_eq!(s.len(), 2);
        // Boosters: 10 t at 500 kN / (250 g0) each.
        let booster_flow = 500_000.0 / (250.0 * G0);
        assert!(
            (s[0].burn_time_s - 10_000.0 / booster_flow).abs() < 0.1,
            "{}",
            s[0].burn_time_s
        );
        // The core burned alongside them and still has fuel after.
        assert!(s[1].delta_v_vac_mps > 1_000.0, "{}", s[1].delta_v_vac_mps);
        // The radial decouplers stay on the core; the spent boosters leave.
        assert!((s[1].mass_start_kg - (s[0].mass_end_kg - 2.0 * 1_500.0)).abs() < 1.0);
    }
}
