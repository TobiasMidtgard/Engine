//! What parts are made of: one registry of materials with the physical numbers the craft's
//! physics reads, real ones and exotic ones on the same footing.
//!
//! A [`Material`] is plain data: density, strength, stiffness, the hottest it may run, how it
//! takes and sheds heat, how much heat it soaks up as it ablates, how well it stops radiation,
//! and how it looks. Exotic matter carries [`Traits`] on top: a lattice that pushes back against
//! gravity, a superconductor at room temperature, a char that grows back. The physics reads the
//! traits, not the names, so a material added in `designs/materials.json` (same fields) flies
//! the same way as a built-in one, with no code.
//!
//! Structure mass: a part's structural share scales by the material's structural index against
//! aluminium 2219 ([`Material::structure_factor`]): half of it strength-limited (pressure walls,
//! mass ∝ ρ/σ_y), half buckling-limited (panels and stringers in compression, mass ∝ ρ/E^⅓,
//! Ashby's plate index).

use std::sync::{Arc, OnceLock, RwLock};

use engine_core::prelude::*;

/// The reference structure (aluminium 2219-T87): ρ, σ_y (MPa), E (GPa).
const REF: (f32, f32, f32) = (2_840.0, 395.0, 73.0);

/// A broad class of material, for grouping in the creator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialClass {
    #[default]
    Metal,
    Composite,
    Ceramic,
    Ablator,
    Polymer,
    Glass,
    Exotic,
}

impl MaterialClass {
    pub fn name(self) -> &'static str {
        match self {
            MaterialClass::Metal => "Metal",
            MaterialClass::Composite => "Composite",
            MaterialClass::Ceramic => "Ceramic",
            MaterialClass::Ablator => "Ablator",
            MaterialClass::Polymer => "Polymer",
            MaterialClass::Glass => "Glass",
            MaterialClass::Exotic => "Exotic",
        }
    }
}

/// How a material's surface looks on a part.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Base colour, sRGB hex.
    pub color: u32,
    pub metallic: f32,
    pub roughness: f32,
    /// Light it gives off, in multiples of its base colour (0 = none).
    pub glow: f32,
    /// A woven surface (carbon, aramid).
    pub weave: bool,
}

/// Properties no Earth material has (all zero / off on real ones). The physics reads these.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Traits {
    /// Pushes back against gravity with this share of its own weight (1 = weightless, more
    /// lifts what it carries). Applied in flight as an upward force at the part.
    pub antigravity: f32,
    /// Carries current with no loss at any temperature: power lines and batteries lose
    /// nothing, and its field shields the crew from charged particles.
    pub superconductor: bool,
    /// Char and cracks grow back: this share of the ablated depth returns per hour.
    pub self_healing: f32,
    /// Lets light through.
    pub transparent: bool,
}

impl Traits {
    pub fn any(&self) -> bool {
        self.antigravity != 0.0 || self.superconductor || self.self_healing > 0.0
    }
}

/// One material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    /// Its id in designs (`al2219`, `pica`).
    pub id: String,
    pub name: String,
    pub class: MaterialClass,
    pub blurb: String,
    /// kg/m³.
    pub density: f32,
    /// Yield (or ultimate, for brittle and fibrous materials) strength, MPa.
    pub strength_mpa: f32,
    /// Young's modulus, GPa.
    pub modulus_gpa: f32,
    /// The hottest it may run in service, K.
    pub max_temp_k: f32,
    /// J/(kg·K).
    pub specific_heat: f32,
    /// W/(m·K).
    pub conductivity: f32,
    /// Thermal emissivity of its surface.
    pub emissivity: f32,
    /// Effective heat of ablation, MJ/kg (0: it does not ablate).
    pub ablation_mj_kg: f32,
    /// Radiation stopping per areal mass against aluminium (polyethylene ≈ 1.4, lead ≈ 0.6).
    pub shielding: f32,
    pub look: Look,
    pub traits: Traits,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            class: MaterialClass::Metal,
            blurb: String::new(),
            density: REF.0,
            strength_mpa: REF.1,
            modulus_gpa: REF.2,
            max_temp_k: 450.0,
            specific_heat: 864.0,
            conductivity: 120.0,
            emissivity: 0.2,
            ablation_mj_kg: 0.0,
            shielding: 1.0,
            look: Look {
                color: 0xb9bdc2,
                metallic: 1.0,
                roughness: 0.4,
                glow: 0.0,
                weave: false,
            },
            traits: Traits::default(),
        }
    }
}

