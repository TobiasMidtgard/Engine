//! The continent as a drawn map: coastlines and lake shores as closed rings, rivers and roads
//! as lines, places and region labels as marks, all in world X/Z meters (home frame), for a
//! world map screen to ink on parchment (`continent.outline` API).
//!
//! Shores are traced from the baked water grid with marching squares between map pixel
//! centers (the way contour lines are drawn), then thinned with Douglas-Peucker to the asked
//! tolerance. Only the painted map is traced (inside the parchment frame), so every coast ring
//! closes: fill the coast rings even-odd for the land (inland seas and lagoons come out as
//! holes), then the lakes over it.

use std::collections::HashMap;

use engine_core::math::DVec2;
use serde::Serialize;

use crate::Continent;

/// The continent's map, world X/Z meters.
#[derive(Debug, Clone, Serialize)]
pub struct MapOutline {
    /// The painted map's corners (min, max), world X/Z: north is +Z, east is -X.
    pub bounds: [[f64; 2]; 2],
    /// Where land meets the sea: closed rings (last point not repeated). Fill even-odd.
    pub coasts: Vec<Vec<[f64; 2]>>,
    /// Lake shores: closed rings.
    pub lakes: Vec<Vec<[f64; 2]>>,
    /// Rivers, source to mouth.
    pub rivers: Vec<MapLine>,
    pub roads: Vec<MapLine>,
    /// Cities, waystations, dungeons, gates and region labels.
    pub places: Vec<MapMark>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapLine {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub points: Vec<[f64; 2]>,
    /// Widest along it, m.
    pub width_m: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapMark {
    pub id: String,
    pub name: String,
    /// `city`, `waystation`, `dungeon`, `gate`, `region`, ...
    pub kind: String,
    pub at: [f64; 2],
}

/// The parchment frame left untraced, map pixels (as in the bake).
const FRAME: i32 = 24;
/// Rings smaller than this many square map pixels are left off (specks of the painting).
const MIN_RING_PX2: f64 = 3.0;

impl Continent {
    /// The map as lines and rings, thinned so no drawn point is farther than `tolerance_m`
    /// from the traced shore or line.
    pub fn outline(&self, tolerance_m: f64) -> MapOutline {
        let g = &self.grids;
        let m = self.spec.m_per_px;
        let tol_px = (tolerance_m / m).max(0.05);
        let world = |p: DVec2| {
            let w = (DVec2::from_array(self.spec.home_px) - p) * m;
            [w.x, w.y]
        };
        let rings = |is: &dyn Fn(u8) -> bool| -> Vec<Vec<[f64; 2]>> {
            let (w, h) = (g.w as i32, g.h as i32);
            let solid = |i: i32, j: i32| {
                i >= FRAME
                    && j >= FRAME
                    && i < w - FRAME
                    && j < h - FRAME
                    && is(g.water[(j * w + i) as usize])
            };
            trace(w, h, &solid)
                .into_iter()
                .filter(|r| ring_area(r).abs() >= MIN_RING_PX2)
                .map(|r| simplify_ring(&r, tol_px).into_iter().map(world).collect())
                .filter(|r: &Vec<[f64; 2]>| r.len() >= 3)
                .collect()
        };
        let line = |l: &crate::Line| MapLine {
            id: l.id.clone(),
            name: l.name.clone(),
            kind: l.kind.clone(),
            points: simplify_open(&l.points, tolerance_m)
                .into_iter()
                .map(|p| [p.x, p.y])
                .collect(),
            width_m: l.widths.iter().copied().fold(0.0, f64::max),
        };
        let (a, b) = (
            world(DVec2::splat(FRAME as f64)),
            world(DVec2::new(
                (g.w as i32 - FRAME) as f64,
                (g.h as i32 - FRAME) as f64,
            )),
        );
        MapOutline {
            bounds: [
                [a[0].min(b[0]), a[1].min(b[1])],
                [a[0].max(b[0]), a[1].max(b[1])],
            ],
            coasts: rings(&|w| w != 1),
            lakes: rings(&|w| w == 2),
            rivers: self.rivers.iter().map(line).collect(),
            roads: self.roads.iter().map(line).collect(),
            places: self
                .places
                .iter()
                .map(|p| MapMark {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    kind: p.kind.clone(),
                    at: [p.at.x, p.at.y],
                })
                .collect(),
        }
    }
}

/// Marching squares over a `w` x `h` grid of samples at map pixel centers: the closed rings
/// round every patch where `solid`, in map pixels. Samples off the grid are not solid, so every
/// ring closes. A saddle (two solid corners across) joins the solid ones.
fn trace(w: i32, h: i32, solid: &dyn Fn(i32, i32) -> bool) -> Vec<Vec<DVec2>> {
    // Edge midpoints keyed in doubled coordinates: the edge between samples (i, j) and
    // (i + 1, j) is (2i + 1, 2j), between (i, j) and (i, j + 1) is (2i, 2j + 1).
    let mut next: HashMap<(i32, i32), [(i32, i32); 2]> = HashMap::new();
    let mut link = |a: (i32, i32), b: (i32, i32)| {
        for (k, o) in [(a, b), (b, a)] {
            next.entry(k)
                .and_modify(|e| e[1] = o)
                .or_insert([o, (i32::MIN, i32::MIN)]);
        }
    };
    for j in -1..h {
        for i in -1..w {
            let (c00, c10, c11, c01) = (
                solid(i, j),
                solid(i + 1, j),
                solid(i + 1, j + 1),
                solid(i, j + 1),
            );
            let top = (2 * i + 1, 2 * j);
            let right = (2 * i + 2, 2 * j + 1);
            let bottom = (2 * i + 1, 2 * j + 2);
            let left = (2 * i, 2 * j + 1);
            let case = c00 as u8 | (c10 as u8) << 1 | (c11 as u8) << 2 | (c01 as u8) << 3;
            match case {
                0 | 15 => {}
                1 | 14 => link(left, top),
                2 | 13 => link(top, right),
                4 | 11 => link(right, bottom),
                8 | 7 => link(bottom, left),
                3 | 12 => link(left, right),
                6 | 9 => link(top, bottom),
                // Saddles: the solid corners join across the middle.
                5 => {
                    link(left, bottom);
                    link(top, right);
                }
                10 => {
                    link(left, top);
                    link(right, bottom);
                }
                _ => unreachable!(),
            }
        }
    }
    let mut rings = Vec::new();
    let mut seen: std::collections::HashSet<(i32, i32)> = Default::default();
    let mut keys: Vec<(i32, i32)> = next.keys().copied().collect();
    keys.sort_unstable();
    for start in keys {
        if !seen.insert(start) {
            continue;
        }
        let mut ring = vec![start];
        let (mut prev, mut at) = (start, next[&start][0]);
        while at != start && seen.insert(at) {
            ring.push(at);
            let [a, b] = next[&at];
            let step = if a == prev { b } else { a };
            prev = at;
            at = step;
        }
        rings.push(
            ring.into_iter()
                .map(|(x, y)| DVec2::new(x as f64 * 0.5 + 0.5, y as f64 * 0.5 + 0.5))
                .collect(),
        );
    }
    rings
}

/// The ring's signed area (shoelace), in its own units squared.
fn ring_area(r: &[DVec2]) -> f64 {
    let n = r.len();
    (0..n).map(|k| r[k].perp_dot(r[(k + 1) % n])).sum::<f64>() * 0.5
}

/// Douglas-Peucker on a closed ring: split at the point farthest from the first, thin both
/// halves.
fn simplify_ring(r: &[DVec2], tol: f64) -> Vec<DVec2> {
    if r.len() < 4 {
        return r.to_vec();
    }
    let far = (1..r.len())
        .max_by(|&a, &b| {
            r[a].distance_squared(r[0])
                .total_cmp(&r[b].distance_squared(r[0]))
        })
        .unwrap_or(1);
    let mut a = simplify_open(&r[..=far], tol);
    let mut back: Vec<DVec2> = r[far..].to_vec();
    back.push(r[0]);
    let b = simplify_open(&back, tol);
    a.pop();
    a.extend_from_slice(&b[..b.len() - 1]);
    a
}

/// Douglas-Peucker on an open line: keeps its ends and every point needed so none dropped
/// lies farther than `tol` from what is kept.
fn simplify_open(p: &[DVec2], tol: f64) -> Vec<DVec2> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    let mut stack = vec![(0usize, p.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (mut worst, mut at) = (0.0, 0);
        for k in a + 1..b {
            let (q, _) = crate::lines::closest_on_segment(p[k], p[a], p[b]);
            let d = q.distance(p[k]);
            if d > worst {
                (worst, at) = (d, k);
            }
        }
        if worst > tol {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    p.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_patch_is_one_closed_ring_round_it() {
        let solid = |i: i32, j: i32| (2..5).contains(&i) && (3..6).contains(&j);
        let rings = trace(10, 10, &solid);
        assert_eq!(rings.len(), 1);
        // 3 x 3 samples: the ring runs half a sample outside their centers, corners cut.
        let area = ring_area(&rings[0]).abs();
        assert!((area - 8.5).abs() < 1e-9, "{area}");
        let thin = simplify_ring(&rings[0], 0.01);
        assert_eq!(thin.len(), 8, "{thin:?}");
    }

    #[test]
    fn a_patch_with_a_hole_has_two_rings() {
        let solid = |i: i32, j: i32| (1..8).contains(&i) && (1..8).contains(&j) && (i, j) != (4, 4);
        assert_eq!(trace(10, 10, &solid).len(), 2);
    }
}
