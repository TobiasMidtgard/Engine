//! The road graph for long trips (E4): the roads between towns as a graph of points the game
//! fills ([`NavRoads::add_road`]), searched before the local grid when a trip is longer than
//! the grid's search window. The route only guides: the grid walks from road point to road
//! point, so a stale or missing road slows a trip but never sends a walker through a wall
//! (the abstract-then-local split of HPA* and Factorio's long-distance pathing, FFF-317).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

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
}

impl NavRoads {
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
                        self.edges.push((a, i));
                    }
                    prev = Some(i);
                }
            }
            let i = self.point(p);
            if let Some(a) = prev
                && a != i
            {
                self.edges.push((a, i));
            }
            prev = Some(i);
            last = Some(p);
        }
        self.generation += 1;
    }

    /// The road point at `p`: one within two meters, else a new one, set into any stretch
    /// of road it lies on (a road crossing another mid-stretch makes a crossroads).
    fn point(&mut self, p: DVec2) -> u32 {
        if let Some(i) = self.points.iter().position(|q| q.distance(p) <= JOIN_M) {
            return i as u32;
        }
        self.points.push(p);
        let i = (self.points.len() - 1) as u32;
        let on = self.edges.iter().position(|&(a, b)| {
            let (a, b) = (self.points[a as usize], self.points[b as usize]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (a + ab * t).distance(p) <= JOIN_M
        });
        if let Some(k) = on {
            let (a, b) = self.edges[k];
            self.edges[k] = (a, i);
            self.edges.push((i, b));
        }
        i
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
}
