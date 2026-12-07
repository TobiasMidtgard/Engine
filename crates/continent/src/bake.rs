//! Baking the traced map into grids, one cell a map pixel.

use engine_core::math::DVec2;
use engine_core::math::noise::quick::{fbm2, ridged2};

use crate::smoothstep;

use crate::spec::ContinentSpec;

/// The continent's grids. Cell (i, j) covers map pixel (i, j); its center is (i + ½, j + ½).
pub(crate) struct Grids {
    pub w: usize,
    pub h: usize,
    /// Meters above sea level (lakes at their bed, the sea at its floor).
    pub height: Vec<f32>,
    pub rough: Vec<f32>,
    pub mountain: Vec<f32>,
    pub wet: Vec<f32>,
    pub arid: Vec<f32>,
    pub forest: Vec<f32>,
    pub region: Vec<u8>,
    /// The next nearest region and its share of the cell (0..255 for 0..½), for blending
    /// the regions' looks across their borders.
    pub region2: Vec<u8>,
    pub share2: Vec<u8>,
    /// 0 land, 1 sea, 2 inland water.
    pub water: Vec<u8>,
    /// Map pixels from the coast: + on land, − on water.
    pub coast: Vec<f32>,
}

/// Past the map's frame the land carries on mirrored, then falls to a sea this deep, m.
const OUTER_SEA_M: f64 = -300.0;
/// Where that fall starts and ends, map pixels past the frame, and how ragged the coast it
/// draws is (± map pixels), so the land ends in a coastline rather than along the frame.
const EDGE_FADE_PX: (f64, f64) = (60.0, 260.0);
const EDGE_RAGGED_PX: f64 = 80.0;
/// How far the mirrored land's lookup wanders, map pixels, so the mirror's seam isn't straight.
const EDGE_WARP_PX: f64 = 110.0;
const EDGE_SEED: u64 = 0x5eed_ed6e;
/// The map's parchment frame, map pixels (`scripts/continent-trace.py`'s margin).
const FRAME_PX: f64 = 24.0;

impl Grids {
    /// The cell holding map point `px`; past the painted map, its mirror image (see [`fold`]).
    pub fn cell(&self, px: DVec2) -> (usize, usize) {
        (
            fold(px.x.floor() as isize, self.w),
            fold(px.y.floor() as isize, self.h),
        )
    }

    fn at(&self, g: &[f32], i: isize, j: isize) -> f32 {
        g[fold(j, self.h) * self.w + fold(i, self.w)]
    }

    /// The four cells around map point `px` and their bilinear weights (as [`bilinear`]
    /// reads them).
    ///
    /// [`bilinear`]: Self::bilinear
    pub fn corners(&self, px: DVec2) -> [(usize, f32); 4] {
        let q = px - 0.5;
        let (i, j) = (q.x.floor(), q.y.floor());
        let (fx, fy) = ((q.x - i) as f32, (q.y - j) as f32);
        let (i, j) = (i as isize, j as isize);
        let k = |i: isize, j: isize| fold(j, self.h) * self.w + fold(i, self.w);
        [
            (k(i, j), (1.0 - fx) * (1.0 - fy)),
            (k(i + 1, j), fx * (1.0 - fy)),
            (k(i, j + 1), (1.0 - fx) * fy),
            (k(i + 1, j + 1), fx * fy),
        ]
    }

    /// `g` at map point `px`, bilinear between cell centers, mirrored past the painted map.
    pub fn bilinear(&self, g: &[f32], px: DVec2) -> f32 {
        let q = px - 0.5;
        let (i, j) = (q.x.floor(), q.y.floor());
        let (fx, fy) = ((q.x - i) as f32, (q.y - j) as f32);
        let (i, j) = (i as isize, j as isize);
        let a = self.at(g, i, j) + (self.at(g, i + 1, j) - self.at(g, i, j)) * fx;
        let b = self.at(g, i, j + 1) + (self.at(g, i + 1, j + 1) - self.at(g, i, j + 1)) * fx;
        a + (b - a) * fy
    }

    /// Where map point `px` reads the grids, and how far it has fallen into the outer sea
    /// (0 on the map, 1 far out). Past the frame the land carries on as the map mirrored, its
    /// lookup wandering a little so the seam isn't straight, and falls into the sea along a
    /// ragged line some 7 to 32 km out, not along the frame.
    pub fn edge(&self, px: DVec2) -> (DVec2, f64) {
        let out = self.outside(px);
        if out <= 0.0 {
            return (px, 0.0);
        }
        let n = |scale: f64, k: u64| fbm2(px.x / scale, px.y / scale, EDGE_SEED + k, 4, 2.0, 0.5);
        let warp = DVec2::new(n(170.0, 0) as f64, n(170.0, 1) as f64)
            * EDGE_WARP_PX
            * (out / EDGE_WARP_PX).min(1.0);
        let ragged = out + EDGE_RAGGED_PX * n(150.0, 2) as f64;
        (
            px + warp,
            smoothstep(EDGE_FADE_PX.0, EDGE_FADE_PX.1, ragged),
        )
    }

