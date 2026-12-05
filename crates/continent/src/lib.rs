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
//! (always running downhill to the sea), the roads lay their grade (at most 7 %) and the places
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

use std::path::Path;
use std::sync::Arc;

use engine_core::math::DVec2;
use engine_core::math::noise::{fbm2, ridged2};
use engine_core::prelude::*;
use serde_json::json;

use crate::bake::Grids;
use crate::lines::{SegmentGrid, closest_on_segment};
use crate::spec::{ContinentSpec, LineSpec};

/// Where the continent's files are, from the asset root.
pub const DEFAULT_DIR: &str = "world/continent";

/// Earth's radius, m (the planet the continent lies on).
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Steepest a road climbs, rise over run.
const ROAD_GRADE: f64 = 0.07;
/// Shoulders blend a road back into the ground over this, m.
const ROAD_SHOULDER_M: f64 = 14.0;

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
    /// Its length, m.
    pub length_m: f64,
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
    grids: Grids,
    road_index: SegmentGrid,
    river_index: SegmentGrid,
    seed: u64,
}

impl std::fmt::Debug for Continent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Continent")
            .field("name", &self.spec.name)
            .field("size_px", &self.spec.size_px)
            .field("places", &self.places.len())
            .field("roads", &self.roads.len())
            .field("rivers", &self.rivers.len())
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
                })
                .collect(),
            places: Vec::new(),
            roads: Vec::new(),
            rivers: Vec::new(),
            grids,
            road_index: SegmentGrid::default(),
            river_index: SegmentGrid::default(),
            seed,
            spec,
        };
        c.rivers = c.spec.rivers.iter().map(|l| c.river(l)).collect();
        c.river_index = SegmentGrid::new(
            &c.rivers
                .iter()
                .map(|r| {
                    (
                        r.points.as_slice(),
                        river_reach(r.widths.last().copied().unwrap_or(10.0)),
                    )
                })
                .collect::<Vec<_>>(),
            1000.0,
        );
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
                    height_m: c.smooth_height(at, p.pad_m.max(150.0)).max(1.0),
                    pad_m: p.pad_m,
                    page: p.page.clone(),
                }
            })
            .collect();
        c.roads = c.spec.roads.iter().map(|l| c.road(l)).collect();
        c.road_index = SegmentGrid::new(
            &c.roads
                .iter()
                .map(|r| {
                    (
                        r.points.as_slice(),
                        r.widths.iter().copied().fold(0.0, f64::max) * 0.5 + ROAD_SHOULDER_M + 2.0,
                    )
                })
                .collect::<Vec<_>>(),
            1000.0,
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
        let px = self.to_map(DVec2::new(x, z));
        let g = &self.grids;
        let macro_h = g.height_bicubic(px);
        // Off the map the edge's coast doesn't carry on (it would draw the edge's land out to
        // sea in stripes): it ends a pixel out.
        let coast = g.bilinear(&g.coast, px) - (g.outside(px) as f32 * 0.5);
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
        // Places first: a town's ground, then its roads and river through it.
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
        for &(li, si) in self.river_index.near(p) {
            let r = &self.rivers[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = closest_on_segment(p, r.points[i], r.points[j]);
            let d = q.distance(p);
            let half = (r.widths[i] + (r.widths[j] - r.widths[i]) * t) * 0.5;
            let reach = river_reach(half * 2.0);
            if d < reach {
                let bed = r.profile[i] + (r.profile[j] - r.profile[i]) * t;
                let banks = bed + 1.5 + (h - bed - 1.5).max(0.0) * smoothstep(half, reach, d);
                let carved = if d < half {
                    bed - 1.5 * (1.0 - (d / half).powi(2))
                } else {
                    banks
                };
                h = h.min(carved);
            }
        }
        let mut best: Option<(f64, f64)> = None;
        for &(li, si) in self.road_index.near(p) {
            let r = &self.roads[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = closest_on_segment(p, r.points[i], r.points[j]);
            let d = q.distance(p);
            let half = r.widths[i] * 0.5;
            if half > 0.0 && d < half + ROAD_SHOULDER_M {
                let w = 1.0 - smoothstep(half, half + ROAD_SHOULDER_M, d);
                let top = r.profile[i] + (r.profile[j] - r.profile[i]) * t;
                if best.is_none_or(|b| w > b.0) {
                    best = Some((w, top));
                }
            }
        }
        if let Some((w, top)) = best {
            h += (top - h) * w;
        }
        h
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
        let (i, j) = g.cell(px);
        let k = j * g.w + i;
        let water = match if g.outside(px) > 2.0 { 1 } else { g.water[k] } {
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
                return 0.0;
            }
            (1.0 - smoothstep(half - 0.5, half + 1.5, q.distance(p))) as f32
        })
        .fold(0.0, f32::max);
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
        Sample {
            height_m: g.height_bicubic(px),
            water,
            region: g.region[k] as usize,
            arid: g.bilinear(&g.arid, px),
            forest: g.bilinear(&g.forest, px),
            wet: g.bilinear(&g.wet, px),
            mountain: g.bilinear(&g.mountain, px),
            coast_m: g.bilinear(&g.coast, px) as f64 * self.spec.m_per_px,
            road,
            river,
        }
    }

    /// The region at world X/Z.
    pub fn region_at(&self, x: f64, z: f64) -> &Region {
        let px = self.to_map(DVec2::new(x, z));
        let (i, j) = self.grids.cell(px);
        &self.regions[self.grids.region[j * self.grids.w + i] as usize]
    }

    /// How the ground is painted at world X/Z (roads, beaches, swamps, deserts), or `None` to
    /// leave the terrain's own ground (grass, rock and snow by slope and climate).
    pub fn paint(&self, x: f64, z: f64) -> Option<Paint> {
        let s = self.fields(x, z);
        if s.water == Water::Sea && s.height_m < -2.0 {
            return None;
        }
        if s.road > 0.0 {
            return Some(Paint {
                layer: "dirt",
                weight: s.road,
                tint: [0.30, 0.24, 0.17],
                tint_amount: 0.4 * s.road,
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
        if s.wet > 0.35 {
            return Some(Paint {
                layer: "mud",
                weight: ((s.wet - 0.35) * 1.6).min(0.85),
                tint: [0.14, 0.17, 0.08],
                tint_amount: 0.6,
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

    fn river(&self, l: &LineSpec) -> Line {
        let pts: Vec<DVec2> = l
            .points
            .iter()
            .map(|p| self.to_world(DVec2::from_array(*p)))
            .collect();
        let points = lines::densify(&pts);
        let s = lines::arc_lengths(&points);
        let length_m = s.last().copied().unwrap_or(0.0);
        let widths: Vec<f64> = s
            .iter()
            .map(|d| l.width_m.at(d / length_m.max(1.0)))
            .collect();
        // The bed runs downhill all the way: below the ground beside it, and never up again.
        let mut profile = Vec::with_capacity(points.len());
        let mut last = f64::MAX;
        for (k, p) in points.iter().enumerate() {
            let ground = self.smooth_height(*p, widths[k] * 2.0 + 60.0);
            let depth = 1.5 + widths[k] * 0.06;
            let ds = if k > 0 { s[k] - s[k - 1] } else { 0.0 };
            let bed = (ground - depth).min(last - 0.0004 * ds);
            profile.push(bed);
            last = bed;
        }
        Line {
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
            length_m,
        }
    }

    fn road(&self, l: &LineSpec) -> Line {
        let pts: Vec<DVec2> = l
            .points
            .iter()
            .map(|p| self.to_world(DVec2::from_array(*p)))
            .collect();
        let points = lines::densify(&pts);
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
        // The ground under it, with the places' pads and the rivers' banks (it fords them).
        let ground: Vec<f64> = points
            .iter()
            .map(|p| {
                let mut h = self.smooth_height(*p, 40.0);
                for place in &self.places {
                    if place.pad_m > 0.0 && place.at.distance(*p) < place.pad_m {
                        h = place.height_m;
                    }
                }
                h.max(0.8)
            })
            .collect();
        // Smooth over about 400 m, then hold the grade.
        let n = ground.len();
        let half = 8usize;
        let mut profile: Vec<f64> = (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(half), (i + half).min(n - 1));
                ground[a..=b].iter().sum::<f64>() / (b - a + 1) as f64
            })
            .collect();
        for i in 1..n {
            let ds = s[i] - s[i - 1];
            let lim = ROAD_GRADE * ds;
            profile[i] = profile[i].clamp(profile[i - 1] - lim, profile[i - 1] + lim);
        }
        for i in (0..n.saturating_sub(1)).rev() {
            let ds = s[i + 1] - s[i];
            let lim = ROAD_GRADE * ds;
            profile[i] = profile[i].clamp(profile[i + 1] - lim, profile[i + 1] + lim);
        }
        Line {
            id: l.id.clone(),
            name: l.name.clone(),
            kind: l.kind.clone(),
            points,
            widths,
            profile,
            length_m,
        }
    }
}

/// Hermite step from 0 at `e0` to 1 at `e1`, in f64.
pub(crate) fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far a river of width `w` m shapes its banks, m.
fn river_reach(w: f64) -> f64 {
    w * 0.5 + 40.0 + w * 5.0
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
        app.insert_resource(ContinentJob(Some(handle))).add_systems(
            First,
            job_ready.pipe(engine_core::schedule::queue_when(take_when_baked)),
        );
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
