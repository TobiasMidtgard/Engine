//! Crafts built from parts: the vehicle creator's design format and everything that turns a
//! design into a machine.
//!
//! A [`CraftDesign`] is a tree of [`Part`]s. Each part names a [`PartKind`] from the
//! [`catalog`], its procedural sizes (`params`, sliders with ranges in the catalogue), where it
//! hangs on its parent ([`Attach`]: a stack node such as `top` or `bottom`, or a point on the
//! parent's surface), its [`Symmetry`] (radial copies around the parent's axis or a mirror copy
//! across the craft's centre plane; the whole subtree is copied), the stage it fires in and its
//! paint. Poses are never stored: [`resolve`] works them out from the tree, so making a tank
//! longer moves everything hung under it.
//!
//! - [`resolve`]: the tree and its symmetry to [`resolve::Placed`] parts in the craft's frame.
//! - [`physics`]: each part's mass, propellant, inertia, collider and engine numbers (a rocket
//!   engine is designed from thrust, cycle, propellant and nozzle expansion; its bell is drawn
//!   at the size those give).
//! - [`engine`]: the engine framework: car, aircraft, jet and marine engines designed from
//!   bore, stroke, cylinders, boost, compressor stages or motor windings (or picked from the
//!   standard engines), giving torque curves, power, fuel flow, mass, size and sound.
//! - [`stats`]: the readouts a designer works from: per-stage delta-v and TWR, centre of mass,
//!   lift and thrust, static margin and stall speed, weight distribution and power to weight,
//!   displacement, draft and metacentric height, gross and net lift.
//! - [`compile`]: a design to the vehicle components (wheels and drivetrain, lifting surfaces,
//!   propellers and jets, thrusters, buoyant hulls, lifting gas) and [`compile::spawn`].
//! - [`mesh`]: a detailed procedural mesh for every part at its size, and the craft materials.
//! - [`presets`]: designs to start from (cars, a boat, an airship, planes, rockets, a missile).
//!
//! Frames: craft local, Y up. Cars, boats, planes and airships face −Z like every vehicle;
//! rockets and missiles are built standing up, nose +Y. Metres, kilograms, seconds.

pub mod catalog;
pub mod compile;
pub mod engine;
pub mod geometry;
pub mod loft;
pub mod materials;
pub mod mesh;
pub mod physics;
pub mod presets;
pub mod resolve;
pub mod stats;
pub mod systems;
pub mod tunnel;

use std::collections::BTreeMap;
use std::sync::Arc;

use engine_core::math::Vec3;
use engine_core::prelude::*;

pub use catalog::{Category, ParamSpec, PartDef, PartKind};
pub use resolve::{Placed, resolve};
pub use stats::CraftStats;

/// Version written into new designs.
pub const DESIGN_VERSION: u32 = 1;

/// What a craft is for: picks the stats the creator shows, how [`compile::spawn`] sets the
/// vehicle up and which way the craft faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CraftKind {
    #[default]
    Rocket,
    Missile,
    Plane,
    Car,
    Boat,
    Airship,
    Spaceship,
}

impl CraftKind {
    pub const ALL: [CraftKind; 7] = [
        CraftKind::Car,
        CraftKind::Boat,
        CraftKind::Airship,
        CraftKind::Plane,
        CraftKind::Rocket,
        CraftKind::Missile,
        CraftKind::Spaceship,
    ];

    pub fn name(self) -> &'static str {
        match self {
            CraftKind::Rocket => "Rocket",
            CraftKind::Missile => "Missile",
            CraftKind::Plane => "Plane",
            CraftKind::Car => "Car",
            CraftKind::Boat => "Boat",
            CraftKind::Airship => "Airship",
            CraftKind::Spaceship => "Spaceship",
        }
    }

    /// Built standing up (nose +Y) rather than facing −Z.
    pub fn vertical(self) -> bool {
        matches!(
            self,
            CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship
        )
    }
}

/// The craft's colours (sRGB hex). Parts pick one by their `paint` slot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Livery {
    pub primary: u32,
    pub secondary: u32,
    pub accent: u32,
    pub trim: u32,
    /// Stripes painted over the body in the accent colour ([`STRIPES`]; 0 = none).
    pub stripes: u8,
    /// A race number in white roundels on the doors and bonnet (0 = none).
    pub number: u16,
}

