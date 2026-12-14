//! The world map: a continent on parchment, at the scale of days on the road.
//!
//! The game fills [`WorldMap`] (the coasts and lakes as closed rings, rivers and roads as
//! lines, the places, all in world metres on the engine's compass: north +Z, east -X). It reads
//! straight from engine_continent's `continent.outline` JSON, which a game passes to
//! [`WorldMap::from_outline`]. The land is baked once into a picture ([`LAND_PICTURE`]): the
//! coasts filled even-odd, the lakes cut out, the sea washed blue-green with ripple lines along
//! the shore, the paper mottled. The `world_map` painter lays that picture under crisp ink:
//! coastlines, rivers, roads, cities, waystations, dungeons and gates, region names, the
//! player's arrow and the quests' markers, a compass rose and a scale bar in kilometres.
//!
//! The view is a [`LocalMapView`] (span, centre, focus), so the wheel zooms it, dragging pans
//! it and Home brings it back to the player, as on the local map.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec2};
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::draw::{DrawCtx, Painters};
use crate::icons::IconLibrary;
use crate::kit::brass::Colors;
use crate::localmap::{
    self, LocalMap, LocalMapView, chevron, ink, marker_points, nice_length, tracked_title, words,
};
use crate::node::*;
use crate::style::Fill;
use crate::text::{DISPLAY_CAPS_FONT, DISPLAY_FONT};

/// The picture the land is baked into.
pub const LAND_PICTURE: &str = "world_map_land";
/// The baked picture's longer side, px.
const BAKE_PX: u32 = 2048;
/// Margin round the land in the picture, as a share of the land's size.
const MARGIN: f64 = 0.06;

/// A river or a road.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldLine {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// [x, z] world metres.
    pub points: Vec<[f64; 2]>,
    pub width_m: f32,
}

/// A place on the world map: `kind` city, waystation, dungeon, gate or region (a label).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldPlace {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub at: [f64; 2],
    /// Known to the player (undiscovered places are left off).
    pub discovered: bool,
}

impl Default for WorldPlace {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: String::new(),
            at: [0.0, 0.0],
            discovered: true,
        }
    }
}

/// The continent to draw (a resource). Change it with [`WorldMap::set`] so the land is baked
/// again.
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldMap {
    pub title: String,
    /// [[min x, min z], [max x, max z]].
    pub bounds: [[f64; 2]; 2],
    /// Closed rings; land is inside an odd number of them.
    pub coasts: Vec<Vec<[f64; 2]>>,
    pub lakes: Vec<Vec<[f64; 2]>>,
    pub rivers: Vec<WorldLine>,
    pub roads: Vec<WorldLine>,
    pub places: Vec<WorldPlace>,
    /// The lie of the land (empty: plain paper), for relief shading, woods and peaks.
    pub terrain: Terrain,
    /// Bumped by every change (the bake follows it).
    #[serde(skip)]
    pub revision: u64,
}

impl WorldMap {
    /// From engine_continent's `continent.outline` answer.
    pub fn from_outline(title: &str, outline: &serde_json::Value) -> Result<Self, String> {
        let mut m: WorldMap = serde_json::from_value(outline.clone()).map_err(|e| e.to_string())?;
        m.title = title.to_string();
        Ok(m)
    }

    /// Puts `map` in the world and has its land baked again.
    pub fn set(world: &mut World, mut map: WorldMap) {
        let rev = world.get_resource::<WorldMap>().map_or(0, |m| m.revision);
        map.revision = rev + 1;
        world.insert_resource(map);
    }

    pub fn is_empty(&self) -> bool {
        self.coasts.is_empty()
    }

    /// The land's box with the margin: [[min x, min z], [max x, max z]].
    pub fn padded(&self) -> [[f64; 2]; 2] {
        let [lo, hi] = self.bounds;
        let (dx, dz) = ((hi[0] - lo[0]) * MARGIN, (hi[1] - lo[1]) * MARGIN);
        [[lo[0] - dx, lo[1] - dz], [hi[0] + dx, hi[1] + dz]]
    }
}

/// The land on a coarse grid over the map's `bounds`: cell (i, j) at x = min x + (i + ½) of a
/// column's width, z = min z + (j + ½) of a row's height. A game fills it from its terrain.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Terrain {
    pub cols: u32,
    pub rows: u32,
    /// Metres above the sea.
    pub height_m: Vec<f32>,
    /// 0 open .. 1 deep wood.
    pub forest: Vec<f32>,
    /// 0 rolling .. 1 mountains.
    pub mountain: Vec<f32>,
}

impl Terrain {
    pub fn is_empty(&self) -> bool {
        self.cols < 2 || self.rows < 2 || self.height_m.len() < (self.cols * self.rows) as usize
    }

    /// A field at (x, z), blended between the four nearest cells (0 off the grid's data).
    pub fn at(&self, field: &[f32], bounds: [[f64; 2]; 2], x: f64, z: f64) -> f32 {
        if self.is_empty() || field.len() < (self.cols * self.rows) as usize {
            return 0.0;
        }
        let [lo, hi] = bounds;
        let u = ((x - lo[0]) / (hi[0] - lo[0]).max(1.0) * self.cols as f64 - 0.5)
            .clamp(0.0, self.cols as f64 - 1.001);
        let v = ((z - lo[1]) / (hi[1] - lo[1]).max(1.0) * self.rows as f64 - 0.5)
            .clamp(0.0, self.rows as f64 - 1.001);
        let (i, j) = (u.floor() as usize, v.floor() as usize);
        let (fu, fv) = ((u - i as f64) as f32, (v - j as f64) as f32);
        let w = self.cols as usize;
        let g = |i: usize, j: usize| field[j * w + i];
        let a = g(i, j) + (g(i + 1, j) - g(i, j)) * fu;
        let b = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * fu;
        a + (b - a) * fv
    }

