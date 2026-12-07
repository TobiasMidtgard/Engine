//! Records › 🗺 World map: the great continent the game is played on ([`crate::continent`]),
//! drawn over its painting. Regions are the land nearest each region's seed points: drag a
//! seed to move a border, Ctrl+click to add one. Each region's ground (height, relief,
//! mountains, dryness, forest, wetness, biome and seasons) is set in the side panel, its
//! levels and danger shown as the wiki gives them. "Relief" bakes the continent the way the
//! game does (engine_continent) with the edits in, on a thread. Save writes only the changed
//! values into `continent.json`.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

use egui::{
    Align2, Color32, ColorImage, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, TextureHandle,
    pos2, vec2,
};
use engine::world::Biome;
use engine_continent::Continent;
use engine_continent::spec::{ContinentSpec, LineSpec, PlaceSpec, RegionSpec};
use glam::DVec2;
use serde::Serialize;

use crate::continent::{self, Source, WikiRegion};
use crate::records_ui::{CONFLICT, DRAFT, RecordsTab};
use crate::theme;

/// What the map shows under the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The painted world map the continent was traced from.
    Painting,
    /// Each region's land in its own colour.
    Regions,
    /// Regions by the levels the wiki gives them.
    Levels,
    /// The ground as the game bakes it (height and shade), edits included.
    Relief,
}

/// What the side panel edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sel {
    Region(usize),
    Place(usize),
    Road(usize),
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    Pan,
    Seed(usize, usize),
    Place(usize),
    /// A point of the selected road.
    RoadPoint(usize, usize),
    /// A road's line (a click picks it; a drag pans).
    Road(usize),
}

/// Grid of regions over the map: each cell's region, land cells per region and their middle.
struct Grid {
    key: u64,
    cells: Vec<u8>,
    count: Vec<usize>,
    middle: Vec<Option<[f32; 2]>>,
}

const GRID: [usize; 2] = [576, 384];
const RELIEF: [usize; 2] = [768, 512];

pub struct WorldState {
    loaded: bool,
    pub src: Option<Source>,
    pub error: Option<String>,
    /// The regions and places as edited (the file's until changed).
    pub regions: Vec<RegionSpec>,
    pub places: Vec<PlaceSpec>,
    /// Roads and rivers: their points that sit on a place move with it.
    pub roads: Vec<LineSpec>,
    pub rivers: Vec<LineSpec>,
    pub(crate) wiki: BTreeMap<String, WikiRegion>,
    pub mode: Mode,
    pub selected: Option<Sel>,
    pub show_roads: bool,
    pub show_rivers: bool,
    pub show_places: bool,
    /// Map centre (map pixels) and scale (points a map pixel); None until fitted.
    pub center: Option<[f32; 2]>,
    pub zoom: f32,
    painting: Option<TextureHandle>,
    grid: Option<Grid>,
    overlay: Option<(u64, TextureHandle)>,
    relief: Option<(u64, TextureHandle)>,
    relief_job: Option<(u64, JoinHandle<Baked>)>,
    relief_ready: Option<(u64, Baked)>,
    /// The continent as last baked (for heights along journeys), and the edits it had.
    pub baked: Option<(u64, Arc<Continent>)>,
    /// A journey between two places (indexes into `places`), and what it takes.
    pub journey: Option<(usize, usize)>,
    pub(crate) trip: Option<crate::journey_ui::Trip>,
    /// Meters along the journey the pointer is over in its profile (drawn on the map).
    pub(crate) trip_hover: Option<f64>,
    relief_error: Option<String>,
    drag: Option<Drag>,
    pub status: Option<(String, bool)>,
    pub road_tools: crate::road_ui::RoadTools,
    /// A kind of place the next click on the map adds.
    pub adding: Option<&'static str>,
}

impl Default for WorldState {
    fn default() -> Self {
        Self {
            loaded: false,
            src: None,
            error: None,
            regions: Vec::new(),
            places: Vec::new(),
            roads: Vec::new(),
            rivers: Vec::new(),
            wiki: BTreeMap::new(),
            mode: Mode::Regions,
            selected: None,
            show_roads: true,
            show_rivers: true,
            show_places: true,
            center: None,
            zoom: 1.0,
            painting: None,
            grid: None,
            overlay: None,
            relief: None,
            relief_job: None,
            relief_ready: None,
            baked: None,
            journey: None,
            trip: None,
            trip_hover: None,
            relief_error: None,
            drag: None,
            status: None,
            road_tools: Default::default(),
            adding: None,
        }
    }
}

/// The engine's asset root (`EngineConfig.asset_root`): the continent lives there, the wiki
/// and the painting beside it.
pub fn asset_root(world: &engine::prelude::World) -> PathBuf {
    PathBuf::from(
        world
            .get_resource::<engine::prelude::EngineConfig>()
            .map_or_else(|| "assets".to_string(), |c| c.asset_root.clone()),
    )
}

fn repo_of(asset_root: &Path) -> PathBuf {
    asset_root
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

pub(crate) fn key_of(v: &impl Serialize) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(v).unwrap_or_default().hash(&mut h);
    h.finish()
}

/// The top-level fields that differ between two specs.
fn changed(old: &impl Serialize, new: &impl Serialize) -> Vec<String> {
    let (Ok(a), Ok(b)) = (serde_json::to_value(old), serde_json::to_value(new)) else {
        return Vec::new();
    };
    match (a.as_object(), b.as_object()) {
        (Some(a), Some(b)) => b
            .iter()
            .filter(|(k, v)| a.get(*k) != Some(*v))
            .map(|(k, _)| k.clone())
            .collect(),
        _ => Vec::new(),
    }
}

