//! Roads and rivers as dense polylines in world X/Z, and a grid that finds the ones near a point.

use engine_core::math::DVec2;

/// Points every this many meters along a line.
pub const STEP_M: f64 = 25.0;

/// A smooth line through `points` (Catmull-Rom), sampled about every [`STEP_M`].
pub fn densify(points: &[DVec2]) -> Vec<DVec2> {
    densify_every(points, STEP_M)
}

/// A smooth line through `points` (Catmull-Rom), sampled about every `step` m.
pub fn densify_every(points: &[DVec2], step: f64) -> Vec<DVec2> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for i in 0..points.len() - 1 {
        let p0 = points[i.saturating_sub(1)];
        let (p1, p2) = (points[i], points[i + 1]);
        let p3 = points[(i + 2).min(points.len() - 1)];
        let n = ((p2 - p1).length() / step).ceil().max(1.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                0.5 * ((2.0 * p1)
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    out
}

/// Distances along a polyline from its start, m.
pub fn arc_lengths(points: &[DVec2]) -> Vec<f64> {
    let mut s = Vec::with_capacity(points.len());
    let mut acc = 0.0;
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            acc += (*p - points[i - 1]).length();
        }
        s.push(acc);
    }
    s
}

/// The nearest point of segment `a..b` to `p`, and how far along it (0..1).
pub fn closest_on_segment(p: DVec2, a: DVec2, b: DVec2) -> (DVec2, f64) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t, t)
}

/// Which line's which segments pass through each cell of a square grid.
#[derive(Debug, Clone, Default)]
pub struct SegmentGrid {
    origin: DVec2,
    cell: f64,
    cols: usize,
    rows: usize,
    /// Per cell: (line, segment) pairs.
    cells: Vec<Vec<(u16, u32)>>,
}

impl SegmentGrid {
    /// Index the segments of `lines`, each widened by its `reach` (m), over cells of `cell` m.
    pub fn new(lines: &[(&[DVec2], f64)], cell: f64) -> Self {
        let (mut lo, mut hi) = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
        for (pts, reach) in lines {
            for p in *pts {
                lo = lo.min(*p - *reach);
                hi = hi.max(*p + *reach);
            }
        }
        if lo.x > hi.x {
            return Self::default();
        }
        let cols = ((hi.x - lo.x) / cell).ceil() as usize + 1;
        let rows = ((hi.y - lo.y) / cell).ceil() as usize + 1;
        let mut grid = Self {
            origin: lo,
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
        };
        for (li, (pts, reach)) in lines.iter().enumerate() {
            for (si, w) in pts.windows(2).enumerate() {
                let a = w[0].min(w[1]) - *reach;
                let b = w[0].max(w[1]) + *reach;
                let (c0, r0) = grid.cell_of(a);
                let (c1, r1) = grid.cell_of(b);
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        grid.cells[r * cols + c].push((li as u16, si as u32));
                    }
                }
            }
        }
        grid
    }

    fn cell_of(&self, p: DVec2) -> (usize, usize) {
        let q = (p - self.origin) / self.cell;
        (
            (q.x.max(0.0) as usize).min(self.cols.saturating_sub(1)),
            (q.y.max(0.0) as usize).min(self.rows.saturating_sub(1)),
        )
    }

    /// The (line, segment) pairs whose widened box covers `p`.
    pub fn near(&self, p: DVec2) -> &[(u16, u32)] {
        if self.cells.is_empty() {
            return &[];
        }
        let q = (p - self.origin) / self.cell;
        if q.x < 0.0 || q.y < 0.0 || q.x >= self.cols as f64 || q.y >= self.rows as f64 {
            return &[];
        }
        &self.cells[q.y as usize * self.cols + q.x as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_smooth_through_its_points_and_found_near_them() {
        let pts = [
            DVec2::ZERO,
            DVec2::new(1000.0, 0.0),
            DVec2::new(1000.0, 1000.0),
        ];
        let d = densify(&pts);
        assert!(d.iter().any(|p| p.distance(pts[1]) < 1e-9));
        assert!(d.windows(2).all(|w| w[0].distance(w[1]) <= STEP_M * 1.5));
        let grid = SegmentGrid::new(&[(&d, 50.0)], 200.0);
        assert!(!grid.near(DVec2::new(500.0, 20.0)).is_empty());
        assert!(grid.near(DVec2::new(500.0, 600.0)).is_empty());
    }
}
