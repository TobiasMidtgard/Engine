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
    /// Mill races led off the rivers, laid out in meters around a place.
    pub races: Vec<RaceSpec>,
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
    /// Its kind of country (`engine_world::Biome::key`: "alpine", "old_forest", ..); empty or
    /// unknown is temperate.
    pub biome: String,
    /// Its fixed season: days its plants run ahead (+) or behind (−) the calendar.
    pub season_days: f64,
    /// How its ground looks (its season and cover), if not the plain green-to-straw of its
    /// dryness.
    pub ground: Option<GroundSpec>,
}

/// How a region's ground looks: the tint its grass leans toward (its season), patches of a
/// second tint through it (bracken, heather, gorse, flowers), patches where another surface
/// shows (chalk, rock, ash, salt, sand) and a snow line.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroundSpec {
    /// Linear albedo the ground leans toward, and how far (0..1).
    pub tint: [f32; 3],
    pub amount: f32,
    /// The patches' tint, the share of the ground they cover (0..1) and their size, m.
    pub patch_tint: [f32; 3],
    pub patch_share: f32,
    pub patch_m: f32,
    /// A surface showing through ("rock", "sand", "gravel", "dirt", "mud", "ash", "leaves",
    /// "snow"), its tint, its share of the ground and the size of its patches, m.
    pub bare: String,
    pub bare_tint: [f32; 3],
    pub bare_share: f32,
    pub bare_m: f32,
    /// Snow lies above this height, m above sea (0: none).
    pub snow_m: f32,
    /// Rock formations standing on it: how likely each kind is (arches, hoodoos, buttes,
    /// tors, ice spires; ice spires only above the snow line) and how many, 0..1 (1: about
    /// two and a half a square kilometer).
    pub formations: [f32; 5],
    pub formation_density: f32,
}

/// A road's surface: a terrain layer by name ("dirt", "gravel", "sand", "mud", "ash",
/// "rock", "leaves", "snow") with a tint.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceSpec {
    pub layer: String,
    pub tint: [f32; 3],
    /// How far toward `tint` (0..1).
    pub amount: f32,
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
    /// A road's surface (packed brown dirt if not given).
    pub surface: Option<SurfaceSpec>,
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

/// A mill race: a channel led off a river above a weir, nearly level along the ground to a
/// waterwheel, where it falls into the wheel pit, and back to the river (the tailrace). Laid
/// out in meters around a place, so it can be drawn finer than the map's pixels.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RaceSpec {
    pub id: String,
    pub name: String,
    /// The place its points are measured from (the mill).
    pub place: String,
    /// The river it leaves and returns to.
    pub river: String,
    /// Meters east and north of the place: the intake on the river's bank, the headrace, the
    /// wheel, the tailrace and the outfall on the river's bank.
    pub points: Vec<[f64; 2]>,
    /// Which of `points` the wheel turns at.
    pub wheel: usize,
    /// Width of the channel and depth of its water, m.
    pub width_m: f64,
    pub depth_m: f64,
    /// How far the water falls at the wheel, m (the weir holds the river up to give it).
    pub head_m: f64,
    /// Length of the wheel pit along the race (the wheel in its middle), and how far its
    /// floor lies under the tail water, m.
    pub pit_m: [f64; 2],
}

impl Default for RaceSpec {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            place: String::new(),
            river: String::new(),
            points: Vec::new(),
            wheel: 0,
            width_m: 2.6,
            depth_m: 0.8,
            head_m: 2.0,
            pit_m: [6.0, 1.2],
        }
    }
}