impl WorldState {
    /// Read the continent, its wiki entries and the painting (once; Revert reads again).
    pub fn load(&mut self, asset_root: &Path) {
        self.loaded = true;
        match Source::load(&continent::dir(asset_root)) {
            Ok(src) => {
                self.take_file(&src.spec);
                self.wiki =
                    continent::wiki_regions(&repo_of(asset_root).join("wiki/src"), &src.spec);
                self.src = Some(src);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn take_file(&mut self, spec: &ContinentSpec) {
        self.regions = spec.regions.clone();
        self.places = spec.places.clone();
        self.roads = spec.roads.clone();
        self.rivers = spec.rivers.clone();
    }

    /// Regions, places, roads and rivers that differ from the file.
    pub fn unsaved(&self) -> usize {
        let Some(src) = &self.src else {
            return 0;
        };
        fn count<T: Serialize>(now: &[T], file: &[T]) -> usize {
            now.iter()
                .zip(file)
                .filter(|(a, b)| !changed(*b, *a).is_empty())
                .count()
        }
        count(&self.regions, &src.spec.regions)
            + count(&self.places, &src.spec.places)
            + count(&self.roads, &src.spec.roads)
            + count(&self.rivers, &src.spec.rivers)
    }

    /// The spec with the edits in.
    pub fn edited(&self) -> Option<ContinentSpec> {
        let mut spec = self.src.as_ref()?.spec.clone();
        spec.regions = self.regions.clone();
        spec.places = self.places.clone();
        spec.roads = self.roads.clone();
        spec.rivers = self.rivers.clone();
        Some(spec)
    }

    fn edit_key(&self) -> u64 {
        key_of(&(&self.regions, &self.places, &self.roads, &self.rivers))
    }

    /// Move a place, taking the road and river points on it along; how many moved.
    pub fn move_place(&mut self, i: usize, to: [f64; 2]) -> usize {
        let mut spec = ContinentSpec {
            places: std::mem::take(&mut self.places),
            roads: std::mem::take(&mut self.roads),
            rivers: std::mem::take(&mut self.rivers),
            ..Default::default()
        };
        let n = continent::move_place(&mut spec, i, to);
        self.places = spec.places;
        self.roads = spec.roads;
        self.rivers = spec.rivers;
        n
    }

    pub fn region_index(&self, id: &str) -> Option<usize> {
        self.regions.iter().position(|r| r.id == id)
    }

    /// Wait for the relief bake (shot scripts).
    pub fn wait_for_relief(&mut self) {
        if let Some((k, j)) = self.relief_job.take() {
            let r = j.join().unwrap_or_else(|_| Err("the bake panicked".into()));
            self.relief_ready = Some((k, r));
        }
    }

    /// Centre the map on a map pixel at a scale (shot scripts).
    pub fn look_at(&mut self, px: [f32; 2], zoom: f32) {
        self.center = Some(px);
        self.zoom = zoom;
    }

    /// Write the changed values into continent.json and read it back.
    pub fn save(&mut self) -> Result<usize, String> {
        let src = self.src.as_ref().ok_or("no continent loaded")?;
        let n = self.unsaved();
        if n == 0 {
            return Ok(0);
        }
        let now = self.edited().ok_or("no continent loaded")?;
        let text = continent::save_text(&src.text, &src.spec, &now)?;
        let back: ContinentSpec = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let path = src.path.clone();
        std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        // Numbers are written to 2 decimals: take the file's values.
        self.take_file(&back);
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        self.src = Some(Source::load(&dir)?);
        Ok(n)
    }

    pub fn revert(&mut self) {
        if let Some(spec) = self.src.as_ref().map(|s| s.spec.clone()) {
            self.take_file(&spec);
        }
    }
}

// --------------------------------------------------------------------------- colours

fn region_color(i: usize) -> Color32 {
    let h = (i as f32 * 0.618_034).fract();
    egui::ecolor::Hsva::new(h, 0.55, 0.9, 1.0).into()
}

/// Green (level 1) through yellow and red to violet (80).
pub(crate) fn level_color(levels: Option<(u32, u32)>) -> Color32 {
    let Some((a, b)) = levels else {
        return Color32::from_rgb(0x60, 0x62, 0x68);
    };
    let t = (((a + b) as f32 * 0.5 - 1.0) / 79.0).clamp(0.0, 1.0);
    let stops = [
        (0.0, [0x4c, 0xc2, 0x6a]),
        (0.3, [0xe8, 0xd4, 0x48]),
        (0.6, [0xe8, 0x6a, 0x40]),
        (1.0, [0x9a, 0x4c, 0xd8]),
    ];
    lerp_stops(&stops, t)
}

fn lerp_stops(stops: &[(f32, [u8; 3])], t: f32) -> Color32 {
    let mut out = stops[stops.len() - 1].1;
    for w in stops.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            out = [0, 1, 2].map(|k| {
                (f32::from(c0[k]) + (f32::from(c1[k]) - f32::from(c0[k])) * f).round() as u8
            });
            break;
        }
    }
    Color32::from_rgb(out[0], out[1], out[2])
}

pub(crate) fn place_color(kind: &str) -> Color32 {
    match kind {
        "city" => Color32::from_rgb(0xf5, 0xe6, 0xc0),
        "dungeon" => Color32::from_rgb(0xe0, 0x56, 0x4c),
        "waystation" => Color32::from_rgb(0x8c, 0xd0, 0xf0),
        "gate" => Color32::from_rgb(0xf5, 0xc5, 0x4a),
        _ => Color32::from_rgb(0xc8, 0xc8, 0xd0),
    }
}

// --------------------------------------------------------------------------- grids

fn region_grid(src: &Source, regions: &[RegionSpec], key: u64) -> Grid {
    let [w, h] = GRID;
    let cells = continent::region_grid(src, regions, w, h);
    let mut count = vec![0usize; regions.len()];
    let mut sum = vec![[0f64; 2]; regions.len()];
    let (sx, sy) = (
        f64::from(src.spec.size_px[0]) / w as f64,
        f64::from(src.spec.size_px[1]) / h as f64,
    );
    for y in 0..h {
        for x in 0..w {
            let c = cells[y * w + x] as usize;
            if c < regions.len() {
                count[c] += 1;
                sum[c][0] += (x as f64 + 0.5) * sx;
                sum[c][1] += (y as f64 + 0.5) * sy;
            }
        }
    }
    let middle = count
        .iter()
        .zip(&sum)
        .map(|(&n, s)| (n > 0).then(|| [(s[0] / n as f64) as f32, (s[1] / n as f64) as f32]))
        .collect();
    Grid {
        key,
        cells,
        count,
        middle,
    }
}

/// The overlay image: each region's land tinted, its borders drawn darker.
fn overlay_image(grid: &Grid, colors: &[Color32], selected: Option<usize>) -> ColorImage {
    let [w, h] = GRID;
    let mut px = vec![Color32::TRANSPARENT; w * h];
    for y in 0..h {
        for x in 0..w {
            let c = grid.cells[y * w + x];
            if c == 255 {
                continue;
            }
            let border = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    nx >= 0
                        && ny >= 0
                        && (nx as usize) < w
                        && (ny as usize) < h
                        && grid.cells[ny as usize * w + nx as usize] != c
                        && grid.cells[ny as usize * w + nx as usize] != 255
                });
            let base = colors.get(c as usize).copied().unwrap_or(Color32::GRAY);
            let sel = selected == Some(c as usize);
            px[y * w + x] = if border {
                Color32::from_rgba_unmultiplied(0x10, 0x10, 0x12, 200)
            } else {
                let a = if sel {
                    170
                } else if selected.is_some() {
                    70
                } else {
                    120
                };
                Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a)
            };
        }
    }
    ColorImage {
        size: [w, h],
        source_size: vec2(w as f32, h as f32),
        pixels: px,
    }
}

/// Bake the continent as the game does and shade its ground: height tints, forest and
/// dryness, hill shade from the north-west, water.
type Baked = Result<(ColorImage, Arc<Continent>), String>;

