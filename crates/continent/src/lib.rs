//! A continent at real scale, traced from a painted world map.
//!
//! The source is `assets/world/continent/` ([`spec::ContinentSpec`]): the map's scale and where
//! the home spot (the world origin) lies on it, a water mask and a dryness map traced from the
//! painting (`scripts/continent-trace.py`), and by hand the regions with their climate and
//! relief, the places (cities, waystations, dungeons), the roads and the rivers.
//! [`Continent::load`] bakes it into grids at one cell a map pixel (about 124 m): heights from
//! the coast up (each region's base, relief and mountains, soft borders between regions, swamps
//! at the water's level, lakes with a level and a bed, a shelf under the sea), and the regions'
//! roughness, mountains, wetness, dryness and forest.
//!
//! [`Continent::height`] answers any point in meters above sea level: the baked heights
//! (bicubic), procedural detail below a map pixel (noise whose kind and size follow the region:
//! ridges in mountains, gentle swells on farmland, flat swamps), then the rivers cut their beds
//! (always running downhill to the sea), the roads lay their grade (at most 7 %, or up to 22 %
//! where the land climbs steeply) and the places
//! flatten their ground. A planet's terrain reads it through its height overlay
//! ([`Continent::world_y`] adds the home height and the planet's curvature), and paints with
//! [`Continent::paint`].
//!
//! Coordinates are the home frame's: X/Z meters from the home spot, +X west and +Z north (the
//! weather's compass; the map's east is −X). After the world re-homes (a long trip), convert
//! through the space module's home transform.
//!
//! Script and console: `continent.at`, `continent.places`, `continent.place`, `continent.roads`.

pub mod spec;

mod bake;
pub mod lines;
pub mod outline;

use std::path::Path;
use std::sync::Arc;

use engine_core::math::DVec2;
use engine_core::math::noise::quick::{fbm2, ridged2};
use engine_core::prelude::*;
use engine_world::{Biome, BiomeMap, BiomeQuery, BiomeSample, WorldShiftAppExt};
use serde_json::json;

use crate::bake::Grids;
use crate::lines::{SegmentGrid, closest_on_segment};
use crate::spec::{ContinentSpec, LineSpec, RaceSpec};

/// Where the continent's files are, from the asset root.
pub const DEFAULT_DIR: &str = "world/continent";

/// Earth's radius, m (the planet the continent lies on).
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Deepest a road sits in the ground, m: it is laid on the land, not dug into it (snow and
/// water would fill a trench).
const ROAD_CUT_M: f64 = 2.0;
/// Highest a road rides over the ground, m (a low causeway over a dip).
const ROAD_FILL_M: f64 = 2.0;
/// Steepest a road climbs on gentle ground, rise over run.
const ROAD_GRADE: f64 = 0.07;
/// Steepest a road climbs where the land itself climbs steeply (a hill track up a mountain's
/// flank): it follows the land, a little gentler than it, rather than cutting a canyon.
const ROAD_GRADE_STEEP: f64 = 0.22;
/// Half the stretch over which the land's own climb is judged, m.
const LAND_SLOPE_HALF_M: f64 = 250.0;
/// A road's shoulders, m: where a race crossing it fords it (the road ramps down to the water).
const ROAD_SHOULDER_M: f64 = 14.0;
/// A road's verge, level with it, before its cuttings and embankments, m.
const ROAD_VERGE_M: f64 = 1.0;
/// A road's cuttings and embankments slope this much (rise over run, about 31°: grass holds on
/// them, unlike the cliffs a road held to its grade otherwise leaves through the hills).
const ROAD_BATTER: f64 = 0.6;
/// How far out from its edge a road's cuttings and embankments may reach, m (a cutting or
/// embankment 47 m high; they fade out over the last 30 m).
const ROAD_BATTER_M: f64 = 80.0;
/// A river's valley sides rise no steeper than this beyond its flood plain (rise over run,
/// about 22°): a river cut deep through hills runs in a broad valley, not a slot.
const VALLEY_WALL: f64 = 0.4;
/// A river's broad valley: the ground falls to its flood plain no steeper than this on average
/// (rise over run, about 8.5°), over a run that grows with how deep the river lies under the
/// ground around (a river through a plain has low banks, one through hills a wide valley).
const BROAD_SLOPE: f64 = 0.15;
/// The shortest and longest runs of a broad valley's sides, m.
const BROAD_RUN_M: (f64, f64) = (150.0, 3_000.0);
/// A river's broad valley axis is its line before it meanders, a point every this many m.
const AXIS_STEP_M: f64 = 200.0;
/// A river's points, every this many m (it meanders).
const RIVER_STEP_M: f64 = 10.0;
/// A meandering river is walked down its valley this many m a step.
const MEANDER_STEP_M: f64 = 2.0;
/// A river meanders with a wavelength of this many of its widths (no shorter than
/// [`MEANDER_MIN_M`]), swinging out a quarter of a wavelength either side at most.
const MEANDER_WIDTHS: f64 = 12.0;
const MEANDER_MIN_M: f64 = 200.0;
/// Where a place's pad stands out over a river's flood plain, it falls to the plain this
/// steeply (rise over run, about 34°).
const PAD_BANK: f64 = 0.67;
/// A river's water stands this far over its bed at the channel's edge, m.
const RIVER_FILL_M: f64 = 0.6;
/// The lowest a river's bed lies: its water then stands just over sea level, where it meets
/// the sea or crosses a coastal lagoon.
const SEA_LEVEL_BED_M: f64 = 0.05 - RIVER_FILL_M;
/// A river's water reaches this far out over its banks, m (the 1-in-2 banks rise clear of
/// 3.6 m of water held up behind a weir within it).
const RIVER_SHORE_M: f64 = 12.0;
/// A river's banks stand this far over its water, m.
const BANK_M: f64 = 0.9;
/// A mill race's water falls 1 in this many meters along its headrace, and its tailrace's.
const HEADRACE_FALL: f64 = 2000.0;
const TAILRACE_FALL: f64 = 1000.0;

/// What a point of the continent is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Water {
    Land,
    Sea,
    /// A lake or another inland water.
    Lake,
}

/// A region as baked: its name and index in the spec.
#[derive(Debug, Clone)]
pub struct Region {
    pub id: String,
    pub name: String,
    /// Its kind of country.
    pub biome: Biome,
    /// Its fixed season (days ahead of the calendar).
    pub season_days: f32,
}

/// A place in world X/Z with its ground height.
#[derive(Debug, Clone)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// World X/Z, m.
    pub at: DVec2,
    /// Its ground, m above sea.
    pub height_m: f64,
    pub pad_m: f64,
    pub page: String,
}

/// A road or a river, dense in world X/Z.
#[derive(Debug, Clone)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// About every [`lines::STEP_M`].
    pub points: Vec<DVec2>,
    /// Width at each point, m.
    pub widths: Vec<f64>,
    /// A road's surface or a river's bed at each point, m above sea.
    pub profile: Vec<f64>,
    /// A river's water surface at each point, m above sea (held up behind a mill's weir);
    /// empty for a road. A river's points run downstream.
    pub water: Vec<f64>,
    /// Its length, m.
    pub length_m: f64,
    /// A river's weirs: the point each stands at and the water just below it (the water steps
    /// down there instead of sloping to the next point).
    pub weirs: Vec<(usize, f64)>,
}

impl Line {
    /// A river's water surface on its segment `i` at `t` (0..1 to the next point).
    pub fn water_on(&self, i: usize, t: f64) -> f64 {
        let next = self.water[i + 1];
        let here = match self.weirs.iter().find(|w| w.0 == i) {
            Some(&(_, below)) => below,
            None => self.water[i],
        };
        here + (next - here) * t
    }
}

/// A terrain layer's name as the terrain knows it, if it is one.
fn layer_name(name: &str) -> Option<&'static str> {
    [
        "grass", "dirt", "gravel", "sand", "mud", "rock", "snow", "ash", "leaves", "concrete",
    ]
    .into_iter()
    .find(|l| *l == name)
}

/// A region's look ([`spec::GroundSpec`]), or several blended.
#[derive(Debug, Clone, Copy, Default)]
struct Look {
    tint: [f32; 3],
    amount: f32,
    patch_tint: [f32; 3],
    patch_share: f32,
    patch_m: f32,
    bare: &'static str,
    bare_tint: [f32; 3],
    bare_share: f32,
    bare_m: f32,
    snow_m: f32,
}

impl Look {
    /// Add `w` of `spec`.
    fn add(&mut self, spec: &spec::GroundSpec, w: f32) {
        let mix = |a: &mut [f32; 3], b: [f32; 3]| {
            for (a, b) in a.iter_mut().zip(b) {
                *a += b * w;
            }
        };
        mix(&mut self.tint, spec.tint);
        mix(&mut self.patch_tint, spec.patch_tint);
        mix(&mut self.bare_tint, spec.bare_tint);
        self.amount += spec.amount * w;
        self.patch_share += spec.patch_share * w;
        self.patch_m += spec.patch_m.max(5.0) * w;
        self.bare_share += spec.bare_share * w;
        self.bare_m += spec.bare_m.max(5.0) * w;
        // A snow line only where every region blended has one (else it would fade to sea level).
        self.snow_m += if spec.snow_m > 0.0 {
            spec.snow_m
        } else {
            9_000.0
        } * w;
    }

    /// The paint at world X/Z, `height_m` above sea.
    fn paint(&self, x: f64, z: f64, height_m: f64) -> Paint {
        // Patches cover about `share` of the ground: noise over a threshold that falls as the
        // share rises.
        let patch = |share: f32, size: f32, seed: u64, feather: f64| -> f32 {
            if share <= 0.0 {
                return 0.0;
            }
            let n = fbm2(x / size as f64, z / size as f64, seed, 4, 2.0, 0.5) as f64;
            // The noise is about normal with spread 0.22: the threshold that leaves `share`
            // above it (the logistic stand-in for the normal's quantile).
            let s = (share as f64).clamp(0.01, 0.99);
            let edge = 0.22 * ((1.0 - s) / s).ln() / 1.7;
            smoothstep(edge - feather, edge + feather, n) as f32
        };
        let snow_line =
            self.snow_m as f64 + 140.0 * fbm2(x / 900.0, z / 900.0, 0x5_0e_11, 3, 2.0, 0.5) as f64;
        let snow = smoothstep(snow_line - 60.0, snow_line + 60.0, height_m) as f32;
        if snow > 0.0 {
            return Paint {
                layer: "snow",
                weight: snow,
                tint: [0.85, 0.87, 0.9],
                tint_amount: 0.2 * snow,
            };
        }
        let bare = if self.bare.is_empty() {
            0.0
        } else {
            // Ragged: the surface breaks up into scatter toward the patch's edges.
            let grain = fbm2(x / 4.0, z / 4.0, 0x6a_14, 3, 2.0, 0.5) as f32;
            patch(self.bare_share, self.bare_m, 0xba_7e, 0.12)
                * (0.75 + 0.6 * grain).clamp(0.0, 1.0)
        };
        if bare > 0.02 {
            return Paint {
                layer: self.bare,
                weight: bare * 0.9,
                tint: self.bare_tint,
                tint_amount: 0.6 * bare,
            };
        }
        let t = patch(self.patch_share, self.patch_m, 0x9a_7c, 0.1);
        let tint = std::array::from_fn(|i| self.tint[i] + (self.patch_tint[i] - self.tint[i]) * t);
        Paint {
            layer: "",
            weight: 0.0,
            tint,
            tint_amount: self.amount,
        }
    }
}