impl Material {
    /// Structure mass against aluminium 2219 for the same loads: half strength-limited
    /// (ρ/σ), half buckling-limited (ρ/E^⅓), never under a minimum gauge of a quarter of the
    /// density ratio.
    pub fn structure_factor(&self) -> f32 {
        let strength = (self.density / self.strength_mpa.max(0.1)) / (REF.0 / REF.1);
        let buckling = (self.density / self.modulus_gpa.max(1e-3).cbrt()) / (REF.0 / REF.2.cbrt());
        let gauge = 0.25 * self.density / REF.0;
        (0.5 * strength + 0.5 * buckling).max(gauge)
    }

    /// Heat one square metre of it `thickness_m` thick soaks up before it is gone, J/m²
    /// (ablation, then its heat capacity from 300 K to its limit).
    pub fn heat_load_capacity(&self, thickness_m: f32) -> f32 {
        let areal = self.density * thickness_m;
        areal
            * (self.ablation_mj_kg * 1.0e6
                + self.specific_heat * (self.max_temp_k - 300.0).max(0.0))
    }

    /// Specific strength, kN·m/kg.
    pub fn specific_strength(&self) -> f32 {
        self.strength_mpa * 1000.0 / self.density.max(1.0)
    }

    /// A stable hash of the numbers (mesh and stats caches key on it).
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.id.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        for v in [
            self.density,
            self.strength_mpa,
            self.modulus_gpa,
            self.max_temp_k,
            self.traits.antigravity,
            self.look.glow,
        ] {
            h ^= v.to_bits() as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= self.look.color as u64;
        h.wrapping_mul(0x0100_0000_01b3)
    }
}

#[allow(clippy::too_many_arguments)]
fn real(
    id: &str,
    name: &str,
    class: MaterialClass,
    blurb: &str,
    (density, strength_mpa, modulus_gpa): (f32, f32, f32),
    (max_temp_k, specific_heat, conductivity, emissivity): (f32, f32, f32, f32),
    ablation_mj_kg: f32,
    shielding: f32,
    look: Look,
) -> Material {
    Material {
        id: id.into(),
        name: name.into(),
        class,
        blurb: blurb.into(),
        density,
        strength_mpa,
        modulus_gpa,
        max_temp_k,
        specific_heat,
        conductivity,
        emissivity,
        ablation_mj_kg,
        shielding,
        look,
        traits: Traits::default(),
    }
}

const fn metal(color: u32, roughness: f32) -> Look {
    Look {
        color,
        metallic: 1.0,
        roughness,
        glow: 0.0,
        weave: false,
    }
}

const fn matte(color: u32, roughness: f32) -> Look {
    Look {
        color,
        metallic: 0.0,
        roughness,
        glow: 0.0,
        weave: false,
    }
}