fn bake_relief(spec: ContinentSpec, water: image::GrayImage, dry: image::GrayImage) -> Baked {
    let c = Continent::bake(spec, &water, &dry)?;
    let [w, h] = RELIEF;
    let (sx, sy) = (
        f64::from(c.spec.size_px[0]) / w as f64,
        f64::from(c.spec.size_px[1]) / h as f64,
    );
    let cell_m = sx * c.spec.m_per_px;
    // (height, water 0/1/2, forest, arid, river)
    let mut s = vec![(0f64, 0u8, 0f32, 0f32, 0f32); w * h];
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(16);
    let rows = h.div_ceil(threads);
    std::thread::scope(|scope| {
        for (t, chunk) in s.chunks_mut(rows * w).enumerate() {
            let c = &c;
            scope.spawn(move || {
                for (i, out) in chunk.iter_mut().enumerate() {
                    let (x, y) = (i % w, t * rows + i / w);
                    let px = DVec2::new((x as f64 + 0.5) * sx, (y as f64 + 0.5) * sy);
                    let p = c.to_world(px);
                    let f = c.fields(p.x, p.y);
                    let water = match f.water {
                        engine_continent::Water::Land => 0,
                        engine_continent::Water::Sea => 1,
                        engine_continent::Water::Lake => 2,
                    };
                    let height = if water == 0 {
                        c.ground(p.x, p.y)
                    } else {
                        f.height_m
                    };
                    *out = (height, water, f.forest, f.arid, f.river);
                }
            });
        }
    });
    let stops = [
        (0.0, [0x5a, 0x7c, 0x46]),
        (0.06, [0x74, 0x8e, 0x52]),
        (0.18, [0x98, 0x98, 0x60]),
        (0.38, [0x9a, 0x80, 0x60]),
        (0.66, [0x84, 0x76, 0x6c]),
        (1.0, [0xee, 0xee, 0xf2]),
    ];
    let light = glam::Vec3::new(-1.0, -1.0, 1.3).normalize();
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (hgt, water, forest, arid, river) = s[y * w + x];
            if water == 1 {
                pixels.push(Color32::from_rgb(0x26, 0x44, 0x62));
                continue;
            }
            if water == 2 || river > 0.4 {
                pixels.push(Color32::from_rgb(0x3c, 0x6a, 0x8c));
                continue;
            }
            let at = |xx: usize, yy: usize| {
                let v = s[yy.min(h - 1) * w + xx.min(w - 1)];
                if v.1 == 0 { v.0 } else { 0.0 }
            };
            let dx = (at(x + 1, y) - at(x.saturating_sub(1), y)) / (2.0 * cell_m);
            let dy = (at(x, y + 1) - at(x, y.saturating_sub(1))) / (2.0 * cell_m);
            let n = glam::Vec3::new(-(dx * 4.0) as f32, -(dy * 4.0) as f32, 1.0).normalize();
            let shade = (0.45 + 0.75 * n.dot(light)).clamp(0.35, 1.3);
            let base = lerp_stops(&stops, (hgt / 2600.0).clamp(0.0, 1.0) as f32);
            let mut c3 = [base.r(), base.g(), base.b()].map(f32::from);
            let snow = (hgt / 2600.0).clamp(0.0, 1.0) as f32;
            let fo = forest * 0.55 * (1.0 - snow);
            let ar = arid * 0.55 * (1.0 - snow);
            for (k, v) in c3.iter_mut().enumerate() {
                *v += ([0x3a, 0x5c, 0x34][k] as f32 - *v) * fo;
                *v += ([0xc8, 0xb0, 0x7c][k] as f32 - *v) * ar;
                *v = (*v * shade).clamp(0.0, 255.0);
            }
            pixels.push(Color32::from_rgb(c3[0] as u8, c3[1] as u8, c3[2] as u8));
        }
    }
    let img = ColorImage {
        size: [w, h],
        source_size: vec2(w as f32, h as f32),
        pixels,
    };
    Ok((img, Arc::new(c)))
}

// --------------------------------------------------------------------------- the view

#[derive(Clone, Copy)]
struct View {
    rect: Rect,
    center: [f32; 2],
    zoom: f32,
}

impl View {
    fn to_screen(self, p: [f64; 2]) -> Pos2 {
        pos2(
            self.rect.center().x + (p[0] as f32 - self.center[0]) * self.zoom,
            self.rect.center().y + (p[1] as f32 - self.center[1]) * self.zoom,
        )
    }

    fn to_map(self, p: Pos2) -> [f64; 2] {
        [
            f64::from(self.center[0] + (p.x - self.rect.center().x) / self.zoom),
            f64::from(self.center[1] + (p.y - self.rect.center().y) / self.zoom),
        ]
    }
}

pub(crate) fn shadow_text(
    painter: &egui::Painter,
    at: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    c: Color32,
) {
    let font = FontId::proportional(size);
    for d in [
        vec2(1.0, 1.0),
        vec2(-1.0, 1.0),
        vec2(1.0, -1.0),
        vec2(-1.0, -1.0),
    ] {
        painter.text(
            at + d,
            align,
            text,
            font.clone(),
            Color32::from_black_alpha(200),
        );
    }
    painter.text(at, align, text, font, c);
}

pub(crate) fn levels_text(w: Option<&WikiRegion>) -> String {
    match w.and_then(|w| w.levels) {
        Some((a, b)) => format!("levels {a}–{b}"),
        None => "no levels".into(),
    }
}

fn km(spec: &ContinentSpec, px: [f64; 2]) -> String {
    let dx = (px[0] - spec.home_px[0]) * spec.m_per_px / 1000.0;
    let dy = (px[1] - spec.home_px[1]) * spec.m_per_px / 1000.0;
    let ew = if dx >= 0.0 { "E" } else { "W" };
    let ns = if dy >= 0.0 { "S" } else { "N" };
    format!("{:.1} km {ew}, {:.1} km {ns} of home", dx.abs(), dy.abs())
}

/// The regions a road passes through, in order (water skipped).
pub fn regions_along(src: &Source, regions: &[RegionSpec], points: &[[f64; 2]]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let n = (len / 2.0).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if src.water_at(p) != 0 {
                continue;
            }
            if let Some(i) = continent::region_at(regions, p)
                && out.last() != Some(&i)
            {
                out.push(i);
            }
        }
    }
    out
}

/// Something worth a look, and what to select for it.
pub struct Check {
    pub text: String,
    pub sel: Option<Sel>,
}

/// A road's line: its surface's tint (lightened to read on the map), else packed dirt.
fn road_color(r: &LineSpec) -> Color32 {
    match &r.surface {
        Some(s) if s.amount > 0.0 => {
            let c = Color32::from(egui::Rgba::from_rgb(s.tint[0], s.tint[1], s.tint[2]));
            c.lerp_to_gamma(Color32::WHITE, 0.35)
        }
        _ => Color32::from_rgb(0xd8, 0xc0, 0x98),
    }
}

/// A city on the water with no ground pad: it floats (Vantress on its rafts).
fn floats(p: &PlaceSpec) -> bool {
    p.kind == "city" && p.pad_m == 0.0
}

pub fn checks(st: &WorldState) -> Vec<Check> {
    let Some(src) = &st.src else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(spec) = st.edited() {
        for (ri, end, pi, m) in crate::journey::missed_towns(&spec) {
            out.push(Check {
                text: format!(
                    "{} {} {:.0} m short of {}, not on it: the road misses the town",
                    spec.roads[ri].name,
                    if end == 0 { "starts" } else { "ends" },
                    m,
                    spec.places[pi].name
                ),
                sel: Some(Sel::Place(pi)),
            });
        }
    }
    for (i, p) in st.places.iter().enumerate() {
        // A city with no pad on the water floats (Vantress, on its rafts).
        if p.kind == "region" || floats(p) {
            continue;
        }
        match src.water_at(p.at) {
            0 => {}
            w => out.push(Check {
                text: format!(
                    "{} stands in {}",
                    p.name,
                    if w == 1 { "the sea" } else { "a lake" }
                ),
                sel: Some(Sel::Place(i)),
            }),
        }
    }
    for (i, r) in st.regions.iter().enumerate() {
        if let Some(g) = &st.grid
            && g.count.get(i) == Some(&0)
        {
            out.push(Check {
                text: format!(
                    "{} has no land: other regions' seeds are nearer everywhere",
                    r.name
                ),
                sel: Some(Sel::Region(i)),
            });
        }
        let w = st.wiki.get(&r.id);
        if w.is_none_or(|w| w.levels.is_none()) {
            out.push(Check {
                text: format!(
                    "{}: its wiki page ({}) gives no \"Levels: a to b\" line",
                    r.name,
                    w.map_or("?", |w| w.page.as_str())
                ),
                sel: Some(Sel::Region(i)),
            });
        }
        if Biome::from_key(&r.biome).is_none() {
            out.push(Check {
                text: format!(
                    "{}: biome \"{}\" isn't one the game knows (it reads temperate)",
                    r.name, r.biome
                ),
                sel: Some(Sel::Region(i)),
            });
        }
    }
    out
}

