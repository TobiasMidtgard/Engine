//! The parts a craft is built from: what each is, its procedural parameters (slider ranges,
//! defaults, units, choices) and its attach nodes. Sizes are free within the ranges: a tank is
//! as long and as wide as the design asks, and a part stacked under another takes its radius
//! when it is added (see `games/vehicle_creator`).

use engine_core::prelude::*;

/// Where a part sits in the creator's palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Command,
    Structure,
    Propellant,
    Engines,
    Power,
    Crew,
    Comms,
    Aero,
    Ground,
    Water,
    Air,
    Utility,
}

impl Category {
    pub const ALL: [Category; 12] = [
        Category::Command,
        Category::Structure,
        Category::Propellant,
        Category::Engines,
        Category::Power,
        Category::Crew,
        Category::Comms,
        Category::Aero,
        Category::Ground,
        Category::Water,
        Category::Air,
        Category::Utility,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::Command => "Command",
            Category::Structure => "Structure",
            Category::Propellant => "Propellant",
            Category::Engines => "Engines",
            Category::Power => "Power and heat",
            Category::Crew => "Crew and life support",
            Category::Comms => "Communications",
            Category::Aero => "Aero",
            Category::Ground => "Ground",
            Category::Water => "Water",
            Category::Air => "Air",
            Category::Utility => "Utility",
        }
    }
}

/// One slider (or choice) of a part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub step: f32,
    pub unit: &'static str,
    /// Names for a choice parameter (its value is the index); empty for a number.
    pub choices: &'static [&'static str],
}

impl ParamSpec {
    pub fn clamp(&self, v: f32) -> f32 {
        let v = v.clamp(self.min, self.max);
        if self.choices.is_empty() {
            v
        } else {
            v.round()
        }
    }

    pub fn is_choice(&self) -> bool {
        !self.choices.is_empty()
    }

    /// A choice's name for value `v`.
    pub fn choice_name(&self, v: f32) -> &'static str {
        self.choices
            .get(v.round().max(0.0) as usize)
            .copied()
            .unwrap_or("")
    }
}

/// How a probe core is fitted out: flying alone with its own solar wings and dish, or as the
/// avionics ring of a launcher's stage, flush with the tanks.
const PROBE_FITS: &[&str] = &["Probe with solar wings", "Avionics ring"];

const fn num(
    key: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    default: f32,
    step: f32,
    unit: &'static str,
) -> ParamSpec {
    ParamSpec {
        key,
        label,
        min,
        max,
        default,
        step,
        unit,
        choices: &[],
    }
}

const fn pick(
    key: &'static str,
    label: &'static str,
    choices: &'static [&'static str],
    default: f32,
) -> ParamSpec {
    ParamSpec {
        key,
        label,
        min: 0.0,
        max: (choices.len() - 1) as f32,
        default,
        step: 1.0,
        unit: "",
        choices,
    }
}

const ON_OFF: &[&str] = &["off", "on"];

pub const PROPELLANTS: &[&str] = &[
    "kerosene + LOX",
    "methane + LOX",
    "hydrogen + LOX",
    "hypergolic",
];
pub const CYCLES: &[&str] = &[
    "gas generator",
    "staged combustion",
    "full flow",
    "pressure fed",
    "expander",
];
pub const FINISHES: &[&str] = &[
    "painted",
    "stainless",
    "orange foam",
    "bare aluminium",
    "carbon",
];
pub const NOSES: &[&str] = &["ogive", "conic", "blunt", "von Karman"];
pub const CONTROLS: &[&str] = &["none", "aileron", "elevator", "rudder", "elevon", "flap"];
pub const WHEEL_STYLES: &[&str] = &["road", "off-road", "aircraft"];
/// Tyre compounds, in `carsim::Compound` order.
pub const COMPOUNDS: &[&str] = &[
    "street",
    "performance",
    "semi-slick",
    "slick",
    "all-season",
    "winter",
    "studded",
];
/// Brake pads, in `carsim::Pad` order.
pub const PADS: &[&str] = &["street", "sport", "race", "carbon-ceramic"];
pub const BODY_STYLES: &[&str] = &["coupe", "saloon", "pickup", "van", "buggy"];
pub const LAYOUTS: &[&str] = &["inline", "V", "flat", "radial"];
pub const STROKES: &[&str] = &["four-stroke", "two-stroke"];
pub const FUELS: &[&str] = &["petrol", "diesel", "heavy fuel oil"];
pub const INDUCTIONS: &[&str] = &["natural", "turbocharged", "supercharged"];
pub const COOLINGS: &[&str] = &["liquid", "air"];
pub const HULLS: &[&str] = &["planing", "displacement"];
pub const GASES: &[&str] = &["helium", "hydrogen", "hot air"];
pub const SEEKERS: &[&str] = &["infrared", "radar"];
pub const SKINS: &[&str] = &["aluminium", "carbon fibre", "steel", "wood and fabric"];
pub const CELLS: &[&str] = &["silicon", "triple-junction GaAs", "roll-out thin film"];
pub const CHEMISTRIES: &[&str] = &[
    "lithium-ion",
    "lithium-sulphur",
    "solid state",
    "nickel-hydrogen",
];
pub const PLANTS: &[&str] = &["radioisotope (RTG)", "fuel cell", "fission reactor"];
pub const ANTENNAS: &[&str] = &[
    "omni whip",
    "parabolic dish",
    "phased array",
    "laser terminal",
];
pub const BANDS: &[&str] = &["S band (2.2 GHz)", "X band (8.4 GHz)", "Ka band (32 GHz)"];
pub const HABITATS: &[&str] = &["rigid module", "inflatable", "cupola", "spin ring"];
pub const ECLSS: &[&str] = &[
    "open loop (LiOH, stored oxygen)",
    "regenerative (ISS-like)",
    "bioregenerative greenhouse",
];
pub const FLOATS: &[&str] = &["pontoon", "inflatable airbag", "buoy"];
pub const SHAPES: &[&str] = &[
    "cylinder",
    "cone",
    "sphere",
    "capsule",
    "box",
    "torus",
    "hex prism",
    "wedge",
];
pub const FUNCTIONS: &[&str] = &[
    "structure",
    "propellant tank",
    "habitat",
    "battery",
    "radiator",
    "float",
    "ballast",
];

