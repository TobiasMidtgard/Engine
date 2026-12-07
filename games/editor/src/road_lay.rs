//! Laying a road along the ground: the cheapest way over the baked continent's landform
//! between a road's ends (and the places it passes through), where steep stretches cost much
//! more than their length and the sea and lakes can't be crossed. This is the anisotropic
//! shortest path of Galin et al., "Procedural Generation of Roads" (Eurographics 2010): a grid
//! with a k = 3 neighbourhood (32 directions, 18.5° apart, rather than 8-connectivity's 45°,
//! which climbs straight up a hill), a hard-to-pass grade limit, and a bridge cost for rivers.
//! Switchbacks come out of the grade limit by themselves. The grid path is then pulled
//! straight wherever a straight line keeps under the limit, so the road gets long legs and
//! sharp hairpins rather than a staircase of cells.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use engine_continent::{Continent, Water};
use glam::DVec2;

/// What the road may do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Steepest grade wanted (0.10 = 10 %); steeper stretches are taken only to avoid a much
    /// longer way round.
    pub max_grade: f64,
    /// Grid cell, m.
    pub cell_m: f64,
    /// What a river crossing costs, in meters of road.
    pub bridge_m: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_grade: 0.10,
            cell_m: 60.0,
            bridge_m: 600.0,
        }
    }
}

/// What a meter over the sea or a lake (a ferry) costs, in meters of easy road.
const FERRY: f64 = 25.0;

/// Most cells a section's grid may have (a 1400 × 1400 grid at most).
const MAX_CELLS: usize = 2_000_000;

/// The bare ground over a box of the map, one value per cell.
struct Ground {
    /// Map pixel of cell (0, 0) and the cell's size in map pixels.
    origin: [f64; 2],
    cell_px: f64,
    w: usize,
    h: usize,
    height: Vec<f32>,
    /// 0 land, 1 sea or lake, 2 a river's channel.
    water: Vec<u8>,
}