/// A mill race as baked: dense in world X/Z (about a point a meter), with its water.
#[derive(Debug, Clone)]
pub struct Race {
    pub id: String,
    pub name: String,
    pub points: Vec<DVec2>,
    /// Distance along at each point, m.
    pub along: Vec<f64>,
    /// The water's surface at each point, m above sea.
    pub water: Vec<f64>,
    pub half_width_m: f64,
    pub depth_m: f64,
    /// Where along it the water falls into the wheel pit (the pit's head wall), and where the
    /// wheel turns, m.
    pub drop_s: f64,
    pub wheel_s: f64,
    /// The wheel's spot and the way the water runs there (world X/Z).
    pub wheel: DVec2,
    pub wheel_dir: DVec2,
    /// The pit's length along the race, m; its floor and the top of its walls, m above sea.
    pub pit_m: f64,
    pub pit_floor_m: f64,
    pub pit_top_m: f64,
    /// The weir across the river that holds it up to feed the race: its middle, the river's
    /// way there, and its crest (m above sea). No weir when the river stands high enough.
    pub weir: Option<(DVec2, DVec2, f64)>,
}

/// Water at a point of the continent (see [`Continent::water`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterAt {
    /// The surface, m above sea level.
    pub level_m: f64,
    /// 0..1 how far it reaches here: 1 over a channel and its banks, 0 where no ground could
    /// lie under it. The ground draws the shore: water shows only where it stands above it.
    pub reach: f32,
    /// The current at the surface, world X/Z, m/s.
    pub flow: DVec2,
}

/// How the continent paints its ground at a point (the terrain maps it to its layers).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    /// A surface name ("grass", "dirt", "gravel", "sand", "mud", "rock", "snow"), or "" to
    /// keep the planet's own ground under the tint.
    pub layer: &'static str,
    pub weight: f32,
    /// Linear albedo the ground leans toward.
    pub tint: [f32; 3],
    pub tint_amount: f32,
}

/// What [`Continent::sample`] finds at a point.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Meters above sea level.
    pub height_m: f64,
    pub water: Water,
    /// Index into [`Continent::regions`].
    pub region: usize,
    pub arid: f32,
    pub forest: f32,
    pub wet: f32,
    /// 0 rolling .. 1 mountains.
    pub mountain: f32,
    /// Meters from the coast, + inland, − at sea.
    pub coast_m: f64,
    /// On a road (0..1 across its width and shoulders).
    pub road: f32,
    /// Which road that is (index into [`Continent::roads`]), if any.
    pub road_line: Option<usize>,
    /// In a river's channel (0..1).
    pub river: f32,
}

/// The baked continent. Cheap to share (`Arc`); every query is read-only.
pub struct Continent {
    pub spec: ContinentSpec,
    pub regions: Vec<Region>,
    pub places: Vec<Place>,
    pub roads: Vec<Line>,
    pub rivers: Vec<Line>,
    pub races: Vec<Race>,
    grids: Grids,
    road_index: SegmentGrid,
    river_index: SegmentGrid,
    /// Each river's broad valley (its line before it meanders), indexed as far as it reaches.
    valleys: Vec<Valley>,
    valley_index: SegmentGrid,
    race_index: SegmentGrid,
    seed: u64,
}

/// A river's broad valley: its axis (the river's line before it meanders, coarse), the flood
/// plain's level, how far out its meanders swing (the plain is flat out to there), and how far
/// beyond that its sides run up to the ground.
#[derive(Debug, Clone, Default)]
struct Valley {
    points: Vec<DVec2>,
    /// The river's point level with each.
    at: Vec<usize>,
    floor: Vec<f64>,
    belt: Vec<f64>,
    run: Vec<f64>,
}

impl std::fmt::Debug for Continent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Continent")
            .field("name", &self.spec.name)
            .field("size_px", &self.spec.size_px)
            .field("places", &self.places.len())
            .field("roads", &self.roads.len())
            .field("rivers", &self.rivers.len())
            .field("races", &self.races.len())
            .finish()
    }
}