    /// Metres from a cell's middle to the next.
    fn cell_m(&self, bounds: [[f64; 2]; 2]) -> f64 {
        let [lo, hi] = bounds;
        ((hi[0] - lo[0]) / self.cols.max(1) as f64).max((hi[1] - lo[1]) / self.rows.max(1) as f64)
    }

    /// How lit the ground is from the north-west, -1..1 round flat ground's 0.
    fn shade(&self, bounds: [[f64; 2]; 2], x: f64, z: f64) -> f32 {
        // Over two cells, so the broad lie of the land shows, not every hummock.
        let d = self.cell_m(bounds) * 2.0;
        let hx = (self.at(&self.height_m, bounds, x + d, z)
            - self.at(&self.height_m, bounds, x - d, z)) as f64
            / (2.0 * d);
        let hz = (self.at(&self.height_m, bounds, x, z + d)
            - self.at(&self.height_m, bounds, x, z - d)) as f64
            / (2.0 * d);
        // Heights drawn steeper than they are, so hills read at a continent's scale.
        let k = 3.5;
        let n = DVec3::new(-hx * k, 1.0, -hz * k).normalize();
        // Toward the light: west is +X, north +Z.
        let l = DVec3::new(0.7, 0.9, 0.7).normalize();
        (n.dot(l) - l.y) as f32 / (1.0 - l.y as f32)
    }
}

/// Which revision of the map the land picture shows.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct WorldMapBake {
    pub revision: u64,
}

pub fn add_painters(p: &mut Painters) {
    p.add("world_map", paint_world_map);
    p.add("map_mark_town", |_, _, ctx| paint_mark(ctx, "town"));
    p.add("map_mark_inn", |_, _, ctx| paint_mark(ctx, "inn"));
    p.add("map_mark_peak", |_, _, ctx| paint_mark(ctx, "peak"));
    p.add("map_mark_wood", |_, _, ctx| paint_mark(ctx, "wood"));
}

// ------------------------------------------------------------------------------- the bake

/// Bakes the land picture when the map changed.
pub fn worldmap_system(world: &mut World) {
    let Some(map) = world.get_resource::<WorldMap>() else {
        return;
    };
    let baked = world
        .get_resource::<WorldMapBake>()
        .map_or(0, |b| b.revision);
    if map.revision == baked || map.is_empty() {
        return;
    }
    let map = map.clone();
    let (w, h, pixels) = bake(&map);
    world
        .resource_mut::<IconLibrary>()
        .add_picture_rgba(LAND_PICTURE, w, h, pixels);
    world.insert_resource(WorldMapBake {
        revision: map.revision,
    });
}

/// Where each row of a raster crosses a set of rings: x crossings per row, sorted.
fn crossings(rings: &[Vec<[f64; 2]>], rows: u32, z_of: impl Fn(u32) -> f64) -> Vec<Vec<f64>> {
    let mut out = vec![Vec::new(); rows as usize];
    for (j, row) in out.iter_mut().enumerate() {
        let z = z_of(j as u32);
        for ring in rings {
            let n = ring.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                if (a[1] > z) != (b[1] > z) {
                    let t = (z - a[1]) / (b[1] - a[1]);
                    row.push(a[0] + t * (b[0] - a[0]));
                }
            }
        }
        row.sort_by(f64::total_cmp);
    }
    out
}

/// Inside an odd number of rings, by row crossings.
fn fill(mask: &mut [bool], w: u32, cross: &[Vec<f64>], x_of: impl Fn(u32) -> f64, on: bool) {
    for (j, row) in cross.iter().enumerate() {
        for i in 0..w {
            let x = x_of(i);
            let inside = row.iter().filter(|&&c| c < x).count() % 2 == 1;
            if inside {
                mask[j * w as usize + i as usize] = on;
            }
        }
    }
}

/// Distance in px (chamfer 3-4, /3) from each cell to the nearest cell where `mask` differs,
/// up to `cap`.
fn distance(mask: &[bool], w: usize, h: usize, cap: f32) -> Vec<f32> {
    let big = cap * 3.0 + 10.0;
    let mut d: Vec<f32> = vec![big; w * h];
    let edge = |i: usize, j: usize| {
        let v = mask[j * w + i];
        (i > 0 && mask[j * w + i - 1] != v)
            || (i + 1 < w && mask[j * w + i + 1] != v)
            || (j > 0 && mask[(j - 1) * w + i] != v)
            || (j + 1 < h && mask[(j + 1) * w + i] != v)
    };
    for j in 0..h {
        for i in 0..w {
            if edge(i, j) {
                d[j * w + i] = 0.0;
            }
        }
    }
    for j in 0..h {
        for i in 0..w {
            let mut v = d[j * w + i];
            if i > 0 {
                v = v.min(d[j * w + i - 1] + 3.0);
            }
            if j > 0 {
                v = v.min(d[(j - 1) * w + i] + 3.0);
                if i > 0 {
                    v = v.min(d[(j - 1) * w + i - 1] + 4.0);
                }
                if i + 1 < w {
                    v = v.min(d[(j - 1) * w + i + 1] + 4.0);
                }
            }
            d[j * w + i] = v;
        }
    }
    for j in (0..h).rev() {
        for i in (0..w).rev() {
            let mut v = d[j * w + i];
            if i + 1 < w {
                v = v.min(d[j * w + i + 1] + 3.0);
            }
            if j + 1 < h {
                v = v.min(d[(j + 1) * w + i] + 3.0);
                if i + 1 < w {
                    v = v.min(d[(j + 1) * w + i + 1] + 4.0);
                }
                if i > 0 {
                    v = v.min(d[(j + 1) * w + i - 1] + 4.0);
                }
            }
            d[j * w + i] = v;
        }
    }
    d.iter().map(|v| (v / 3.0).min(cap)).collect()
}