/// The built-in materials: real engineering materials (handbook values: MMPDS, ASM, NASA
/// TPSX for the thermal protection), then the exotic ones.
pub fn builtin() -> Vec<Material> {
    use MaterialClass::*;
    let mut v = vec![
        real(
            "al2219",
            "Aluminium 2219",
            Metal,
            "The classic tank alloy (Saturn V, Shuttle tank): weldable, tough at cryogenic temperatures.",
            (2_840.0, 395.0, 73.0),
            (450.0, 864.0, 120.0, 0.15),
            0.0,
            1.0,
            metal(0xc4c8cc, 0.38),
        ),
        real(
            "al_li_2195",
            "Aluminium-lithium 2195",
            Metal,
            "Lighter and stronger than 2219 (Super Lightweight Tank, Falcon 9).",
            (2_710.0, 530.0, 78.0),
            (450.0, 900.0, 90.0, 0.15),
            0.0,
            1.0,
            metal(0xc9ccd0, 0.34),
        ),
        real(
            "ti64",
            "Titanium Ti-6Al-4V",
            Metal,
            "Strong, light for its strength and good to about 670 K (SR-71 skin, fasteners, pressure vessels).",
            (4_430.0, 880.0, 114.0),
            (670.0, 526.0, 6.7, 0.3),
            0.0,
            0.95,
            metal(0x8e8a84, 0.42),
        ),
        real(
            "ss304l",
            "Stainless steel 304L",
            Metal,
            "Heavy but cheap, gets stronger when cold and keeps its strength to about 1,100 K.",
            (8_000.0, 520.0, 193.0),
            (1_100.0, 500.0, 16.0, 0.35),
            0.0,
            0.9,
            metal(0xd6d8db, 0.22),
        ),
        real(
            "inconel718",
            "Inconel 718",
            Metal,
            "Nickel superalloy for turbines, nozzles and hot structure, strong to about 980 K.",
            (8_190.0, 1_030.0, 200.0),
            (980.0, 435.0, 11.4, 0.4),
            0.0,
            0.85,
            metal(0x9b9690, 0.35),
        ),
        real(
            "cfrp",
            "Carbon fibre composite",
            Composite,
            "Quasi-isotropic carbon-epoxy laminate: very stiff and light, but the resin softens near 420 K.",
            (1_600.0, 600.0, 70.0),
            (420.0, 1_000.0, 5.0, 0.85),
            0.0,
            1.2,
            Look {
                color: 0x1b1c1f,
                metallic: 0.0,
                roughness: 0.3,
                glow: 0.0,
                weave: true,
            },
        ),
        real(
            "aramid",
            "Aramid composite",
            Composite,
            "Kevlar-epoxy: tough against impacts and debris (Whipple shields, pressure vessel overwraps).",
            (1_440.0, 1_200.0, 76.0),
            (450.0, 1_420.0, 0.04, 0.85),
            0.0,
            1.3,
            Look {
                color: 0xc9a43a,
                metallic: 0.0,
                roughness: 0.55,
                glow: 0.0,
                weave: true,
            },
        ),
        real(
            "beryllium",
            "Beryllium",
            Metal,
            "Very stiff and light, holds shape across temperatures (telescope mirrors, Shuttle windows frames). Toxic to machine.",
            (1_850.0, 345.0, 287.0),
            (870.0, 1_825.0, 200.0, 0.2),
            0.0,
            1.05,
            metal(0x7f8286, 0.3),
        ),
        real(
            "tungsten",
            "Tungsten",
            Metal,
            "The densest practical metal, melts at 3,700 K: ballast, radiation shadow shields, nozzle throats.",
            (19_300.0, 750.0, 411.0),
            (2_500.0, 134.0, 173.0, 0.3),
            0.0,
            0.55,
            metal(0x6f6f72, 0.32),
        ),
        real(
            "uhmwpe",
            "Polyethylene (UHMW)",
            Polymer,
            "Soft and weak, but full of hydrogen: the best common radiation shield per kilogram.",
            (950.0, 40.0, 0.8),
            (360.0, 1_900.0, 0.4, 0.9),
            0.0,
            1.45,
            matte(0xeeeeea, 0.6),
        ),
        real(
            "fused_silica",
            "Fused silica glass",
            Glass,
            "Window glass of spacecraft: clear, takes thermal shock, brittle in tension.",
            (2_200.0, 50.0, 72.0),
            (1_400.0, 740.0, 1.4, 0.9),
            0.0,
            0.95,
            Look {
                color: 0xcfe3ea,
                metallic: 0.0,
                roughness: 0.05,
                glow: 0.0,
                weave: false,
            },
        ),
        real(
            "pica",
            "PICA",
            Ablator,
            "Phenolic-impregnated carbon ablator: very light, takes the fiercest heating (Stardust, Dragon's PICA-X).",
            (270.0, 1.0, 0.1),
            (3_000.0, 1_300.0, 0.2, 0.9),
            45.0,
            1.2,
            matte(0x2a2724, 0.85),
        ),
        real(
            "avcoat",
            "AVCOAT",
            Ablator,
            "Epoxy novolac in a fibreglass honeycomb, filled cell by cell (Apollo, Orion).",
            (510.0, 2.0, 0.2),
            (3_000.0, 1_500.0, 0.3, 0.9),
            35.0,
            1.2,
            matte(0x4a3d33, 0.85),
        ),
        real(
            "sla561v",
            "SLA-561V",
            Ablator,
            "Cork and silica in a silicone binder: light, for moderate heating (Mars landers' aeroshells).",
            (256.0, 1.0, 0.05),
            (2_000.0, 1_200.0, 0.1, 0.85),
            25.0,
            1.2,
            matte(0x9c5a36, 0.8),
        ),
        real(
            "carbon_phenolic",
            "Carbon phenolic",
            Ablator,
            "Dense, for the worst heating of all (Galileo's Jupiter probe, missile nose tips).",
            (1_450.0, 100.0, 15.0),
            (3_500.0, 1_300.0, 1.0, 0.9),
            60.0,
            1.1,
            matte(0x1e1d1c, 0.7),
        ),
        real(
            "rcc",
            "Reinforced carbon-carbon",
            Ceramic,
            "Reusable hot structure, does not ablate, good to about 1,900 K (Shuttle wing leading edges and nose cap).",
            (1_600.0, 150.0, 60.0),
            (1_900.0, 1_400.0, 6.0, 0.85),
            0.0,
            1.15,
            matte(0x45474b, 0.6),
        ),
        real(
            "li900",
            "Silica tiles (LI-900)",
            Ceramic,
            "The Shuttle's black and white tiles: 94 % air, reusable to about 1,530 K, fragile.",
            (144.0, 0.2, 0.05),
            (1_530.0, 630.0, 0.05, 0.85),
            0.0,
            1.1,
            matte(0x101114, 0.75),
        ),
    ];
    let exotic = |id: &str,
                  name: &str,
                  blurb: &str,
                  numbers: (f32, f32, f32, f32),
                  ablation: f32,
                  look: Look,
                  traits: Traits| Material {
        id: id.into(),
        name: name.into(),
        class: MaterialClass::Exotic,
        blurb: blurb.into(),
        density: numbers.0,
        strength_mpa: numbers.1,
        modulus_gpa: numbers.2,
        max_temp_k: numbers.3,
        specific_heat: 900.0,
        conductivity: 50.0,
        emissivity: 0.6,
        ablation_mj_kg: ablation,
        shielding: 1.0,
        look,
        traits,
    };
    v.extend([
        exotic(
            "levium",
            "Levium",
            "A crystal from a captured asteroid's core that repels gravity: every kilogram of it pushes back with 1.6 times its own weight, so a hull of it carries its load in the air.",
            (3_200.0, 420.0, 90.0, 800.0),
            0.0,
            Look {
                color: 0x3fd6c4,
                metallic: 0.6,
                roughness: 0.25,
                glow: 0.35,
                weave: false,
            },
            Traits {
                antigravity: 1.6,
                ..Default::default()
            },
        ),
        exotic(
            "nullsteel",
            "Nullsteel",
            "A metallic glass that never yields below 20 GPa: hulls of it are a tenth as heavy as steel for the same loads.",
            (6_900.0, 20_000.0, 900.0, 1_600.0),
            0.0,
            metal(0x30343c, 0.18),
            Traits::default(),
        ),
        exotic(
            "phoenix",
            "Phoenix char",
            "An ablator whose char grows back from the resin beneath: it soaks up eight times what PICA does and regrows a fifth of what it lost each hour.",
            (330.0, 3.0, 0.3, 3_600.0),
            360.0,
            Look {
                color: 0x6b2414,
                metallic: 0.0,
                roughness: 0.7,
                glow: 0.08,
                weave: false,
            },
            Traits {
                self_healing: 0.2,
                ..Default::default()
            },
        ),
        exotic(
            "cryocore",
            "Cryocore",
            "A room-temperature superconductor: power lines and batteries lose nothing, and its field turns charged particles away from the crew (five times aluminium's shielding).",
            (5_100.0, 600.0, 150.0, 900.0),
            0.0,
            Look {
                color: 0x6f86d8,
                metallic: 0.9,
                roughness: 0.2,
                glow: 0.12,
                weave: false,
            },
            Traits {
                superconductor: true,
                ..Default::default()
            },
        ),
        exotic(
            "lumen_glass",
            "Lumen glass",
            "Transparent armour that glows softly from within: stronger than titanium, clear as window glass.",
            (2_400.0, 2_200.0, 120.0, 1_500.0),
            0.0,
            Look {
                color: 0xbfe9ff,
                metallic: 0.0,
                roughness: 0.04,
                glow: 0.5,
                weave: false,
            },
            Traits {
                transparent: true,
                ..Default::default()
            },
        ),
        exotic(
            "graphene",
            "Graphene laminate",
            "Stacked graphene sheets in a thin binder: about ten times aluminium's strength at two thirds of its weight.",
            (1_800.0, 5_000.0, 400.0, 700.0),
            0.0,
            Look {
                color: 0x26292e,
                metallic: 0.4,
                roughness: 0.15,
                glow: 0.0,
                weave: true,
            },
            Traits::default(),
        ),
    ]);
    // Exotic shields: cryocore's field.
    if let Some(m) = v.iter_mut().find(|m| m.id == "cryocore") {
        m.shielding = 5.0;
    }
    v
}