impl Ground {
    /// The ground round `along` (the old line, ends first and last), with room to go round.
    fn read(c: &Continent, along: &[[f64; 2]], lim: &Limits, m_per_px: f64) -> Self {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in along {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let span_px = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        // A third of the span each side, at least 4 km: the old line's own detours (to a pass,
        // say) are in, and ways round it too.
        let pad = (span_px * 0.35).max(4000.0 / m_per_px);
        let mut cell_px = lim.cell_m / m_per_px;
        let lo = [lo[0] - pad, lo[1] - pad];
        let hi = [hi[0] + pad, hi[1] + pad];
        let size = |cell: f64| {
            (
                ((hi[0] - lo[0]) / cell).ceil() as usize + 1,
                ((hi[1] - lo[1]) / cell).ceil() as usize + 1,
            )
        };
        let (mut w, mut h) = size(cell_px);
        while w * h > MAX_CELLS {
            cell_px *= 1.25;
            (w, h) = size(cell_px);
        }
        let mut height = vec![0.0f32; w * h];
        let mut water = vec![0u8; w * h];
        for j in 0..h {
            for i in 0..w {
                let px = [lo[0] + i as f64 * cell_px, lo[1] + j as f64 * cell_px];
                let p = c.to_world(DVec2::from_array(px));
                let f = c.fields(p.x, p.y);
                let k = j * w + i;
                // The landform without its detail below a map pixel: cuttings and embankments
                // take that out when the game lays the road; the passes and valleys stay.
                height[k] = f.height_m as f32;
                water[k] = match f.water {
                    Water::Land if f.river > 0.3 => 2,
                    Water::Land => 0,
                    _ => 1,
                };
            }
        }
        // Rivers drawn along their whole line (a cell's sample misses a narrow one): the four
        // cells round each of a river's points, so no step can jump it unseen.
        for r in &c.rivers {
            for q in &r.points {
                let px = c.to_map(*q);
                let x = (px.x - lo[0]) / cell_px;
                let y = (px.y - lo[1]) / cell_px;
                if x < 0.0 || y < 0.0 || x >= (w - 1) as f64 || y >= (h - 1) as f64 {
                    continue;
                }
                let (i, j) = (x as usize, y as usize);
                for k in [
                    j * w + i,
                    j * w + i + 1,
                    (j + 1) * w + i,
                    (j + 1) * w + i + 1,
                ] {
                    if water[k] == 0 {
                        water[k] = 2;
                    }
                }
            }
        }
        Self {
            origin: lo,
            cell_px,
            w,
            h,
            height,
            water,
        }
    }

    fn cell_of(&self, px: [f64; 2]) -> (usize, usize) {
        let i = ((px[0] - self.origin[0]) / self.cell_px).round();
        let j = ((px[1] - self.origin[1]) / self.cell_px).round();
        (
            (i.max(0.0) as usize).min(self.w - 1),
            (j.max(0.0) as usize).min(self.h - 1),
        )
    }

    fn px_of(&self, k: usize) -> [f64; 2] {
        [
            self.origin[0] + (k % self.w) as f64 * self.cell_px,
            self.origin[1] + (k / self.w) as f64 * self.cell_px,
        ]
    }

    /// Height between cells (bilinear), at a map pixel.
    fn height_at(&self, px: [f64; 2]) -> f64 {
        let x = ((px[0] - self.origin[0]) / self.cell_px).clamp(0.0, (self.w - 1) as f64);
        let y = ((px[1] - self.origin[1]) / self.cell_px).clamp(0.0, (self.h - 1) as f64);
        let (i, j) = ((x as usize).min(self.w - 2), (y as usize).min(self.h - 2));
        let (fx, fy) = (x - i as f64, y - j as f64);
        let at = |i: usize, j: usize| f64::from(self.height[j * self.w + i]);
        let top = at(i, j) * (1.0 - fx) + at(i + 1, j) * fx;
        let bottom = at(i, j + 1) * (1.0 - fx) + at(i + 1, j + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    fn water_at(&self, px: [f64; 2]) -> u8 {
        let (i, j) = self.cell_of(px);
        self.water[j * self.w + i]
    }
}

/// The k = 3 neighbourhood: every step (i, j) in [-3, 3]² with gcd(|i|, |j|) = 1.
fn mask() -> Vec<(i32, i32)> {
    fn gcd(a: i32, b: i32) -> i32 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let mut out = Vec::new();
    for j in -3i32..=3 {
        for i in -3i32..=3 {
            if (i, j) != (0, 0) && gcd(i.abs(), j.abs()) == 1 {
                out.push((i, j));
            }
        }
    }
    out
}

/// What `len_m` of road at `grade` costs, in meters of easy road.
pub fn cost(len_m: f64, grade: f64, max_grade: f64) -> f64 {
    let g = grade.abs() / max_grade;
    if g <= 1.0 {
        len_m * (1.0 + g * g)
    } else {
        // Past the limit: worth a way round up to ~20 times as long.
        len_m * (2.0 + 40.0 * (g - 1.0))
    }
}

#[derive(PartialEq)]
struct Open(f64, usize);
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.partial_cmp(&self.0).unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// The grid path from `a` to `b` (map pixels), A* over the cost above.
fn grid_path(
    g: &Ground,
    a: [f64; 2],
    b: [f64; 2],
    lim: &Limits,
    m_per_px: f64,
) -> Option<Vec<usize>> {
    let (ai, aj) = g.cell_of(a);
    let (bi, bj) = g.cell_of(b);
    let (start, goal) = (aj * g.w + ai, bj * g.w + bi);
    let cell_m = g.cell_px * m_per_px;
    let steps: Vec<(i32, i32, f64)> = mask()
        .into_iter()
        .map(|(i, j)| (i, j, f64::from(i * i + j * j).sqrt() * cell_m))
        .collect();
    // Ends may sit on water (a harbour, a raft city): their own few cells are allowed.
    let near_end = |k: usize| {
        let (i, j) = ((k % g.w) as i64, (k / g.w) as i64);
        let d = |x: usize, y: usize| (i - x as i64).abs().max((j - y as i64).abs());
        d(ai, aj) <= 3 || d(bi, bj) <= 3
    };
    let goal_px = g.px_of(goal);
    let h = |k: usize| {
        let p = g.px_of(k);
        ((p[0] - goal_px[0]).hypot(p[1] - goal_px[1])) * m_per_px
    };
    let n = g.w * g.h;
    let mut best = vec![f64::INFINITY; n];
    let mut from = vec![u32::MAX; n];
    let mut open = BinaryHeap::new();
    best[start] = 0.0;
    open.push(Open(h(start), start));
    while let Some(Open(f, k)) = open.pop() {
        if k == goal {
            break;
        }
        if f - h(k) > best[k] + 1e-6 {
            continue;
        }
        let (i, j) = ((k % g.w) as i32, (k / g.w) as i32);
        let hk = f64::from(g.height[k]);
        for &(di, dj, len) in &steps {
            let (ni, nj) = (i + di, j + dj);
            if ni < 0 || nj < 0 || ni >= g.w as i32 || nj >= g.h as i32 {
                continue;
            }
            let nk = nj as usize * g.w + ni as usize;
            // The step's middle too: a long step mustn't jump a ridge or a lake.
            let mid = [
                g.origin[0] + (f64::from(i) + f64::from(di) * 0.5) * g.cell_px,
                g.origin[1] + (f64::from(j) + f64::from(dj) * 0.5) * g.cell_px,
            ];
            let wet = (g.water[nk] == 1 || g.water_at(mid) == 1) && !near_end(nk);
            let hm = g.height_at(mid);
            let hn = f64::from(g.height[nk]);
            let grade = ((hm - hk).abs().max((hn - hm).abs())) / (len * 0.5);
            let mut c = if wet {
                // A ferry: only where there's no way round.
                len * FERRY
            } else {
                cost(len, grade, lim.max_grade)
            };
            if g.water[k] != 2 && (g.water[nk] == 2 || g.water_at(mid) == 2) {
                c += lim.bridge_m;
            }
            let nb = best[k] + c;
            if nb < best[nk] {
                best[nk] = nb;
                from[nk] = k as u32;
                open.push(Open(nb + h(nk), nk));
            }
        }
    }
    if !best[goal].is_finite() {
        return None;
    }
    let mut path = vec![goal];
    let mut k = goal;
    while k != start {
        k = from[k] as usize;
        path.push(k);
    }
    path.reverse();
    Some(path)
}

/// The steepest grade on a straight line `a`–`b` over the ground (over windows of two cells),
/// and whether it crosses the sea or a lake, and how many rivers.
fn line_check(g: &Ground, a: [f64; 2], b: [f64; 2], m_per_px: f64) -> (f64, bool, usize) {
    let len_px = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = ((len_px / g.cell_px).ceil() as usize).max(1);
    let step_m = len_px * m_per_px / n as f64;
    let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let hs: Vec<f64> = (0..=n)
        .map(|s| g.height_at(at(s as f64 / n as f64)))
        .collect();
    let mut steepest = 0.0f64;
    for s in 0..n {
        let s2 = (s + 2).min(n);
        let run = step_m * (s2 - s) as f64;
        steepest = steepest.max((hs[s2] - hs[s]).abs() / run);
    }
    let mut wet = false;
    let mut rivers = 0;
    let mut in_river = false;
    for s in 1..n {
        match g.water_at(at(s as f64 / n as f64)) {
            1 => wet = true,
            2 => {
                if !in_river {
                    rivers += 1;
                }
                in_river = true;
            }
            _ => in_river = false,
        }
    }
    (steepest, wet, rivers)
}

/// The grid path pulled straight: from each corner, the farthest later corner a straight line
/// reaches without going steeper than the path itself there (or the limit), into water, or
/// over more rivers.
fn pull_straight(g: &Ground, path: &[[f64; 2]], lim: &Limits, m_per_px: f64) -> Vec<[f64; 2]> {
    if path.len() <= 2 {
        return path.to_vec();
    }
    // The path's own steepest grade and rivers from corner to corner, to compare against.
    let seg: Vec<(f64, bool, usize)> = path
        .windows(2)
        .map(|w| line_check(g, w[0], w[1], m_per_px))
        .collect();
    let mut out = vec![path[0]];
    let mut i = 0;
    while i + 1 < path.len() {
        let mut best = i + 1;
        let mut worst = seg[i].0;
        let mut rivers = seg[i].2;
        let mut wet_ok = seg[i].1;
        let mut misses = 0;
        let mut j = i + 2;
        while j < path.len() && j <= i + 400 && misses < 40 {
            worst = worst.max(seg[j - 1].0);
            rivers += seg[j - 1].2;
            wet_ok |= seg[j - 1].1;
            let (steep, wet, r) = line_check(g, path[i], path[j], m_per_px);
            let allowed = worst.max(lim.max_grade) + 0.005;
            if steep <= allowed && (!wet || wet_ok) && r <= rivers {
                best = j;
                misses = 0;
            } else {
                misses += 1;
            }
            j += 1;
        }
        out.push(path[best]);
        i = best;
    }
    out
}

/// A road laid along the ground between `points`' ends, through every point in `keep` (indexes
/// of points that must stay, such as places on the way), as new road points in map pixels.
pub fn lay(
    c: &Continent,
    points: &[[f64; 2]],
    keep: &[usize],
    lim: &Limits,
    m_per_px: f64,
) -> Result<Vec<[f64; 2]>, String> {
    if points.len() < 2 {
        return Err("a road needs two ends".into());
    }
    let mut anchors: Vec<usize> = keep.to_vec();
    anchors.push(0);
    anchors.push(points.len() - 1);
    anchors.sort_unstable();
    anchors.dedup();
    let mut out: Vec<[f64; 2]> = vec![points[0]];
    for w in anchors.windows(2) {
        let (a, b) = (points[w[0]], points[w[1]]);
        let g = Ground::read(c, &points[w[0]..=w[1]], lim, m_per_px);
        let path =
            grid_path(&g, a, b, lim, m_per_px).ok_or_else(|| "no way between them".to_string())?;
        let mut pts: Vec<[f64; 2]> = path.iter().map(|&k| g.px_of(k)).collect();
        // The ends exactly where they were (on their places).
        pts[0] = a;
        let last = pts.len() - 1;
        pts[last] = b;
        let straight = pull_straight(&g, &pts, lim, m_per_px);
        out.extend(straight.into_iter().skip(1));
    }
    Ok(out
        .into_iter()
        .map(|p| p.map(|v| (v * 100.0).round() / 100.0))
        .collect())
}

/// How many times a polyline (map pixels) crosses the baked rivers.
pub fn river_crossings(c: &Continent, points: &[[f64; 2]]) -> usize {
    fn cross(a: DVec2, b: DVec2, p: DVec2, q: DVec2) -> bool {
        let d = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
        let (d1, d2) = (d(p, q, a), d(p, q, b));
        let (d3, d4) = (d(a, b, p), d(a, b, q));
        d1 * d2 < 0.0 && d3 * d4 < 0.0
    }
    let pts: Vec<DVec2> = points
        .iter()
        .map(|p| c.to_world(DVec2::from_array(*p)))
        .collect();
    let mut n = 0;
    for r in &c.rivers {
        for s in r.points.windows(2) {
            for w in pts.windows(2) {
                if cross(w[0], w[1], s[0], s[1]) {
                    n += 1;
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steep_costs_more_than_long() {
        // 100 m at twice the limit costs more than a 2 km way round at the limit.
        assert!(cost(100.0, 0.20, 0.10) > cost(2000.0, 0.10, 0.10));
        assert!((cost(100.0, 0.0, 0.10) - 100.0).abs() < 1e-9);
        assert_eq!(mask().len(), 32);
    }

    /// The steep roads laid along the ground, before and after, as the game lays them:
    /// `cargo test -p editor --release -- --ignored lay_the_steep_roads --nocapture`.
    #[test]
    #[ignore]
    fn lay_the_steep_roads() {
        use crate::continent::{self, Source};
        use crate::road_ui::Measure;
        let dir =
            continent::dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        let src = Source::load(&dir).unwrap();
        let (water, dry) = src.masks().unwrap();
        let c = Continent::bake(src.spec.clone(), &water, &dry).unwrap();
        let m = src.spec.m_per_px;
        let report = |c: &Continent, i: usize| {
            let r = Measure::of_road(c, i);
            let st = r.stats;
            format!(
                "{:>5.1} km up {:>5.0} m steepest {:>3.0}% >12%: {:>4.1} km cart {:>4.1} h, {} pts, {} bridges",
                st.length_m / 1000.0,
                st.up_m,
                st.steepest.abs() * 100.0,
                st.cart_steep_m / 1000.0,
                st.cart_h,
                r.points,
                r.bridges
            )
        };
        let only = std::env::var("LAY_ROADS").unwrap_or_default();
        for (i, road) in src.spec.roads.iter().enumerate() {
            if !only.is_empty() && !only.split(',').any(|o| o == road.id) {
                continue;
            }
            let keep: Vec<usize> = (1..road.points.len() - 1)
                .filter(|&k| {
                    src.spec.places.iter().any(|p| {
                        (p.at[0] - road.points[k][0]).hypot(p.at[1] - road.points[k][1]) < 0.05
                    })
                })
                .collect();
            let t = std::time::Instant::now();
            let new = match lay(&c, &road.points, &keep, &Limits::default(), m) {
                Ok(n) => n,
                Err(e) => {
                    println!("{:<14} {e}", road.id);
                    continue;
                }
            };
            let mut spec = src.spec.clone();
            spec.roads[i].points = new;
            let c2 = Continent::bake(spec, &water, &dry).unwrap();
            println!("{:<14} old {}", road.id, report(&c, i));
            println!(
                "{:<14} new {}  ({:.1} s)",
                road.id,
                report(&c2, i),
                t.elapsed().as_secs_f64()
            );
        }
    }
}