/// Smooth value noise in 0..1 (cell size `cell` px).
fn noise(x: f32, y: f32, cell: f32, seed: f32) -> f32 {
    let (x, y) = (x / cell, y / cell);
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let h = |a: f32, b: f32| localmap::hash2((a + seed) as f64, (b - seed * 0.7) as f64);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(fx), s(fy));
    let top = h(ix, iy) + (h(ix + 1.0, iy) - h(ix, iy)) * u;
    let bot = h(ix, iy + 1.0) + (h(ix + 1.0, iy + 1.0) - h(ix, iy + 1.0)) * u;
    top + (bot - top) * v
}

/// The land picture: width, height, straight-alpha sRGB RGBA8.
pub fn bake(map: &WorldMap) -> (u32, u32, Vec<u8>) {
    let [lo, hi] = map.padded();
    let (span_x, span_z) = ((hi[0] - lo[0]).max(1.0), (hi[1] - lo[1]).max(1.0));
    let (w, h) = if span_x >= span_z {
        (
            BAKE_PX,
            ((BAKE_PX as f64) * span_z / span_x).round().max(1.0) as u32,
        )
    } else {
        (
            ((BAKE_PX as f64) * span_x / span_z).round().max(1.0) as u32,
            BAKE_PX,
        )
    };
    // East (-X) to the right, north (+Z) up.
    let x_of = |i: u32| hi[0] - (i as f64 + 0.5) / w as f64 * span_x;
    let z_of = |j: u32| hi[1] - (j as f64 + 0.5) / h as f64 * span_z;
    let mut land = vec![false; (w * h) as usize];
    fill(&mut land, w, &crossings(&map.coasts, h, z_of), x_of, true);
    fill(&mut land, w, &crossings(&map.lakes, h, z_of), x_of, false);
    // Past the traced sheet's edge nothing is known: counted as land so the sea there gets no
    // shore lines, then faded into the margin below.
    let [blo, bhi] = map.bounds;
    let px_per_m = w as f64 / span_x;
    let beyond = |i: u32, j: u32| -> f32 {
        let (x, z) = (x_of(i), z_of(j));
        let out = (blo[0] - x).max(x - bhi[0]).max(blo[1] - z).max(z - bhi[1]);
        (out * px_per_m) as f32
    };
    for j in 0..h {
        for i in 0..w {
            if beyond(i, j) > 0.0 {
                land[(j * w + i) as usize] = true;
            }
        }
    }
    let d = distance(&land, w as usize, h as usize, 40.0);
    let margin = Color::hex(0xd8c49a);

    let paper = Color::hex(0xe9d8b0);
    let paper_dark = Color::hex(0xcfb582);
    let green = Color::hex(0xb9b98a);
    let sea = Color::hex(0x9fb8b2);
    let sea_deep = Color::hex(0x7f9ea0);
    let shore = Color::hex(0xc6d4c4);
    let line = Color::hex(0x5d7f80);
    let stone = Color::hex(0xd6ccb4);
    let wood_green = Color::hex(0x8e9a62);
    let wood_dark = Color::hex(0x55623a);
    let sepia = Color::hex(0x6b4a2a);
    let lit = Color::hex(0xf6ead0);
    let relief = !map.terrain.is_empty();
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for j in 0..h {
        for i in 0..w {
            let k = (j * w + i) as usize;
            let (x, y) = (i as f32, j as f32);
            let grain = noise(x, y, 3.0, 1.3) * 0.5 + noise(x, y, 41.0, 7.9) * 0.5;
            let c = if land[k] {
                let dd = d[k];
                // Mottled paper, greener in broad patches, darker by the shore.
                let mut c = paper.lerp(paper_dark, grain * 0.55);
                if relief {
                    let (wx, wz) = (x_of(i), z_of(j));
                    let t = &map.terrain;
                    let forest = t.at(&t.forest, map.bounds, wx, wz);
                    let height = t.at(&t.height_m, map.bounds, wx, wz);
                    // Low ground a little greener, high ground paler and greyer.
                    c = c.lerp(green, (0.55 - height / 900.0).clamp(0.0, 0.5));
                    c = c.lerp(stone, ((height - 500.0) / 1400.0).clamp(0.0, 0.55));
                    // Woods: a green wash with a stipple of crowns.
                    let wood = ((forest - 0.35) / 0.4).clamp(0.0, 1.0);
                    if wood > 0.0 {
                        c = c.lerp(wood_green, wood * 0.45);
                        let dot = noise(x, y, 2.2, 11.7);
                        if dot > 0.78 - wood * 0.12 {
                            c = c.lerp(wood_dark, 0.55 * wood);
                        }
                    }
                    // Relief: lit to the north-west, shaded away from it, in sepia.
                    let sh = t.shade(map.bounds, wx, wz);
                    c = if sh < 0.0 {
                        c.lerp(sepia, (-sh * 0.9).min(0.42))
                    } else {
                        c.lerp(lit, (sh * 0.7).min(0.3))
                    };
                    // Contours every 200 m, faint.
                    let step = 200.0;
                    let off = (height / step - (height / step).round()).abs() * step;
                    let m_per_px = (span_x / w as f64) as f32;
                    if height > 60.0 && off < 0.8 * m_per_px * slope_at(t, map.bounds, wx, wz) {
                        c = c.lerp(sepia, 0.22);
                    }
                } else {
                    c = c.lerp(
                        green,
                        (noise(x, y, 160.0, 3.1) - 0.45).clamp(0.0, 0.5) * 0.9,
                    );
                }
                c = c.lerp(paper_dark, (1.0 - dd / 10.0).clamp(0.0, 1.0) * 0.45);
                c
            } else {
                let dd = d[k];
                let mut c = shore.lerp(sea, (dd / 16.0).clamp(0.0, 1.0));
                c = c.lerp(sea_deep, ((dd - 16.0) / 24.0).clamp(0.0, 1.0));
                c = c.lerp(sea_deep, grain * 0.18);
                // Ripple lines parallel to the shore, fading out to sea.
                for (r, a) in [(4.0, 0.55), (9.0, 0.38), (15.0, 0.24), (23.0, 0.14)] {
                    let t = 1.0 - ((dd - r).abs() / 0.8).min(1.0);
                    c = c.lerp(line, t * a);
                }
                c
            };
            // Into the margin over the last 28 px of the sheet.
            let c = c.lerp(margin, ((beyond(i, j) + 28.0) / 28.0).clamp(0.0, 1.0));
            let [r, g, b, _] = c.to_srgb8();
            px.extend_from_slice(&[r, g, b, 255]);
        }
    }
    (w, h, px)
}

