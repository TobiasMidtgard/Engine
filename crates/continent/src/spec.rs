//! The continent's source file (`assets/world/continent/continent.json`): what was traced from
//! the painted map, in map pixels.

use engine_core::prelude::*;

/// The whole file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContinentSpec {
    pub name: String,
    pub about: String,
    /// The painted map, from the repository root.
    pub image: String,
    pub size_px: [u32; 2],
    /// Meters per map pixel.
    pub m_per_px: f64,
    /// The map pixel at the world origin (the home spot).
    pub home_px: [f64; 2],
    /// Height of the home spot above sea level, m (the planet pad's).
    pub home_height_m: f64,
    /// One byte a map pixel: 0 land, 1 sea, 2 inland water.
    pub water_mask: String,
    /// How dry the land looks, 0..255, at a quarter of the map's size.
    pub dry_map: String,
    pub regions: Vec<RegionSpec>,
    pub places: Vec<PlaceSpec>,
    pub roads: Vec<LineSpec>,
    pub rivers: Vec<LineSpec>,
}

/// A region (the wiki's): where it lies (seed points; each map pixel belongs to the nearest
/// seed's region, with soft borders) and what its land is like.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RegionSpec {
    pub id: String,
    pub name: String,
    pub seeds: Vec<[f64; 2]>,
    /// Typical height of its land away from the coast, m above sea.
    pub base_m: f64,
    /// How far the land rises and falls across kilometers, m.
    pub relief_m: f64,
    /// Bumps and hollows of tens to hundreds of meters, m.
    pub rough_m: f64,
    /// 0 rolling land .. 1 ridged mountains.
    pub mountain: f64,
    /// 0 green .. 1 desert.
    pub arid: f64,
    /// 0 open .. 1 forested.
    pub forest: f64,
    /// 0 dry ground .. 1 swamp at the water's level.
    pub wet: f64,
}

/// A named spot: a city, a waystation, a dungeon, a region's label.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceSpec {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub at: [f64; 2],
    /// Radius flattened for it, m (0 for none).
    pub pad_m: f64,
    pub page: String,
    pub note: String,
}

/// A road or a river: points from start to end (a river from its source to its mouth).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LineSpec {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub points: Vec<[f64; 2]>,
    /// A road's width, m.
    pub width_m: WidthSpec,
}

/// One width, or a river's width at its source and its mouth.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WidthSpec {
    One(f64),
    Range([f64; 2]),
}

impl Default for WidthSpec {
    fn default() -> Self {
        Self::One(6.0)
    }
}

impl WidthSpec {
    /// Width at `t`, 0 at the start .. 1 at the end.
    pub fn at(self, t: f64) -> f64 {
        match self {
            Self::One(w) => w,
            Self::Range([a, b]) => a + (b - a) * t.clamp(0.0, 1.0),
        }
    }
}