/// A part type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Capsule,
    Probe,
    Cockpit,
    #[default]
    Tube,
    Nose,
    Tank,
    Booster,
    RocketEngine,
    Jet,
    Propeller,
    Screw,
    Wing,
    Fin,
    Wheel,
    Gear,
    CarBody,
    Motor,
    Hull,
    Rudder,
    Envelope,
    Gondola,
    Decoupler,
    RadialDecoupler,
    Parachute,
    Leg,
    HeatShield,
    ReactionWheel,
    Rcs,
    Warhead,
    Seeker,
    Fuselage,
    BoosterLeg,
    GridFin,
    Fairing,
    Satellite,
    SolarPanel,
    Battery,
    PowerPlant,
    Antenna,
    Radiator,
    Habitat,
    LifeSupport,
    DockingPort,
    Truss,
    Float,
    Custom,
    EngineMount,
}

/// A part type's catalogue entry.
#[derive(Debug, Clone, Copy)]
pub struct PartDef {
    pub kind: PartKind,
    /// Its id in designs (`tank`, `rocket_engine`).
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub blurb: &'static str,
    pub params: &'static [ParamSpec],
    /// Fires in a stage (engines, decouplers, parachutes).
    pub stages: bool,
    /// Stacks along its own Y axis (has `top` and/or `bottom` nodes).
    pub stack: bool,
}

impl PartDef {
    pub fn param(&self, key: &str) -> Option<&'static ParamSpec> {
        self.params.iter().find(|p| p.key == key)
    }
}

macro_rules! def {
    ($kind:ident, $id:literal, $name:literal, $cat:ident, $stages:literal, $stack:literal, $blurb:literal, [$($p:expr),* $(,)?]) => {
        PartDef {
            kind: PartKind::$kind,
            id: $id,
            name: $name,
            category: Category::$cat,
            blurb: $blurb,
            params: &[$($p),*],
            stages: $stages,
            stack: $stack,
        }
    };
}