/// The old mapmaker's marks over the shaded land: inked peaks where the land is mountains
/// (hatched on their eastern faces), little round crowns where it is wooded. Set on a world
/// grid that doubles as the sheet zooms out, so they stay put when panning.
fn terrain_glyphs(ctx: &mut DrawCtx, fr: &Frame, map: &WorldMap, r: Rect) {
    let px = ctx.px;
    let t = &map.terrain;
    let want = (40.0 * px / fr.scale) as f64;
    let step = 2f64.powf(want.max(1.0).log2().ceil());
    let size = (step as f32 * fr.scale).max(18.0 * px);
    // The sheet's corners in the world (east is -X).
    let world = |p: Vec2| {
        let d = (p - fr.mid) / fr.scale;
        [fr.center[0] - d.x as f64, fr.center[1] - d.y as f64]
    };
    let (a, b) = (
        world(Vec2::new(r.x, r.y)),
        world(Vec2::new(r.x + r.w, r.y + r.h)),
    );
    let (lo, hi) = (
        [a[0].min(b[0]) - step, a[1].min(b[1]) - step],
        [a[0].max(b[0]) + step, a[1].max(b[1]) + step],
    );
    let [blo, bhi] = map.bounds;
    let mut peaks: Vec<(Vec2, f32)> = Vec::new();
    let mut crowns: Vec<(Vec2, f32)> = Vec::new();
    let mut z = (lo[1] / step).floor() * step;
    while z <= hi[1] {
        let mut x = (lo[0] / step).floor() * step;
        while x <= hi[0] {
            let j = crate::localmap::hash2(x, z);
            let k = crate::localmap::hash2(z + 1.7, x - 4.3);
            let (wx, wz) = (
                x + (j as f64 - 0.5) * step * 0.7,
                z + (k as f64 - 0.5) * step * 0.7,
            );
            x += step;
            if wx < blo[0] || wx > bhi[0] || wz < blo[1] || wz > bhi[1] {
                continue;
            }
            let h = t.at(&t.height_m, map.bounds, wx, wz);
            if h < 15.0 {
                continue;
            }
            let m = t.at(&t.mountain, map.bounds, wx, wz);
            let f = t.at(&t.forest, map.bounds, wx, wz);
            let c = fr.at(wx, wz);
            if m > 0.55 && h > 350.0 {
                peaks.push((c, size * (0.45 + 0.35 * m.min(1.0)) * (0.85 + 0.3 * j)));
            } else if f > 0.5 {
                // A cluster of small crowns, more of them in deeper wood.
                let n = 2 + ((f - 0.5) * 8.0) as usize;
                for q in 0..n.min(5) {
                    let a = (j * 7.0 + q as f32 * 2.4) * std::f32::consts::TAU;
                    let rr = size * 0.28 * ((q as f32 + 0.5) / n as f32).sqrt();
                    crowns.push((
                        c + Vec2::new(a.cos(), a.sin() * 0.7) * rr,
                        size * 0.085 * (0.85 + 0.3 * k),
                    ));
                }
            }
        }
        z += step;
    }
    // Northern ones first, so the nearer (southern) marks overlap them.
    peaks.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    crowns.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    for (c, s) in crowns {
        crown(ctx, c, s);
    }
    for (c, s) in peaks {
        peak(ctx, c, s);
    }
}

/// A tree mark: a small round crown on a stroke of trunk, `s` its radius.
fn crown(ctx: &mut DrawCtx, c: Vec2, s: f32) {
    let px = ctx.px;
    ctx.line(
        c,
        c + Vec2::new(0.0, s * 1.5),
        1.0 * px,
        ink::line().with_alpha(0.8),
        0.0,
    );
    ctx.rect(
        Rect::new(c.x - s, c.y - s, s * 2.0, s * 2.0),
        Color::hex(0x6f7d45),
        s,
        1.0 * px,
        Color::hex(0x34401e),
    );
}

/// A peak mark standing on `c`, `s` tall: a paper face, the eastern face shaded and hatched,
/// inked slopes and a spur down from the summit.
fn peak(ctx: &mut DrawCtx, c: Vec2, s: f32) {
    let px = ctx.px;
    let ink_c = ink::line().with_alpha(0.8);
    let half = s * 0.55;
    let top = c - Vec2::new(0.0, s * 0.75);
    let (l, rr) = (c - Vec2::new(half, 0.0), c + Vec2::new(half, 0.0));
    for i in 0..6 {
        let t = i as f32 / 6.0;
        ctx.line(
            l.lerp(top, t),
            rr.lerp(top, t),
            s * 0.13,
            Color::hex(0xe6d6b0).with_alpha(0.8),
            0.0,
        );
        ctx.line(
            c.lerp(top, t),
            rr.lerp(top, t),
            s * 0.13,
            Color::hex(0x9c7c50).with_alpha(0.5),
            0.0,
        );
    }
    for i in 1..5 {
        let t = i as f32 / 5.0;
        let a = top.lerp(rr, t);
        ctx.line(a, a.lerp(c, 0.55), 1.0 * px, ink_c.with_alpha(0.7), 0.0);
    }
    ctx.line(l, top, 1.6 * px, ink_c, 0.0);
    ctx.line(top, rr, 1.6 * px, ink_c, 0.0);
    ctx.line(
        top,
        top.lerp(c, 0.6) + Vec2::new(half * 0.15, 0.0),
        1.0 * px,
        ink_c,
        0.0,
    );
}