    /// A height `h` read past the map, fallen `fade` (from [`edge`](Self::edge)) into the sea.
    pub fn faded(h: f64, fade: f64) -> f64 {
        h + (OUTER_SEA_M.min(h) - h) * fade
    }

    /// How far `px` lies outside the painted map, in map pixels (0 on it): past its parchment
    /// frame, whose traced water is only the nearest map pixel carried out.
    pub fn outside(&self, px: DVec2) -> f64 {
        let (w, h) = (self.w as f64 - FRAME_PX, self.h as f64 - FRAME_PX);
        DVec2::new(
            (FRAME_PX - px.x).max(px.x - w).max(0.0),
            (FRAME_PX - px.y).max(px.y - h).max(0.0),
        )
        .length()
    }

    /// Height at map point `px`, bicubic (Catmull-Rom) between cell centers; past the map the
    /// mirrored land falls away to a deep sea ([`edge`](Self::edge)).
    pub fn height_bicubic(&self, px: DVec2) -> f64 {
        let (q, fade) = self.edge(px);
        let h = self.bicubic(&self.height, q);
        if fade > 0.0 { Self::faded(h, fade) } else { h }
    }

    /// The baked height at grid point `px` (already through [`edge`](Self::edge)), bicubic.
    pub fn bicubic_height(&self, px: DVec2) -> f64 {
        self.bicubic(&self.height, px)
    }

    fn bicubic(&self, g: &[f32], px: DVec2) -> f64 {
        let q = px - 0.5;
        let (i, j) = (q.x.floor(), q.y.floor());
        let (fx, fy) = (q.x - i, q.y - j);
        let (i, j) = (i as isize, j as isize);
        let cr = |p0: f64, p1: f64, p2: f64, p3: f64, t: f64| {
            0.5 * (2.0 * p1
                + (p2 - p0) * t
                + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t
                + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t)
        };
        let row = |jj: isize| {
            let v = |di: isize| self.at(g, i + di, jj) as f64;
            cr(v(-1), v(0), v(1), v(2), fx)
        };
        cr(row(j - 1), row(j), row(j + 1), row(j + 2), fy)
    }
}

/// Cell index `i` on an axis of `n` cells, mirrored back and forth across the painted map
/// (inside the parchment frame), so the land past the map's edge is the map's edge reflected.
fn fold(i: isize, n: usize) -> usize {
    let lo = FRAME_PX as isize;
    let span = (n as isize - 2 * lo).max(1);
    let t = (i - lo).rem_euclid(2 * span);
    (lo + if t < span { t } else { 2 * span - 1 - t }) as usize
}

/// Chamfer distance (in cells) from every cell to the nearest cell where `target` is true.
fn distance_to(target: &[bool], w: usize, h: usize) -> Vec<f32> {
    let big = 1e9f32;
    let mut d: Vec<f32> = target.iter().map(|&t| if t { 0.0 } else { big }).collect();
    let (a, b) = (1.0f32, std::f32::consts::SQRT_2);
    for j in 0..h {
        for i in 0..w {
            let k = j * w + i;
            let mut v = d[k];
            if i > 0 {
                v = v.min(d[k - 1] + a);
            }
            if j > 0 {
                v = v.min(d[k - w] + a);
                if i > 0 {
                    v = v.min(d[k - w - 1] + b);
                }
                if i + 1 < w {
                    v = v.min(d[k - w + 1] + b);
                }
            }
            d[k] = v;
        }
    }
    for j in (0..h).rev() {
        for i in (0..w).rev() {
            let k = j * w + i;
            let mut v = d[k];
            if i + 1 < w {
                v = v.min(d[k + 1] + a);
            }
            if j + 1 < h {
                v = v.min(d[k + w] + a);
                if i + 1 < w {
                    v = v.min(d[k + w + 1] + b);
                }
                if i > 0 {
                    v = v.min(d[k + w - 1] + b);
                }
            }
            d[k] = v;
        }
    }
    d
}

/// A 3×3 box blur of `g` where `mask` is true (other cells keep their value and are not read).
fn blur_where(g: &mut [f32], mask: &[bool], w: usize, h: usize) {
    let src = g.to_vec();
    for j in 0..h {
        for i in 0..w {
            let k = j * w + i;
            if !mask[k] {
                continue;
            }
            let (mut sum, mut n) = (0.0, 0.0);
            for dj in -1isize..=1 {
                for di in -1isize..=1 {
                    let (ii, jj) = (i as isize + di, j as isize + dj);
                    if ii < 0 || jj < 0 || ii >= w as isize || jj >= h as isize {
                        continue;
                    }
                    let kk = jj as usize * w + ii as usize;
                    if mask[kk] {
                        sum += src[kk];
                        n += 1.0;
                    }
                }
            }
            g[k] = sum / n;
        }
    }
}