impl Continent {
    /// Read the continent from `dir` (holding `continent.json` and the masks it names) and
    /// bake it. Takes about a second (release), most of it on worker threads when there is a
    /// pool.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(dir.join("continent.json"))
            .map_err(|e| format!("{}: {e}", dir.join("continent.json").display()))?;
        let spec: ContinentSpec = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let water = image::open(dir.join(&spec.water_mask))
            .map_err(|e| format!("{}: {e}", spec.water_mask))?
            .into_luma8();
        let dry = image::open(dir.join(&spec.dry_map))
            .map_err(|e| format!("{}: {e}", spec.dry_map))?
            .into_luma8();
        Self::bake(spec, &water, &dry)
    }

    /// Bake from a spec and its masks (see [`load`](Self::load)).
    pub fn bake(
        spec: ContinentSpec,
        water: &image::GrayImage,
        dry: &image::GrayImage,
    ) -> Result<Self, String> {
        let [w, h] = spec.size_px;
        if water.width() != w || water.height() != h {
            return Err(format!(
                "the water mask is {}x{}, the map {w}x{h}",
                water.width(),
                water.height()
            ));
        }
        if spec.regions.is_empty() || spec.m_per_px <= 0.0 {
            return Err("the continent needs regions and a scale".into());
        }
        let seed = 0x0c0f_7123;
        let grids = bake::bake(&spec, water, dry, seed);
        let mut c = Self {
            regions: spec
                .regions
                .iter()
                .map(|r| Region {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    biome: Biome::from_key(&r.biome).unwrap_or_default(),
                    season_days: r.season_days as f32,
                })
                .collect(),
            places: Vec::new(),
            roads: Vec::new(),
            rivers: Vec::new(),
            races: Vec::new(),
            grids,
            road_index: SegmentGrid::default(),
            river_index: SegmentGrid::default(),
            valleys: Vec::new(),
            valley_index: SegmentGrid::default(),
            race_index: SegmentGrid::default(),
            seed,
            spec,
        };
        let (rivers, valleys) = c.spec.rivers.iter().map(|l| c.river(l)).unzip();
        (c.rivers, c.valleys) = (rivers, valleys);
        c.index_rivers();
        c.places = c
            .spec
            .places
            .iter()
            .map(|p| {
                let at = c.to_world(DVec2::from_array(p.at));
                Place {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    kind: p.kind.clone(),
                    at,
                    // On the ground the rivers' valleys leave.
                    height_m: c.carved_height(at, p.pad_m.max(40.0)).max(1.0),
                    pad_m: p.pad_m,
                    page: p.page.clone(),
                }
            })
            .collect();
        // Mill races before the roads: their weirs hold the rivers up, and the roads keep
        // above the rivers' water.
        let specs = c.spec.races.clone();
        for spec in &specs {
            match c.race(spec) {
                Ok(race) => c.races.push(race),
                Err(e) => engine_core::log::warn!("continent: race {}: {e}", spec.id),
            }
        }
        if !c.races.is_empty() {
            // The plains beside water a weir holds up stand clear of it too.
            for (v, r) in c.valleys.iter_mut().zip(&c.rivers) {
                for (floor, &i) in v.floor.iter_mut().zip(&v.at) {
                    let water = r.water[i].max(r.water[(i + 1).min(r.water.len() - 1)]);
                    *floor = floor.max(water + BANK_M);
                }
            }
            c.index_rivers();
        }
        c.roads = c.spec.roads.iter().map(|l| c.road(l)).collect();
        c.road_index = SegmentGrid::new(
            &c.roads
                .iter()
                .map(|r| {
                    (
                        r.points.as_slice(),
                        r.widths.iter().copied().fold(0.0, f64::max) * 0.5 + ROAD_BATTER_M + 2.0,
                    )
                })
                .collect::<Vec<_>>(),
            1000.0,
        );
        c.race_index = SegmentGrid::new(
            &c.races
                .iter()
                .map(|r| (r.points.as_slice(), r.half_width_m + 60.0))
                .collect::<Vec<_>>(),
            250.0,
        );
        Ok(c)
    }

    /// World X/Z of a map pixel.
    pub fn to_world(&self, px: DVec2) -> DVec2 {
        let home = DVec2::from_array(self.spec.home_px);
        -(px - home) * self.spec.m_per_px
    }

    /// The map pixel at world X/Z.
    pub fn to_map(&self, p: DVec2) -> DVec2 {
        DVec2::from_array(self.spec.home_px) - p / self.spec.m_per_px
    }

    /// The map's size in meters (east-west, north-south).
    pub fn size_m(&self) -> DVec2 {
        DVec2::new(self.spec.size_px[0] as f64, self.spec.size_px[1] as f64) * self.spec.m_per_px
    }

    /// How far the map reaches from the home spot, m (its farthest corner).
    pub fn reach_m(&self) -> f64 {
        let [w, h] = self.spec.size_px;
        let home = DVec2::from_array(self.spec.home_px);
        [
            (0.0, 0.0),
            (w as f64, 0.0),
            (0.0, h as f64),
            (w as f64, h as f64),
        ]
        .iter()
        .map(|&(x, y)| (DVec2::new(x, y) - home).length() * self.spec.m_per_px)
        .fold(0.0, f64::max)
    }

    /// Height in meters above sea level at world X/Z, all of it: baked ground, detail, rivers,
    /// roads and places.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        self.lines(x, z, self.ground(x, z))
    }

    /// World Y of the ground as a terrain overlay wants it: [`height`](Self::height) less the
    /// home spot's height and the planet's curvature drop (`radius` m).
    pub fn world_y(&self, x: f64, z: f64, radius: f64) -> f64 {
        self.height(x, z) - self.spec.home_height_m - (x * x + z * z) / (2.0 * radius)
    }

    /// The ground without rivers, roads and places: baked heights and their detail.
    pub fn ground(&self, x: f64, z: f64) -> f64 {
        let g = &self.grids;
        // Past the map the land is the map mirrored, falling into the sea some way out: its
        // coast is where that fall takes it under (a map pixel per 40 m of height).
        let (px, fade) = g.edge(self.to_map(DVec2::new(x, z)));
        let mut coast = g.bilinear(&g.coast, px);
        let macro_h = if fade > 0.0 {
            let h = bake::Grids::faded(g.bicubic_height(px), fade);
            coast = coast.min((h / 40.0) as f32);
            h
        } else {
            g.bicubic_height(px)
        };
        if coast <= 0.0 {
            return macro_h;
        }
        let rough = g.bilinear(&g.rough, px) as f64;
        let mountain = g.bilinear(&g.mountain, px) as f64;
        let wet = g.bilinear(&g.wet, px) as f64;
        let s = self.seed;
        let land = smoothstep(0.0, 4.0, coast as f64) * (1.0 - 0.85 * wet);
        let mut d = 2.0 * rough * fbm2(x / 900.0, z / 900.0, s + 3, 7, 2.0, 0.5) as f64;
        if mountain > 0.05 {
            d += mountain * 260.0 * (ridged2(x / 2600.0, z / 2600.0, s + 4, 6) as f64 - 0.45);
        }
        d += 1.2 * fbm2(x / 55.0, z / 55.0, s + 5, 4, 2.0, 0.5) as f64;
        let h = macro_h + d * land;
        // Land stays above the sea; the coast itself is a beach a meter or so up.
        h.max(0.3 * smoothstep(0.0, 1.0, coast as f64))
    }

    /// Cut the rivers, lay the roads and flatten the places into a ground height `h` at X/Z
    /// (m above sea). Lets a hand-made landscape blended in take the continent's lines.
    pub fn lines(&self, x: f64, z: f64, mut h: f64) -> f64 {
        let p = DVec2::new(x, z);
        // The rivers' valleys first, then the places' ground in them, then the rivers' channels
        // through the places, the roads, and the mill races (which ford the roads).
        h = self.cut_rivers(p, h, true);
        for place in &self.places {
            if place.pad_m <= 0.0 {
                continue;
            }
            let d = place.at.distance(p);
            let edge = (place.pad_m * 0.6).min(400.0);
            if d < place.pad_m + edge {
                let w = 1.0 - smoothstep(place.pad_m, place.pad_m + edge, d);
                h += (place.height_m - h) * w;
            }
        }
        h = self.cut_rivers(p, h, false);
        // The roads: each one's surface, a verge, then cuttings and embankments out to the
        // ground, rounded where they meet it and faded out at the end of their reach. Where two
        // roads' reaches overlap (at a junction and where they part) the nearer one weighs more,
        // so the ground never steps from one to the other.
        let mut near: [(usize, f64, f64); 4] = [(usize::MAX, f64::MAX, 0.0); 4];
        for &(li, si) in self.road_index.near(p) {
            let r = &self.roads[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let half = r.widths[i] * 0.5;
            if half <= 0.0 {
                continue;
            }
            let (q, t) = closest_on_segment(p, r.points[i], r.points[j]);
            let out = q.distance(p) - half;
            if out >= ROAD_BATTER_M {
                continue;
            }
            let top = r.profile[i] + (r.profile[j] - r.profile[i]) * t;
            let li = li as usize;
            // Each road's nearest segment, for up to four roads.
            match near.iter_mut().find(|n| n.0 == li) {
                Some(n) if out < n.1 => *n = (li, out, top),
                Some(_) => {}
                None => {
                    if let Some(n) = near.iter_mut().max_by(|a, b| a.1.total_cmp(&b.1))
                        && out < n.1
                    {
                        *n = (li, out, top);
                    }
                }
            }
        }
        let mut on_road = 0.0f64;
        let (mut sum, mut weights) = (0.0, 0.0);
        let river_floor = self.river_floor(p);
        for &(li, out, top) in &near {
            if li == usize::MAX {
                continue;
            }
            on_road = on_road.max(1.0 - smoothstep(0.0, ROAD_SHOULDER_M, out));
            let run = (out - ROAD_VERGE_M).max(0.0) * ROAD_BATTER;
            let k = run.min(1.5);
            let shaped = smooth_max(smooth_min(h, top + run, k), top - run, k);
            // Never banked up into a river's channel (where a road stops at the water).
            let shaped = shaped.min(h.max(river_floor));
            let w = 1.0 - smoothstep(ROAD_BATTER_M - 30.0, ROAD_BATTER_M, out);
            let weight = (out.max(0.0) + 1.0).powi(-4);
            sum += weight * (h + (shaped - h) * w);
            weights += weight;
        }
        if weights > 0.0 {
            h = sum / weights;
        }
        for race in self.races_near(p) {
            let carved = race.carve(p, h, on_road);
            // A race never builds up a river's own channel (where it leaves and rejoins it).
            h = if carved > h {
                h + (carved - h).min((self.river_floor(p) - h).max(0.0))
            } else {
                carved
            };
        }
        h
    }

    /// The rivers' valleys (`valley`) or only their channels, banks and flood plains, cut into
    /// ground `h` at `p` (m above sea).
    fn cut_rivers(&self, p: DVec2, h: f64, valley: bool) -> f64 {
        let h = if valley { self.broad_valleys(p, h) } else { h };
        // The lowest wall and channel floor any river puts here, then the ground rounded
        // into them once (rounding segment by segment would sink it a little each time).
        let (mut wall_min, mut floor_min) = (f64::MAX, f64::MAX);
        // And the highest shore: ground in a hollow beside a river rises out of its water
        // within 3 m of its edge, so the water never ends where its reach does.
        let mut shore_max = f64::MIN;
        // And the highest water nearby with the gentlest rise: no bank stands lower than that
        // water (by a weir, the held-up water's banks hold beside the lower water's too).
        let (mut water_hi, mut rise_lo) = (f64::MIN, f64::MAX);
        // Banks slope up from the water at the channel's edge (1 in 2), never a wall straight up.
        let mut ramp_lo = f64::MAX;
        for &(li, si) in self.river_index.near(p) {
            let r = &self.rivers[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = closest_on_segment(p, r.points[i], r.points[j]);
            let d = q.distance(p);
            let half = (r.widths[i] + (r.widths[j] - r.widths[i]) * t) * 0.5;
            let bed = r.profile[i] + (r.profile[j] - r.profile[i]) * t;
            if d < half {
                let mut floor = bed - 1.5 * (1.0 - (d / half).powi(2));
                // A weir's sill across the channel, just under its crest.
                for race in &self.races {
                    if let Some((at, way, crest)) = race.weir
                        && (p - at).dot(way).abs() < 1.2
                        && (p - at).length() < half + 2.0
                    {
                        floor = floor.max(crest - 0.12);
                    }
                }
                floor_min = floor_min.min(floor);
                water_hi = water_hi.max(r.water_on(i, t));
                rise_lo = rise_lo.min(0.0);
                ramp_lo = ramp_lo.min(bed);
                continue;
            }
            let water = r.water_on(i, t);
            let plain = river_plain(half);
            let x = d - half;
            if x <= plain {
                water_hi = water_hi.max(water);
            }
            if !valley && x <= plain {
                shore_max = shore_max.max(water - 0.4 + 0.9 * smoothstep(0.0, 3.0, x));
            }
            // Banks clear of the water, a flood plain rising gently, then the valley's sides (on
            // the second pass steeper, trimming only a place's pad built out over the plain).
            let u = x - plain;
            let k = 6.0;
            let wall = if valley { VALLEY_WALL } else { PAD_BANK };
            let rise = wall * 0.5 * (u + (u * u + k * k).sqrt());
            let ramp = bed + RIVER_FILL_M + 0.5 * x;
            wall_min = wall_min.min((bed + 1.5).max(water + BANK_M).min(ramp) + rise);
            if x <= plain {
                rise_lo = rise_lo.min(rise);
                ramp_lo = ramp_lo.min(ramp);
            }
        }
        if water_hi > f64::MIN && wall_min < f64::MAX {
            wall_min = wall_min.max((water_hi + BANK_M).min(ramp_lo) + rise_lo);
        }
        let mut h = h;
        if valley {
            h = smooth_min(h, wall_min, 4.0);
        } else {
            // (The valley's pass rounded the rim already.)
            h = h.max(shore_max).min(wall_min);
        }
        h.min(floor_min)
    }

    /// Ground `h` at `p` let down into the rivers' broad valleys: flat over the plain their
    /// meanders swing across, then rising to the ground around (smoothly, the hills beside a
    /// river eased down towards it rather than cut by a wall).
    fn broad_valleys(&self, p: DVec2, h: f64) -> f64 {
        let mut out = h;
        for &(vi, si) in self.valley_index.near(p) {
            let v = &self.valleys[vi as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = closest_on_segment(p, v.points[i], v.points[j]);
            let lerp = |a: &[f64]| a[i] + (a[j] - a[i]) * t;
            let floor = lerp(&v.floor);
            if h <= floor {
                continue;
            }
            let u = q.distance(p) - lerp(&v.belt);
            let run = lerp(&v.run);
            if u >= run {
                continue;
            }
            out = out.min(floor + (h - floor) * smoothstep(0.0, run, u));
        }
        out
    }

    /// The lowest channel floor any river has at `p`, or `f64::MAX` off their channels.
    fn river_floor(&self, p: DVec2) -> f64 {
        let mut floor = f64::MAX;
        for &(li, si) in self.river_index.near(p) {
            let r = &self.rivers[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = closest_on_segment(p, r.points[i], r.points[j]);
            let half = (r.widths[i] + (r.widths[j] - r.widths[i]) * t) * 0.5;
            if q.distance(p) < half {
                floor = floor.min(r.profile[i] + (r.profile[j] - r.profile[i]) * t);
            }
        }
        floor
    }

    /// The races whose reach covers `p`, each once.
    fn races_near(&self, p: DVec2) -> impl Iterator<Item = &Race> {
        let near = self.race_index.near(p);
        let mut seen = 0u64;
        near.iter().filter_map(move |&(li, _)| {
            let bit = 1u64 << (li as u64 % 64);
            if seen & bit != 0 {
                return None;
            }
            seen |= bit;
            self.races.get(li as usize)
        })
    }

    /// The water at world X/Z: a mill race's, or a river's (with its banks), or `None`.
    pub fn water(&self, x: f64, z: f64) -> Option<WaterAt> {
        let p = DVec2::new(x, z);
        for race in self.races_near(p) {
            if let Some(w) = race.water_at(p) {
                return Some(w);
            }
        }
        self.river_water(p)
    }

    /// The water of the river nearest `p`, out over its banks.
    fn river_water(&self, p: DVec2) -> Option<WaterAt> {
        let mut best: Option<(f64, WaterAt)> = None;
        for &(li, si) in self.river_index.near(p) {
            let r = &self.rivers[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = closest_on_segment(p, r.points[i], r.points[j]);
            let d = q.distance(p);
            if best.is_some_and(|b| b.0 <= d) {
                continue;
            }
            let half = (r.widths[i] + (r.widths[j] - r.widths[i]) * t) * 0.5;
            // Out over its banks to where they rise clear of the water (also behind a weir), not
            // across its flood plain: the water's edge is the ground's, and a weir's step down
            // stops with the water instead of running on through the grass.
            let reach_m = (half + RIVER_SHORE_M).min(half + river_plain(half));
            if d >= reach_m {
                continue;
            }
            let water = r.water_on(i, t);
            let bed = r.profile[i] + (r.profile[j] - r.profile[i]) * t;
            // Slower where a weir holds it up: the same flow through a deeper channel.
            let normal = RIVER_FILL_M + 1.0;
            let speed = (0.35 + 0.015 * half * 2.0) * normal / (water - bed + 1.0).max(normal);
            let way = (r.points[j] - r.points[i]).normalize_or_zero();
            best = Some((
                d,
                WaterAt {
                    level_m: water,
                    reach: (1.0 - smoothstep(reach_m - 4.0, reach_m, d)) as f32,
                    flow: way * speed,
                },
            ));
        }
        best.map(|b| b.1)
    }

    /// Everything known at a point.
    pub fn sample(&self, x: f64, z: f64) -> Sample {
        Sample {
            height_m: self.height(x, z),
            ..self.fields(x, z)
        }
    }

    /// [`sample`](Self::sample) with the baked height only (no detail, rivers or roads):
    /// cheaper, for painting every vertex.
    pub fn fields(&self, x: f64, z: f64) -> Sample {
        let p = DVec2::new(x, z);
        let px = self.to_map(p);
        let g = &self.grids;
        let (q, fade) = g.edge(px);
        let height_m = if fade > 0.0 {
            bake::Grids::faded(g.bicubic_height(q), fade)
        } else {
            g.bicubic_height(q)
        };
        let (i, j) = g.cell(q);
        let k = j * g.w + i;
        // Past the map, where the mirrored land has fallen under, it's the outer sea.
        let water = match if fade > 0.0 && height_m <= 0.0 {
            1
        } else {
            g.water[k]
        } {
            1 => Water::Sea,
            2 => Water::Lake,
            _ => Water::Land,
        };
        // Roads stop at the waterline (crossings are ferries and bridges).
        let road = if water != Water::Land {
            &[][..]
        } else {
            self.road_index.near(p)
        }
        .iter()
        .map(|&(li, si)| {
            let r = &self.roads[li as usize];
            let (q, _) = closest_on_segment(p, r.points[si as usize], r.points[si as usize + 1]);
            let half = r.widths[si as usize] * 0.5;
            if half <= 0.0 {
                return (0.0, li);
            }
            (
                (1.0 - smoothstep(half - 0.5, half + 1.5, q.distance(p))) as f32,
                li,
            )
        })
        .fold((0.0f32, u16::MAX), |a, b| if b.0 > a.0 { b } else { a });
        let (road, road_line) = (road.0, (road.0 > 0.0).then_some(road.1 as usize));
        let river = self
            .river_index
            .near(p)
            .iter()
            .map(|&(li, si)| {
                let r = &self.rivers[li as usize];
                let (q, _) =
                    closest_on_segment(p, r.points[si as usize], r.points[si as usize + 1]);
                let half = r.widths[si as usize] * 0.5;
                (1.0 - smoothstep(half * 0.8, half, q.distance(p))) as f32
            })
            .fold(0.0, f32::max);
        let coast = g.bilinear(&g.coast, q) as f64;
        Sample {
            height_m,
            water,
            region: g.region[k] as usize,
            arid: g.bilinear(&g.arid, q),
            forest: g.bilinear(&g.forest, q),
            wet: g.bilinear(&g.wet, q),
            mountain: g.bilinear(&g.mountain, q),
            coast_m: if fade > 0.0 {
                coast.min(height_m / 40.0)
            } else {
                coast
            } * self.spec.m_per_px,
            road,
            road_line,
            river,
        }
    }

    /// The region at world X/Z.
    pub fn region_at(&self, x: f64, z: f64) -> &Region {
        let px = self.to_map(DVec2::new(x, z));
        let (i, j) = self.grids.cell(px);
        &self.regions[self.grids.region[j * self.grids.w + i] as usize]
    }

    /// Meters from (x, z) to the nearest road's edge, 0 on one, `f64::INFINITY` farther than
    /// its batters reach (about 80 m).
    pub fn road_edge_m(&self, x: f64, z: f64) -> f64 {
        let p = DVec2::new(x, z);
        self.road_index
            .near(p)
            .iter()
            .map(|&(li, si)| {
                let r = &self.roads[li as usize];
                let (q, _) =
                    closest_on_segment(p, r.points[si as usize], r.points[si as usize + 1]);
                (q.distance(p) - r.widths[si as usize] * 0.5).max(0.0)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// The nearest road at world X/Z within `margin_m` of its edge: the signed distance from
    /// its center line (positive on its right, looking from its first point) and its half
    /// width, meters. For the terrain to lay out wheel ruts and loose edges across the road.
    pub fn track(&self, x: f64, z: f64, margin_m: f64) -> Option<(f64, f64)> {
        let p = DVec2::new(x, z);
        let mut best: Option<(f64, f64, f64)> = None;
        for &(li, si) in self.road_index.near(p) {
            let r = &self.roads[li as usize];
            let (a, b) = (r.points[si as usize], r.points[si as usize + 1]);
            let half = r.widths[si as usize] * 0.5;
            if half <= 0.0 {
                continue;
            }
            let (q, _) = closest_on_segment(p, a, b);
            let d = q.distance(p);
            if d > half + margin_m || best.is_some_and(|(bd, ..)| bd <= d) {
                continue;
            }
            let way = (b - a).normalize_or_zero();
            let side = if way.perp_dot(p - a) < 0.0 { 1.0 } else { -1.0 };
            best = Some((d, d * side, half));
        }
        best.map(|(_, across, half)| (across, half))
    }

    /// The kind of country at world X/Z (`engine_world::BiomeMap`), `None` at sea. Regions'
    /// borders interleave over about a kilometer and their seasons ease into each other over
    /// a few.
    pub fn biome(&self, x: f64, z: f64) -> Option<BiomeSample> {
        let s = self.fields(x, z);
        if s.water == Water::Sea {
            return None;
        }
        let ragged = |seed: u64| fbm2(x / 1400.0, z / 1400.0, seed, 3, 2.0, 0.5) as f64 * 900.0;
        let here = self.region_at(x + ragged(0xb10e), z + ragged(0xb10f));
        let mut season = 0.0;
        for k in 0..6 {
            let a = k as f64 / 6.0 * std::f64::consts::TAU;
            season += self
                .region_at(x + a.cos() * 2500.0, z + a.sin() * 2500.0)
                .season_days;
        }
        let season = (season / 6.0 + here.season_days) * 0.5;
        Some(BiomeSample {
            biome: here.biome,
            dry: s.arid,
            wet: s.wet,
            woods: s.forest,
            mountain: s.mountain,
            road_m: self.road_edge_m(x, z) as f32,
            season_days: season,
        })
    }

    /// How the ground is painted at world X/Z (roads, beaches, swamps, deserts), or `None` to
    /// leave the terrain's own ground (grass, rock and snow by slope and climate).
    pub fn paint(&self, x: f64, z: f64) -> Option<Paint> {
        let s = self.fields(x, z);
        if s.water == Water::Sea && s.height_m < -2.0 {
            return None;
        }
        if s.road > 0.0 {
            // Each road its own surface: chalk on the downs, cinders on the Black Track, red
            // clay to the south, peat through the mire.
            let surface = s
                .road_line
                .and_then(|i| self.spec.roads.get(i))
                .and_then(|l| l.surface.as_ref());
            let (layer, tint, amount) = surface.map_or(("dirt", [0.30, 0.24, 0.17], 0.4), |f| {
                (layer_name(&f.layer).unwrap_or("dirt"), f.tint, f.amount)
            });
            return Some(Paint {
                layer,
                weight: s.road,
                tint,
                tint_amount: amount * s.road,
            });
        }
        // A mill's yard round its wheel and mown banks along its race: no woods there.
        let p = DVec2::new(x, z);
        let mut yard = 0.0f64;
        for race in self.races_near(p) {
            yard = yard.max(1.0 - smoothstep(16.0, 30.0, p.distance(race.wheel)));
            if let Some((d, ..)) = race.locate(p) {
                let bank = race.half_width_m + 5.0;
                yard = yard.max(1.0 - smoothstep(bank, bank + 8.0, d));
            }
        }
        if yard > 0.0 {
            return Some(Paint {
                layer: "grass",
                weight: yard as f32,
                tint: [0.09, 0.15, 0.05],
                tint_amount: 0.35,
            });
        }
        if s.river > 0.3 || (s.coast_m < 40.0 && s.height_m < 2.5) {
            return Some(Paint {
                layer: if s.wet > 0.5 { "mud" } else { "sand" },
                weight: 0.9,
                tint: [0.42, 0.37, 0.28],
                tint_amount: 0.2,
            });
        }
        let look = self.look(x, z).map(|look| look.paint(x, z, s.height_m));
        if look.is_some_and(|p| p.layer == "snow") {
            return look;
        }
        // The region's woods: its share of the ground in stands with clearings between,
        // coming to the roads' verges (a ride through the trees) but not onto the towns.
        let woods = self.woods(x, z, &s);
        if woods > 0.05 {
            return Some(Paint {
                layer: "leaves",
                weight: woods,
                tint: [0.10, 0.08, 0.05],
                tint_amount: 0.25 * woods,
            });
        }
        if look.is_some() {
            return look;
        }
        // Fens and marshes: sedge and reed green with mud showing through in the wettest
        // (bare mud reads mauve from the air).
        if s.wet > 0.35 {
            return Some(Paint {
                layer: "mud",
                weight: ((s.wet - 0.35) * 0.9).min(0.4),
                tint: [0.11, 0.15, 0.06],
                tint_amount: 0.75,
            });
        }
        if s.arid > 0.62 && s.mountain < 0.6 {
            let w = ((s.arid - 0.62) * 2.6).min(1.0);
            return Some(Paint {
                layer: "sand",
                weight: w,
                tint: [0.60, 0.47, 0.30],
                tint_amount: 0.45 * w,
            });
        }
        // Grass from lush green to straw with the region's dryness.
        let a = s.arid.clamp(0.0, 1.0);
        let lerp = |g: f32, d: f32| g + (d - g) * a;
        Some(Paint {
            layer: "",
            weight: 0.0,
            tint: [lerp(0.07, 0.30), lerp(0.13, 0.24), lerp(0.04, 0.10)],
            tint_amount: 0.35,
        })
    }

    /// How wooded the region leaves the ground at world X/Z, 0..1: its `forest` share in stands
    /// a few hundred meters across with clearings between, thinning toward the tree line and
    /// kept off the roads (to 8 m past their edge) and the towns (to 150 m past their pads).
    pub fn woods(&self, x: f64, z: f64, s: &Sample) -> f32 {
        if s.water != Water::Land || s.forest <= 0.02 || s.road > 0.0 || s.river > 0.0 {
            return 0.0;
        }
        // The share eased over a kilometer or so, so stands thin out across a region's border
        // rather than along it.
        let g = &self.grids;
        let mut share = 0.0;
        for k in 0..7 {
            let q = if k == 0 {
                DVec2::new(x, z)
            } else {
                let a = k as f64 / 6.0 * std::f64::consts::TAU;
                DVec2::new(x + a.cos() * 700.0, z + a.sin() * 700.0)
            };
            share += g.bilinear(&g.forest, g.edge(self.to_map(q)).0) as f64 / 7.0;
        }
        let share = share.clamp(0.01, 0.99);
        // Stands a kilometer or two across with clearings and glades, edges ragged over tens
        // of meters.
        let n = fbm2(x / 1400.0, z / 1400.0, 0x00f0_4e57, 4, 2.0, 0.45) as f64
            + 0.12 * fbm2(x / 90.0, z / 90.0, 0x00f0_4e58, 2, 2.0, 0.5) as f64;
        // The noise is about normal with spread 0.22: the threshold that leaves `share` above.
        let edge = 0.22 * ((1.0 - share) / share).ln() / 1.7;
        let mut w = smoothstep(edge - 0.05, edge + 0.05, n);
        w *= 1.0 - smoothstep(1700.0, 2300.0, s.height_m);
        if w <= 0.0 {
            return 0.0;
        }
        w *= smoothstep(8.0, 20.0, self.road_edge_m(x, z));
        let p = DVec2::new(x, z);
        for place in &self.places {
            if place.pad_m > 0.0 {
                w *= smoothstep(
                    place.pad_m + 60.0,
                    place.pad_m + 150.0,
                    place.at.distance(p),
                );
            }
        }
        w as f32
    }

    /// The rock formations its region lets stand at world X/Z (how likely each kind is:
    /// arches, hoodoos, buttes, tors, ice spires) and how many (0..1, 1 about 2.5 a square
    /// kilometer), or `None` where none may: on water, within 60 m of a road (beside it, so
    /// they are seen from it, not on it), 80 m of a river or 300 m past a place's pad.
    pub fn formations(&self, x: f64, z: f64) -> Option<([f32; 5], f32)> {
        let s = self.fields(x, z);
        if s.water != Water::Land || s.road > 0.0 || s.river > 0.0 {
            return None;
        }
        let spec = self.spec.regions.get(s.region)?.ground.as_ref()?;
        if spec.formation_density <= 0.0 {
            return None;
        }
        let p = DVec2::new(x, z);
        let near = |index: &SegmentGrid, lines: &[Line], m: f64| {
            index.near(p).iter().any(|&(li, si)| {
                let l = &lines[li as usize];
                let (q, _) =
                    closest_on_segment(p, l.points[si as usize], l.points[si as usize + 1]);
                q.distance(p) < m + l.widths[si as usize] * 0.5
            })
        };
        if near(&self.road_index, &self.roads, 60.0) || near(&self.river_index, &self.rivers, 80.0)
        {
            return None;
        }
        if self
            .places
            .iter()
            .any(|pl| pl.at.distance(p) < pl.pad_m + 300.0)
        {
            return None;
        }
        let mut weights = spec.formations;
        if spec.snow_m <= 0.0 || s.height_m < spec.snow_m as f64 {
            weights[4] = 0.0;
        }
        Some((weights, spec.formation_density))
    }

    /// The regions' looks at world X/Z, blended across their borders (`None` where a region
    /// there has none: the plain look of its dryness).
    fn look(&self, x: f64, z: f64) -> Option<Look> {
        let g = &self.grids;
        let px = self.to_map(DVec2::new(x, z));
        let (q, _) = g.edge(px);
        let mut out = Look::default();
        let mut bare_best = (0.0f32, "");
        for (k, w) in g.corners(q) {
            let share2 = g.share2[k] as f32 / 510.0;
            for (r, wr) in [
                (g.region[k] as usize, 1.0 - share2),
                (g.region2[k] as usize, share2),
            ] {
                let wt = w * wr;
                if wt <= 0.0 {
                    continue;
                }
                let spec = self.spec.regions.get(r)?.ground.as_ref()?;
                out.add(spec, wt);
                let bare = layer_name(&spec.bare).unwrap_or("");
                if !bare.is_empty() && spec.bare_share * wt > bare_best.0 {
                    bare_best = (spec.bare_share * wt, bare);
                }
            }
        }
        out.bare = bare_best.1;
        Some(out)
    }

    /// The place by id.
    pub fn place(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.id == id)
    }

    /// The road by id.
    pub fn road_by_id(&self, id: &str) -> Option<&Line> {
        self.roads.iter().find(|r| r.id == id)
    }

    /// Height of the baked ground averaged over a disc of `radius` m (a town's level).
    fn smooth_height(&self, p: DVec2, radius: f64) -> f64 {
        let mut sum = 0.0;
        let mut n = 0.0;
        for k in 0..13 {
            let q = if k == 0 {
                p
            } else {
                let a = k as f64 / 12.0 * std::f64::consts::TAU;
                p + DVec2::new(a.cos(), a.sin()) * radius * if k % 2 == 0 { 1.0 } else { 0.5 }
            };
            sum += self.grids.height_bicubic(self.to_map(q));
            n += 1.0;
        }
        sum / n
    }

    /// The whole ground (baked heights and their detail, as [`ground`](Self::ground)) averaged
    /// over a disc of `radius` m round `p`: what a road is laid on.
    fn smooth_ground(&self, p: DVec2, radius: f64) -> f64 {
        let mut sum = 0.0;
        for k in 0..13 {
            let q = if k == 0 {
                p
            } else {
                let a = k as f64 / 12.0 * std::f64::consts::TAU;
                p + DVec2::new(a.cos(), a.sin()) * radius * if k % 2 == 0 { 1.0 } else { 0.5 }
            };
            sum += self.ground(q.x, q.y);
        }
        sum / 13.0
    }

    fn river(&self, l: &LineSpec) -> (Line, Valley) {
        let pts: Vec<DVec2> = l
            .points
            .iter()
            .map(|p| self.to_world(DVec2::from_array(*p)))
            .collect();
        let mut axis = lines::densify_every(&pts, RIVER_STEP_M);
        // A river runs from its higher end, whichever way it was traced, and widens downstream.
        if let (Some(&a), Some(&b)) = (axis.first(), axis.last())
            && self.smooth_height(b, 300.0) > self.smooth_height(a, 300.0)
        {
            axis.reverse();
        }
        // It ends where it reaches the sea: a trace drawn on out over the water would lay its
        // bed along the sea floor and hold the whole lower river down at that depth.
        if let Some(k) = axis
            .iter()
            .position(|p| self.fields(p.x, p.y).water == Water::Sea)
        {
            axis.truncate((k + 1).max(2));
        }
        let s0 = lines::arc_lengths(&axis);
        let length0 = s0.last().copied().unwrap_or(0.0).max(1.0);
        let widths0: Vec<f64> = s0.iter().map(|d| l.width_m.at(d / length0)).collect();
        // It meanders, except near its ends, places, fords and mill races (they stay put): a
        // walk down its valley, `x` along the line and `y` out to its left, every 2 m.
        let walk = self.meander_walk(&axis, &s0, &widths0);
        let on_axis = |x: f64| {
            let k = s0.partition_point(|&d| d < x).clamp(1, axis.len() - 1);
            let t = ((x - s0[k - 1]) / (s0[k] - s0[k - 1]).max(1e-9)).clamp(0.0, 1.0);
            let way = (axis[k] - axis[k - 1]).normalize_or_zero();
            (
                axis[k - 1] + (axis[k] - axis[k - 1]) * t,
                DVec2::new(-way.y, way.x),
            )
        };
        let every = (RIVER_STEP_M / MEANDER_STEP_M).round().max(1.0) as usize;
        let mut picks: Vec<usize> = (0..walk.len()).step_by(every).collect();
        if picks.last() != Some(&(walk.len() - 1)) {
            picks.push(walk.len() - 1);
        }
        let xs: Vec<f64> = picks
            .iter()
            .map(|&i| walk[i].0.clamp(0.0, length0))
            .collect();
        let points: Vec<DVec2> = picks
            .iter()
            .zip(&xs)
            .map(|(&i, &x)| {
                let (at, left) = on_axis(x);
                at + left * walk[i].1
            })
            .collect();
        let widths: Vec<f64> = xs.iter().map(|x| l.width_m.at(x / length0)).collect();
        let s = lines::arc_lengths(&points);
        let length_m = s.last().copied().unwrap_or(0.0);
        // The bed runs downhill all the way: below the ground beside it, and never up again.
        let mut profile = Vec::with_capacity(points.len());
        let mut last = f64::MAX;
        for (k, p) in points.iter().enumerate() {
            let ground = self.smooth_height(*p, widths[k] * 2.0 + 60.0);
            let depth = 1.5 + widths[k] * 0.06;
            let ds = if k > 0 { s[k] - s[k - 1] } else { 0.0 };
            // Never under the sea: low on a delta its water stays at sea level, through a
            // lagoon too, rather than ratcheting down to the deepest floor it crossed.
            let bed = (ground - depth)
                .min(last - 0.0004 * ds)
                .max(SEA_LEVEL_BED_M);
            profile.push(bed);
            last = bed;
        }
        let water: Vec<f64> = profile.iter().map(|b| b + RIVER_FILL_M).collect();
        // The broad valley: its axis every AXIS_STEP_M, the plain flat out over the meanders,
        // its sides running out further the deeper the river lies under the ground around.
        let every = (AXIS_STEP_M / RIVER_STEP_M).round().max(1.0) as usize;
        let mut on: Vec<usize> = (0..axis.len()).step_by(every).collect();
        if on.last() != Some(&(axis.len() - 1)) {
            on.push(axis.len() - 1);
        }
        let mut valley = Valley::default();
        let (mut i, mut w) = (0usize, 0usize);
        for &k in &on {
            let x = s0[k];
            // The river's own water where it comes level with this point of the valley.
            while i + 1 < xs.len() && xs[i] < x {
                i += 1;
            }
            // And the most its meanders swing out near here.
            let reach = 0.75 * (MEANDER_WIDTHS * widths0[k]).max(MEANDER_MIN_M);
            while w < walk.len() && walk[w].0 < x - reach {
                w += 1;
            }
            let swing = walk[w..]
                .iter()
                .take_while(|p| p.0 <= x + reach)
                .fold(0.0f64, |m, p| m.max(p.1.abs()));
            let half = widths0[k] * 0.5;
            let floor = water[i] + BANK_M;
            let deep = (self.smooth_height(axis[k], 300.0) - floor).max(0.0);
            valley.points.push(axis[k]);
            valley.at.push(i);
            valley.floor.push(floor);
            valley.belt.push(half + river_plain(half) + swing);
            valley
                .run
                .push((1.5 * deep / BROAD_SLOPE).clamp(BROAD_RUN_M.0, BROAD_RUN_M.1));
        }
        let line = Line {
            id: l.id.clone(),
            name: l.name.clone(),
            kind: if l.kind.is_empty() {
                "river".into()
            } else {
                l.kind.clone()
            },
            points,
            widths,
            profile,
            water,
            length_m,
            weirs: Vec::new(),
        };
        (line, valley)
    }

    /// A river meandering down its valley (the line `axis`, distances `s` along it, its widths
    /// there): a walk every [`MEANDER_STEP_M`] along the river, each step as (m along the
    /// valley's line, m out to its left).
    fn meander_walk(&self, axis: &[DVec2], s: &[f64], widths: &[f64]) -> Vec<(f64, f64)> {
        let n = axis.len();
        let length = s.last().copied().unwrap_or(0.0);
        // Where it must stay put: the places (and a mill race's, further), and the roads that
        // cross it.
        let mut fixed: Vec<(DVec2, f64)> = Vec::new();
        for p in &self.spec.places {
            let at = self.to_world(DVec2::from_array(p.at));
            let race = self.spec.races.iter().any(|r| r.place == p.id);
            fixed.push((at, if race { 600.0 } else { p.pad_m + 60.0 }));
        }
        let roads: Vec<Vec<DVec2>> = self
            .spec
            .roads
            .iter()
            .map(|r| {
                let pts: Vec<DVec2> = r
                    .points
                    .iter()
                    .map(|p| self.to_world(DVec2::from_array(*p)))
                    .collect();
                lines::densify(&pts)
            })
            .collect();
        let grid = SegmentGrid::new(
            &roads
                .iter()
                .map(|r| (r.as_slice(), 40.0))
                .collect::<Vec<_>>(),
            1000.0,
        );
        let mut crossings: Vec<f64> = Vec::new();
        for k in 0..n.saturating_sub(1) {
            let (a, b) = (axis[k], axis[k + 1]);
            for &(li, si) in grid.near(a) {
                let r = &roads[li as usize];
                let (c, d) = (r[si as usize], r[si as usize + 1]);
                if segments_cross(a, b, c, d) {
                    crossings.push(s[k]);
                }
            }
        }
        // How still it must be at each point (0 at a place, a ford or its ends, 1 free).
        let calm: Vec<f64> = (0..n)
            .map(|k| {
                let mut calm = smoothstep(0.0, 300.0, s[k]) * smoothstep(0.0, 300.0, length - s[k]);
                for &(at, r) in &fixed {
                    calm *= smoothstep(r, r + 300.0, at.distance(axis[k]));
                }
                for &c in &crossings {
                    calm *= smoothstep(120.0, 400.0, (s[k] - c).abs());
                }
                calm
            })
            .collect();
        let lambda = |k: usize| (MEANDER_WIDTHS * widths[k]).max(MEANDER_MIN_M);
        // A sine-generated curve (Langbein and Leopold, with Kinoshita's skew and flattening):
        // the river's heading swings by up to `omega` either side of the valley's, so its loops
        // are round and, where the swing is large, nearly close. Each river has its own rhythm,
        // the swing and the wavelength wandering over several loops.
        let seed = axis
            .first()
            .map_or(0.0, |p| (p.x * 0.013 + p.y * 0.007).sin() * 1000.0);
        let wander = |x: f64, rate: f64, salt: f64| {
            0.6 * (x * rate + seed * salt).sin()
                + 0.4 * (x * rate * 2.37 + seed * salt * 1.7 + 1.0).sin()
        };
        let (mut x, mut y, mut k) = (0.0f64, 0.0f64, 0usize);
        // The loops, and two slower swings under them (a loop is never quite like the last).
        let mut phase = [seed, seed * 1.3 + 2.0, seed * 0.7 + 4.0];
        let mut walk: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        let (mut xs, mut calms) = (vec![0.0], vec![calm[0]]);
        while x < length && walk.len() < 4_000_000 {
            while k + 1 < n && s[k + 1] <= x {
                k += 1;
            }
            let lam = lambda(k);
            let omega = (0.95 + 0.5 * wander(x, 1.0 / (2.3 * lam), 1.0)) * calm[k];
            // A wavelength down the valley is a longer one along the river.
            let o2 = omega * omega;
            let j0 = 1.0 - o2 / 4.0 + o2 * o2 / 64.0 - o2 * o2 * o2 / 2304.0;
            let rate = 1.0 + 0.4 * wander(x, 1.0 / (1.1 * lam), 2.0);
            let step = std::f64::consts::TAU * MEANDER_STEP_M * j0.max(0.3) / lam;
            phase[0] += step * rate;
            phase[1] += step / 2.7;
            phase[2] += step / 6.1;
            let f = phase[0];
            let theta = omega * f.sin()
                + omega * o2 * (0.03 * (3.0 * f).cos() - 0.02 * (3.0 * f).sin())
                + calm[k] * (0.4 * phase[1].sin() + 0.3 * phase[2].sin());
            x += theta.cos() * MEANDER_STEP_M;
            y += theta.sin() * MEANDER_STEP_M;
            walk.push((x, y));
            xs.push(x);
            calms.push(calm[k]);
        }
        // Any drift from the valley's line taken out (a running mean over about a wavelength),
        // and none at all where it must be still.
        let m = walk.len();
        let mut sum = vec![0.0; m + 1];
        for i in 0..m {
            sum[i + 1] = sum[i] + walk[i].1;
        }
        let mut k = 0usize;
        (0..m)
            .map(|i| {
                while k + 1 < n && s[k + 1] <= xs[i] {
                    k += 1;
                }
                let half = (lambda(k) * 1.5 / MEANDER_STEP_M) as usize;
                let (a, b) = (i.saturating_sub(half), (i + half).min(m - 1));
                let mean = (sum[b + 1] - sum[a]) / (b + 1 - a) as f64;
                (walk[i].0, (walk[i].1 - mean) * calms[i])
            })
            .collect()
    }

    fn road(&self, l: &LineSpec) -> Line {
        let pts: Vec<DVec2> = l
            .points
            .iter()
            .map(|p| self.to_world(DVec2::from_array(*p)))
            .collect();
        let mut points = lines::densify(&pts);
        self.keep_off_rivers(&mut points);
        let s = lines::arc_lengths(&points);
        let length_m = s.last().copied().unwrap_or(0.0);
        // No road over open water: crossings there are ferries or bridges, not causeways.
        let widths: Vec<f64> = points
            .iter()
            .map(|p| {
                let (i, j) = self.grids.cell(self.to_map(*p));
                if self.grids.water[j * self.grids.w + i] == 0 {
                    l.width_m.at(0.0)
                } else {
                    0.0
                }
            })
            .collect();
        // The ground under it, with the rivers' banks (it fords them); the places' pads it
        // passes through and the water beside it are also held as hard limits.
        let n = points.len();
        let mut pads: Vec<Option<f64>> = vec![None; n];
        let mut floor: Vec<f64> = vec![0.8; n];
        let ground: Vec<f64> = points
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let mut h = self.cut_rivers(*p, self.smooth_ground(*p, 20.0), true);
                for place in &self.places {
                    if place.pad_m <= 0.0 {
                        continue;
                    }
                    // Level on its pad, and on the ground eased down to it round the pad (as
                    // `lines` eases it).
                    let d = place.at.distance(*p);
                    let edge = (place.pad_m * 0.6).min(400.0);
                    if d < place.pad_m {
                        h = place.height_m;
                        pads[k] = Some(h);
                    } else if d < place.pad_m + edge {
                        let w = 1.0 - smoothstep(place.pad_m, place.pad_m + edge, d);
                        h += (place.height_m - h) * w;
                    }
                }
                // Beside a river it keeps out of the water, on its own bank if need be.
                if let Some(w) = self.river_water(*p) {
                    floor[k] = floor[k].max(w.level_m + 0.8);
                }
                h.max(floor[k])
            })
            .collect();
        // Smooth over about 400 m.
        let half = 8usize;
        let smooth: Vec<f64> = (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(half), (i + half).min(n - 1));
                ground[a..=b].iter().sum::<f64>() / (b - a + 1) as f64
            })
            .collect();
        // Then hold the grade, cutting into the high ground about as much as it banks over the
        // low, level with each pad it passes through and clear of the water beside it.
        // How steeply each stretch may climb: gently, or nearly as steeply as the land.
        let grades: Vec<f64> = (0..n)
            .map(|i| {
                if i == 0 {
                    return ROAD_GRADE;
                }
                let mid = 0.5 * (s[i] + s[i - 1]);
                let a = s
                    .partition_point(|&x| x < mid - LAND_SLOPE_HALF_M)
                    .min(n - 1);
                let b = s
                    .partition_point(|&x| x <= mid + LAND_SLOPE_HALF_M)
                    .clamp(1, n)
                    - 1;
                let land = if b > a {
                    (smooth[b] - smooth[a]).abs() / (s[b] - s[a])
                } else {
                    0.0
                };
                (land * 0.95).clamp(ROAD_GRADE, ROAD_GRADE_STEEP)
            })
            .collect();
        // Then onto the ground: a road is worn and laid on the land, not dug into it, so it
        // rides at most a step above or below the ground (more only to keep out of a river or
        // level with a town).
        let profile: Vec<f64> = hold_grade(&s, &smooth, &grades, &pads, &floor)
            .into_iter()
            .enumerate()
            .map(|(k, h)| match pads[k] {
                Some(pad) => pad,
                None => h
                    .clamp(ground[k] - ROAD_CUT_M, ground[k] + ROAD_FILL_M)
                    .max(floor[k]),
            })
            .collect();
        Line {
            id: l.id.clone(),
            name: l.name.clone(),
            kind: l.kind.clone(),
            points,
            widths,
            profile,
            water: Vec::new(),
            length_m,
            weirs: Vec::new(),
        }
    }

    /// Move a road's points that run along a river inside its channel or flood plain out to
    /// the plain's edge on their own side (where they cross it, they stay: a ford or bridge).
    fn keep_off_rivers(&self, points: &mut [DVec2]) {
        let n = points.len();
        if n < 2 {
            return;
        }
        let way: Vec<DVec2> = (0..n)
            .map(|k| (points[(k + 1).min(n - 1)] - points[k.saturating_sub(1)]).normalize_or_zero())
            .collect();
        // Each pushed point's nearest on the valley's axis, the axis's left there, and the
        // signed distance out to that side it was put at.
        let mut pushed: Vec<Option<(DVec2, DVec2, f64)>> = vec![None; n];
        for k in 0..n {
            let p = points[k];
            let mut best: Option<(f64, DVec2, DVec2, f64)> = None;
            // (From the valley's axis: clear of the plain the river meanders across.)
            for &(vi, si) in self.valley_index.near(p) {
                let v = &self.valleys[vi as usize];
                let (i, j) = (si as usize, si as usize + 1);
                let (q, t) = closest_on_segment(p, v.points[i], v.points[j]);
                let d = q.distance(p);
                let belt = v.belt[i] + (v.belt[j] - v.belt[i]) * t;
                if d < belt + 50.0 && best.is_none_or(|b| d < b.0) {
                    let along = (v.points[j] - v.points[i]).normalize_or_zero();
                    best = Some((d, q, along, belt));
                }
            }
            let Some((d, q, along, keep)) = best else {
                continue;
            };
            if d >= keep || way[k].dot(along).abs() < 0.8 {
                continue;
            }
            let mut out = p - q;
            out -= along * out.dot(along);
            let side = if out.length() > 0.5 {
                out.normalize()
            } else {
                // On the river's line: the side its start lies on.
                let s = DVec2::new(-along.y, along.x);
                if (points[0] - q).dot(s) >= 0.0 { s } else { -s }
            };
            let normal = DVec2::new(-along.y, along.x);
            pushed[k] = Some((q, normal, keep * side.dot(normal).signum()));
            points[k] = q + side * keep;
        }
        // It fords where the river runs at its own level, not in water a weir holds up: a
        // crossing there moves to the nearest place the river is shallow again (the points
        // between keep to the side they come from). That is by the weir, so it crosses its mill
        // race too, and goes over squarely rather than along beside the race.
        const SEEK: usize = 80;
        let mut square = vec![false; n];
        for k in 0..n - 1 {
            let (Some(a), Some(b)) = (pushed[k], pushed[k + 1]) else {
                continue;
            };
            if a.2 * b.2 >= 0.0 || !self.held_up(a.0.lerp(b.0, 0.5)) {
                continue;
            }
            let shallow = |j: usize| {
                j + 1 < n
                    && match (pushed[j], pushed[j + 1]) {
                        (Some(a), Some(b)) => !self.held_up(a.0.lerp(b.0, 0.5)),
                        _ => false,
                    }
            };
            let to = (1..SEEK).find_map(|d| {
                [k.checked_sub(d), Some(k + d)]
                    .into_iter()
                    .flatten()
                    .find(|&j| shallow(j) && (j.min(k)..=j.max(k) + 1).all(|i| pushed[i].is_some()))
            });
            let Some(to) = to else {
                continue;
            };
            square[to] = true;
            let (range, keep) = if to < k {
                (to + 1..=k, b.2)
            } else {
                (k + 1..=to, a.2)
            };
            for j in range {
                if let Some((q, normal, out)) = pushed[j].as_mut() {
                    *out = out.abs() * keep.signum();
                    points[j] = *q + *normal * *out;
                }
            }
        }
        // Where it changes sides it fords the river on a slant over 150 m or so, not straight
        // across at a right angle.
        const EASE: usize = 3;
        for k in 0..n - 1 {
            let (Some(a), Some(b)) = (pushed[k], pushed[k + 1]) else {
                continue;
            };
            if a.2 * b.2 >= 0.0 {
                continue;
            }
            let ease = if square[k] { 1 } else { EASE };
            let (lo, hi) = (k.saturating_sub(ease), (k + 1 + ease).min(n - 1));
            let (Some(from), Some(to)) = (pushed[lo], pushed[hi]) else {
                continue;
            };
            for (j, point) in points.iter_mut().enumerate().take(hi + 1).skip(lo) {
                if let Some((q, normal, _)) = pushed[j] {
                    let t = smoothstep(lo as f64, hi as f64, j as f64);
                    *point = q + normal * (from.2 + (to.2 - from.2) * t);
                }
            }
        }
    }

    /// Whether a weir holds the nearest river up over its own level at `p`.
    fn held_up(&self, p: DVec2) -> bool {
        let mut best: Option<(f64, &Line, usize, f64)> = None;
        for &(li, si) in self.river_index.near(p) {
            let r = &self.rivers[li as usize];
            let i = si as usize;
            let (q, t) = closest_on_segment(p, r.points[i], r.points[i + 1]);
            let d = q.distance(p);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, r, i, t));
            }
        }
        best.is_some_and(|(_, r, i, t)| {
            let bed = r.profile[i] + (r.profile[i + 1] - r.profile[i]) * t;
            r.water_on(i, t) > bed + RIVER_FILL_M + 0.1
        })
    }

    /// Index the rivers for [`lines`](Self::lines) and [`water`](Self::water), each as far
    /// out as its valley reaches.
    fn index_rivers(&mut self) {
        // The channels, banks and plains (out to where their walls meet the broad valley's).
        let reach: Vec<f64> = self
            .rivers
            .iter()
            .map(|r| {
                let half = r.widths.iter().copied().fold(0.0, f64::max) * 0.5;
                half + river_plain(half) + 100.0
            })
            .collect();
        self.river_index = SegmentGrid::new(
            &self
                .rivers
                .iter()
                .zip(&reach)
                .map(|(r, &reach)| (r.points.as_slice(), reach))
                .collect::<Vec<_>>(),
            1000.0,
        );
        self.valley_index = SegmentGrid::new(
            &self
                .valleys
                .iter()
                .map(|v| {
                    let reach = v
                        .belt
                        .iter()
                        .zip(&v.run)
                        .map(|(b, r)| b + r)
                        .fold(0.0, f64::max);
                    (v.points.as_slice(), reach + 10.0)
                })
                .collect::<Vec<_>>(),
            1000.0,
        );
    }

    /// [`smooth_height`](Self::smooth_height) of the ground the rivers' valleys leave.
    fn carved_height(&self, p: DVec2, radius: f64) -> f64 {
        let mut sum = 0.0;
        for k in 0..13 {
            let q = if k == 0 {
                p
            } else {
                let a = k as f64 / 12.0 * std::f64::consts::TAU;
                p + DVec2::new(a.cos(), a.sin()) * radius * if k % 2 == 0 { 1.0 } else { 0.5 }
            };
            sum += self.cut_rivers(q, self.grids.height_bicubic(self.to_map(q)), true);
        }
        sum / 13.0
    }

    /// Bake a mill race: its points from the place, its water from the river's (the tailrace
    /// falls to the river at its outfall, the wheel drops `head_m`, the headrace rises gently
    /// back to its intake) and the weir that holds the river up to the intake's level.
    fn race(&mut self, spec: &RaceSpec) -> Result<Race, String> {
        let place = self
            .place(&spec.place)
            .ok_or_else(|| format!("no place {}", spec.place))?
            .at;
        let ri = self
            .rivers
            .iter()
            .position(|r| r.id == spec.river)
            .ok_or_else(|| format!("no river {}", spec.river))?;
        if spec.points.len() < 3 || spec.wheel == 0 || spec.wheel + 1 >= spec.points.len() {
            return Err("a race needs an intake, a wheel between and an outfall".into());
        }
        // Meters east and north of the place (east is −X).
        let corners: Vec<DVec2> = spec
            .points
            .iter()
            .map(|[e, n]| place + DVec2::new(-e, *n))
            .collect();
        let mut points = vec![corners[0]];
        let mut wheel_k = 0;
        for i in 0..corners.len() - 1 {
            let n = corners[i].distance(corners[i + 1]).ceil().max(1.0) as usize;
            for k in 1..=n {
                points.push(corners[i].lerp(corners[i + 1], k as f64 / n as f64));
            }
            if i + 1 == spec.wheel {
                wheel_k = points.len() - 1;
            }
        }
        let along = lines::arc_lengths(&points);
        let wheel_s = along[wheel_k];
        let pit_m = spec.pit_m[0].max(1.0);
        let drop_k = along.partition_point(|&a| a < wheel_s - pit_m * 0.5).max(1);
        let drop_s = along[drop_k];
        let n = points.len();
        let river = &self.rivers[ri];
        let near = |p: DVec2| {
            (0..river.points.len())
                .min_by(|&a, &b| {
                    river.points[a]
                        .distance(p)
                        .total_cmp(&river.points[b].distance(p))
                })
                .unwrap_or(0)
        };
        let (intake_k, outfall_k) = (near(points[0]), near(points[n - 1]));
        let outfall = river.water[outfall_k];
        // The tail water: from the pit down to the outfall, 1 in 1,000, and as fast as the
        // ground where that falls faster; never under the river's.
        let tail_len = along[n - 1] - drop_s;
        let mut water = vec![0.0; n];
        water[drop_k] = outfall + tail_len / TAILRACE_FALL;
        for k in drop_k + 1..n {
            let ground = self.height(points[k].x, points[k].y);
            let ds = along[k] - along[k - 1];
            water[k] = (water[k - 1] - ds / TAILRACE_FALL)
                .min((ground - spec.depth_m * 0.75).max(outfall));
        }
        // The head water: `head_m` over the pit's tail water, rising 1 in 2,000 to the intake.
        let pit_floor_m = water[drop_k] - spec.pit_m[1];
        let head = water[drop_k] + spec.head_m;
        for k in (0..drop_k).rev() {
            water[k] = head + (drop_s - along[k]) / HEADRACE_FALL;
        }
        let pit_top_m = head + 0.4;
        // The weir, just below the intake: the river stands at the intake's level behind it,
        // falling back to its own level upstream.
        let crest = water[0] + 0.05;
        let weir = if crest > river.water[intake_k] + 0.02 {
            let k = (intake_k + 1).min(river.points.len() - 2);
            let way = (river.points[k + 1] - river.points[k]).normalize_or_zero();
            let at = river.points[k];
            let r = &mut self.rivers[ri];
            r.weirs.push((k, r.water[k]));
            let mut level = crest;
            for i in (0..=k).rev() {
                if i < k {
                    level -= r.points[i + 1].distance(r.points[i]) * 0.0001;
                }
                if r.water[i] >= level {
                    break;
                }
                r.water[i] = level;
            }
            Some((at, way, crest))
        } else {
            None
        };
        let wheel_dir = (points[(wheel_k + 1).min(n - 1)] - points[wheel_k.saturating_sub(1)])
            .normalize_or_zero();
        Ok(Race {
            id: spec.id.clone(),
            name: spec.name.clone(),
            wheel: points[wheel_k],
            points,
            along,
            water,
            half_width_m: spec.width_m * 0.5,
            depth_m: spec.depth_m,
            drop_s,
            wheel_s,
            wheel_dir,
            pit_m,
            pit_floor_m,
            pit_top_m,
            weir,
        })
    }
}