/// The map's marks as legend swatches (`map_mark_town`, `_inn`, `_peak`, `_wood`): each
/// drawn to fit its node.
fn paint_mark(ctx: &mut DrawCtx, kind: &str) {
    {
        let r = ctx.rect;
        let s = r.w.min(r.h);
        let foot = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5 + s * 0.38);
        match kind {
            "town" => town(ctx, foot - Vec2::new(0.0, s * 0.05), s * 0.95),
            "inn" => house(ctx, foot - Vec2::new(0.0, s * 0.12), s * 0.8),
            "peak" => peak(ctx, foot, s * 1.05),
            _ => {
                let k = s * 0.2;
                crown(ctx, foot - Vec2::new(s * 0.22, s * 0.45), k);
                crown(ctx, foot - Vec2::new(-s * 0.2, s * 0.5), k * 0.9);
                crown(ctx, foot - Vec2::new(0.0, s * 0.2), k);
            }
        }
    }
}

/// A filled triangle (apex up) by stacked strokes.
fn gable(ctx: &mut DrawCtx, left: Vec2, right: Vec2, top: Vec2, color: Color) {
    let n = ((right.x - left.x) / (1.5 * ctx.px)).clamp(3.0, 24.0) as i32;
    let w = (top.y - left.y).abs() / n as f32 * 1.6;
    for i in 0..n {
        let t = i as f32 / n as f32;
        ctx.line(left.lerp(top, t), right.lerp(top, t), w, color, 0.0);
    }
}

/// A walled town in ink: a curtain wall with a gate, three towers with red roofs, the middle
/// one tallest. `s` is the mark's width; it stands on `c`.
fn town(ctx: &mut DrawCtx, c: Vec2, s: f32) {
    let px = ctx.px;
    let ink_c = ink::line();
    let paper = Color::hex(0xefe2c2);
    let roof = Color::hex(0xa83a26);
    // Shadow, then the wall.
    ctx.rect(
        Rect::new(
            c.x - s * 0.5 + 2.0 * px,
            c.y - s * 0.28 + 2.0 * px,
            s,
            s * 0.3,
        ),
        Color::BLACK.with_alpha(0.18),
        1.0 * px,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.rect(
        Rect::new(c.x - s * 0.5, c.y - s * 0.28, s, s * 0.3),
        paper,
        0.0,
        1.3 * px,
        ink_c,
    );
    // Crenels along the wall's top.
    let n = 6;
    for i in 0..n {
        let x = c.x - s * 0.5 + (i as f32 + 0.25) * s / n as f32;
        ctx.rect(
            Rect::new(x, c.y - s * 0.34, s / n as f32 * 0.5, s * 0.07),
            paper,
            0.0,
            1.0 * px,
            ink_c,
        );
    }
    // The gate.
    ctx.rect(
        Rect::new(c.x - s * 0.07, c.y - s * 0.14, s * 0.14, s * 0.16),
        ink_c,
        s * 0.07,
        0.0,
        Color::TRANSPARENT,
    );
    // Towers: left, right, then the tall one in the middle.
    for (dx, h, w) in [(-0.36, 0.52, 0.2), (0.36, 0.52, 0.2), (0.0, 0.72, 0.24)] {
        let (w, h) = (s * w, s * h);
        let base = Vec2::new(c.x + s * dx, c.y + s * 0.02);
        let body = Rect::new(base.x - w * 0.5, base.y - h, w, h * 0.72);
        ctx.rect(body, paper, 0.0, 1.3 * px, ink_c);
        // A window slit.
        ctx.line(
            Vec2::new(base.x, body.y + h * 0.18),
            Vec2::new(base.x, body.y + h * 0.32),
            1.3 * px,
            ink_c,
            0.0,
        );
        let eave = body.y;
        let (l, r) = (
            Vec2::new(body.x - w * 0.12, eave),
            Vec2::new(body.x + w * 1.12, eave),
        );
        let top = Vec2::new(base.x, eave - h * 0.42);
        gable(ctx, l, r, top, roof);
        ctx.line(l, top, 1.2 * px, ink_c, 0.0);
        ctx.line(top, r, 1.2 * px, ink_c, 0.0);
        ctx.line(l, r, 1.2 * px, ink_c, 0.0);
    }
    // A pennant on the tall tower.
    let mast = Vec2::new(c.x, c.y + s * 0.02 - s * 0.72 * 1.14);
    ctx.line(mast, mast - Vec2::new(0.0, s * 0.16), 1.0 * px, ink_c, 0.0);
    gable(
        ctx,
        mast - Vec2::new(0.0, s * 0.16),
        mast - Vec2::new(0.0, s * 0.08),
        mast - Vec2::new(-s * 0.14, s * 0.12),
        roof,
    );
}

/// A waystation: a small inn with a pitched roof and a lit door. `s` is its width.
fn house(ctx: &mut DrawCtx, c: Vec2, s: f32) {
    let px = ctx.px;
    let ink_c = ink::line();
    let body = Rect::new(c.x - s * 0.4, c.y - s * 0.45, s * 0.8, s * 0.5);
    ctx.rect(body, Color::hex(0xefe2c2), 0.0, 1.2 * px, ink_c);
    let (l, r) = (
        Vec2::new(body.x - s * 0.1, body.y),
        Vec2::new(body.x + body.w + s * 0.1, body.y),
    );
    let top = Vec2::new(c.x, body.y - s * 0.42);
    gable(ctx, l, r, top, Color::hex(0x7a5232));
    ctx.line(l, top, 1.1 * px, ink_c, 0.0);
    ctx.line(top, r, 1.1 * px, ink_c, 0.0);
    ctx.rect(
        Rect::new(
            c.x - s * 0.08,
            body.y + body.h * 0.45,
            s * 0.16,
            body.h * 0.55,
        ),
        Color::hex(0xd89a3a),
        0.0,
        1.0 * px,
        ink_c,
    );
}

/// How steep the ground is at (x, z): metres of rise a metre across.
fn slope_at(t: &Terrain, bounds: [[f64; 2]; 2], x: f64, z: f64) -> f32 {
    let d = t.cell_m(bounds) * 0.75;
    let hx = t.at(&t.height_m, bounds, x + d, z) - t.at(&t.height_m, bounds, x - d, z);
    let hz = t.at(&t.height_m, bounds, x, z + d) - t.at(&t.height_m, bounds, x, z - d);
    (hx.hypot(hz) as f64 / (2.0 * d)) as f32
}

// ------------------------------------------------------------------------------ the painter

/// World to sheet: north (+Z) up, east (-X) right.
struct Frame {
    center: [f64; 2],
    mid: Vec2,
    scale: f32,
}

impl Frame {
    fn at(&self, x: f64, z: f64) -> Vec2 {
        self.mid
            + Vec2::new(
                ((self.center[0] - x) as f32) * self.scale,
                ((self.center[1] - z) as f32) * self.scale,
            )
    }
}

/// A ring's edges in ink, except those along the traced sheet's own border (`bounds`): that is
/// the edge of what is known, not a coast.
fn ring_lines(
    ctx: &mut DrawCtx,
    fr: &Frame,
    ring: &[[f64; 2]],
    bounds: [[f64; 2]; 2],
    width: f32,
    color: Color,
) {
    let [lo, hi] = bounds;
    let eps = ((hi[0] - lo[0]).max(hi[1] - lo[1]) * 0.002).max(1.0);
    let on = |v: f64, edge: f64| (v - edge).abs() < eps;
    let border = |a: [f64; 2], b: [f64; 2]| {
        (on(a[0], lo[0]) && on(b[0], lo[0]))
            || (on(a[0], hi[0]) && on(b[0], hi[0]))
            || (on(a[1], lo[1]) && on(b[1], lo[1]))
            || (on(a[1], hi[1]) && on(b[1], hi[1]))
    };
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if !border(a, b) {
            ctx.line(fr.at(a[0], a[1]), fr.at(b[0], b[1]), width, color, 0.0);
        }
    }
}

