//! The road graph for long trips (E4): the roads between towns as a graph of points the game
//! fills ([`NavRoads::add_road`]), searched before the local grid when a trip is longer than
//! the grid's search window. The route only guides: the grid walks from road point to road
//! point, so a stale or missing road slows a trip but never sends a walker through a wall
//! (the abstract-then-local split of HPA* and Factorio's long-distance pathing, FFF-317).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use bevy_platform::collections::HashMap;
use engine_core::prelude::*;

/// Road points this close (meters, across) are one junction.
const JOIN_M: f64 = 2.0;
/// How far apart a road's points are kept, meters (longer segments are split).
const SPACING_M: f64 = 12.0;

/// The roads walkers may follow: points (X/Z, the ground gives the height) and the stretches
/// of road between them.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct NavRoads {
    pub points: Vec<DVec2>,
    /// Stretches of road: (point, point), both ways.
    pub edges: Vec<(u32, u32)>,
    #[serde(skip)]
    pub generation: u64,
    /// Points and stretches by grid cell, to find what is near a point without looking at
    /// the whole map's roads (rebuilt when empty: after a load or a shift).
    #[serde(skip)]
    cells: HashMap<(i64, i64), (Vec<u32>, Vec<u32>)>,
}

/// The lookup grid's cell, meters (wider than a stretch plus the join distance, so whatever
/// is within [`JOIN_M`] of a point is in its cell or the next).
const CELL_M: f64 = 16.0;

fn cell(p: DVec2) -> (i64, i64) {
    ((p.x / CELL_M).floor() as i64, (p.y / CELL_M).floor() as i64)
}