impl Race {
    /// Where `p` lies by the race: distance from its line, distance along, the water there and
    /// the way it runs. `None` beyond its ends.
    fn locate(&self, p: DVec2) -> Option<(f64, f64, f64, DVec2)> {
        let mut best: Option<(f64, f64, f64, DVec2)> = None;
        let mut past_end = false;
        let last = self.points.len() - 2;
        for k in 0..=last {
            let (a, b) = (self.points[k], self.points[k + 1]);
            let ab = b - a;
            let raw = (p - a).dot(ab) / ab.length_squared().max(1e-9);
            let t = raw.clamp(0.0, 1.0);
            let d = (a + ab * t).distance(p);
            if best.is_some_and(|b| b.0 <= d) {
                continue;
            }
            // Nothing past its ends (round them, the next segment's end would make a disc).
            if (k == 0 && raw < 0.0) || (k == last && raw > 1.0) {
                past_end = true;
                best = Some((d, 0.0, 0.0, DVec2::ZERO));
                continue;
            }
            past_end = false;
            let s = self.along[k] + t * (self.along[k + 1] - self.along[k]);
            // The water steps at the pit's head wall, not between the points around it.
            let level = if k + 1 < self.along.len() && (s - self.drop_s).abs() < 1.5 {
                if s < self.drop_s {
                    self.water[k]
                } else {
                    self.water[k + 1]
                }
            } else {
                self.water[k] + t * (self.water[k + 1] - self.water[k])
            };
            best = Some((d, s, level, ab.normalize_or_zero()));
        }
        best.filter(|_| !past_end)
    }