fn polyline(ctx: &mut DrawCtx, fr: &Frame, pts: &[[f64; 2]], width: f32, color: Color, dash: f32) {
    for p in pts.windows(2) {
        ctx.line(
            fr.at(p[0][0], p[0][1]),
            fr.at(p[1][0], p[1][1]),
            width,
            color,
            dash,
        );
    }
}

/// "12 km", "800 m".
fn km(m: f32) -> String {
    if m >= 1000.0 {
        format!("{} km", (m / 1000.0).round() as i64)
    } else {
        format!("{} m", m.round() as i64)
    }
}

fn paint_world_map(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(view) = world.get::<LocalMapView>(e).cloned() else {
        return;
    };
    let tracked = if view.focus.is_empty() {
        tracked_title(world, &view.tracked)
    } else {
        view.focus.clone()
    };
    let marks = marker_points(world, &tracked);
    let player = world.get_resource::<LocalMap>().and_then(|m| m.player);
    let Some(map) = world.get_resource::<WorldMap>().cloned() else {
        return;
    };
    let baked = world
        .get_resource::<WorldMapBake>()
        .is_some_and(|b| b.revision == map.revision && b.revision > 0);
    let r = ctx.rect;
    let px = ctx.px;
    let span = if view.shown_span > 0.0 {
        view.shown_span
    } else {
        view.span_m
    }
    .max(1.0);
    let center = view
        .center
        .or_else(|| player.map(|p| [p.at.x, p.at.z]))
        .unwrap_or([0.0, 0.0]);
    let fr = Frame {
        center,
        mid: Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5),
        scale: r.w.min(r.h) / span,
    };

    // The bare sheet round the picture, then the picture.
    ctx.rect_fill(
        r,
        Fill::Solid(Color::hex(0xd8c49a)),
        [6.0 * px; 4],
        0.0,
        Color::TRANSPARENT,
    );
    ctx.with_clip(r, |ctx| {
        if baked {
            let [lo, hi] = map.padded();
            let a = fr.at(hi[0], hi[1]);
            let b = fr.at(lo[0], lo[1]);
            ctx.picture(
                LAND_PICTURE,
                Rect::new(a.x, a.y, b.x - a.x, b.y - a.y),
                Color::WHITE,
            );
        }
        // The sheet's edges burnt brown, over the picture's own edge.
        ctx.rect_fill(
            r,
            Fill::Radial {
                inner: Color::hex(0x7a5230).with_alpha(0.0),
                outer: Color::hex(0x7a5230).with_alpha(0.38),
            },
            [6.0 * px; 4],
            0.0,
            Color::TRANSPARENT,
        );
        // Crisp ink over the baked land, thicker as it nears.
        let coast_w = (1.1 + (30_000.0 / span).clamp(0.0, 1.6)) * px;
        for ring in &map.coasts {
            ring_lines(
                ctx,
                &fr,
                ring,
                map.bounds,
                coast_w,
                ink::line().with_alpha(0.85),
            );
        }
        for ring in &map.lakes {
            ring_lines(
                ctx,
                &fr,
                ring,
                map.bounds,
                coast_w * 0.8,
                ink::line().with_alpha(0.7),
            );
        }
        if !map.terrain.is_empty() {
            terrain_glyphs(ctx, &fr, &map, r);
        }
        for river in &map.rivers {
            let w = (river.width_m * fr.scale).max(1.6 * px);
            polyline(
                ctx,
                &fr,
                &river.points,
                w + 1.4 * px,
                Color::hex(0x4f7480).with_alpha(0.7),
                0.0,
            );
            polyline(ctx, &fr, &river.points, w, Color::hex(0x8fb4bb), 0.0);
        }
        for road in &map.roads {
            let w = (road.width_m * fr.scale).max(1.8 * px);
            polyline(
                ctx,
                &fr,
                &road.points,
                w + 1.6 * px,
                Color::hex(0xf2e6c6).with_alpha(0.7),
                0.0,
            );
            polyline(ctx, &fr, &road.points, w, Color::hex(0x8a3a22), 7.0 * px);
        }

        // Region names, wide and faint, under everything else.
        for p in map
            .places
            .iter()
            .filter(|p| p.discovered && p.kind == "region")
        {
            // Set a little above the spot, clear of whatever stands on it.
            let c = fr.at(p.at[0], p.at[1]) - Vec2::new(0.0, 34.0 * px);
            words(
                ctx,
                &spaced(&p.name.to_uppercase()),
                22.0,
                700,
                Color::hex(0x6d4526).with_alpha(0.55),
                Some(DISPLAY_CAPS_FONT),
                false,
                c,
                Vec2::splat(0.5),
            );
        }
        // Places: dungeons and gates only when near enough to matter.
        let detail = span < 70_000.0;
        let mut taken: Vec<Rect> = Vec::new();
        let mut order: Vec<&WorldPlace> = map
            .places
            .iter()
            .filter(|p| p.discovered && p.kind != "region")
            .collect();
        order.sort_by_key(|p| match p.kind.as_str() {
            "city" => 0,
            "waystation" => 1,
            "gate" => 2,
            _ => 3,
        });
        for p in order {
            let c = fr.at(p.at[0], p.at[1]);
            if !r.inflate(40.0 * px).contains(c) {
                continue;
            }
            let (label, size, weight, family, color) = match p.kind.as_str() {
                "city" => {
                    town(ctx, c, 36.0 * px);
                    (true, 20.0, 700, Some(DISPLAY_FONT), ink::line())
                }
                "waystation" => {
                    house(ctx, c, 15.0 * px);
                    (detail, 15.0, 600, Some(DISPLAY_FONT), ink::line())
                }
                "gate" if detail => {
                    let s = 22.0 * px;
                    ctx.icon(
                        "marker_outpost",
                        Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
                        Color::WHITE,
                    );
                    (true, 14.0, 700, Some(DISPLAY_FONT), ink::line())
                }
                _ if detail => {
                    let s = 18.0 * px;
                    ctx.icon(
                        "marker_danger",
                        Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
                        Color::WHITE.with_alpha(0.85),
                    );
                    (
                        span < 30_000.0,
                        13.0,
                        700,
                        Some(DISPLAY_FONT),
                        Color::hex(0x6d2a1e),
                    )
                }
                _ => continue,
            };
            if !label {
                continue;
            }
            let at = Vec2::new(c.x, c.y + 6.0 * px);
            let spec_size = Vec2::new(p.name.len() as f32 * size * 0.52, size * 1.3) * px;
            let bx = Rect::new(at.x - spec_size.x * 0.5, at.y, spec_size.x, spec_size.y);
            if taken.iter().any(|t| !t.intersect(&bx).is_empty()) {
                continue;
            }
            taken.push(bx);
            // A paper halo keeps names readable over coasts and roads.
            words(
                ctx,
                &p.name,
                size,
                weight,
                Colors::paper_top().with_alpha(0.8),
                family,
                false,
                at + Vec2::new(0.0, 1.0 * px),
                Vec2::new(0.5, 0.0),
            );
            words(
                ctx,
                &p.name,
                size,
                weight,
                color,
                family,
                false,
                at,
                Vec2::new(0.5, 0.0),
            );
        }

        // The quests' markers, pinned to the edge when off the sheet.
        let inner = r.inflate(-30.0 * px);
        for m in marks.iter().filter(|m| m.tracked) {
            let p = fr.at(m.at.x, m.at.z);
            let inside = inner.contains(p);
            let c = if inside {
                p
            } else {
                let d = p - fr.mid;
                let k = (d.x.abs() / (inner.w * 0.5)).max(d.y.abs() / (inner.h * 0.5));
                fr.mid + d / k.max(1e-4)
            };
            let s = 28.0 * px;
            let pulse = (ctx.time * 1.4).fract();
            ctx.ring(
                c,
                Vec2::splat(s * (0.6 + pulse * 0.9)),
                2.0 * px,
                Colors::brass_dark().with_alpha(0.8 * (1.0 - pulse)),
                0.0,
                std::f32::consts::TAU,
                0.0,
            );
            ctx.icon(
                &m.icon,
                Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
                Color::WHITE,
            );
            if !inside {
                let d = (p - fr.mid).normalize_or_zero();
                chevron(ctx, c + d * (s * 0.5 + 12.0 * px), d, 9.0 * px, ink::line());
            }
        }

        // You are here.
        if let Some(pl) = player {
            let c = fr.at(pl.at.x, pl.at.z);
            ctx.glow(c, 28.0 * px, Color::hex(0xfff3cc).with_alpha(0.6), 1.2);
            let s = 30.0 * px;
            ctx.icon_rotated(
                "map_arrow",
                Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
                Color::WHITE,
                pl.heading_deg.to_radians(),
            );
        }
    });

    if !baked {
        words(
            ctx,
            "The map is being drawn…",
            18.0,
            600,
            Colors::cream(),
            Some(DISPLAY_FONT),
            true,
            Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5),
            Vec2::splat(0.5),
        );
    }

    if view.furniture {
        let rose = 120.0 * px;
        ctx.faded(0.9, |ctx| {
            ctx.icon(
                "map_rose",
                Rect::new(r.x + r.w - rose - 34.0 * px, r.y + 52.0 * px, rose, rose),
                Color::WHITE,
            );
        });
        words(
            ctx,
            "N",
            20.0,
            700,
            Color::hex(0x9b2a1e),
            Some(DISPLAY_CAPS_FONT),
            false,
            Vec2::new(r.x + r.w - rose * 0.5 - 34.0 * px, r.y + 50.0 * px),
            Vec2::new(0.5, 1.0),
        );
        // The map's title in a cartouche, bottom right: a paper slip, a double ink rule, the
        // name in spaced capitals with a diamond either side.
        if !map.title.is_empty() {
            let size = 30.0;
            let name = spaced(&map.title.to_uppercase());
            let w = (name.chars().count() as f32 * size * 0.62 + 90.0) * px;
            let h = 64.0 * px;
            let bx = Rect::new(r.x + r.w - w - 40.0 * px, r.y + r.h - h - 40.0 * px, w, h);
            ctx.rect(
                Rect::new(bx.x + 3.0 * px, bx.y + 4.0 * px, bx.w, bx.h),
                Color::BLACK.with_alpha(0.18),
                3.0 * px,
                0.0,
                Color::TRANSPARENT,
            );
            ctx.rect(
                bx,
                Colors::paper_top().with_alpha(0.94),
                3.0 * px,
                1.8 * px,
                ink::line().with_alpha(0.8),
            );
            let inner = bx.inflate(-5.0 * px);
            ctx.rect(
                inner,
                Color::TRANSPARENT,
                2.0 * px,
                0.8 * px,
                ink::line().with_alpha(0.6),
            );
            let mid = bx.center();
            words(
                ctx,
                &name,
                size,
                700,
                ink::line(),
                Some(DISPLAY_CAPS_FONT),
                false,
                mid,
                Vec2::splat(0.5),
            );
            for side in [-1.0f32, 1.0] {
                let d = mid + Vec2::new(side * (w * 0.5 - 22.0 * px), 0.0);
                let k = 5.0 * px;
                gable(
                    ctx,
                    d - Vec2::new(k, 0.0),
                    d + Vec2::new(k, 0.0),
                    d - Vec2::new(0.0, k),
                    Color::hex(0x9b2a1e),
                );
                gable(
                    ctx,
                    d - Vec2::new(k, 0.0),
                    d + Vec2::new(k, 0.0),
                    d + Vec2::new(0.0, k),
                    Color::hex(0x9b2a1e),
                );
            }
        }
        // The scale bar on a paper slip.
        let want = 180.0 * px / fr.scale;
        let len_m = nice_length(want);
        let len = len_m * fr.scale;
        let base = Vec2::new(r.x + 40.0 * px, r.y + r.h - 40.0 * px);
        let h = 7.0 * px;
        ctx.rect(
            Rect::new(
                base.x - 14.0 * px,
                base.y - h - 34.0 * px,
                len + 40.0 * px,
                h + 46.0 * px,
            ),
            Colors::paper_top().with_alpha(0.85),
            4.0 * px,
            1.0 * px,
            ink::line().with_alpha(0.5),
        );
        ctx.rect(
            Rect::new(
                base.x - 1.0 * px,
                base.y - h - 1.0 * px,
                len + 2.0 * px,
                h + 2.0 * px,
            ),
            ink::line(),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
        for i in (1..4).step_by(2) {
            ctx.rect(
                Rect::new(base.x + len * i as f32 / 4.0, base.y - h, len / 4.0, h),
                Colors::paper_top(),
                0.0,
                0.0,
                Color::TRANSPARENT,
            );
        }
        for (t, text) in [(0.0, "0".to_string()), (1.0, km(len_m))] {
            words(
                ctx,
                &text,
                13.0,
                600,
                Colors::ink(),
                None,
                false,
                Vec2::new(base.x + len * t, base.y - h - 4.0 * px),
                Vec2::new(0.5, 1.0),
            );
        }
    }
    // A double ink border inside the sheet's edge.
    for (inset, w, a) in [(10.0, 2.0, 0.75), (16.0, 1.0, 0.5)] {
        let b = r.inflate(-inset * px);
        localmap::outline(
            ctx,
            b.center(),
            Vec2::X,
            Vec2::Y,
            Vec2::new(b.w * 0.5, b.h * 0.5),
            w * px,
            ink::line().with_alpha(a),
        );
    }
}