// --------------------------------------------------------------------------- the panel

pub fn panel(ui: &mut egui::Ui, world: &engine::prelude::World, tab: &mut RecordsTab) {
    let root = asset_root(world);
    let st = &mut tab.world_map;
    if !st.loaded {
        st.load(&root);
    }
    let ctx = ui.ctx().clone();
    let unsaved = st.unsaved();

    ui.horizontal(|ui| {
        ui.label(RichText::new("🗺  World map").size(17.0).strong());
        ui.add_space(12.0);
        for (m, name, hint) in [
            (
                Mode::Painting,
                "Painting",
                "The painted map the continent was traced from",
            ),
            (
                Mode::Regions,
                "Regions",
                "Each region's land: the land nearest its seeds",
            ),
            (
                Mode::Levels,
                "Levels",
                "Regions by the levels their wiki pages give",
            ),
            (
                Mode::Relief,
                "Relief",
                "The ground as the game bakes it, with your edits in (a second or two)",
            ),
        ] {
            if ui
                .selectable_label(st.mode == m, name)
                .on_hover_text(hint)
                .clicked()
            {
                st.mode = m;
            }
        }
        ui.add_space(12.0);
        ui.checkbox(&mut st.show_roads, "Roads");
        ui.checkbox(&mut st.show_rivers, "Rivers");
        ui.checkbox(&mut st.show_places, "Places");
        ui.add_space(12.0);
        if unsaved > 0 {
            ui.label(RichText::new(format!("⏺ {unsaved} unsaved")).color(DRAFT));
            if ui
                .button("💾 Save")
                .on_hover_text("Write the changed values into continent.json; nothing else moves")
                .clicked()
            {
                st.status = Some(match st.save() {
                    Ok(n) => (
                        format!(
                            "Saved {n} changed lines. Run cargo test -p engine_continent: it \
                             checks that roads reach their places and towns sit on their ground."
                        ),
                        false,
                    ),
                    Err(e) => (e, true),
                });
            }
            if ui.button("Revert").clicked() {
                st.revert();
            }
        }
        if let Some((s, bad)) = &st.status {
            ui.label(RichText::new(s).color(if *bad { CONFLICT } else { theme::TEXT_DIM }));
        }
    });
    if let Some(e) = &st.error {
        ui.label(RichText::new(format!("⚠ Couldn't read the continent: {e}")).color(CONFLICT));
        return;
    }
    let Some(src) = st.src.clone() else {
        return;
    };

    // Caches: the painting, the region grid, the overlay and the relief.
    if st.painting.is_none() {
        let path = repo_of(&root).join(&src.spec.image);
        if let Ok(img) = image::open(&path) {
            let rgb = img.into_rgb8();
            let size = [rgb.width() as usize, rgb.height() as usize];
            st.painting = Some(ctx.load_texture(
                "world painting",
                ColorImage::from_rgb(size, rgb.as_raw()),
                egui::TextureOptions::LINEAR,
            ));
        }
    }
    let key = st.edit_key();
    let regions_key = key_of(&st.regions);
    if st.grid.as_ref().is_none_or(|g| g.key != regions_key) {
        st.grid = Some(region_grid(&src, &st.regions, regions_key));
    }
    let sel_region = match st.selected {
        Some(Sel::Region(i)) => Some(i),
        _ => None,
    };
    let overlay_key = key_of(&(regions_key, st.mode == Mode::Levels, sel_region));
    if matches!(st.mode, Mode::Regions | Mode::Levels)
        && st.overlay.as_ref().is_none_or(|o| o.0 != overlay_key)
        && let Some(grid) = &st.grid
    {
        let colors: Vec<Color32> = st
            .regions
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if st.mode == Mode::Levels {
                    level_color(st.wiki.get(&r.id).and_then(|w| w.levels))
                } else {
                    region_color(i)
                }
            })
            .collect();
        let img = overlay_image(grid, &colors, sel_region);
        st.overlay = Some((
            overlay_key,
            ctx.load_texture("world regions", img, egui::TextureOptions::NEAREST),
        ));
    }
    if st.relief_job.as_ref().is_some_and(|j| j.1.is_finished())
        && let Some((k, j)) = st.relief_job.take()
    {
        st.relief_ready = Some((
            k,
            j.join().unwrap_or_else(|_| Err("the bake panicked".into())),
        ));
    }
    if let Some((k, r)) = st.relief_ready.take() {
        match r {
            Ok((img, c)) => {
                st.relief = Some((
                    k,
                    ctx.load_texture("world relief", img, egui::TextureOptions::LINEAR),
                ));
                st.baked = Some((k, c));
                st.relief_error = None;
            }
            Err(e) => st.relief_error = Some(e),
        }
    }
    if (st.mode == Mode::Relief
        || st.journey.is_some()
        || matches!(st.selected, Some(Sel::Road(_))))
        && st.drag.is_none()
        && st.relief_job.is_none()
        && st.relief.as_ref().is_none_or(|r| r.0 != key)
        && let (Some(spec), Some((water, dry))) = (st.edited(), src.masks())
    {
        st.relief_job = Some((
            key,
            std::thread::spawn(move || bake_relief(spec, water, dry)),
        ));
    }
    if st.relief_job.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    crate::journey_ui::update(&src, st, key);

    let avail = ui.available_rect_before_wrap();
    let side_w = 520.0f32.min(avail.width() * 0.4);
    let map_rect = Rect::from_min_max(avail.min, pos2(avail.max.x - side_w - 8.0, avail.max.y));
    let side_rect = Rect::from_min_max(pos2(map_rect.max.x + 8.0, avail.min.y), avail.max);
    ui.allocate_rect(avail, Sense::hover());
    map_view(ui, map_rect, &src, st);
    let mut side = ui.new_child(egui::UiBuilder::new().max_rect(side_rect));
    egui::ScrollArea::vertical()
        .id_salt("world map side")
        .auto_shrink([false, false])
        .show(&mut side, |ui| side_panel(ui, &src, st));
}