pub static CATALOG: &[PartDef] = &[
    def!(
        Capsule,
        "capsule",
        "Crew capsule",
        Command,
        false,
        true,
        "Blunt-cone crew capsule with windows, hatch and docking ring.",
        [
            num("radius", "Base radius", 0.6, 3.5, 1.9, 0.05, "m"),
            num("height", "Height", 1.2, 5.0, 3.0, 0.05, "m"),
            num("crew", "Crew", 1.0, 7.0, 4.0, 1.0, "")
        ]
    ),
    def!(
        Probe,
        "probe",
        "Probe core",
        Command,
        false,
        true,
        "Guidance computer, batteries and antennas in a short drum.",
        [
            num("radius", "Radius", 0.15, 7.0, 0.6, 0.05, "m"),
            num("height", "Height", 0.1, 1.5, 0.35, 0.05, "m"),
            pick("fit", "Fitted as", PROBE_FITS, 0.0)
        ]
    ),
    def!(
        Cockpit,
        "cockpit",
        "Cockpit",
        Command,
        false,
        true,
        "Pilot's section with a framed canopy on its +Z side (on top when the fuselage points \
         forward); taper it to make a nose.",
        [
            num("radius", "Radius", 0.4, 2.5, 0.75, 0.05, "m"),
            num("length", "Length", 1.5, 10.0, 3.6, 0.1, "m"),
            num("taper", "Front radius", 0.05, 1.0, 1.0, 0.01, "of radius"),
            num("canopy", "Canopy bubble", 0.0, 1.0, 0.6, 0.05, "")
        ]
    ),
    def!(
        Tube,
        "tube",
        "Fuselage / adapter",
        Structure,
        false,
        true,
        "Hollow stringer-stiffened section; different end radii make an adapter.",
        [
            num("length", "Length", 0.1, 40.0, 3.0, 0.1, "m"),
            num("radius_top", "Top radius", 0.05, 7.0, 1.0, 0.05, "m"),
            num("radius_bottom", "Bottom radius", 0.05, 7.0, 1.0, 0.05, "m"),
            num("squareness", "Squareness", 0.0, 1.0, 0.0, 0.05, ""),
            pick("finish", "Finish", FINISHES, 0.0),
            pick(
                "windows",
                "Cabin windows",
                &["none", "one row", "row and cheatline"],
                0.0
            )
        ]
    ),
    def!(
        Fuselage,
        "fuselage",
        "Shaped fuselage",
        Structure,
        false,
        true,
        "A freeform body lofted through cross-sections: drag their points in the view, add \
         or remove sections, make panels glass or open. Its mass and drag come from its \
         shape.",
        [
            num("scale_length", "Stretch length", 0.25, 4.0, 1.0, 0.01, "×"),
            num("scale_width", "Stretch width", 0.25, 4.0, 1.0, 0.01, "×"),
            num("scale_height", "Stretch height", 0.25, 4.0, 1.0, 0.01, "×"),
            num("skin_mm", "Skin thickness", 0.3, 12.0, 1.0, 0.1, "mm"),
            pick("material", "Skin", SKINS, 0.0),
            pick(
                "cabin",
                "Inside",
                &["empty", "crew seats", "passenger cabin"],
                1.0
            ),
            pick("intakes", "Air intakes", &["none", "cheek"], 0.0)
        ]
    ),
    def!(
        Nose,
        "nose",
        "Nose cone",
        Structure,
        false,
        true,
        "Aerodynamic nose; von Karman has the least wave drag.",
        [
            num("length", "Length", 0.2, 20.0, 3.0, 0.1, "m"),
            num("radius", "Base radius", 0.05, 7.0, 1.0, 0.05, "m"),
            pick("shape", "Shape", NOSES, 3.0),
            num("squareness", "Squareness", 0.0, 1.0, 0.0, 0.05, ""),
            pick("finish", "Finish", FINISHES, 0.0)
        ]
    ),
    def!(
        Tank,
        "tank",
        "Propellant tank",
        Propellant,
        false,
        true,
        "Liquid propellant tank with domed bulkheads; mass follows its wall area and pressure.",
        [
            num("length", "Length", 0.4, 70.0, 8.0, 0.1, "m"),
            num("radius", "Radius", 0.2, 7.0, 1.8, 0.05, "m"),
            pick("propellant", "Propellant", PROPELLANTS, 0.0),
            num("fill", "Fill", 0.0, 1.0, 1.0, 0.01, ""),
            pick("finish", "Finish", FINISHES, 0.0),
            pick("wear", "Wear", &["new", "flown"], 0.0)
        ]
    ),
    def!(
        Booster,
        "booster",
        "Solid booster",
        Propellant,
        true,
        true,
        "Segmented solid rocket motor with its own nozzle; burns to the end once lit.",
        [
            num("length", "Length", 1.0, 50.0, 14.0, 0.1, "m"),
            num("radius", "Radius", 0.1, 3.0, 0.9, 0.05, "m"),
            num("thrust_kn", "Thrust", 1.0, 16000.0, 2200.0, 10.0, "kN"),
            pick("finish", "Finish", FINISHES, 0.0)
        ]
    ),
    def!(
        RocketEngine,
        "rocket_engine",
        "Liquid rocket engine",
        Engines,
        true,
        true,
        "Designed from thrust, cycle and nozzle expansion: a bigger bell gives more vacuum Isp \
         and less sea-level thrust, and is drawn at that size.",
        [
            num("thrust_kn", "Vacuum thrust", 0.5, 5000.0, 900.0, 5.0, "kN"),
            num("expansion", "Expansion ratio", 3.0, 250.0, 16.0, 0.5, ""),
            pick("cycle", "Cycle", CYCLES, 0.0),
            pick("propellant", "Propellant", PROPELLANTS, 0.0),
            num("gimbal_deg", "Gimbal", 0.0, 12.0, 5.0, 0.5, "deg"),
            num("count", "Engines in cluster", 1.0, 33.0, 1.0, 1.0, ""),
            num("skirt", "Thrust skirt radius", 0.0, 7.0, 0.0, 0.05, "m")
        ]
    ),
    def!(
        EngineMount,
        "engine_mount",
        "Engine mount plate",
        Engines,
        false,
        true,
        "Splits a stage's bottom into rings of engine mounts: one, a ring, a centre engine \
         and a ring, up to 33 in three rings. An engine on a ring is placed on all its mounts.",
        [
            num("radius", "Radius", 0.2, 9.0, 1.85, 0.05, "m"),
            pick("layout", "Mounts", &crate::craft::mounts::LAYOUT_NAMES, 6.0),
            num("spread", "Outer ring", 0.4, 0.95, 0.74, 0.01, "of radius"),
            num("depth", "Depth", 0.1, 3.0, 0.6, 0.05, "m")
        ]
    ),
    def!(
        Jet,
        "jet",
        "Jet engine",
        Engines,
        false,
        true,
        "Turbojet or turbofan designed from its airflow, bypass, compressor stages and turbine \
         temperature; thrust, fuel burn and size come from the cycle. Intake on +Y.",
        [
            num("airflow", "Airflow", 5.0, 1500.0, 355.0, 1.0, "kg/s"),
            num("bypass", "Bypass ratio", 0.0, 12.0, 5.1, 0.1, ""),
            num("fan_pr", "Fan pressure ratio", 1.2, 4.5, 1.6, 0.05, ""),
            num("axial", "Axial compressor stages", 2.0, 20.0, 12.0, 1.0, ""),
            num("centrifugal", "Centrifugal stages", 0.0, 2.0, 0.0, 1.0, ""),
            num(
                "tit_k",
                "Turbine inlet temperature",
                1000.0,
                2100.0,
                1500.0,
                10.0,
                "K"
            ),
            pick("afterburner", "Afterburner", ON_OFF, 0.0),
            pick("cowl", "Cowling", &["closed", "cutaway"], 0.0)
        ]
    ),
    def!(
        Propeller,
        "propeller",
        "Propeller engine",
        Engines,
        false,
        true,
        "Piston, turboprop or electric engine with spinner and blades, designed cylinder by \
         cylinder or stage by stage; thrust on +Y.",
        [
            pick(
                "family",
                "Engine",
                &["piston", "turboprop", "electric"],
                0.0
            ),
            pick("layout", "Layout", LAYOUTS, 2.0),
            num("cylinders", "Cylinders", 1.0, 28.0, 4.0, 1.0, ""),
            num("bore_mm", "Bore", 50.0, 200.0, 130.2, 0.2, "mm"),
            num("stroke_mm", "Stroke", 40.0, 250.0, 111.1, 0.2, "mm"),
            pick("strokes", "Cycle", STROKES, 0.0),
            pick("fuel", "Fuel", FUELS, 0.0),
            pick("induction", "Induction", INDUCTIONS, 0.0),
            num("boost_bar", "Boost", 0.0, 3.0, 0.0, 0.05, "bar"),
            num(
                "compression",
                "Compression ratio",
                5.0,
                22.0,
                8.5,
                0.1,
                ":1"
            ),
            pick("cooling", "Cooling", COOLINGS, 1.0),
            num("tune", "Cam tune (torque to revs)", 0.0, 1.0, 0.3, 0.05, ""),
            num("bank_deg", "V angle", 45.0, 135.0, 90.0, 5.0, "deg"),
            num("airflow", "Airflow", 0.5, 30.0, 3.0, 0.1, "kg/s"),
            num("axial", "Axial compressor stages", 0.0, 10.0, 3.0, 1.0, ""),
            num("centrifugal", "Centrifugal stages", 0.0, 2.0, 1.0, 1.0, ""),
            num(
                "tit_k",
                "Turbine inlet temperature",
                1000.0,
                1700.0,
                1280.0,
                10.0,
                "K"
            ),
            num("motor_kw", "Motor power", 5.0, 3000.0, 60.0, 5.0, "kW"),
            num(
                "base_rpm",
                "Base speed",
                500.0,
                10000.0,
                2000.0,
                50.0,
                "rpm"
            ),
            num("max_rpm", "Top speed", 1000.0, 12000.0, 2600.0, 50.0, "rpm"),
            num("voltage", "Voltage", 48.0, 1000.0, 400.0, 10.0, "V"),
            num("battery_kwh", "Battery", 1.0, 400.0, 25.0, 0.5, "kWh"),
            num("reduction", "Reduction gear", 1.0, 20.0, 1.0, 0.05, ":1"),
            num("diameter", "Propeller diameter", 0.5, 7.0, 2.0, 0.05, "m"),
            num("blades", "Blades", 2.0, 8.0, 3.0, 1.0, ""),
            pick("cowl", "Cowling", &["closed", "cutaway"], 0.0)
        ]
    ),
    def!(
        Screw,
        "screw",
        "Ship propeller",
        Water,
        false,
        true,
        "Shaft, strut and bronze screw driven by a marine engine you design (diesel, gas turbine \
         or electric); pushes only under water, and a steerable drive turns its thrust with the \
         helm. Thrust on +Y.",
        [
            pick(
                "family",
                "Engine",
                &["piston", "gas turbine", "electric"],
                0.0
            ),
            pick("layout", "Layout", LAYOUTS, 0.0),
            num("cylinders", "Cylinders", 1.0, 20.0, 6.0, 1.0, ""),
            num("bore_mm", "Bore", 50.0, 1000.0, 114.0, 1.0, "mm"),
            num("stroke_mm", "Stroke", 40.0, 3500.0, 135.0, 1.0, "mm"),
            pick("strokes", "Cycle", STROKES, 0.0),
            pick("fuel", "Fuel", FUELS, 1.0),
            pick("induction", "Induction", INDUCTIONS, 1.0),
            num("boost_bar", "Boost", 0.0, 4.5, 1.8, 0.05, "bar"),
            num(
                "compression",
                "Compression ratio",
                6.0,
                24.0,
                17.0,
                0.1,
                ":1"
            ),
            pick("cooling", "Cooling", COOLINGS, 0.0),
            num("tune", "Cam tune (torque to revs)", 0.0, 1.0, 0.5, 0.05, ""),
            num("bank_deg", "V angle", 45.0, 135.0, 90.0, 5.0, "deg"),
            num("airflow", "Airflow", 5.0, 200.0, 70.0, 0.5, "kg/s"),
            num("axial", "Axial compressor stages", 0.0, 20.0, 11.0, 1.0, ""),
            num("centrifugal", "Centrifugal stages", 0.0, 1.0, 0.0, 1.0, ""),
            num(
                "tit_k",
                "Turbine inlet temperature",
                1000.0,
                1700.0,
                1500.0,
                10.0,
                "K"
            ),
            num("motor_kw", "Motor power", 5.0, 30000.0, 400.0, 5.0, "kW"),
            num("base_rpm", "Base speed", 100.0, 6000.0, 900.0, 10.0, "rpm"),
            num("max_rpm", "Top speed", 200.0, 8000.0, 1200.0, 10.0, "rpm"),
            num("voltage", "Voltage", 24.0, 6600.0, 1000.0, 10.0, "V"),
            num("battery_kwh", "Battery", 1.0, 10000.0, 1500.0, 1.0, "kWh"),
            num("reduction", "Reduction gear", 1.0, 40.0, 2.0, 0.1, ":1"),
            num("diameter", "Screw diameter", 0.15, 10.0, 0.55, 0.01, "m"),
            num("blades", "Blades", 2.0, 7.0, 4.0, 1.0, ""),
            pick("drive", "Drive", &["fixed shaft", "steerable drive"], 0.0)
        ]
    ),
    def!(
        Wing,
        "wing",
        "Wing",
        Aero,
        false,
        false,
        "Tapered, swept wing panel with an airfoil and a control surface. Root on the parent, \
         span along +X.",
        [
            num("span", "Span", 0.3, 45.0, 5.0, 0.05, "m"),
            num("root_chord", "Root chord", 0.2, 25.0, 2.0, 0.05, "m"),
            num("tip_chord", "Tip chord", 0.05, 20.0, 1.0, 0.05, "m"),
            num("sweep_deg", "Sweep", -30.0, 75.0, 5.0, 0.5, "deg"),
            num("dihedral_deg", "Dihedral", -15.0, 20.0, 3.0, 0.5, "deg"),
            num(
                "washout_deg",
                "Washout (tip twist)",
                -4.0,
                8.0,
                0.0,
                0.5,
                "deg"
            ),
            num(
                "thickness",
                "Thickness",
                0.03,
                0.22,
                0.12,
                0.005,
                "of chord"
            ),
            num("camber", "Camber", 0.0, 0.06, 0.02, 0.005, "of chord"),
            num("flap", "Control surface", 0.0, 0.45, 0.25, 0.01, "of chord"),
            pick("control", "Moves with", CONTROLS, 1.0),
            num("winglet", "Winglet", 0.0, 0.3, 0.0, 0.01, "of span"),
            num("fairing", "Root fairing", 0.0, 1.0, 0.0, 0.05, ""),
            pick(
                "stores",
                "Stores (drawn only)",
                &["none", "wingtip missiles", "tips and pylons"],
                0.0
            )
        ]
    ),
    def!(
        Fin,
        "fin",
        "Rocket fin",
        Aero,
        false,
        false,
        "Thin swept fin for missiles and rockets; can steer.",
        [
            num("span", "Span", 0.05, 8.0, 1.2, 0.02, "m"),
            num("root_chord", "Root chord", 0.1, 10.0, 1.6, 0.02, "m"),
            num("tip_chord", "Tip chord", 0.0, 8.0, 0.6, 0.02, "m"),
            num("sweep_deg", "Sweep", 0.0, 75.0, 40.0, 0.5, "deg"),
            pick("control", "Steers", ON_OFF, 0.0),
            num("hinge", "Hinged share", 0.0, 0.5, 0.0, 0.01, "of chord")
        ]
    ),
    def!(
        Wheel,
        "wheel",
        "Wheel",
        Ground,
        false,
        false,
        "Tyre, rim, brake and suspension. Hub face on the parent, axle along X.",
        [
            num("radius", "Radius", 0.12, 1.4, 0.33, 0.01, "m"),
            num("width", "Width", 0.06, 0.9, 0.25, 0.01, "m"),
            num("travel", "Suspension travel", 0.04, 0.7, 0.2, 0.01, "m"),
            pick("steer", "Steers", ON_OFF, 0.0),
            pick("drive", "Driven", ON_OFF, 1.0),
            pick("brake", "Brakes", ON_OFF, 1.0),
            pick("style", "Style", WHEEL_STYLES, 0.0),
            pick("compound", "Tyre compound", COMPOUNDS, 1.0),
            num("grip_trim", "Grip trim", 0.8, 1.2, 1.0, 0.01, "x"),
            num(
                "pressure",
                "Tyre pressure (cold)",
                1.2,
                3.5,
                2.3,
                0.05,
                "bar"
            ),
            num(
                "ride_hz",
                "Spring rate (ride frequency)",
                0.8,
                4.0,
                1.8,
                0.05,
                "Hz"
            ),
            num("progression", "Spring progression", 0.0, 1.5, 0.3, 0.05, ""),
            num("preload", "Spring preload", 0.0, 3000.0, 0.0, 50.0, "N"),
            num(
                "damping",
                "Damping (of critical)",
                0.15,
                0.9,
                0.42,
                0.01,
                ""
            ),
            num("rebound", "Rebound to bump", 0.8, 2.5, 1.5, 0.05, "x"),
            num("damper_knee", "Damper knee", 0.0, 0.5, 0.12, 0.01, "m/s"),
            num("arb", "Anti-roll bar", 0.0, 3.0, 1.0, 0.05, "x"),
            num("camber", "Camber", -5.0, 2.0, -1.0, 0.1, "deg"),
            num("toe", "Toe-in", -1.0, 1.0, 0.05, 0.01, "deg"),
            num("caster", "Caster", 0.0, 10.0, 5.0, 0.1, "deg"),
            num(
                "camber_gain",
                "Camber gain",
                -60.0,
                0.0,
                -20.0,
                1.0,
                "deg/m"
            ),
            pick("pads", "Brake pads", PADS, 0.0),
            pick("vented", "Vented discs", ON_OFF, 1.0)
        ]
    ),
    def!(
        Gear,
        "gear",
        "Landing gear",
        Ground,
        false,
        false,
        "Oleo strut with a wheel; retracts in flight.",
        [
            num("height", "Strut length", 0.3, 5.0, 1.2, 0.05, "m"),
            num("wheel_radius", "Wheel radius", 0.12, 1.0, 0.3, 0.01, "m"),
            pick("steer", "Steers", ON_OFF, 0.0),
            pick("wheels", "Wheels", &["single", "twin"], 0.0)
        ]
    ),
    def!(
        CarBody,
        "car_body",
        "Car body",
        Ground,
        false,
        false,
        "Sculpted body shell with cabin, glass, lights and interior; faces -Z.",
        [
            pick("style", "Style", BODY_STYLES, 0.0),
            num("length", "Length", 2.6, 8.0, 4.4, 0.05, "m"),
            num("width", "Width", 1.3, 2.6, 1.86, 0.01, "m"),
            num("height", "Height", 0.9, 2.8, 1.28, 0.01, "m"),
            num("wheelbase", "Wheelbase", 1.6, 5.0, 2.65, 0.01, "m"),
            num("cabin", "Cabin forward", 0.0, 1.0, 0.45, 0.01, ""),
            num("clearance", "Ground clearance", 0.06, 0.6, 0.13, 0.01, "m"),
            num(
                "wheel_radius",
                "Wheel arch radius",
                0.25,
                0.9,
                0.34,
                0.01,
                "m"
            )
        ]
    ),
    def!(
        Motor,
        "motor",
        "Car powertrain",
        Ground,
        false,
        false,
        "Engine and gearbox driving the wheels marked Driven: design the engine cylinder by \
         cylinder (or an electric motor and pack), or pick a standard one.",
        [
            pick("family", "Engine", &["piston", "electric"], 0.0),
            pick("layout", "Layout", LAYOUTS, 0.0),
            num("cylinders", "Cylinders", 1.0, 16.0, 4.0, 1.0, ""),
            num("bore_mm", "Bore", 50.0, 140.0, 82.5, 0.5, "mm"),
            num("stroke_mm", "Stroke", 40.0, 140.0, 92.8, 0.5, "mm"),
            pick("strokes", "Cycle", STROKES, 0.0),
            pick("fuel", "Fuel", FUELS, 0.0),
            pick("induction", "Induction", INDUCTIONS, 1.0),
            num("boost_bar", "Boost", 0.0, 3.0, 1.1, 0.05, "bar"),
            num(
                "compression",
                "Compression ratio",
                6.0,
                23.0,
                9.6,
                0.1,
                ":1"
            ),
            pick("cooling", "Cooling", COOLINGS, 0.0),
            num("tune", "Cam tune (torque to revs)", 0.0, 1.0, 0.5, 0.05, ""),
            num("bank_deg", "V angle", 45.0, 135.0, 90.0, 5.0, "deg"),
            num("motor_kw", "Motor power", 10.0, 1500.0, 150.0, 5.0, "kW"),
            num(
                "base_rpm",
                "Base speed",
                1000.0,
                12000.0,
                4500.0,
                100.0,
                "rpm"
            ),
            num(
                "max_rpm",
                "Top speed",
                4000.0,
                25000.0,
                14000.0,
                100.0,
                "rpm"
            ),
            num("voltage", "Voltage", 48.0, 1000.0, 400.0, 10.0, "V"),
            num("battery_kwh", "Battery", 5.0, 200.0, 60.0, 1.0, "kWh"),
            num("gears", "Gears", 1.0, 10.0, 6.0, 1.0, "")
        ]
    ),
    def!(
        Hull,
        "hull",
        "Boat hull",
        Water,
        false,
        false,
        "V-bottom hull with chines, spray rails and deck; faces -Z. It floats on its real shape.",
        [
            pick("style", "Style", HULLS, 0.0),
            num("length", "Length", 2.5, 80.0, 8.0, 0.1, "m"),
            num("beam", "Beam", 0.8, 16.0, 2.6, 0.05, "m"),
            num("depth", "Depth", 0.4, 10.0, 1.3, 0.05, "m"),
            num("deadrise_deg", "Deadrise", 0.0, 30.0, 20.0, 0.5, "deg"),
            num("flare", "Bow flare", 0.0, 1.0, 0.5, 0.05, ""),
            pick("layout", "Deck", &["flush", "runabout"], 0.0)
        ]
    ),
    def!(
        Rudder,
        "rudder",
        "Rudder",
        Water,
        false,
        false,
        "Steering blade that works in water (and in air on an airship).",
        [
            num("span", "Depth", 0.1, 6.0, 0.6, 0.02, "m"),
            num("chord", "Chord", 0.1, 4.0, 0.4, 0.02, "m")
        ]
    ),
    def!(
        Envelope,
        "envelope",
        "Gas envelope",
        Air,
        false,
        true,
        "Streamlined gas envelope; lifts by the air it displaces.",
        [
            num("length", "Length", 6.0, 260.0, 60.0, 0.5, "m"),
            num("diameter", "Diameter", 2.0, 50.0, 14.0, 0.1, "m"),
            pick("gas", "Gas", GASES, 0.0),
            num("fill", "Fill", 0.3, 1.0, 0.95, 0.01, "")
        ]
    ),
    def!(
        Gondola,
        "gondola",
        "Gondola",
        Air,
        false,
        false,
        "Crew and passenger car with windows, or an open boat cockpit; faces -Z.",
        [
            num("length", "Length", 1.5, 40.0, 9.0, 0.1, "m"),
            num("width", "Width", 1.0, 8.0, 2.6, 0.05, "m"),
            num("height", "Height", 1.0, 6.0, 2.3, 0.05, "m"),
            pick("style", "Style", &["enclosed cabin", "open cockpit"], 0.0)
        ]
    ),
    def!(
        Decoupler,
        "decoupler",
        "Stack decoupler",
        Utility,
        true,
        true,
        "Separation ring with pyrotechnic bolts; drops everything under it when it fires.",
        [
            num("radius", "Radius", 0.1, 7.0, 1.8, 0.05, "m"),
            num("height", "Height", 0.05, 3.0, 0.4, 0.05, "m")
        ]
    ),
    def!(
        RadialDecoupler,
        "radial_decoupler",
        "Radial decoupler",
        Utility,
        true,
        false,
        "Side mount for boosters and pods; drops them when it fires.",
        [num("size", "Size", 0.1, 2.0, 0.4, 0.02, "m")]
    ),
    def!(
        Parachute,
        "parachute",
        "Parachute",
        Utility,
        true,
        true,
        "Packed main parachute; deploys when its stage fires.",
        [
            num("canopy_m", "Canopy diameter", 1.0, 60.0, 16.0, 0.5, "m"),
            num("radius", "Pack radius", 0.1, 2.0, 0.45, 0.05, "m")
        ]
    ),
    def!(
        Leg,
        "leg",
        "Landing leg",
        Utility,
        true,
        false,
        "Folding landing leg with a pad.",
        [num("length", "Length", 0.4, 15.0, 3.0, 0.1, "m")]
    ),
    def!(
        BoosterLeg,
        "booster_leg",
        "Folding booster leg",
        Utility,
        false,
        false,
        "A long carbon leg folded flat up the side of a stage; a telescoping strut swings it \
         down and out for landing, and it carries the stage on its foot once locked.",
        [
            num("length", "Length", 2.0, 25.0, 10.0, 0.1, "m"),
            num("width", "Width at the hinge", 0.4, 5.0, 1.6, 0.05, "m"),
            num("swing_deg", "Opens by", 95.0, 140.0, 118.0, 1.0, "deg")
        ]
    ),
    def!(
        GridFin,
        "grid_fin",
        "Grid fin",
        Aero,
        false,
        false,
        "A lattice fin folded flat against the stage; it swings out square to the air and \
         turns to steer a booster falling tail first.",
        [
            num("size", "Length", 0.4, 6.0, 2.4, 0.05, "m"),
            num("width", "Width", 0.4, 6.0, 2.0, 0.05, "m"),
            num("chord", "Depth", 0.04, 0.6, 0.16, 0.01, "m"),
            num("cells", "Cells across", 3.0, 12.0, 6.0, 1.0, "")
        ]
    ),
    def!(
        Fairing,
        "fairing",
        "Payload fairing half",
        Structure,
        true,
        false,
        "Half of a clamshell nose fairing; mount two around a payload deck. Each half is \
         pushed off sideways when its stage fires.",
        [
            num("radius", "Radius", 0.3, 7.0, 2.6, 0.05, "m"),
            num("length", "Length", 1.0, 40.0, 12.0, 0.1, "m"),
            num("nose", "Nose share of length", 0.15, 0.7, 0.4, 0.01, ""),
            pick("finish", "Finish", FINISHES, 0.0)
        ]
    ),
    def!(
        Satellite,
        "satellite",
        "Flat-pack satellite",
        Command,
        true,
        true,
        "A flat satellite bus with a phased-array face and a folded solar wing, made to \
         stack by the dozen; each lets go of the one below when its stage fires.",
        [
            num("width", "Width", 0.6, 8.0, 3.2, 0.05, "m"),
            num("depth", "Depth", 0.4, 6.0, 1.6, 0.05, "m"),
            num("thickness", "Thickness", 0.08, 1.0, 0.26, 0.01, "m"),
            num("mass_kg", "Mass", 20.0, 6000.0, 300.0, 5.0, "kg")
        ]
    ),
    def!(
        HeatShield,
        "heat_shield",
        "Heat shield",
        Utility,
        false,
        true,
        "Shield for re-entry: an ablator (AVCOAT unless you pick another material) that chars \
         and erodes, soaking up the heat; thicker takes a hotter entry.",
        [
            num("radius", "Radius", 0.3, 7.0, 1.95, 0.05, "m"),
            num(
                "thickness_cm",
                "Ablator thickness",
                0.5,
                20.0,
                4.0,
                0.1,
                "cm"
            )
        ]
    ),
    def!(
        ReactionWheel,
        "reaction_wheel",
        "Reaction wheel",
        Utility,
        false,
        true,
        "Spins up to turn the craft without propellant.",
        [
            num("radius", "Radius", 0.1, 4.0, 0.6, 0.05, "m"),
            num("torque_knm", "Torque", 0.1, 400.0, 5.0, 0.1, "kN·m")
        ]
    ),
    def!(
        Rcs,
        "rcs",
        "RCS block",
        Utility,
        false,
        false,
        "Four-nozzle reaction control thruster block with its own propellant bottle.",
        [
            num(
                "thrust_n",
                "Thrust per nozzle",
                20.0,
                60000.0,
                450.0,
                10.0,
                "N"
            ),
            num("propellant_kg", "Propellant", 0.0, 6000.0, 20.0, 5.0, "kg")
        ]
    ),
    def!(
        Warhead,
        "warhead",
        "Warhead",
        Utility,
        false,
        true,
        "Blast-fragmentation warhead section.",
        [
            num("radius", "Radius", 0.05, 1.5, 0.25, 0.01, "m"),
            num("length", "Length", 0.2, 4.0, 0.9, 0.05, "m"),
            num("mass_kg", "Mass", 2.0, 2000.0, 90.0, 1.0, "kg")
        ]
    ),
    def!(
        Seeker,
        "seeker",
        "Seeker head",
        Utility,
        false,
        true,
        "Guidance seeker under a dome; the missile flies toward what it sees.",
        [
            num("radius", "Radius", 0.05, 1.5, 0.25, 0.01, "m"),
            pick("kind", "Seeker", SEEKERS, 0.0),
            num("cone_deg", "Field of view", 2.0, 90.0, 30.0, 1.0, "deg"),
            num("nav_gain", "Navigation gain", 2.0, 6.0, 4.0, 0.1, "")
        ]
    ),
    def!(
        SolarPanel,
        "solar_panel",
        "Solar array",
        Power,
        false,
        false,
        "A wing of solar cells on a boom: power in sunlight, falling with the square of the \
         distance from the Sun.",
        [
            num("area", "Cell area", 0.5, 600.0, 30.0, 0.5, "m²"),
            num("aspect", "Length / width", 1.0, 14.0, 4.0, 0.1, ""),
            pick("cells", "Cells", CELLS, 1.0)
        ]
    ),
    def!(
        Battery,
        "battery",
        "Battery",
        Power,
        false,
        false,
        "Stores power for the night side of an orbit and for peaks.",
        [
            num("capacity_kwh", "Capacity", 0.05, 2000.0, 12.0, 0.05, "kWh"),
            pick("chemistry", "Chemistry", CHEMISTRIES, 0.0)
        ]
    ),
    def!(
        PowerPlant,
        "power_plant",
        "Power plant",
        Power,
        false,
        false,
        "Power that does not need the Sun: a radioisotope generator, a fuel cell burning \
         hydrogen and oxygen, or a small fission reactor behind its shadow shield.",
        [
            pick("kind", "Kind", PLANTS, 0.0),
            num("power_kw", "Electric power", 0.05, 2000.0, 0.11, 0.01, "kW")
        ]
    ),
    def!(
        Antenna,
        "antenna",
        "Antenna",
        Comms,
        false,
        false,
        "Talks to the ground: a bigger dish, a higher band or more power carries more data \
         farther (the link is worked out against a 34 m deep-space station).",
        [
            pick("kind", "Kind", ANTENNAS, 1.0),
            num("diameter", "Dish or aperture", 0.05, 12.0, 2.0, 0.05, "m"),
            pick("band", "Band", BANDS, 1.0),
            num("power_w", "Transmit power", 0.5, 2000.0, 20.0, 0.5, "W")
        ]
    ),
    def!(
        Radiator,
        "radiator",
        "Radiator",
        Power,
        false,
        false,
        "A two-sided panel that sheds the craft's waste heat into space by radiation \
         (σεT⁴ from both faces).",
        [
            num("area", "Panel area", 0.5, 400.0, 20.0, 0.5, "m²"),
            num(
                "temp_k",
                "Running temperature",
                250.0,
                1200.0,
                290.0,
                5.0,
                "K"
            )
        ]
    ),
    def!(
        Habitat,
        "habitat",
        "Habitat module",
        Crew,
        false,
        true,
        "Where a crew lives: a rigid aluminium module, an inflatable that packs small for \
         launch, a cupola of windows, or a spinning ring that makes gravity.",
        [
            pick("kind", "Kind", HABITATS, 0.0),
            num("radius", "Radius", 0.8, 12.0, 2.1, 0.05, "m"),
            num("length", "Length", 0.8, 30.0, 7.0, 0.1, "m"),
            num("crew", "Crew it houses", 0.0, 40.0, 3.0, 1.0, ""),
            num("spin_rpm", "Spin (rings)", 0.0, 6.0, 3.0, 0.1, "rpm")
        ]
    ),
    def!(
        LifeSupport,
        "life_support",
        "Life support",
        Crew,
        false,
        false,
        "Keeps the air and water fit to live on: scrubs CO₂, makes oxygen, recycles water, \
         and stores the consumables for the days it is sized for.",
        [
            pick("kind", "System", ECLSS, 1.0),
            num("crew", "Crew it serves", 1.0, 40.0, 4.0, 1.0, ""),
            num("days", "Supplies for", 1.0, 1500.0, 60.0, 1.0, "days")
        ]
    ),
    def!(
        DockingPort,
        "docking_port",
        "Docking port",
        Structure,
        false,
        true,
        "An androgynous docking ring with guide petals and a hatch.",
        [num("radius", "Radius", 0.3, 3.0, 0.8, 0.05, "m")]
    ),
    def!(
        Truss,
        "truss",
        "Truss",
        Structure,
        false,
        true,
        "A square lattice girder: carries arrays and radiators far from the modules.",
        [
            num("length", "Length", 0.5, 60.0, 10.0, 0.1, "m"),
            num("width", "Width", 0.3, 8.0, 1.8, 0.05, "m")
        ]
    ),
    def!(
        Float,
        "float",
        "Float",
        Water,
        false,
        false,
        "Keeps a craft on the water: a seaplane pontoon, an airbag that inflates for a \
         splashdown, or a round buoy.",
        [
            pick("kind", "Kind", FLOATS, 0.0),
            num("length", "Length", 0.3, 20.0, 4.0, 0.05, "m"),
            num("radius", "Radius", 0.1, 3.0, 0.45, 0.01, "m")
        ]
    ),
    def!(
        Custom,
        "custom",
        "Custom part",
        Structure,
        false,
        true,
        "A part of your own: pick a shape, size it, give it a wall and a material, and say \
         what it does. Its mass, volume and strength come from what it is made of.",
        [
            pick("shape", "Shape", SHAPES, 0.0),
            pick("function", "What it does", FUNCTIONS, 0.0),
            num("length", "Length", 0.05, 60.0, 2.0, 0.05, "m"),
            num(
                "radius_bottom",
                "Radius (bottom)",
                0.02,
                15.0,
                1.0,
                0.01,
                "m"
            ),
            num("radius_top", "Radius (top)", 0.0, 15.0, 1.0, 0.01, "m"),
            num("width", "Width", 0.05, 40.0, 2.0, 0.05, "m"),
            num("depth", "Depth", 0.05, 40.0, 2.0, 0.05, "m"),
            num("wall_mm", "Wall", 0.2, 300.0, 4.0, 0.1, "mm"),
            pick("propellant", "Propellant (tanks)", PROPELLANTS, 0.0),
            num("crew", "Crew (habitats)", 0.0, 40.0, 2.0, 1.0, "")
        ]
    ),
];