    /// Ground `h` at `p` with the race dug into it: a flat-floored channel, a ford where it
    /// crosses a road (`on_road` 0..1), the wheel pit, a bank beside it where the ground falls
    /// away and a cutting 2 in 3 where it rises.
    fn carve(&self, p: DVec2, h: f64, on_road: f64) -> f64 {
        let Some((d, s, level, _)) = self.locate(p) else {
            return h;
        };
        let reach = self.half_width_m + 60.0;
        if d > reach {
            return h;
        }
        let in_pit = (s - self.wheel_s).abs() < self.pit_m * 0.5;
        let ford = if in_pit { 0.0 } else { on_road.clamp(0.0, 1.0) };
        let floor = if in_pit {
            self.pit_floor_m
        } else {
            let floor = level - self.depth_m;
            floor + (level - 0.25 - floor).max(0.0) * smoothstep(0.2, 0.6, ford)
        };
        if d < self.half_width_m {
            return floor + 0.15 * (d / self.half_width_m).powi(4);
        }
        let top = if in_pit { self.pit_top_m } else { level + 0.35 };
        let out = d - self.half_width_m;
        // Cut 2 in 3 into rising ground; over a ford the road ramps down to the water at 1 in 10.
        let hi = top + out * (0.67 - 0.57 * ford);
        let lo = top - (out - 1.6).max(0.0) * 0.6;
        // Fade out at the edge of its reach, so nothing steps there.
        let w = 1.0 - smoothstep(reach - 15.0, reach, d);
        h + (h.clamp(lo, hi) - h) * w
    }