fn map_view(ui: &mut egui::Ui, rect: Rect, src: &Source, st: &mut WorldState) {
    let [mw, mh] = src.spec.size_px.map(|v| v as f32);
    if st.center.is_none() {
        st.center = Some([mw * 0.5, mh * 0.5]);
        st.zoom = (rect.width() / mw).min(rect.height() / mh);
    }
    let resp = ui.interact(rect, ui.id().with("world map"), Sense::click_and_drag());
    let mut view = View {
        rect,
        center: st.center.unwrap_or([0.0, 0.0]),
        zoom: st.zoom,
    };
    if let Some(hp) = resp.hover_pos() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let before = view.to_map(hp);
            view.zoom = (view.zoom * (scroll * 0.0025).exp()).clamp(0.2, 40.0);
            let after = view.to_map(hp);
            view.center[0] += (before[0] - after[0]) as f32;
            view.center[1] += (before[1] - after[1]) as f32;
        }
    }

    // What's under a point: a seed of the selected region, else a place.
    let sel_region = match st.selected {
        Some(Sel::Region(i)) => Some(i),
        _ => None,
    };
    let sel_road = crate::road_ui::selected(st);
    let hit = move |st: &WorldState, p: Pos2| -> Option<Drag> {
        if let Some(r) = sel_region
            && let Some(reg) = st.regions.get(r)
        {
            for (k, s) in reg.seeds.iter().enumerate() {
                if view.to_screen(*s).distance(p) < 9.0 {
                    return Some(Drag::Seed(r, k));
                }
            }
        }
        if let Some(r) = sel_road
            && let Some(road) = st.roads.get(r)
        {
            for (k, q) in road.points.iter().enumerate() {
                if view.to_screen(*q).distance(p) < 7.0 {
                    return Some(Drag::RoadPoint(r, k));
                }
            }
        }
        if st.show_places {
            for (i, pl) in st.places.iter().enumerate() {
                if pl.kind != "region" && view.to_screen(pl.at).distance(p) < 8.0 {
                    return Some(Drag::Place(i));
                }
            }
        }
        if st.show_roads
            && let Some((r, _)) = crate::road_ui::road_at(st, |q| view.to_screen(q), p, 5.0)
        {
            return Some(Drag::Road(r));
        }
        None
    };
    let round = |p: [f64; 2]| p.map(|v| (v * 10.0).round() / 10.0);
    if resp.drag_started()
        && let Some(p) = resp.interact_pointer_pos()
    {
        st.drag = Some(match hit(st, p) {
            Some(Drag::Road(_)) | None => Drag::Pan,
            Some(d) => d,
        });
        if let Some(Drag::Place(i)) = st.drag {
            st.selected = Some(Sel::Place(i));
        }
    }
    if resp.dragged()
        && let Some(p) = resp.interact_pointer_pos()
    {
        match st.drag {
            Some(Drag::RoadPoint(r, k)) => {
                if let Some(q) = st.roads.get_mut(r).and_then(|r| r.points.get_mut(k)) {
                    *q = view.to_map(p).map(|v| (v * 100.0).round() / 100.0);
                }
            }
            Some(Drag::Pan | Drag::Road(_)) | None => {
                let d = resp.drag_delta();
                view.center[0] -= d.x / view.zoom;
                view.center[1] -= d.y / view.zoom;
            }
            Some(Drag::Seed(r, k)) => {
                if let Some(s) = st.regions.get_mut(r).and_then(|r| r.seeds.get_mut(k)) {
                    *s = round(view.to_map(p));
                }
            }
            Some(Drag::Place(i)) => {
                if i < st.places.len() {
                    st.move_place(i, round(view.to_map(p)));
                }
            }
        }
    }
    if resp.drag_stopped() {
        st.drag = None;
    }
    if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let ctrl = ui.input(|i| i.modifiers.command);
        if let Some(kind) = st.adding.take() {
            crate::build_ui::add_place(st, kind, view.to_map(p));
        } else if ctrl && let Some(r) = sel_region {
            st.regions[r].seeds.push(round(view.to_map(p)));
        } else if ctrl
            && let Some(r) = sel_road
            && let Some((hr, k)) = crate::road_ui::road_at(st, |q| view.to_screen(q), p, 12.0)
            && hr == r
        {
            let at = view.to_map(p).map(|v| (v * 100.0).round() / 100.0);
            st.roads[r].points.insert(k + 1, at);
        } else {
            st.selected = match hit(st, p) {
                Some(Drag::Place(i)) => Some(Sel::Place(i)),
                Some(Drag::Seed(r, _)) => Some(Sel::Region(r)),
                Some(Drag::Road(r) | Drag::RoadPoint(r, _)) => Some(Sel::Road(r)),
                _ => {
                    let m = view.to_map(p);
                    if src.water_at(m) == 0 {
                        continent::region_at(&st.regions, m).map(Sel::Region)
                    } else {
                        None
                    }
                }
            };
        }
    }
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        match hit(st, p) {
            Some(Drag::Seed(r, k)) if st.regions[r].seeds.len() > 1 => {
                st.regions[r].seeds.remove(k);
            }
            Some(Drag::RoadPoint(r, k)) if st.roads[r].points.len() > 2 => {
                st.roads[r].points.remove(k);
            }
            _ => {}
        }
    }
    if st.adding.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.adding = None;
    }
    if st.adding.is_some() && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    st.center = Some(view.center);
    st.zoom = view.zoom;

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(0x1a, 0x24, 0x30));
    let map = Rect::from_min_max(
        view.to_screen([0.0, 0.0]),
        view.to_screen([f64::from(mw), f64::from(mh)]),
    );
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    match st.mode {
        Mode::Relief => match &st.relief {
            Some((_, t)) => {
                painter.image(t.id(), map, uv, Color32::WHITE);
            }
            None => {
                if let Some(t) = &st.painting {
                    painter.image(t.id(), map, uv, Color32::from_gray(90));
                }
            }
        },
        mode => {
            if let Some(t) = &st.painting {
                let tint = if mode == Mode::Painting {
                    Color32::WHITE
                } else {
                    Color32::from_gray(150)
                };
                painter.image(t.id(), map, uv, tint);
            }
            if mode != Mode::Painting
                && let Some((_, t)) = &st.overlay
            {
                painter.image(t.id(), map, uv, Color32::WHITE);
            }
        }
    }

    if st.show_rivers {
        for r in &st.rivers {
            let pts: Vec<Pos2> = r.points.iter().map(|p| view.to_screen(*p)).collect();
            painter.add(Shape::line(
                pts,
                Stroke::new(2.0, Color32::from_rgb(0x6c, 0xb4, 0xf0)),
            ));
        }
    }
    if st.show_roads {
        for r in &st.roads {
            let pts: Vec<Pos2> = r.points.iter().map(|p| view.to_screen(*p)).collect();
            let bell = r.id == "bell_road";
            painter.add(Shape::line(
                pts.clone(),
                Stroke::new(if bell { 5.0 } else { 3.0 }, Color32::from_black_alpha(160)),
            ));
            painter.add(Shape::line(
                pts,
                Stroke::new(
                    if bell { 3.0 } else { 1.6 },
                    if bell {
                        Color32::from_rgb(0xf5, 0xc5, 0x4a)
                    } else {
                        road_color(r)
                    },
                ),
            ));
        }
    }

    // Region names at their land's middle, with levels in Levels mode.
    if st.mode != Mode::Painting
        && let Some(grid) = &st.grid
    {
        for (i, r) in st.regions.iter().enumerate() {
            let Some(m) = grid.middle.get(i).copied().flatten() else {
                continue;
            };
            let at = view.to_screen([f64::from(m[0]), f64::from(m[1])]);
            if !rect.contains(at) {
                continue;
            }
            let w = st.wiki.get(&r.id);
            shadow_text(
                &painter,
                at,
                Align2::CENTER_CENTER,
                &r.name,
                15.0,
                Color32::WHITE,
            );
            let sub = if st.mode == Mode::Levels {
                let danger = w
                    .and_then(|w| w.danger)
                    .map_or(String::new(), |d| format!(" · danger {d}/5"));
                format!("{}{danger}", levels_text(w))
            } else {
                r.biome.clone()
            };
            shadow_text(
                &painter,
                at + vec2(0.0, 15.0),
                Align2::CENTER_CENTER,
                &sub,
                12.5,
                Color32::from_gray(225),
            );
        }
    }

    // Seeds: dots for every region, handles for the selected one.
    if matches!(st.mode, Mode::Regions | Mode::Levels | Mode::Relief) {
        for (i, r) in st.regions.iter().enumerate() {
            let selected = sel_region == Some(i);
            for s in &r.seeds {
                let at = view.to_screen(*s);
                if selected {
                    painter.circle_filled(at, 7.0, region_color(i));
                    painter.circle_stroke(at, 7.0, Stroke::new(2.0, Color32::WHITE));
                } else if st.mode == Mode::Regions {
                    painter.circle_filled(at, 2.5, Color32::from_black_alpha(170));
                }
            }
        }
    }

    crate::road_ui::draw(&painter, |p| view.to_screen(p), st, sel_road);
    st.trip_hover = crate::journey_ui::hover(ui.ctx());
    crate::journey_ui::draw(&painter, |p| view.to_screen(p), st);
    if st.show_places {
        let selected_place = match st.selected {
            Some(Sel::Place(i)) => Some(i),
            _ => None,
        };
        for (i, p) in st.places.iter().enumerate() {
            if p.kind == "region" {
                continue;
            }
            let at = view.to_screen(p.at);
            if !rect.expand(20.0).contains(at) {
                continue;
            }
            let c = place_color(&p.kind);
            let wet = src.water_at(p.at) != 0 && !floats(p);
            let r = if p.kind == "city" { 5.5 } else { 4.0 };
            match p.kind.as_str() {
                "city" => {
                    painter.rect_filled(Rect::from_center_size(at, vec2(r * 2.0, r * 2.0)), 1.5, c);
                    painter.rect_stroke(
                        Rect::from_center_size(at, vec2(r * 2.0, r * 2.0)),
                        1.5,
                        Stroke::new(1.2, Color32::BLACK),
                        egui::StrokeKind::Outside,
                    );
                }
                "dungeon" => {
                    painter.add(Shape::convex_polygon(
                        vec![
                            at + vec2(0.0, -r - 1.0),
                            at + vec2(r + 1.0, r),
                            at + vec2(-r - 1.0, r),
                        ],
                        c,
                        Stroke::new(1.2, Color32::BLACK),
                    ));
                }
                _ => {
                    painter.circle_filled(at, r, c);
                    painter.circle_stroke(at, r, Stroke::new(1.2, Color32::BLACK));
                }
            }
            if wet {
                painter.circle_stroke(at, r + 4.0, Stroke::new(2.0, CONFLICT));
            }
            if selected_place == Some(i) {
                painter.circle_stroke(at, r + 6.0, Stroke::new(2.0, Color32::WHITE));
            }
            if p.kind == "city" || view.zoom > 2.2 || selected_place == Some(i) {
                shadow_text(
                    &painter,
                    at + vec2(r + 4.0, 0.0),
                    Align2::LEFT_CENTER,
                    &p.name,
                    12.5,
                    c,
                );
            }
        }
    }

    // Home.
    let home = view.to_screen(src.spec.home_px);
    painter.circle_stroke(home, 9.0, Stroke::new(2.5, theme::ACCENT));
    painter.circle_filled(home, 3.0, theme::ACCENT);
    shadow_text(
        &painter,
        home + vec2(-13.0, 0.0),
        Align2::RIGHT_CENTER,
        "Home",
        13.0,
        theme::ACCENT,
    );

    // Scale bar.
    let m_per_pt = src.spec.m_per_px / f64::from(view.zoom);
    let want_km = m_per_pt * 160.0 / 1000.0;
    let km_bar = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0]
        .into_iter()
        .find(|k| *k >= want_km * 0.6)
        .unwrap_or(200.0);
    let len = (km_bar * 1000.0 / m_per_pt) as f32;
    let a = pos2(rect.min.x + 16.0, rect.max.y - 20.0);
    painter.rect_filled(
        Rect::from_min_size(a - vec2(6.0, 22.0), vec2(len + 12.0, 30.0)),
        4.0,
        Color32::from_black_alpha(150),
    );
    painter.line_segment([a, a + vec2(len, 0.0)], Stroke::new(3.0, Color32::WHITE));
    painter.text(
        a + vec2(len * 0.5, -5.0),
        Align2::CENTER_BOTTOM,
        format!("{km_bar} km"),
        FontId::proportional(12.0),
        Color32::WHITE,
    );

    // What's under the pointer.
    if let Some(hp) = resp.hover_pos() {
        let m = view.to_map(hp);
        let w = src.water_at(m);
        let text = if w != 0 {
            format!(
                "{} · {}",
                if w == 1 { "Sea" } else { "Lake" },
                km(&src.spec, m)
            )
        } else if let Some(i) = continent::region_at(&st.regions, m) {
            let r = &st.regions[i];
            format!(
                "{} · {} · {}",
                r.name,
                levels_text(st.wiki.get(&r.id)),
                km(&src.spec, m)
            )
        } else {
            km(&src.spec, m)
        };
        let galley = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::WHITE);
        let at = pos2(rect.min.x + 12.0, rect.min.y + 12.0);
        painter.rect_filled(
            Rect::from_min_size(at - vec2(6.0, 4.0), galley.size() + vec2(12.0, 8.0)),
            4.0,
            Color32::from_black_alpha(170),
        );
        painter.galley(at, galley, Color32::WHITE);
    }
    if st.mode == Mode::Relief && (st.relief_job.is_some() || st.relief_error.is_some()) {
        let (text, color) = match &st.relief_error {
            Some(e) => (format!("⚠ Bake failed: {e}"), CONFLICT),
            None => (
                "Baking the continent as the game does…".to_string(),
                Color32::WHITE,
            ),
        };
        shadow_text(
            &painter,
            pos2(rect.max.x - 12.0, rect.min.y + 16.0),
            Align2::RIGHT_CENTER,
            &text,
            14.0,
            color,
        );
    }
}