/// Livery stripe patterns, by `Livery::stripes`.
pub const STRIPES: [&str; 4] = ["None", "Twin stripes", "Side stripe", "Both"];

impl Default for Livery {
    fn default() -> Self {
        Self {
            primary: 0xe9e7e2,
            secondary: 0x22252b,
            accent: 0xc8452c,
            trim: 0x9aa0a6,
            stripes: 0,
            number: 0,
        }
    }
}

impl Livery {
    /// The colour of paint slot `slot` (0 primary, 1 secondary, 2 accent, 3 trim).
    pub fn slot(&self, slot: u8) -> u32 {
        match slot {
            1 => self.secondary,
            2 => self.accent,
            3 => self.trim,
            _ => self.primary,
        }
    }
}

/// Copies of a part (and everything under it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Symmetry {
    /// Radial copies spaced evenly around the parent's axis (1 = just this part).
    pub count: u8,
    /// One more copy mirrored across the craft's X = 0 plane (wings, wheels, fins on a plane).
    pub mirror: bool,
}

impl Default for Symmetry {
    fn default() -> Self {
        Self {
            count: 1,
            mirror: false,
        }
    }
}

impl Symmetry {
    pub const NONE: Symmetry = Symmetry {
        count: 1,
        mirror: false,
    };
    pub const MIRROR: Symmetry = Symmetry {
        count: 1,
        mirror: true,
    };
    pub fn radial(count: u8) -> Self {
        Self {
            count: count.max(1),
            mirror: false,
        }
    }

    /// Copies this symmetry makes.
    pub fn copies(&self) -> usize {
        self.count.max(1) as usize * if self.mirror { 2 } else { 1 }
    }
}

/// Where a part hangs on its parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attach {
    /// The parent's node: `top`, `bottom`, another named node, or `surface` (a point picked by
    /// `along` and `around_deg` on the parent's skin). Ignored on the root part.
    pub node: String,
    /// This part's node that meets it (empty: the usual one for the pair, see
    /// [`catalog::default_child_node`]).
    pub child_node: String,
    /// Along the parent's length for `surface`, 0 (bottom, or front for long parts) .. 1.
    pub along: f32,
    /// Around the parent's axis for `surface`, degrees.
    pub around_deg: f32,
    /// Standoff out along the attach normal, metres (negative sinks the part in).
    pub out_m: f32,
    /// Extra shift in the parent's frame, metres.
    pub offset: Vec3,
    /// Extra turn of this part after it is seated (XYZ Euler, degrees, this part's frame). On
    /// the root it is the craft's own orientation of the part.
    pub rotation_deg: Vec3,
}

impl Default for Attach {
    fn default() -> Self {
        Self {
            node: "bottom".into(),
            child_node: String::new(),
            along: 0.5,
            around_deg: 0.0,
            out_m: 0.0,
            offset: Vec3::ZERO,
            rotation_deg: Vec3::ZERO,
        }
    }
}

impl Attach {
    /// Stacked on the parent's `node`.
    pub fn node(node: &str) -> Self {
        Self {
            node: node.into(),
            ..Default::default()
        }
    }

    /// On the parent's skin.
    pub fn surface(along: f32, around_deg: f32) -> Self {
        Self {
            node: "surface".into(),
            along,
            around_deg,
            ..Default::default()
        }
    }

    pub fn with_out(mut self, out_m: f32) -> Self {
        self.out_m = out_m;
        self
    }

    pub fn with_offset(mut self, offset: Vec3) -> Self {
        self.offset = offset;
        self
    }

    pub fn with_rotation(mut self, deg: Vec3) -> Self {
        self.rotation_deg = deg;
        self
    }

    pub fn with_child_node(mut self, node: &str) -> Self {
        self.child_node = node.into();
        self
    }
}

/// One part of a design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    /// Unique within the design; never reused after a delete.
    pub id: u32,
    pub part: PartKind,
    pub parent: Option<u32>,
    pub attach: Attach,
    /// Procedural sizes and choices by key ([`ParamSpec::key`]); missing keys take the
    /// catalogue default.
    pub params: BTreeMap<String, f32>,
    pub symmetry: Symmetry,
    /// Activation order for engines, decouplers, parachutes (1 fires first); `None` = active
    /// from the start (car and plane engines) or never (structure).
    pub stage: Option<u32>,
    /// Livery slot, 0..3.
    pub paint: u8,
    /// A name of the designer's (shown in the creator).
    pub label: String,
    /// The freeform shape of a shaped fuselage ([`loft::Loft`]); `None` takes the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<loft::Loft>,
    /// What it is made of ([`materials`] id); empty: the part's usual build.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// Off: an engine that will not light, a panel left folded, a system switched off.
    #[serde(skip_serializing_if = "is_true")]
    pub enabled: bool,
}