    /// The race's water at `p`, if `p` is over its channel.
    fn water_at(&self, p: DVec2) -> Option<WaterAt> {
        let (d, s, level, way) = self.locate(p)?;
        if d > self.half_width_m + 2.5 {
            return None;
        }
        // Quick down the last stretch to the wheel and in the pit, slower elsewhere.
        let speed = if s < self.drop_s && s > self.drop_s - 20.0 {
            1.4
        } else if (s - self.wheel_s).abs() < self.pit_m {
            1.8
        } else {
            0.6
        };
        Some(WaterAt {
            level_m: level,
            reach: (1.0 - smoothstep(self.half_width_m + 0.5, self.half_width_m + 2.5, d)) as f32,
            flow: way * speed,
        })
    }
}

/// Hermite step from 0 at `e0` to 1 at `e1`, in f64.
pub(crate) fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Heights `h` at arc lengths `s` moved as little as they need to be (least squares) so that
/// they never climb or fall faster than `grades` (each stretch's own, from the point before),
/// each level with its pin where it has
/// one (a place's pad) and none below its `floor`: the high ground cut about as much as the low
/// ground is banked.
///
/// Dynamic programming down the line: `f_i(x)`, the least cost of the heights up to `i` with
/// `x` at `i`, is convex, and kept as its slope (piecewise linear, with jumps), so each step is
/// a shift of the slope's two sides apart by the grade's allowance and the next point's own
/// cost added; then back up the line, each height as near its own best as the next allows.
fn hold_grade(
    s: &[f64],
    h: &[f64],
    grades: &[f64],
    pins: &[Option<f64>],
    floor: &[f64],
) -> Vec<f64> {
    /// A knot of the slope: where, the slope just left and just right of it (linear between).
    #[derive(Clone, Copy)]
    struct Knot {
        x: f64,
        l: f64,
        r: f64,
    }
    /// The lowest point of the cost whose slope `k` is, and where it falls among the knots.
    fn lowest(k: &[Knot]) -> (f64, usize, bool) {
        if k[0].r >= 0.0 {
            return (k[0].x, 0, true);
        }
        for i in 1..k.len() {
            if k[i].l >= 0.0 {
                let (a, b) = (k[i - 1], k[i]);
                if b.l > 0.0 && b.x > a.x {
                    // Between two knots: the slope crosses zero there.
                    let t = -a.r / (b.l - a.r);
                    return (a.x + (b.x - a.x) * t, i, false);
                }
                return (b.x, i, true);
            }
            if k[i].r >= 0.0 {
                return (k[i].x, i, true);
            }
        }
        (k[k.len() - 1].x, k.len() - 1, true)
    }
    let n = h.len();
    if n == 0 {
        return Vec::new();
    }
    const FAR: f64 = 1.0e5;
    let mut best = vec![0.0; n];
    let mut k: Vec<Knot> = Vec::new();
    for i in 0..n {
        if i == 0 {
            k = vec![
                Knot {
                    x: -FAR,
                    l: 0.0,
                    r: 0.0,
                },
                Knot {
                    x: FAR,
                    l: 0.0,
                    r: 0.0,
                },
            ];
        } else {
            // Any height within the grade's allowance of the last one's best: the slope's left
            // side (falling) moves down by it, its right side (rising) up, flat between.
            let lim = grades[i] * (s[i] - s[i - 1]);
            let (m, at, on_knot) = lowest(&k);
            let mut next = Vec::with_capacity(k.len() + 2);
            for q in &k[..at] {
                next.push(Knot { x: q.x - lim, ..*q });
            }
            let (ml, mr) = if on_knot {
                let q = k[at];
                (if at == 0 { 0.0 } else { q.l.min(0.0) }, q.r.max(0.0))
            } else {
                (0.0, 0.0)
            };
            next.push(Knot {
                x: m - lim,
                l: ml,
                r: 0.0,
            });
            next.push(Knot {
                x: m + lim,
                l: 0.0,
                r: mr,
            });
            let start = if on_knot { at + 1 } else { at };
            for q in &k[start..] {
                next.push(Knot { x: q.x + lim, ..*q });
            }
            k = next;
        }
        if let Some(pin) = pins[i] {
            let pin = pin.max(floor[i]);
            k = vec![Knot {
                x: pin,
                l: f64::NEG_INFINITY,
                r: f64::INFINITY,
            }];
        } else {
            // Its own cost, (x - h)^2.
            for q in &mut k {
                q.l += 2.0 * (q.x - h[i]);
                q.r += 2.0 * (q.x - h[i]);
            }
            // Nothing under its floor.
            if let Some(cut) = k.iter().position(|q| q.x > floor[i])
                && cut > 0
            {
                let (a, b) = (k[cut - 1], k[cut]);
                let t = ((floor[i] - a.x) / (b.x - a.x).max(1e-12)).clamp(0.0, 1.0);
                let d = a.r + (b.l - a.r) * t;
                k.drain(..cut);
                k.insert(
                    0,
                    Knot {
                        x: floor[i],
                        l: d,
                        r: d,
                    },
                );
            } else if k.iter().all(|q| q.x <= floor[i]) {
                k = vec![Knot {
                    x: floor[i],
                    l: f64::NEG_INFINITY,
                    r: f64::INFINITY,
                }];
            }
        }
        best[i] = lowest(&k).0;
    }
    let mut p = best.clone();
    for i in (0..n - 1).rev() {
        let lim = grades[i + 1] * (s[i + 1] - s[i]);
        p[i] = best[i].clamp(p[i + 1] - lim, p[i + 1] + lim);
    }
    p
}

