//! Journeys over the continent's roads ([`crate::continent`]): the road graph (roads meet where
//! they share a point, and towns sit on the points that repeat their coordinates), the shortest
//! way between two places, and what travelling it takes: a height profile from the game's own
//! bake, climb, steepest grades, hours on foot (Tobler's hiking function), by cart and on
//! horseback, the places on the way and off it, and the regions crossed.
//!
//! Speeds: Tobler (1993) W = 6·exp(−3.5·|S + 0.05|) km/h, 5 km/h on the flat, 6 km/h at −5%,
//! ×3/5 off a path, ×5/4 on horseback. A loaded wagon (ox or horse) about 3 km/h on the flat
//! and 16 to 32 km a day; on foot 24 to 40 km a day (Altierrapedia's transport speeds; Boyer's
//! 14th-century records via medievalists.net give about 30 miles a day on foot).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use engine_continent::spec::{ContinentSpec, RegionSpec};

use crate::continent::{self, Source};

/// Tobler's walking speed on a grade (rise over run), km/h.
pub fn tobler_kmh(grade: f64) -> f64 {
    6.0 * (-3.5 * (grade + 0.05).abs()).exp()
}

/// Walking speed for the hours: Tobler's, but never under a scramble's 0.5 km/h (past about
/// 60% the formula runs to nothing; such ground is a cliff and is reported as one).
pub fn walk_kmh(grade: f64) -> f64 {
    tobler_kmh(grade).max(0.5)
}

/// A loaded cart's speed on a grade, km/h: 3 on the flat, slowed as a walker is, and down to a
/// crawl past 12% (oxen and brakes).
pub fn cart_kmh(grade: f64) -> f64 {
    let v = 3.0 * tobler_kmh(grade) / tobler_kmh(0.0);
    if grade.abs() > CART_STEEP {
        v.clamp(0.3, 1.0)
    } else {
        v
    }
}

/// Steeper than this a loaded cart struggles (12%).
pub const CART_STEEP: f64 = 0.12;
/// Steeper than this over 200 m, the road climbs a cliff (50%).
pub const CLIFF: f64 = 0.5;
/// A day's travel at most, km: on foot and by cart.
pub const DAY_FOOT_KM: f64 = 40.0;
pub const DAY_CART_KM: f64 = 32.0;
/// A road ends within this of a town (map px, about 370 m) without sitting on it: it misses.
pub const MISS_PX: f64 = 3.0;

/// Roads as a graph: nodes are road points (shared points join roads), edges their segments.
#[derive(Debug, Default)]
pub struct Graph {
    pub nodes: Vec<[f64; 2]>,
    /// Per node: (other node, length in map px, road index).
    pub edges: Vec<Vec<(usize, f64, usize)>>,
}

fn key(p: [f64; 2]) -> (i64, i64) {
    ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64)
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

impl Graph {
    pub fn build(spec: &ContinentSpec) -> Self {
        let mut g = Graph::default();
        let mut index: HashMap<(i64, i64), usize> = HashMap::new();
        let mut node = |g: &mut Graph, p: [f64; 2]| -> usize {
            *index.entry(key(p)).or_insert_with(|| {
                g.nodes.push(p);
                g.edges.push(Vec::new());
                g.nodes.len() - 1
            })
        };
        for (ri, r) in spec.roads.iter().enumerate() {
            for w in r.points.windows(2) {
                let (a, b) = (node(&mut g, w[0]), node(&mut g, w[1]));
                let d = dist(w[0], w[1]);
                g.edges[a].push((b, d, ri));
                g.edges[b].push((a, d, ri));
            }
        }
        g
    }