fn side_panel(ui: &mut egui::Ui, src: &Source, st: &mut WorldState) {
    match st.selected {
        Some(Sel::Region(i)) if i < st.regions.len() => region_panel(ui, src, st, i),
        Some(Sel::Place(i)) if i < st.places.len() => {
            place_panel(ui, src, st, i);
            if i < st.places.len() {
                crate::build_ui::place_tools(ui, src, st, i);
            }
        }
        Some(Sel::Road(i)) if i < st.roads.len() => crate::road_ui::panel(ui, src, st, i),
        _ => overview(ui, src, st),
    }
}

fn back(ui: &mut egui::Ui, st: &mut WorldState) {
    if ui.link("‹ All regions").clicked() {
        st.selected = None;
    }
}

/// A number field with its file value: marked when changed, with a reset.
#[allow(clippy::too_many_arguments)]
fn number(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    v: &mut f64,
    saved: f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
    step: f64,
) {
    let dirty = (*v - saved).abs() > 1e-9;
    ui.label(if dirty {
        RichText::new(label).color(DRAFT)
    } else {
        RichText::new(label)
    })
    .on_hover_text(hint);
    let r = ui.add(egui::Slider::new(v, range).suffix(suffix));
    if r.changed() {
        *v = (*v / step).round() * step;
    }
    if dirty {
        if ui
            .small_button("reset")
            .on_hover_text(format!("Back to the file's {}", continent::num(saved)))
            .clicked()
        {
            *v = saved;
        }
    } else {
        ui.label("");
    }
    ui.end_row();
}