impl NavRoads {
    /// Into a new frame (`WorldShift`): every road point moves with the world.
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        if self.points.is_empty() {
            return;
        }
        for p in &mut self.points {
            *p = crate::shift::flat_point(s, *p);
        }
        self.cells.clear();
        self.generation += 1;
    }

    /// Add a road through `points` (X/Z), joining its ends and bends to any road point
    /// already within two meters (crossroads and road ends meeting).
    pub fn add_road(&mut self, points: &[DVec2]) {
        let mut prev: Option<u32> = None;
        let mut last = None::<DVec2>;
        for &p in points {
            // Split long stretches so a walker always has a road point near.
            if let Some(l) = last {
                let n = (l.distance(p) / SPACING_M).floor() as usize;
                for k in 1..=n {
                    let q = l.lerp(p, k as f64 / (n + 1) as f64);
                    let i = self.point(q);
                    if let Some(a) = prev
                        && a != i
                    {
                        self.edge(a, i);
                    }
                    prev = Some(i);
                }
            }
            let i = self.point(p);
            if let Some(a) = prev
                && a != i
            {
                self.edge(a, i);
            }
            prev = Some(i);
            last = Some(p);
        }
        self.generation += 1;
    }

    /// The road point at `p`: one within two meters, else a new one, set into any stretch
    /// of road it lies on (a road crossing another mid-stretch makes a crossroads).
    fn point(&mut self, p: DVec2) -> u32 {
        self.index();
        let c = cell(p);
        let close = self.near(c, true);
        if let Some(&i) = close
            .iter()
            .find(|&&i| self.points[i as usize].distance(p) <= JOIN_M)
        {
            return i;
        }
        let stretches = self.near(c, false);
        self.points.push(p);
        let i = (self.points.len() - 1) as u32;
        self.cells.entry(c).or_default().0.push(i);
        let on = stretches.into_iter().find(|&k| {
            let (a, b) = self.edges[k as usize];
            let (a, b) = (self.points[a as usize], self.points[b as usize]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (a + ab * t).distance(p) <= JOIN_M
        });
        if let Some(k) = on {
            let (a, b) = self.edges[k as usize];
            self.edges[k as usize] = (a, i);
            self.cells.entry(c).or_default().1.push(k);
            self.edge(i, b);
        }
        i
    }

    /// The points (or stretches) filed in cell `c` and the cells round it.
    fn near(&self, c: (i64, i64), points: bool) -> Vec<u32> {
        let mut out = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some((p, e)) = self.cells.get(&(c.0 + dx, c.1 + dz)) {
                    out.extend_from_slice(if points { p } else { e });
                }
            }
        }
        out
    }

    /// A new stretch of road, filed under both its ends' cells.
    fn edge(&mut self, a: u32, b: u32) {
        let k = self.edges.len() as u32;
        self.edges.push((a, b));
        let (ca, cb) = (cell(self.points[a as usize]), cell(self.points[b as usize]));
        self.cells.entry(ca).or_default().1.push(k);
        if cb != ca {
            self.cells.entry(cb).or_default().1.push(k);
        }
    }

    /// Files every point and stretch by cell, if they aren't.
    fn index(&mut self) {
        if !self.cells.is_empty() || self.points.is_empty() {
            return;
        }
        for (i, &p) in self.points.iter().enumerate() {
            self.cells.entry(cell(p)).or_default().0.push(i as u32);
        }
        for (k, &(a, b)) in self.edges.iter().enumerate() {
            let (ca, cb) = (cell(self.points[a as usize]), cell(self.points[b as usize]));
            self.cells.entry(ca).or_default().1.push(k as u32);
            if cb != ca {
                self.cells.entry(cb).or_default().1.push(k as u32);
            }
        }
    }

    fn neighbors(&self) -> Vec<Vec<u32>> {
        let mut near = vec![Vec::new(); self.points.len()];
        for &(a, b) in &self.edges {
            near[a as usize].push(b);
            near[b as usize].push(a);
        }
        near
    }

    /// The road point nearest `p` (X/Z) and how far it is.
    pub fn nearest(&self, p: DVec2) -> Option<(u32, f64)> {
        self.points
            .iter()
            .enumerate()
            .map(|(i, q)| (i as u32, q.distance(p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The nearest point on any stretch of road within `within` m of `p` (X/Z), with the
    /// stretch's direction (unit, X/Z) and the distance. Looks only at nearby cells once the
    /// roads are filed (else at every stretch).
    pub fn closest(&self, p: DVec2, within: f64) -> Option<(DVec2, DVec2, f64)> {
        let mut best: Option<(DVec2, DVec2, f64)> = None;
        let mut look = |k: u32| {
            let (a, b) = self.edges[k as usize];
            let (a, b) = (self.points[a as usize], self.points[b as usize]);
            let ab = b - a;
            let len2 = ab.length_squared();
            if len2 < 1e-9 {
                return;
            }
            let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
            let q = a + ab * t;
            let d = q.distance(p);
            if d <= within && best.is_none_or(|b| d < b.2) {
                best = Some((q, ab / len2.sqrt(), d));
            }
        };
        if self.cells.is_empty() {
            (0..self.edges.len() as u32).for_each(&mut look);
        } else {
            // A stretch is filed under its ends' cells, and is at most a spacing long.
            let r = ((within + SPACING_M) / CELL_M).ceil() as i64;
            let c = cell(p);
            for dx in -r..=r {
                for dz in -r..=r {
                    if let Some((_, e)) = self.cells.get(&(c.0 + dx, c.1 + dz)) {
                        e.iter().copied().for_each(&mut look);
                    }
                }
            }
        }
        best
    }

    /// The road points to follow from `from` to `to` (X/Z), joining the road at the point
    /// nearest each end. Empty when getting to and from the road is as far as the trip, or no
    /// road joins the two ends. Walkers ask it only for trips longer than the grid searches.
    pub fn route(&self, from: DVec2, to: DVec2) -> Vec<DVec2> {
        let near = self.neighbors();
        let (Some((s, ds)), Some((g, dg))) = (self.nearest(from), self.nearest(to)) else {
            return Vec::new();
        };
        if s == g {
            return Vec::new();
        }
        let n = self.points.len();
        let mut dist = vec![f64::INFINITY; n];
        let mut parent = vec![u32::MAX; n];
        let mut open = BinaryHeap::new();
        dist[s as usize] = 0.0;
        let goal = self.points[g as usize];
        open.push(Open {
            f: goal.distance(self.points[s as usize]),
            i: s,
        });
        while let Some(Open { i, .. }) = open.pop() {
            if i == g {
                break;
            }
            let here = self.points[i as usize];
            for &j in &near[i as usize] {
                let d = dist[i as usize] + here.distance(self.points[j as usize]);
                if d < dist[j as usize] {
                    dist[j as usize] = d;
                    parent[j as usize] = i;
                    open.push(Open {
                        f: d + goal.distance(self.points[j as usize]),
                        i: j,
                    });
                }
            }
        }
        // No road joins them, or getting on and off the road is already the whole trip.
        if !dist[g as usize].is_finite() || ds + dg >= from.distance(to) {
            return Vec::new();
        }
        let mut out = vec![self.points[g as usize]];
        let mut c = g;
        while c != s {
            c = parent[c as usize];
            out.push(self.points[c as usize]);
        }
        out.reverse();
        out
    }
}

#[derive(PartialEq)]
struct Open {
    f: f64,
    i: u32,
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| other.i.cmp(&self.i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, z: f64) -> DVec2 {
        DVec2::new(x, z)
    }

    #[test]
    fn two_roads_meeting_at_a_crossroads_join_there() {
        let mut r = NavRoads::default();
        r.add_road(&[v(0.0, 0.0), v(100.0, 0.0)]);
        r.add_road(&[v(50.0, -60.0), v(50.5, 0.5), v(50.0, 60.0)]);
        let route = r.route(v(0.0, 1.0), v(50.0, 61.0));
        assert!(route.len() > 4, "{route:?}");
        assert!(
            route.iter().any(|p| p.distance(v(50.0, 0.0)) < 2.1),
            "by the crossroads"
        );
        assert!(route.last().unwrap().distance(v(50.0, 60.0)) < 0.1);
    }

    #[test]
    fn a_trip_shorter_than_the_way_to_the_road_goes_straight() {
        let mut r = NavRoads::default();
        r.add_road(&[v(0.0, 0.0), v(0.0, 200.0), v(200.0, 200.0)]);
        assert!(r.route(v(40.0, 40.0), v(60.0, 50.0)).is_empty());
        assert!(r.route(v(0.0, 0.0), v(0.0, 5.0)).is_empty());
        // A road that ends short of another doesn't join it.
        r.add_road(&[v(400.0, 0.0), v(400.0, 100.0)]);
        assert!(r.route(v(0.0, 1.0), v(400.0, 99.0)).is_empty());
    }

    #[test]
    fn the_maps_roads_go_in_at_once_and_still_meet() {
        // Thirteen roads of 20 km, every 25 m (the map's spacing), crossing a 40 km one.
        let mut r = NavRoads::default();
        let t = std::time::Instant::now();
        let long: Vec<DVec2> = (0..1600)
            .map(|k| DVec2::new(k as f64 * 25.0, 0.0))
            .collect();
        r.add_road(&long);
        for n in 0..13 {
            let x = 1000.0 + n as f64 * 2900.0;
            let road: Vec<DVec2> = (0..800)
                .map(|k| DVec2::new(x, -10_000.0 + k as f64 * 25.0))
                .collect();
            r.add_road(&road);
        }
        let took = t.elapsed().as_secs_f64();
        assert!(took < 2.0, "{took:.2} s");
        assert!(r.points.len() > 30_000, "{}", r.points.len());
        // From the far end of one cross road to the far end of the next, by the long road.
        let route = r.route(DVec2::new(1000.0, 9_900.0), DVec2::new(3900.0, -9_900.0));
        assert!(!route.is_empty());
        assert!(
            route
                .iter()
                .any(|p| p.y.abs() < 1.0 && p.x > 1500.0 && p.x < 3500.0)
        );
    }
}