impl PartKind {
    pub fn def(self) -> &'static PartDef {
        CATALOG
            .iter()
            .find(|d| d.kind == self)
            .expect("every part kind has a catalogue entry")
    }

    pub fn from_id(id: &str) -> Option<PartKind> {
        CATALOG.iter().find(|d| d.id == id).map(|d| d.kind)
    }

    pub fn id(self) -> &'static str {
        self.def().id
    }

    pub fn name(self) -> &'static str {
        self.def().name
    }

    /// Parts that make thrust.
    pub fn is_engine(self) -> bool {
        matches!(
            self,
            PartKind::RocketEngine
                | PartKind::Booster
                | PartKind::Jet
                | PartKind::Propeller
                | PartKind::Screw
        )
    }

    /// Parts that split a craft when they fire.
    pub fn separates(self) -> bool {
        matches!(self, PartKind::Decoupler | PartKind::RadialDecoupler)
    }
}

/// The node a new child uses to meet its parent's `parent_node`.
pub fn default_child_node(child: PartKind, parent_node: &str) -> &'static str {
    let def = child.def();
    // An engine mount plate's rings hang their parts like a bottom node.
    let parent_node = if parent_node.starts_with("ring") {
        "bottom"
    } else {
        parent_node
    };
    // Engines hang under wings and hulls by their pylon.
    if parent_node == "surface"
        && matches!(child, PartKind::Jet | PartKind::Propeller | PartKind::Screw)
    {
        return "pylon";
    }
    if !matches!(parent_node, "top" | "bottom") || !def.stack {
        return match child {
            PartKind::Wing | PartKind::Fin | PartKind::Rudder => "root",
            PartKind::Wheel => "hub",
            PartKind::Gear | PartKind::Leg => "mount",
            PartKind::BoosterLeg | PartKind::GridFin | PartKind::Fairing => "mount",
            PartKind::RadialDecoupler | PartKind::Rcs => "mount",
            PartKind::SolarPanel
            | PartKind::Radiator
            | PartKind::Battery
            | PartKind::PowerPlant
            | PartKind::Antenna
            | PartKind::LifeSupport
            | PartKind::Float => "mount",
            PartKind::CarBody | PartKind::Hull | PartKind::Gondola | PartKind::Motor => "top",
            _ => "side",
        };
    }
    match child {
        // One-ended parts meet with their only stack node.
        PartKind::Nose | PartKind::Seeker => "bottom",
        PartKind::RocketEngine | PartKind::Booster | PartKind::HeatShield => "top",
        _ => {
            if parent_node == "top" {
                "bottom"
            } else {
                "top"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_entry_with_sane_params() {
        let kinds = [
            PartKind::Capsule,
            PartKind::Probe,
            PartKind::Cockpit,
            PartKind::Tube,
            PartKind::Nose,
            PartKind::Tank,
            PartKind::Booster,
            PartKind::RocketEngine,
            PartKind::Jet,
            PartKind::Propeller,
            PartKind::Screw,
            PartKind::Wing,
            PartKind::Fin,
            PartKind::Wheel,
            PartKind::Gear,
            PartKind::CarBody,
            PartKind::Motor,
            PartKind::Hull,
            PartKind::Rudder,
            PartKind::Envelope,
            PartKind::Gondola,
            PartKind::Decoupler,
            PartKind::RadialDecoupler,
            PartKind::Parachute,
            PartKind::Leg,
            PartKind::HeatShield,
            PartKind::ReactionWheel,
            PartKind::Rcs,
            PartKind::Warhead,
            PartKind::Seeker,
            PartKind::Fuselage,
            PartKind::BoosterLeg,
            PartKind::GridFin,
            PartKind::Fairing,
            PartKind::Satellite,
            PartKind::SolarPanel,
            PartKind::Battery,
            PartKind::PowerPlant,
            PartKind::Antenna,
            PartKind::Radiator,
            PartKind::Habitat,
            PartKind::LifeSupport,
            PartKind::DockingPort,
            PartKind::Truss,
            PartKind::Float,
            PartKind::Custom,
            PartKind::EngineMount,
        ];
        assert_eq!(kinds.len(), CATALOG.len());
        for k in kinds {
            let d = k.def();
            assert_eq!(PartKind::from_id(d.id), Some(k));
            // The serde name is the catalogue id.
            assert_eq!(serde_json::to_string(&k).unwrap(), format!("\"{}\"", d.id));
            for p in d.params {
                assert!(
                    p.min <= p.default && p.default <= p.max,
                    "{} {}",
                    d.id,
                    p.key
                );
                assert!(p.step > 0.0);
            }
        }
    }
}