fn is_true(b: &bool) -> bool {
    *b
}

impl Default for Part {
    fn default() -> Self {
        Self {
            id: 0,
            part: PartKind::Tube,
            parent: None,
            attach: Attach::default(),
            params: BTreeMap::new(),
            symmetry: Symmetry::NONE,
            stage: None,
            paint: 0,
            label: String::new(),
            shape: None,
            material: String::new(),
            enabled: true,
        }
    }
}

impl Part {
    pub fn new(part: PartKind) -> Self {
        Self {
            part,
            ..Default::default()
        }
    }

    /// Value of `key`: the part's own or the catalogue default (0 for unknown keys).
    pub fn param(&self, key: &str) -> f32 {
        param_of(self.part, &self.params, key)
    }

    /// Set `key`, clamped to the catalogue's range (unknown keys are ignored).
    pub fn set(&mut self, key: &str, value: f32) {
        if let Some(spec) = self.part.def().param(key) {
            self.params.insert(key.into(), spec.clamp(value));
        }
    }

    pub fn with(mut self, key: &str, value: f32) -> Self {
        self.set(key, value);
        self
    }

    /// Every parameter with its value, in catalogue order.
    pub fn all_params(&self) -> Params {
        let mut p = Params::of(self.part, &self.params);
        if self.part == PartKind::Fuselage {
            p.shape = Some(Arc::new(self.loft()));
        }
        p.material = materials::get(&self.material).or_else(|| match self.part {
            // A heat shield is an ablator even when the designer picked none.
            PartKind::HeatShield => materials::get("avcoat"),
            _ => None,
        });
        p.enabled = self.enabled;
        p
    }

    /// A shaped fuselage's loft as designed (unscaled), the default when it has none.
    pub fn loft(&self) -> loft::Loft {
        self.shape.clone().unwrap_or_default().fixed()
    }
}

/// A part's parameter values, defaults filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    pub kind: PartKind,
    pub values: Vec<(&'static str, f32)>,
    /// A shaped fuselage's loft as designed (before its stretch sliders).
    pub shape: Option<Arc<loft::Loft>>,
    /// What the part is made of, when the designer picked a material.
    pub material: Option<Arc<materials::Material>>,
    /// The part is switched on (see [`Part::enabled`]).
    pub enabled: bool,
}

impl Params {
    pub fn of(kind: PartKind, set: &BTreeMap<String, f32>) -> Self {
        Self {
            kind,
            values: kind
                .def()
                .params
                .iter()
                .map(|s| (s.key, param_of(kind, set, s.key)))
                .collect(),
            shape: None,
            material: None,
            enabled: true,
        }
    }

    /// A shaped fuselage's loft with its stretch sliders applied (part frame).
    pub fn loft(&self) -> loft::Loft {
        let base = match &self.shape {
            Some(s) => (**s).clone(),
            None => loft::Loft::default(),
        };
        base.scaled(self.loft_scale())
    }

    /// The stretch a shaped fuselage's sliders apply to its loft (width, length, height).
    pub fn loft_scale(&self) -> Vec3 {
        let k = |key: &str| {
            let v = self.get(key);
            if v > 0.0 { v } else { 1.0 }
        };
        Vec3::new(k("scale_width"), k("scale_length"), k("scale_height"))
    }

    pub fn get(&self, key: &str) -> f32 {
        self.values
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
            .unwrap_or(0.0)
    }

    /// A choice parameter as an index into its choices.
    pub fn choice(&self, key: &str) -> usize {
        self.get(key).round().max(0.0) as usize
    }

    /// A 0/1 parameter.
    pub fn flag(&self, key: &str) -> bool {
        self.get(key) >= 0.5
    }