fn registry() -> &'static RwLock<Vec<Arc<Material>>> {
    static R: OnceLock<RwLock<Vec<Arc<Material>>>> = OnceLock::new();
    R.get_or_init(|| RwLock::new(builtin().into_iter().map(Arc::new).collect()))
}

/// Every material, built-in first, then any added with [`add`] or [`load_json`].
pub fn all() -> Vec<Arc<Material>> {
    registry().read().map(|r| r.clone()).unwrap_or_default()
}

/// The material with this id.
pub fn get(id: &str) -> Option<Arc<Material>> {
    if id.is_empty() {
        return None;
    }
    registry()
        .read()
        .ok()
        .and_then(|r| r.iter().find(|m| m.id == id).cloned())
}

/// Where a material sits in the list (stable: materials are only added or replaced).
pub fn index_of(id: &str) -> Option<usize> {
    registry().read().ok()?.iter().position(|m| m.id == id)
}

/// The material at a list position.
pub fn at(i: usize) -> Option<Arc<Material>> {
    registry().read().ok()?.get(i).cloned()
}

/// Add a material (or replace the one with its id).
pub fn add(m: Material) {
    if let Ok(mut r) = registry().write() {
        let m = Arc::new(m);
        match r.iter_mut().find(|x| x.id == m.id) {
            Some(slot) => *slot = m,
            None => r.push(m),
        }
    }
}