fn region_panel(ui: &mut egui::Ui, src: &Source, st: &mut WorldState, i: usize) {
    back(ui, st);
    let saved = src
        .spec
        .regions
        .iter()
        .find(|r| r.id == st.regions[i].id)
        .cloned()
        .unwrap_or_default();
    let wiki = st.wiki.get(&st.regions[i].id).cloned();
    let area_km2 = st
        .grid
        .as_ref()
        .and_then(|g| g.count.get(i).copied())
        .unwrap_or(0) as f64
        * (f64::from(src.spec.size_px[0]) / GRID[0] as f64 * src.spec.m_per_px / 1000.0)
        * (f64::from(src.spec.size_px[1]) / GRID[1] as f64 * src.spec.m_per_px / 1000.0);
    let r = &mut st.regions[i];
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        ui.painter()
            .circle_filled(dot.center(), 6.0, region_color(i));
        ui.label(RichText::new(&r.name).size(18.0).strong());
    });
    ui.label(theme::dim(format!(
        "{} · about {:.0} km² of land",
        r.id, area_km2
    )));
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(theme::WIDGET)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let w = wiki.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 5.0, level_color(w.levels));
                ui.label(RichText::new(levels_text(Some(&w))).strong());
                if let Some(d) = w.danger {
                    ui.label(format!("· danger {d}/5"));
                }
            });
            ui.label(theme::dim(format!(
                "From the wiki: {}. Levels and danger are the wiki's; change them there.",
                if w.page.is_empty() {
                    "no page"
                } else {
                    w.page.as_str()
                }
            )));
        });
    ui.add_space(8.0);
    ui.label(RichText::new("Ground").strong());
    egui::Grid::new(("region ground", i))
        .num_columns(3)
        .spacing(vec2(8.0, 6.0))
        .show(ui, |ui| {
            number(
                ui,
                "Height",
                "The region's ground height above the sea before relief",
                &mut r.base_m,
                saved.base_m,
                0.0..=3000.0,
                " m",
                1.0,
            );
            number(
                ui,
                "Relief",
                "How far its hills rise and fall about that height",
                &mut r.relief_m,
                saved.relief_m,
                0.0..=2500.0,
                " m",
                1.0,
            );
            number(
                ui,
                "Roughness",
                "Small bumps, the ground's texture at a few hundred metres",
                &mut r.rough_m,
                saved.rough_m,
                0.0..=400.0,
                " m",
                1.0,
            );
            number(
                ui,
                "Mountains",
                "0 rolling land .. 1 ridged mountains",
                &mut r.mountain,
                saved.mountain,
                0.0..=1.0,
                "",
                0.01,
            );
            number(
                ui,
                "Dryness",
                "0 green .. 1 desert",
                &mut r.arid,
                saved.arid,
                0.0..=1.0,
                "",
                0.01,
            );
            number(
                ui,
                "Forest",
                "How much of it is woods",
                &mut r.forest,
                saved.forest,
                0.0..=1.0,
                "",
                0.01,
            );
            number(
                ui,
                "Wetness",
                "Marsh and mire: flattens the ground and wets it",
                &mut r.wet,
                saved.wet,
                0.0..=1.0,
                "",
                0.01,
            );
            number(
                ui,
                "Snow days",
                "Days a year under snow (0: none)",
                &mut r.season_days,
                saved.season_days,
                0.0..=365.0,
                " d",
                1.0,
            );
            let dirty = r.biome != saved.biome;
            ui.label(if dirty {
                RichText::new("Biome").color(DRAFT)
            } else {
                RichText::new("Biome")
            })
            .on_hover_text("The plants and ground the foliage module grows here");
            egui::ComboBox::from_id_salt(("region biome", i))
                .selected_text(crate::inspector::pretty(&r.biome))
                .show_ui(ui, |ui| {
                    for b in Biome::ALL {
                        ui.selectable_value(
                            &mut r.biome,
                            b.key().to_string(),
                            crate::inspector::pretty(b.key()),
                        );
                    }
                });
            if dirty {
                if ui.small_button("reset").clicked() {
                    r.biome = saved.biome.clone();
                }
            } else {
                ui.label("");
            }
            ui.end_row();
        });
    ui.add_space(8.0);
    ui.label(RichText::new(format!("Seeds ({})", r.seeds.len())).strong());
    ui.label(theme::dim(
        "The region is the land nearer its seeds than any other region's. Drag a seed on the \
         map, Ctrl+click the map to add one, right-click a seed to remove it.",
    ));
    let mut remove = None;
    for (k, s) in r.seeds.iter().enumerate() {
        ui.horizontal(|ui| {
            let moved = saved.seeds.get(k) != Some(s);
            let t = format!(
                "{:>3}  [{}, {}]",
                k + 1,
                continent::num(s[0]),
                continent::num(s[1])
            );
            ui.label(if moved {
                RichText::new(t).color(DRAFT).monospace()
            } else {
                RichText::new(t).monospace()
            });
            if src.water_at(*s) != 0 {
                ui.label(theme::dim("in water"));
            }
            if r.seeds.len() > 1 && ui.small_button("remove").clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        r.seeds.remove(k);
    }
    if r.seeds != saved.seeds && ui.button("Put the seeds back").clicked() {
        r.seeds = saved.seeds.clone();
    }
    // Places in this region.
    let here: Vec<(usize, String, String)> = st
        .places
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.kind != "region"
                && src.water_at(p.at) == 0
                && continent::region_at(&st.regions, p.at) == Some(i)
        })
        .map(|(k, p)| (k, p.name.clone(), p.kind.clone()))
        .collect();
    if !here.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new(format!("Places here ({})", here.len())).strong());
        for (k, name, kind) in here {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 4.0, place_color(&kind));
                if ui.link(name).clicked() {
                    st.selected = Some(Sel::Place(k));
                }
                ui.label(theme::dim(kind));
            });
        }
    }
}