/// "T H E  V A L L E Y".
fn spaced(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == ' ' {
                "  ".to_string()
            } else {
                format!("{c} ")
            }
        })
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(c: [f64; 2], h: f64) -> Vec<[f64; 2]> {
        vec![
            [c[0] - h, c[1] - h],
            [c[0] + h, c[1] - h],
            [c[0] + h, c[1] + h],
            [c[0] - h, c[1] + h],
        ]
    }

    #[test]
    fn the_land_is_filled_and_the_lake_cut_out() {
        let map = WorldMap {
            bounds: [[-1000.0, -1000.0], [1000.0, 1000.0]],
            coasts: vec![square([0.0, 0.0], 700.0)],
            lakes: vec![square([0.0, 0.0], 200.0)],
            ..Default::default()
        };
        let (w, h, px) = bake(&map);
        assert_eq!((w, h), (BAKE_PX, BAKE_PX));
        let at = |i: u32, j: u32| {
            let k = ((j * w + i) * 4) as usize;
            [px[k], px[k + 1], px[k + 2]]
        };
        let land = at(w / 2 + w / 4, h / 2);
        let lake = at(w / 2, h / 2);
        // Inside the sheet, off the coast.
        let sea = at(w * 8 / 100, h / 2);
        // Past the sheet: the bare margin, warm like paper.
        let margin = at(2, 2);
        assert!(margin[0] > margin[2], "{margin:?}");
        // Paper is warm (red over blue); water is cool.
        assert!(land[0] > land[2], "{land:?}");
        assert!(lake[2] >= lake[0], "{lake:?}");
        assert!(sea[2] >= sea[0], "{sea:?}");
    }

    #[test]
    fn the_outline_json_reads() {
        let v = serde_json::json!({
            "bounds": [[-5.0, -5.0], [5.0, 5.0]],
            "coasts": [[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]],
            "lakes": [],
            "rivers": [{"id": "r", "name": "River", "kind": "river", "points": [[0.0, 0.0], [1.0, 1.0]], "width_m": 12.0}],
            "roads": [],
            "places": [{"id": "halfbell", "name": "Halfbell", "kind": "waystation", "at": [3.0, 4.0]}]
        });
        let m = WorldMap::from_outline("The Continent", &v).unwrap();
        assert_eq!(m.coasts.len(), 1);
        assert_eq!(m.rivers[0].width_m, 12.0);
        assert!(m.places[0].discovered);
        assert_eq!(m.title, "The Continent");
        assert_eq!(spaced("THE VALLEY"), "T H E   V A L L E Y");
    }
}