    /// A stable hash of the values (mesh caches key on it).
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ self.kind as u64;
        for (_, v) in &self.values {
            h ^= v.to_bits() as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        if let Some(s) = &self.shape {
            h ^= s.hash();
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        if let Some(m) = &self.material {
            h ^= m.hash();
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        if !self.enabled {
            h = h.rotate_left(17) ^ 0x5bd1_e995;
        }
        h
    }
}

fn param_of(kind: PartKind, set: &BTreeMap<String, f32>, key: &str) -> f32 {
    let def = kind.def().param(key);
    match (set.get(key), def) {
        (Some(v), Some(spec)) => spec.clamp(*v),
        (Some(v), None) => *v,
        (None, Some(spec)) => spec.default,
        (None, None) => 0.0,
    }
}

/// A whole craft.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CraftDesign {
    pub name: String,
    pub kind: CraftKind,
    pub version: u32,
    pub livery: Livery,
    pub parts: Vec<Part>,
    /// Force and moment coefficients measured in the wind tunnel or towing tank
    /// ([`tunnel`]); used in flight while its shape hash matches the design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aero: Option<crate::aeromap::AeroMap>,
}

impl Default for CraftDesign {
    fn default() -> Self {
        Self {
            name: "craft".into(),
            kind: CraftKind::Rocket,
            version: DESIGN_VERSION,
            livery: Livery::default(),
            parts: Vec::new(),
            aero: None,
        }
    }
}

impl CraftDesign {
    pub fn new(name: &str, kind: CraftKind) -> Self {
        Self {
            name: name.into(),
            kind,
            ..Default::default()
        }
    }

    pub fn part(&self, id: u32) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn part_mut(&mut self, id: u32) -> Option<&mut Part> {
        self.parts.iter_mut().find(|p| p.id == id)
    }

    /// The root part (the first part without a parent).
    pub fn root(&self) -> Option<&Part> {
        self.parts.iter().find(|p| p.parent.is_none())
    }

    pub fn children(&self, id: u32) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(move |p| p.parent == Some(id))
    }

    /// An id no part has.
    pub fn next_id(&self) -> u32 {
        self.parts.iter().map(|p| p.id + 1).max().unwrap_or(1)
    }

    /// Add `part` under `parent` (`None` = the root) and return its id.
    pub fn add(&mut self, mut part: Part, parent: Option<u32>) -> u32 {
        part.id = self.next_id();
        part.parent = parent;
        let id = part.id;
        self.parts.push(part);
        id
    }

    /// Remove `id` and everything under it. Returns how many parts went.
    pub fn remove(&mut self, id: u32) -> usize {
        let mut gone = vec![id];
        let mut i = 0;
        while i < gone.len() {
            let p = gone[i];
            gone.extend(
                self.parts
                    .iter()
                    .filter(|c| c.parent == Some(p))
                    .map(|c| c.id),
            );
            i += 1;
        }
        let before = self.parts.len();
        self.parts.retain(|p| !gone.contains(&p.id));
        before - self.parts.len()
    }

    /// `id` and every part under it.
    pub fn subtree(&self, id: u32) -> Vec<u32> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            let p = out[i];
            out.extend(self.children(p).map(|c| c.id));
            i += 1;
        }
        out
    }

    /// The highest stage any part fires in.
    pub fn last_stage(&self) -> u32 {
        self.parts.iter().filter_map(|p| p.stage).max().unwrap_or(0)
    }

    /// Problems that stop the design from working (no root, a parent that doesn't exist, a
    /// loop). Empty when it is sound.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let roots = self.parts.iter().filter(|p| p.parent.is_none()).count();
        if self.parts.is_empty() {
            out.push("no parts".into());
        } else if roots != 1 {
            out.push(format!("{roots} root parts (need exactly one)"));
        }
        for p in &self.parts {
            if let Some(parent) = p.parent
                && self.part(parent).is_none()
            {
                out.push(format!("part {} hangs on missing part {parent}", p.id));
            }
            // Walk up: a loop never reaches the root.
            let mut at = p.parent;
            let mut steps = 0;
            while let Some(a) = at {
                steps += 1;
                if steps > self.parts.len() {
                    out.push(format!("part {} is in a loop", p.id));
                    break;
                }
                at = self.part(a).and_then(|q| q.parent);
            }
        }
        let mut ids: Vec<u32> = self.parts.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != self.parts.len() {
            out.push("two parts share an id".into());
        }
        out
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }
}