pub(crate) fn bake(
    spec: &ContinentSpec,
    water_img: &image::GrayImage,
    dry_img: &image::GrayImage,
    seed: u64,
) -> Grids {
    let (w, h) = (spec.size_px[0] as usize, spec.size_px[1] as usize);
    let n = w * h;
    let water: Vec<u8> = water_img.as_raw().iter().map(|&v| v.min(2)).collect();
    let land: Vec<bool> = water.iter().map(|&v| v == 0).collect();
    let is_water: Vec<bool> = land.iter().map(|&l| !l).collect();
    let to_water = distance_to(&is_water, w, h);
    let to_land = distance_to(&land, w, h);
    let coast: Vec<f32> = (0..n)
        .map(|k| {
            if land[k] {
                to_water[k] - 0.5
            } else {
                -(to_land[k] - 0.5)
            }
        })
        .collect();

    let m = spec.m_per_px;
    // How far each cell is from a river (map px), for the valleys they wear.
    let mut on_river = vec![false; n];
    for river in &spec.rivers {
        let pts: Vec<DVec2> = river.points.iter().map(|p| DVec2::from_array(*p)).collect();
        for p in crate::lines::densify(&pts) {
            let (i, j) = (p.x as isize, p.y as isize);
            if i >= 0 && j >= 0 && (i as usize) < w && (j as usize) < h {
                on_river[j as usize * w + i as usize] = true;
            }
        }
    }
    let to_river = distance_to(&on_river, w, h);
    let valley: Vec<f32> = to_river
        .iter()
        .map(|&d| crate::smoothstep(0.0, 14.0, d as f64) as f32)
        .collect();
    let home = DVec2::from_array(spec.home_px);
    let regions = &spec.regions;
    let nr = regions.len();
    // Per cell: region weights → params, then height. Rows in parallel.
    struct Cell {
        height: f32,
        rough: f32,
        mountain: f32,
        wet: f32,
        arid: f32,
        forest: f32,
        region: u8,
        region2: u8,
        share2: u8,
    }
    let mut cells: Vec<Cell> = (0..n)
        .map(|_| Cell {
            height: 0.0,
            rough: 0.0,
            mountain: 0.0,
            wet: 0.0,
            arid: 0.0,
            forest: 0.0,
            region: 0,
            region2: 0,
            share2: 0,
        })
        .collect();
    let (dw, dh) = (dry_img.width() as f64, dry_img.height() as f64);
    let dry_at = |px: DVec2| -> f32 {
        let x = (px.x / w as f64 * dw).clamp(0.0, dw - 1.0) as u32;
        let y = (px.y / h as f64 * dh).clamp(0.0, dh - 1.0) as u32;
        dry_img.get_pixel(x, y).0[0] as f32 / 255.0
    };
    engine_core::tasks::par_chunks_mut(&mut cells, w * 16, |chunk_i, chunk| {
        let mut dist = vec![0.0f64; nr];
        for (o, cell) in chunk.iter_mut().enumerate() {
            let k = chunk_i * w * 16 + o;
            let (i, j) = (k % w, k / w);
            let px = DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
            // Borders wander, as a coast or a watershed does, instead of Voronoi's straight
            // lines.
            let warp = DVec2::new(
                fbm2(px.x / 70.0, px.y / 70.0, seed + 11, 4, 2.0, 0.5) as f64,
                fbm2(px.x / 70.0, px.y / 70.0, seed + 12, 4, 2.0, 0.5) as f64,
            ) * 22.0;
            let q = px + warp;
            let mut best = (f64::MAX, 0usize);
            let mut next = (f64::MAX, 0usize);
            for (r, region) in regions.iter().enumerate() {
                let d = region
                    .seeds
                    .iter()
                    .map(|s| q.distance_squared(DVec2::from_array(*s)))
                    .fold(f64::MAX, f64::min)
                    .sqrt();
                dist[r] = d;
                if d < best.0 {
                    next = best;
                    best = (d, r);
                } else if d < next.0 {
                    next = (d, r);
                }
            }
            let w2 = if next.0 < f64::MAX {
                (-(next.0 - best.0) / 12.0).exp()
            } else {
                0.0
            };
            // Soft borders about 3 km wide.
            let (mut wsum, mut p) = (0.0, [0.0f64; 8]);
            for (r, region) in regions.iter().enumerate() {
                let wgt = (-(dist[r] - best.0) / 12.0).exp();
                if wgt < 1e-3 {
                    continue;
                }
                wsum += wgt;
                for (slot, v) in p.iter_mut().zip([
                    region.base_m,
                    region.relief_m,
                    region.rough_m,
                    region.mountain,
                    region.arid,
                    region.forest,
                    region.wet,
                    0.0,
                ]) {
                    *slot += v * wgt;
                }
            }
            for v in &mut p {
                *v /= wsum;
            }
            let [base, relief, rough, mountain, arid, forest, wet, _] = p;
            let world = -(px - home) * m;
            let (x, z) = (world.x, world.y);
            let c = coast[k] as f64;
            let height = if c > 0.0 {
                // Land rises from the coast over a few km (sooner and higher in mountains).
                let ramp = 6.0 + 30.0 * mountain;
                let inland = smoothstep(0.0, ramp, c);
                let swell = fbm2(x / 14_000.0, z / 14_000.0, seed + 1, 4, 2.0, 0.5) as f64;
                // Hills on warped noise (long ridges and winding hollows), and sharper ridges
                // where the region is mountainous.
                let wx = x + 2_500.0 * fbm2(x / 9_000.0, z / 9_000.0, seed + 6, 3, 2.0, 0.5) as f64;
                let wz = z + 2_500.0 * fbm2(x / 9_000.0, z / 9_000.0, seed + 7, 3, 2.0, 0.5) as f64;
                let hills = fbm2(wx / 3_500.0, wz / 3_500.0, seed + 2, 6, 2.0, 0.5) as f64;
                let crests = ridged2(wx / 1_800.0, wz / 1_800.0, seed + 8, 4) as f64;
                let ridge = ridged2(x / 9_000.0, z / 9_000.0, seed + 3, 5) as f64;
                let mut h0 = base * (1.0 + 0.35 * swell)
                    + relief
                        * ((1.0 - mountain) * (2.2 * hills + 0.9 * (crests - 0.45))
                            + mountain * (ridge.powf(1.5) * 1.6 - 0.3));
                // River valleys: the land sinks toward its rivers.
                h0 *= 0.3 + 0.7 * valley[k] as f64;
                h0 *= inland;
                // Swamps lie at the water's level.
                let low = 0.8 + 1.2 * (0.5 + 0.5 * hills);
                h0 += (low - h0) * wet.clamp(0.0, 1.0);
                h0.max(0.5)
            } else {
                // The sea: a shelf near the coast, then deeper.
                -(4.0 + (-c * 6.0).min(400.0))
            };
            *cell = Cell {
                height: height as f32,
                rough: rough as f32,
                mountain: mountain as f32,
                wet: wet as f32,
                arid: (0.65 * arid + 0.35 * dry_at(px) as f64) as f32,
                forest: forest as f32,
                region: best.1 as u8,
                region2: next.1 as u8,
                share2: (w2 / (1.0 + w2) * 510.0).round().min(255.0) as u8,
            };
        }
    });
    let mut height: Vec<f32> = cells.iter().map(|c| c.height).collect();
    // Smooth seams between regions and the warped borders' kinks (land only; the coast stays).
    for _ in 0..2 {
        blur_where(&mut height, &land, w, h);
    }
    // Lakes: each lies level with the lowest land around it, its bed deeper toward the middle.
    let mut done = vec![false; n];
    for start in 0..n {
        if water[start] != 2 || done[start] {
            continue;
        }
        let mut comp = vec![start];
        done[start] = true;
        let mut shore = f32::MAX;
        let mut q = 0;
        while q < comp.len() {
            let k = comp[q];
            q += 1;
            let (i, j) = (k % w, k / w);
            for (di, dj) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                let (ii, jj) = (i as isize + di, j as isize + dj);
                if ii < 0 || jj < 0 || ii >= w as isize || jj >= h as isize {
                    continue;
                }
                let kk = jj as usize * w + ii as usize;
                if water[kk] == 2 && !done[kk] {
                    done[kk] = true;
                    comp.push(kk);
                } else if water[kk] == 0 {
                    shore = shore.min(height[kk]);
                }
            }
        }
        let level = if shore == f32::MAX { 1.0 } else { shore - 0.5 };
        for &k in &comp {
            height[k] = level - (3.0 + (-coast[k] * 4.0).min(30.0));
        }
    }
    Grids {
        w,
        h,
        rough: cells.iter().map(|c| c.rough).collect(),
        mountain: cells.iter().map(|c| c.mountain).collect(),
        wet: cells.iter().map(|c| c.wet).collect(),
        arid: cells.iter().map(|c| c.arid).collect(),
        forest: cells.iter().map(|c| c.forest).collect(),
        region: cells.iter().map(|c| c.region).collect(),
        region2: cells.iter().map(|c| c.region2).collect(),
        share2: cells.iter().map(|c| c.share2).collect(),
        height,
        water,
        coast,
    }
}