fn place_panel(ui: &mut egui::Ui, src: &Source, st: &mut WorldState, i: usize) {
    back(ui, st);
    let saved = src
        .spec
        .places
        .iter()
        .find(|p| p.id == st.places[i].id)
        .cloned()
        .unwrap_or_default();
    let region = continent::region_at(&st.regions, st.places[i].at);
    let old_at = st.places[i].at;
    let p = &mut st.places[i];
    ui.label(RichText::new(&p.name).size(18.0).strong());
    ui.label(theme::dim(format!("{} · {}", p.id, p.kind)));
    ui.add_space(6.0);
    egui::Grid::new(("place fields", i))
        .num_columns(2)
        .spacing(vec2(8.0, 6.0))
        .show(ui, |ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut p.name);
            ui.end_row();
            ui.label(if p.at != saved.at {
                RichText::new("At").color(DRAFT)
            } else {
                RichText::new("At")
            });
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut p.at[0]).speed(0.1).prefix("x "));
                ui.add(egui::DragValue::new(&mut p.at[1]).speed(0.1).prefix("y "));
                if p.at != saved.at && ui.small_button("reset").clicked() {
                    p.at = saved.at;
                }
            });
            ui.end_row();
            ui.label("Flat ground")
                .on_hover_text("The radius the ground is levelled for it, m");
            ui.add(
                egui::DragValue::new(&mut p.pad_m)
                    .speed(5.0)
                    .range(0.0..=5000.0)
                    .suffix(" m"),
            );
            ui.end_row();
        });
    // Typed coordinates move the roads' points on the place too.
    let new_at = p.at;
    if new_at != old_at {
        st.places[i].at = old_at;
        st.move_place(i, new_at);
    }
    let p = &st.places[i];
    let on_lines = st
        .roads
        .iter()
        .chain(&st.rivers)
        .filter(|l| l.points.contains(&p.at))
        .map(|l| l.name.clone())
        .collect::<Vec<_>>();
    ui.add_space(6.0);
    ui.label(km(&src.spec, p.at));
    if !on_lines.is_empty() {
        ui.label(theme::dim(format!(
            "On {}: their points here move with it.",
            on_lines.join(", ")
        )));
    }
    match src.water_at(p.at) {
        0 => {}
        _ if floats(p) => {
            ui.label(theme::dim(
                "It floats: a city on the water with no ground pad.",
            ));
        }
        w => {
            ui.label(
                RichText::new(format!(
                    "⚠ It stands in {}: drag it ashore",
                    if w == 1 { "the sea" } else { "a lake" }
                ))
                .color(CONFLICT),
            );
        }
    }
    if !p.page.is_empty() {
        ui.label(theme::dim(format!("Wiki page: {}", p.page)));
    }
    if !p.note.is_empty() {
        ui.label(theme::dim(&p.note));
    }
    if let Some(r) = region {
        let name = st.regions[r].name.clone();
        let lv = levels_text(st.wiki.get(&st.regions[r].id));
        ui.horizontal(|ui| {
            ui.label("In");
            if ui.link(name).clicked() {
                st.selected = Some(Sel::Region(r));
            }
            ui.label(theme::dim(lv));
        });
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let home = st
            .places
            .iter()
            .position(|p| p.kind == "region" && p.at == src.spec.home_px);
        if ui
            .button("Journey from here")
            .on_hover_text("The way over the roads from here, and what it takes")
            .clicked()
        {
            let to = st
                .journey
                .map(|j| j.1)
                .filter(|&t| t != i)
                .or(home)
                .unwrap_or(i);
            st.journey = Some((i, to));
        }
        if ui.button("Journey to here").clicked() {
            let from = st
                .journey
                .map(|j| j.0)
                .filter(|&f| f != i)
                .or(home)
                .unwrap_or(i);
            st.journey = Some((from, i));
        }
    });
}

fn overview(ui: &mut egui::Ui, src: &Source, st: &mut WorldState) {
    ui.label(theme::dim(format!(
        "{} · {} regions, {} places, {} roads, {} rivers. {:.0} × {:.0} km. Saved into {} \
         (only changed values; a place takes the road points on it along); the game bakes it at \
         start. After a save, cargo test -p engine_continent checks that roads reach their \
         places and towns sit on their ground.",
        src.spec.name,
        st.regions.len(),
        st.places.len(),
        st.roads.len(),
        st.rivers.len(),
        f64::from(src.spec.size_px[0]) * src.spec.m_per_px / 1000.0,
        f64::from(src.spec.size_px[1]) * src.spec.m_per_px / 1000.0,
        src.path.display()
    )));
    crate::build_ui::build_bar(ui, st);
    crate::journey_ui::panel(ui, src, st);
    // The Bell Road's climb.
    if let Some(road) = st.roads.iter().find(|r| r.id == "bell_road") {
        let along = regions_along(src, &st.regions, &road.points);
        crate::records_ui::group(
            ui,
            "Along the Bell Road",
            "The regions the opening road runs through, home first, with the levels their wiki \
             pages give.",
            |ui| {
                let mut last: Option<u32> = None;
                for i in along {
                    let r = &st.regions[i];
                    let w = st.wiki.get(&r.id);
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            5.0,
                            level_color(w.and_then(|w| w.levels)),
                        );
                        if ui.link(&r.name).clicked() {
                            st.selected = Some(Sel::Region(i));
                        }
                        ui.label(theme::dim(levels_text(w)));
                        if let Some((a, _)) = w.and_then(|w| w.levels) {
                            if last.is_some_and(|l| a < l) {
                                ui.label(RichText::new("levels drop here").color(theme::WARN));
                            }
                            last = Some(a);
                        }
                    });
                }
            },
        );
    }
    let found = checks(st);
    crate::records_ui::group(
        ui,
        &format!("Checks ({})", found.len()),
        "Places in water, regions with no land, and wiki pages the levels can't be read from.",
        |ui| {
            if found.is_empty() {
                ui.label(theme::dim("Nothing to look at"));
            }
            for c in found {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("⚠").color(theme::WARN));
                    if ui.link(c.text).clicked() {
                        st.selected = c.sel;
                    }
                });
            }
        },
    );
    crate::records_ui::group(
        ui,
        "Regions",
        "Click one to edit its ground and seeds.",
        |ui| {
            egui::Grid::new("world regions table")
                .striped(true)
                .spacing(vec2(10.0, 4.0))
                .show(ui, |ui| {
                    for h in ["Region", "Levels", "Danger", "Biome", "Height", "Land"] {
                        ui.label(theme::dim(h));
                    }
                    ui.end_row();
                    let cell_km2 = (f64::from(src.spec.size_px[0]) / GRID[0] as f64
                        * src.spec.m_per_px
                        / 1000.0)
                        * (f64::from(src.spec.size_px[1]) / GRID[1] as f64 * src.spec.m_per_px
                            / 1000.0);
                    for i in 0..st.regions.len() {
                        let r = &st.regions[i];
                        let w = st.wiki.get(&r.id);
                        let dirty = src
                            .spec
                            .regions
                            .get(i)
                            .is_some_and(|s| !changed(s, r).is_empty());
                        let name = if dirty {
                            RichText::new(format!("⏺ {}", r.name)).color(DRAFT)
                        } else {
                            RichText::new(&r.name)
                        };
                        let clicked = ui.link(name).clicked();
                        ui.label(
                            w.and_then(|w| w.levels)
                                .map_or("–".into(), |(a, b)| format!("{a}–{b}")),
                        );
                        ui.label(
                            w.and_then(|w| w.danger)
                                .map_or("–".into(), |d| format!("{d}/5")),
                        );
                        ui.label(crate::inspector::pretty(&r.biome));
                        ui.label(format!("{} m", continent::num(r.base_m)));
                        let n = st
                            .grid
                            .as_ref()
                            .and_then(|g| g.count.get(i).copied())
                            .unwrap_or(0);
                        ui.label(format!("{:.0} km²", n as f64 * cell_km2));
                        ui.end_row();
                        if clicked {
                            st.selected = Some(Sel::Region(i));
                        }
                    }
                });
        },
    );
}