/// Whether segments `a..b` and `c..d` cross.
fn segments_cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Width of a river's flood plain beside its channel (half width `half`), m.
fn river_plain(half: f64) -> f64 {
    12.0 + half * 2.5
}

/// The lower of `a` and `b`, rounded over `k` where they meet.
fn smooth_min(a: f64, b: f64, k: f64) -> f64 {
    if b == f64::MAX || k <= 1e-9 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// The higher of `a` and `b`, rounded over `k` where they meet.
fn smooth_max(a: f64, b: f64, k: f64) -> f64 {
    -smooth_min(-a, -b, k)
}

/// The loaded continent, for systems and APIs.
#[derive(Resource, Clone, Debug)]
pub struct ContinentMap(pub Arc<Continent>);

/// Where to load the continent from, and whether to (set before the plugin builds).
#[derive(Resource, Clone, Debug)]
pub struct ContinentConfig {
    /// Directory holding `continent.json`, from the working directory.
    pub dir: String,
}

impl Default for ContinentConfig {
    fn default() -> Self {
        Self {
            dir: format!("assets/{DEFAULT_DIR}"),
        }
    }
}

/// Loads the continent (on a thread from the plugin's build; [`ContinentPlugin::wait`] or the
/// first system that needs it takes it) and registers its APIs.
#[derive(Default)]
pub struct ContinentPlugin;

/// The continent while it bakes.
#[derive(Resource)]
pub struct ContinentJob(Option<std::thread::JoinHandle<Result<Continent, String>>>);

impl ContinentPlugin {
    /// The continent, waiting for its bake if it isn't done. `None` if it failed (logged).
    pub fn wait(world: &mut World) -> Option<Arc<Continent>> {
        if let Some(c) = world.get_resource::<ContinentMap>() {
            return Some(c.0.clone());
        }
        let job = world.get_resource_mut::<ContinentJob>()?.0.take()?;
        match job.join() {
            Ok(Ok(c)) => {
                let c = Arc::new(c);
                world.insert_resource(ContinentMap(c.clone()));
                world.insert_resource(BiomeMap::new(Arc::new(Biomes(c.clone()))));
                Some(c)
            }
            Ok(Err(e)) => {
                engine_core::log::error!("continent: {e}");
                None
            }
            Err(_) => {
                engine_core::log::error!("continent: the bake panicked");
                None
            }
        }
    }
}

/// The continent's regions as the world's [`BiomeMap`].
pub struct Biomes(pub Arc<Continent>);

impl BiomeQuery for Biomes {
    fn sample(&self, x: f64, z: f64) -> Option<BiomeSample> {
        self.0.biome(x, z)
    }

    fn road_m(&self, x: f64, z: f64) -> f32 {
        self.0.road_edge_m(x, z) as f32
    }
}

fn take_when_baked(world: &mut World) {
    let done = world
        .get_resource::<ContinentJob>()
        .is_some_and(|j| j.0.as_ref().is_some_and(|h| h.is_finished()));
    if done {
        ContinentPlugin::wait(world);
    }
}

fn job_ready(job: Option<Res<ContinentJob>>) -> bool {
    job.is_some_and(|j| j.0.as_ref().is_some_and(|h| h.is_finished()))
}

impl Plugin for ContinentPlugin {
    fn build(&self, app: &mut App) {
        let dir = app
            .world
            .get_resource_or_init::<ContinentConfig>()
            .dir
            .clone();
        let handle = std::thread::Builder::new()
            .name("continent bake".into())
            .spawn(move || {
                let t = std::time::Instant::now();
                let c = Continent::load(Path::new(&dir));
                if let Ok(c) = &c {
                    engine_core::log::info!(
                        "continent: {} baked in {:.2} s ({:.0} x {:.0} km, {} places, {} roads, {} rivers)",
                        c.spec.name,
                        t.elapsed().as_secs_f64(),
                        c.size_m().x / 1000.0,
                        c.size_m().y / 1000.0,
                        c.places.len(),
                        c.roads.len(),
                        c.rivers.len()
                    );
                }
                c
            })
            .expect("spawn the continent bake");
        app.insert_resource(ContinentJob(Some(handle)))
            .add_systems(
                First,
                job_ready.pipe(engine_core::schedule::queue_when(take_when_baked)),
            )
            .shift_resource::<BiomeMap>();
        register_apis(app);
    }
}

fn continent(world: &mut World) -> Result<Arc<Continent>, String> {
    ContinentPlugin::wait(world).ok_or_else(|| "no continent loaded (see the log)".to_string())
}

fn line_json(l: &Line) -> serde_json::Value {
    json!({
        "id": l.id, "name": l.name, "kind": l.kind, "length_m": l.length_m,
        "start": [l.points[0].x, l.points[0].y],
        "end": [l.points[l.points.len() - 1].x, l.points[l.points.len() - 1].y],
    })
}

fn register_apis(app: &mut App) {
    app.register_api(
        "continent.at",
        "What the continent is at a point: world x/z (home frame) or map px/py. Height above \
         sea, world y, region, water, dryness, forest, wetness, distance from the coast, road \
         and river.",
        r#"{"x": -2900.0, "z": -6600.0} or {"px": 637.5, "py": 227.5}"#,
        |world, args| {
            let c = continent(world)?;
            let num = |k: &str| args.get(k).and_then(|v| v.as_f64());
            let p = match (num("x"), num("z"), num("px"), num("py")) {
                (Some(x), Some(z), _, _) => DVec2::new(x, z),
                (_, _, Some(px), Some(py)) => c.to_world(DVec2::new(px, py)),
                _ => return Err("give x and z, or px and py".into()),
            };
            let s = c.sample(p.x, p.y);
            let m = c.to_map(p);
            Ok(json!({
                "x": p.x, "z": p.y, "px": m.x, "py": m.y,
                "height_m": s.height_m,
                "world_y": c.world_y(p.x, p.y, EARTH_RADIUS_M),
                "region": c.regions[s.region].id, "water": s.water,
                "arid": s.arid, "forest": s.forest, "wet": s.wet, "mountain": s.mountain,
                "coast_m": s.coast_m, "road": s.road, "river": s.river,
            }))
        },
    )
    .register_api(
        "continent.places",
        "The continent's places (cities, waystations, dungeons, regions), optionally of one \
         kind: id, name, kind, world x/z, ground height.",
        r#"{"kind": "city"}"#,
        |world, args| {
            let c = continent(world)?;
            let kind = args.get("kind").and_then(|v| v.as_str());
            Ok(json!(
                c.places
                    .iter()
                    .filter(|p| kind.is_none_or(|k| p.kind == k))
                    .map(|p| json!({
                        "id": p.id, "name": p.name, "kind": p.kind,
                        "x": p.at.x, "z": p.at.y, "height_m": p.height_m, "page": p.page,
                    }))
                    .collect::<Vec<_>>()
            ))
        },
    )
    .register_api(
        "continent.place",
        "One place by id: where it is (world x/z, map pixel), its ground height and pad.",
        r#"{"id": "halfbell"}"#,
        |world, args| {
            let c = continent(world)?;
            let id = args.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let p = c.place(id).ok_or_else(|| format!("no place \"{id}\""))?;
            let m = c.to_map(p.at);
            Ok(json!({
                "id": p.id, "name": p.name, "kind": p.kind, "x": p.at.x, "z": p.at.y,
                "px": m.x, "py": m.y, "height_m": p.height_m, "pad_m": p.pad_m,
                "world_y": c.world_y(p.at.x, p.at.y, EARTH_RADIUS_M),
            }))
        },
    )
    .register_api(
        "continent.outline",
        "The continent as a map to draw: coast and lake rings (fill coasts even-odd for the \
         land), rivers and roads as lines, places and region labels, all world x/z m (north \
         +Z, east -X), thinned to `tolerance_m` (default 120).",
        r#"{"tolerance_m": 120}"#,
        |world, args| {
            let c = continent(world)?;
            let tol = args
                .get("tolerance_m")
                .and_then(|v| v.as_f64())
                .unwrap_or(120.0);
            serde_json::to_value(c.outline(tol.max(1.0))).map_err(|e| e.to_string())
        },
    )
    .register_api(
        "continent.roads",
        "The continent's roads and rivers: id, name, length, ends (world x/z).",
        "{}",
        |world, _| {
            let c = continent(world)?;
            Ok(json!({
                "roads": c.roads.iter().map(line_json).collect::<Vec<_>>(),
                "rivers": c.rivers.iter().map(line_json).collect::<Vec<_>>(),
            }))
        },
    );
}