    /// The node nearest a point and how far it is (map px).
    pub fn nearest(&self, p: [f64; 2]) -> Option<(usize, f64)> {
        self.nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (i, dist(*n, p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Shortest path between two nodes (by length): the nodes and each step's road.
    pub fn path(&self, from: usize, to: usize) -> Option<(Vec<usize>, Vec<usize>)> {
        let n = self.nodes.len();
        let mut best = vec![f64::INFINITY; n];
        let mut prev: Vec<Option<(usize, usize)>> = vec![None; n];
        let mut heap = BinaryHeap::new();
        best[from] = 0.0;
        heap.push(Reverse(((0.0f64).to_bits(), from)));
        while let Some(Reverse((d, i))) = heap.pop() {
            let d = f64::from_bits(d);
            if d > best[i] {
                continue;
            }
            if i == to {
                break;
            }
            for &(j, len, road) in &self.edges[i] {
                let nd = d + len;
                if nd < best[j] {
                    best[j] = nd;
                    prev[j] = Some((i, road));
                    heap.push(Reverse((nd.to_bits(), j)));
                }
            }
        }
        if !best[to].is_finite() {
            return None;
        }
        let (mut nodes, mut roads) = (vec![to], Vec::new());
        let mut at = to;
        while let Some((p, road)) = prev[at] {
            nodes.push(p);
            roads.push(road);
            at = p;
        }
        nodes.reverse();
        roads.reverse();
        Some((nodes, roads))
    }
}

/// A way between two places: its polyline (map px) and, per segment, its road (None off road).
#[derive(Debug, Clone, Default)]
pub struct Route {
    pub from: usize,
    pub to: usize,
    pub points: Vec<[f64; 2]>,
    pub roads: Vec<Option<usize>>,
}

impl Route {
    #[cfg(test)]
    pub fn length_px(&self) -> f64 {
        self.points.windows(2).map(|w| dist(w[0], w[1])).sum()
    }
}

/// The way from one place to another over the roads, walking from each place to its nearest
/// road point when it isn't on one.
pub fn route(spec: &ContinentSpec, g: &Graph, from: usize, to: usize) -> Option<Route> {
    let (a, b) = (spec.places.get(from)?.at, spec.places.get(to)?.at);
    let (na, _) = g.nearest(a)?;
    let (nb, _) = g.nearest(b)?;
    let (nodes, roads) = g.path(na, nb)?;
    let mut r = Route {
        from,
        to,
        ..Default::default()
    };
    r.points.push(a);
    if dist(a, g.nodes[na]) > 1e-6 {
        r.points.push(g.nodes[na]);
        r.roads.push(None);
    }
    for (k, &n) in nodes.iter().enumerate().skip(1) {
        r.points.push(g.nodes[n]);
        r.roads.push(Some(roads[k - 1]));
    }
    if dist(b, g.nodes[nb]) > 1e-6 {
        r.points.push(b);
        r.roads.push(None);
    }
    Some(r)
}

/// One point along a route.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Meters from the start.
    pub at_m: f64,
    pub px: [f64; 2],
    pub height_m: f64,
    /// On a road (not walking to or from one).
    pub road: bool,
    /// Under water (sea or lake) as the bake has it.
    pub wet: bool,
}

/// Points every `step_m` along a route with the ground's height there.
pub fn samples(
    route: &Route,
    m_per_px: f64,
    step_m: f64,
    ground: impl Fn([f64; 2]) -> (f64, bool),
) -> Vec<Sample> {
    let mut out = Vec::new();
    let mut base = 0.0;
    for (k, w) in route.points.windows(2).enumerate() {
        let len = dist(w[0], w[1]) * m_per_px;
        let n = (len / step_m).ceil().max(1.0) as usize;
        let first = if k == 0 { 0 } else { 1 };
        for s in first..=n {
            let t = s as f64 / n as f64;
            let px = [
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ];
            let (height_m, wet) = ground(px);
            out.push(Sample {
                at_m: base + len * t,
                px,
                height_m,
                road: route.roads.get(k).copied().flatten().is_some(),
                wet,
            });
        }
        base += len;
    }
    out
}

/// What a route takes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub length_m: f64,
    pub up_m: f64,
    pub down_m: f64,
    pub low_m: f64,
    pub high_m: f64,
    /// Steepest grade over 200 m (signed, + uphill in the route's direction) and where.
    pub steepest: f64,
    pub steepest_at_m: f64,
    /// Meters steeper than a loaded cart likes, and steeper than a cliff.
    pub cart_steep_m: f64,
    pub cliff_m: f64,
    /// Meters under water.
    pub wet_m: f64,
    pub foot_h: f64,
    pub cart_h: f64,
    pub horse_h: f64,
}

/// The grade at each sample over a window of about `window_m`.
pub fn grades(s: &[Sample], window_m: f64) -> Vec<f64> {
    let n = s.len();
    (0..n)
        .map(|i| {
            let mut j = i;
            while j + 1 < n && s[j].at_m - s[i].at_m < window_m {
                j += 1;
            }
            let run = s[j].at_m - s[i].at_m;
            if run > 1e-6 {
                (s[j].height_m - s[i].height_m) / run
            } else {
                0.0
            }
        })
        .collect()
}

pub fn stats(s: &[Sample]) -> Stats {
    let mut st = Stats {
        low_m: f64::INFINITY,
        high_m: f64::NEG_INFINITY,
        ..Default::default()
    };
    if s.is_empty() {
        return Stats::default();
    }
    let g = grades(s, 200.0);
    for (i, p) in s.iter().enumerate() {
        st.low_m = st.low_m.min(p.height_m);
        st.high_m = st.high_m.max(p.height_m);
        if g[i].abs() > st.steepest.abs() {
            st.steepest = g[i];
            st.steepest_at_m = p.at_m;
        }
        let Some(q) = s.get(i + 1) else {
            continue;
        };
        let run = q.at_m - p.at_m;
        let rise = q.height_m - p.height_m;
        if rise > 0.0 {
            st.up_m += rise;
        } else {
            st.down_m -= rise;
        }
        let grade = if run > 1e-6 { rise / run } else { 0.0 };
        let off = if q.road { 1.0 } else { 0.6 };
        let km = run / 1000.0;
        st.foot_h += km / (walk_kmh(grade) * off);
        st.cart_h += km / (cart_kmh(grade) * off);
        st.horse_h += km / (walk_kmh(grade) * 1.25 * off);
        if g[i].abs() > CART_STEEP {
            st.cart_steep_m += run;
        }
        if g[i].abs() > CLIFF {
            st.cliff_m += run;
        }
        if q.wet {
            st.wet_m += run;
        }
    }
    st.length_m = s.last().map_or(0.0, |l| l.at_m);
    st
}

/// A place on the way (within `on_m` of it) or near it: where along, and how far off.
#[derive(Debug, Clone, PartialEq)]
pub struct Near {
    pub place: usize,
    pub at_m: f64,
    pub off_m: f64,
}

/// Places along a route (off by less than `on_m`) and near it (less than `near_m`), in order.
pub fn places_by(
    spec: &ContinentSpec,
    s: &[Sample],
    on_m: f64,
    near_m: f64,
) -> (Vec<Near>, Vec<Near>) {
    let (mut on, mut near) = (Vec::new(), Vec::new());
    for (i, p) in spec.places.iter().enumerate() {
        if p.kind == "region" {
            continue;
        }
        let Some((at_m, off_m)) = s
            .iter()
            .map(|q| (q.at_m, dist(q.px, p.at) * spec.m_per_px))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        else {
            continue;
        };
        let n = Near {
            place: i,
            at_m,
            off_m,
        };
        if off_m < on_m {
            on.push(n);
        } else if off_m < near_m {
            near.push(n);
        }
    }
    on.sort_by(|a, b| a.at_m.total_cmp(&b.at_m));
    near.sort_by(|a, b| a.at_m.total_cmp(&b.at_m));
    (on, near)
}

/// Where a traveller can sleep: waystations and cities.
pub fn overnight(kind: &str) -> bool {
    matches!(kind, "waystation" | "city")
}

/// The regions a route crosses, in order, with the meters in each.
pub fn regions_crossed(src: &Source, regions: &[RegionSpec], s: &[Sample]) -> Vec<(usize, f64)> {
    let mut out: Vec<(usize, f64)> = Vec::new();
    for w in s.windows(2) {
        if src.water_at(w[1].px) != 0 {
            continue;
        }
        let Some(r) = continent::region_at(regions, w[1].px) else {
            continue;
        };
        let run = w[1].at_m - w[0].at_m;
        match out.last_mut() {
            Some(last) if last.0 == r => last.1 += run,
            _ => out.push((r, run)),
        }
    }
    out
}

/// A road end that stops short of a town: road index, which end (0 first), the place, meters.
pub fn missed_towns(spec: &ContinentSpec) -> Vec<(usize, usize, usize, f64)> {
    let mut out = Vec::new();
    for (ri, r) in spec.roads.iter().enumerate() {
        let ends = [r.points.first(), r.points.last()];
        for (e, end) in ends.into_iter().enumerate() {
            let Some(&end) = end else {
                continue;
            };
            let Some((pi, d)) = spec
                .places
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind != "region")
                .map(|(i, p)| (i, dist(p.at, end)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
            else {
                continue;
            };
            if d > 1e-6 && d < MISS_PX {
                out.push((ri, e, pi, d * spec.m_per_px));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_continent::spec::{LineSpec, PlaceSpec};

    fn place(id: &str, kind: &str, at: [f64; 2]) -> PlaceSpec {
        PlaceSpec {
            id: id.into(),
            name: id.into(),
            kind: kind.into(),
            at,
            ..Default::default()
        }
    }

    fn road(id: &str, points: &[[f64; 2]]) -> LineSpec {
        LineSpec {
            id: id.into(),
            name: id.into(),
            points: points.to_vec(),
            ..Default::default()
        }
    }

    #[test]
    fn tobler_and_carts() {
        assert!((tobler_kmh(0.0) - 5.036).abs() < 0.01);
        assert!((tobler_kmh(-0.05) - 6.0).abs() < 1e-9);
        assert!((cart_kmh(0.0) - 3.0).abs() < 1e-9);
        assert!(cart_kmh(0.2) <= 1.0);
        assert!(cart_kmh(3.0) >= 0.3 && walk_kmh(3.0) >= 0.5);
    }

    #[test]
    fn routes_follow_the_roads_through_shared_points() {
        let spec = ContinentSpec {
            m_per_px: 100.0,
            places: vec![
                place("home", "region", [0.0, 0.0]),
                place("inn", "waystation", [10.0, 0.0]),
                place("town", "city", [10.0, 10.0]),
                place("cave", "dungeon", [14.0, 5.0]),
            ],
            roads: vec![
                road("main", &[[0.0, 0.0], [10.0, 0.0]]),
                road("spur", &[[10.0, 0.0], [10.0, 9.5]]),
                road("long", &[[0.0, 0.0], [0.0, 30.0], [20.0, 30.0]]),
            ],
            ..Default::default()
        };
        let g = Graph::build(&spec);
        let r = route(&spec, &g, 0, 2).unwrap();
        // Home, the inn's corner, the spur's end, then a walk off road to the town.
        assert_eq!(
            r.points,
            [[0.0, 0.0], [10.0, 0.0], [10.0, 9.5], [10.0, 10.0]]
        );
        assert_eq!(r.roads, [Some(0), Some(1), None]);
        let s = samples(&r, spec.m_per_px, 100.0, |p| (p[1] * 10.0, false));
        assert!((s.last().unwrap().at_m - 2000.0).abs() < 1e-6);
        let st = stats(&s);
        assert!((st.up_m - 100.0).abs() < 1e-6);
        assert!((st.steepest - 0.1).abs() < 1e-6);
        assert!(st.foot_h > 2.0 / 5.04);
        let (on, near) = places_by(&spec, &s, 300.0, 3000.0);
        let on: Vec<usize> = on.iter().map(|n| n.place).collect();
        assert_eq!(on, [1, 2]);
        assert_eq!(near.iter().map(|n| n.place).collect::<Vec<_>>(), [3]);
        assert_eq!(
            missed_towns(&spec).len(),
            1,
            "the spur stops 50 m short of the town"
        );
    }

    /// Every road's length, climb and steepest stretch on the baked ground:
    /// `cargo test -p editor --release -- --ignored roads_report --nocapture`.
    #[test]
    #[ignore]
    fn roads_report() {
        let dir =
            continent::dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        let src = Source::load(&dir).unwrap();
        let (water, dry) = src.masks().unwrap();
        let c = engine_continent::Continent::bake(src.spec.clone(), &water, &dry).unwrap();
        for (i, road) in src.spec.roads.iter().enumerate() {
            let r = Route {
                points: road.points.clone(),
                roads: vec![Some(i); road.points.len().saturating_sub(1)],
                ..Default::default()
            };
            let s = samples(&r, src.spec.m_per_px, 100.0, |px| {
                let p = c.to_world(glam::DVec2::from_array(px));
                (c.height(p.x, p.y), false)
            });
            let st = stats(&s);
            println!(
                "{:<16} {:>5.1} km  up {:>5.0} m  high {:>5.0} m  steepest {:>4.0}% at km {:>4.1}  >12%: {:.1} km",
                road.id,
                st.length_m / 1000.0,
                st.up_m,
                st.high_m,
                st.steepest.abs() * 100.0,
                st.steepest_at_m / 1000.0,
                st.cart_steep_m / 1000.0
            );
        }
    }

    #[test]
    fn the_bell_road_is_forty_km() {
        let dir =
            continent::dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        let Ok(src) = Source::load(&dir) else {
            return;
        };
        let spec = &src.spec;
        let g = Graph::build(spec);
        let at = |id: &str| spec.places.iter().position(|p| p.id == id).unwrap();
        let r = route(spec, &g, at("valley"), at("gilded_ascent")).unwrap();
        let km = r.length_px() * spec.m_per_px / 1000.0;
        assert!((38.0..44.0).contains(&km), "{km} km");
        assert!(
            r.roads.iter().all(|r| *r == Some(0)),
            "all on the Bell Road"
        );
    }
}