/// Add the materials in a JSON list (the fields of [`Material`]; missing fields take
/// aluminium's). Returns how many it added.
pub fn load_json(text: &str) -> Result<usize, String> {
    let list: Vec<Material> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let n = list.len();
    for m in list {
        if m.id.is_empty() {
            return Err(format!("a material without an id ({})", m.name));
        }
        add(m);
    }
    Ok(n)
}

/// The share of a part's dry mass that is structure (scales with its material); the rest is
/// engines, avionics, crew and fittings.
pub fn structural_share(kind: super::PartKind) -> f32 {
    use super::PartKind as K;
    match kind {
        K::Tube | K::Nose | K::Tank | K::Fuselage | K::Wing | K::Fin | K::Rudder | K::Hull => 1.0,
        K::Fairing
        | K::Decoupler
        | K::RadialDecoupler
        | K::Truss
        | K::DockingPort
        | K::EngineMount => 1.0,
        K::Booster | K::Envelope | K::Gondola | K::Float => 0.7,
        K::HeatShield => 0.0,
        K::Habitat => 0.55,
        K::Capsule | K::Cockpit | K::CarBody => 0.45,
        K::Gear | K::Leg | K::BoosterLeg | K::GridFin | K::Radiator => 0.8,
        K::Probe | K::Satellite | K::Seeker | K::Warhead => 0.3,
        K::SolarPanel | K::Antenna => 0.4,
        K::Custom => 0.0,
        _ => 0.15,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aluminium_is_the_reference_and_composites_are_lighter() {
        let f = |id: &str| get(id).unwrap().structure_factor();
        assert!((f("al2219") - 1.0).abs() < 1e-4);
        assert!(f("cfrp") < 0.7, "{}", f("cfrp"));
        assert!(f("al_li_2195") < 1.0);
        assert!(f("ss304l") > 1.4 && f("ss304l") < 2.4, "{}", f("ss304l"));
        assert!(f("ti64") > 0.8 && f("ti64") < 1.3, "{}", f("ti64"));
        assert!(f("nullsteel") < 0.65, "{}", f("nullsteel"));
    }

    #[test]
    fn ablators_soak_up_more_heat_than_tiles_per_area() {
        let pica = get("pica").unwrap().heat_load_capacity(0.07);
        let tiles = get("li900").unwrap().heat_load_capacity(0.07);
        // A 7 cm PICA shield takes a lunar return's ~0.4 GJ/m² peak load with margin.
        assert!(pica > 4.0e8, "{pica}");
        assert!(tiles < pica * 0.2);
        assert!(get("phoenix").unwrap().heat_load_capacity(0.07) > 4.0 * pica);
    }

    #[test]
    fn user_materials_load_from_json_and_keep_defaults() {
        let n = load_json(
            r#"[{"id":"test_foam","name":"Test foam","density":40.0,"traits":{"antigravity":0.5}}]"#,
        )
        .unwrap();
        assert_eq!(n, 1);
        let m = get("test_foam").unwrap();
        assert_eq!(m.strength_mpa, REF.1);
        assert_eq!(m.traits.antigravity, 0.5);
        assert!(load_json(r#"[{"name":"no id"}]"#).is_err());
    }
}
