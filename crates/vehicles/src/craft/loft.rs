//! Freeform fuselages: a skin lofted through cross-sections ("stations") the designer shapes
//! point by point, as in a modelling tool.
//!
//! Each station sits at a height `y` along the part's stack axis and holds the right half of
//! its cross-section, [`POINTS`] points from the top (`x = 0`) round the side to the bottom
//! (`x = 0`); the left half is its mirror. Points are `(x, up)` in the part's frame: `up` is
//! the part's +Z, which is the craft's up when the part lies nose forward. Between points
//! the section is a Catmull-Rom curve (the mirror neighbours keep it smooth across the top
//! and bottom); between stations every point runs along a Catmull-Rom curve too, so a
//! handful of stations make a smooth, fair body.
//!
//! The skin is divided into panels, one per station gap and point gap (mirrored), and each
//! panel is painted metal, glass or open: canopies, windscreens, open cockpits and cabin
//! windows are panels, not separate parts. Mass, drag, volume, the collider and the mesh all
//! come from the same lofted surface.

use std::f32::consts::PI;

use engine_core::math::{Vec2, Vec3};
use engine_core::prelude::*;

/// Points in each half cross-section, top to bottom.
pub const POINTS: usize = 9;

/// Fewest stations a fuselage keeps.
pub const MIN_STATIONS: usize = 3;

/// What a skin panel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skin {
    #[default]
    Paint,
    Glass,
    Open,
}

impl Skin {
    pub fn name(self) -> &'static str {
        match self {
            Skin::Paint => "Metal",
            Skin::Glass => "Glass",
            Skin::Open => "Open",
        }
    }
}

/// One cross-section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    /// Along the part's stack axis, m (the nose of a plane's fuselage is the top, +Y).
    pub y: f32,
    /// The right half, top to bottom, `(x, up)` in metres, `x >= 0`.
    pub points: Vec<Vec2>,
}

impl Default for Station {
    fn default() -> Self {
        Station::ellipse(0.0, 0.5, 0.5, 0.0, 0.0)
    }
}

impl Station {
    /// An elliptical section of half width `rx` and half height `ru`, centred `center` up,
    /// squared off toward a rounded box by `square` (0..1).
    pub fn ellipse(y: f32, rx: f32, ru: f32, center: f32, square: f32) -> Self {
        let points = (0..POINTS)
            .map(|k| {
                let a = k as f32 / (POINTS - 1) as f32 * PI;
                let (s, c) = a.sin_cos();
                // Superellipse: exponent 2 is the ellipse, larger squares it off.
                let e = 2.0 / (2.0 + 4.0 * square.clamp(0.0, 1.0));
                let sx = s.abs().powf(e);
                let cu = c.abs().powf(e) * c.signum();
                Vec2::new(rx * sx, center + ru * cu)
            })
            .collect();
        Self { y, points }
    }

    /// The section's centre: halfway between its top and bottom.
    pub fn center(&self) -> f32 {
        match (self.points.first(), self.points.last()) {
            (Some(a), Some(b)) => (a.y + b.y) * 0.5,
            _ => 0.0,
        }
    }

    /// Half width and half height.
    pub fn half_size(&self) -> Vec2 {
        let w = self.points.iter().map(|p| p.x).fold(0.0, f32::max);
        let (lo, hi) = self
            .points
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            });
        Vec2::new(w, ((hi - lo) * 0.5).max(0.0))
    }

    /// Area of the whole (mirrored) section, m² (polygon through the points).
    pub fn area(&self) -> f32 {
        let pts = &self.points;
        let mut a = 0.0;
        for w in pts.windows(2) {
            a += w[0].x * w[1].y - w[1].x * w[0].y;
        }
        // Close along the centre line (x = 0): adds nothing. The half is traced top to
        // bottom on the right, i.e. clockwise, so the signed area is negative.
        (a * 0.5).abs() * 2.0
    }

    fn fix(&mut self) {
        let n = self.points.len();
        if n != POINTS {
            let s = self.half_size();
            *self = Station::ellipse(self.y, s.x.max(0.05), s.y.max(0.05), self.center(), 0.0);
            return;
        }
        for (k, p) in self.points.iter_mut().enumerate() {
            p.x = if k == 0 || k == n - 1 {
                0.0
            } else {
                p.x.max(0.0)
            };
        }
    }
}

/// A panel's skin, by station gap and point gap (both sides alike).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinMark {
    pub segment: u16,
    pub edge: u16,
    pub skin: Skin,
}

/// A freeform fuselage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Loft {
    /// Tail to nose (rising `y`).
    pub stations: Vec<Station>,
    /// Panels that are not painted metal.
    pub skins: Vec<SkinMark>,
}

impl Default for Loft {
    fn default() -> Self {
        Loft::fuselage(8.0, 0.75, 0.8)
    }
}

/// Catmull-Rom between `b` and `c`.
fn cr<T>(a: T, b: T, c: T, d: T, t: f32) -> T
where
    T: Copy
        + std::ops::Add<Output = T>
        + std::ops::Sub<Output = T>
        + std::ops::Mul<f32, Output = T>,
{
    let t2 = t * t;
    let t3 = t2 * t;
    (b * 2.0
        + (c - a) * t
        + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
        + (b * 3.0 - a - c * 3.0 + d) * t3)
        * 0.5
}

/// The lofted skin sampled on a grid: rows along the length (tail to nose), each a closed
/// ring round the section starting at the top and running down the right side.
#[derive(Debug, Clone)]
pub struct Sampled {
    pub rows: Vec<Vec<Vec3>>,
    /// Station gap of each row's band (row i to i + 1).
    pub segment: Vec<usize>,
    /// Points per section gap.
    pub per_around: usize,
}

impl Sampled {
    /// Point gap of the quad starting at ring index `r` (both sides map to the same gap).
    pub fn edge(&self, r: usize) -> usize {
        let half = (POINTS - 1) * self.per_around;
        if r < half {
            r / self.per_around
        } else {
            (2 * half - r - 1) / self.per_around
        }
    }

    pub fn ring_len(&self) -> usize {
        self.rows.first().map_or(0, |r| r.len())
    }
}

impl Loft {
    /// A conventional fuselage `length` long: a rounded nose, the full section a third of
    /// the way back and a tail that tapers and rises to the empennage. `width` and
    /// `height` are its widest section.
    pub fn fuselage(length: f32, width: f32, height: f32) -> Self {
        let (w, h) = (width * 0.5, height * 0.5);
        // (fraction from the tail, half width, half height, centre up, squareness)
        let plan = [
            (0.0, 0.07, 0.09, 0.42, 0.0),
            (0.2, 0.3, 0.45, 0.22, 0.1),
            (0.45, 0.9, 0.9, 0.05, 0.25),
            (0.68, 1.0, 1.0, 0.0, 0.3),
            (0.86, 0.85, 0.82, -0.05, 0.2),
            (0.96, 0.48, 0.44, -0.1, 0.0),
            (1.0, 0.06, 0.06, -0.12, 0.0),
        ];
        Self {
            stations: plan
                .iter()
                .map(|&(t, sw, sh, c, sq)| {
                    Station::ellipse((t - 0.5) * length, w * sw, h * sh, c * h, sq)
                })
                .collect(),
            skins: Vec::new(),
        }
    }

    /// Bring a loaded or edited loft into shape: at least [`MIN_STATIONS`] stations in
    /// rising order, [`POINTS`] points each, centre-line points on the centre line, skin
    /// marks inside the grid.
    pub fn fixed(mut self) -> Self {
        if self.stations.len() < MIN_STATIONS {
            self = Loft::default();
        }
        for s in &mut self.stations {
            s.fix();
        }
        self.stations.sort_by(|a, b| a.y.total_cmp(&b.y));
        for i in 1..self.stations.len() {
            let min = self.stations[i - 1].y + 0.02;
            if self.stations[i].y < min {
                self.stations[i].y = min;
            }
        }
        let segs = self.stations.len() - 1;
        self.skins.retain(|m| {
            (m.segment as usize) < segs && (m.edge as usize) < POINTS - 1 && m.skin != Skin::Paint
        });
        self
    }

    /// Scaled about the origin: `x` across, `y` along, `up` up.
    pub fn scaled(&self, s: Vec3) -> Self {
        let mut l = self.clone();
        for st in &mut l.stations {
            st.y *= s.y;
            for p in &mut st.points {
                p.x *= s.x;
                p.y *= s.z;
            }
        }
        l
    }

    pub fn length(&self) -> f32 {
        match (self.stations.first(), self.stations.last()) {
            (Some(a), Some(b)) => b.y - a.y,
            _ => 0.0,
        }
    }

    pub fn skin(&self, segment: usize, edge: usize) -> Skin {
        self.skins
            .iter()
            .find(|m| m.segment as usize == segment && m.edge as usize == edge)
            .map_or(Skin::Paint, |m| m.skin)
    }

    pub fn set_skin(&mut self, segment: usize, edge: usize, skin: Skin) {
        self.skins
            .retain(|m| !(m.segment as usize == segment && m.edge as usize == edge));
        if skin != Skin::Paint {
            self.skins.push(SkinMark {
                segment: segment as u16,
                edge: edge as u16,
                skin,
            });
        }
    }

    /// Any panel of this kind.
    pub fn has(&self, skin: Skin) -> bool {
        self.skins.iter().any(|m| m.skin == skin)
    }

    /// The section at station `i`, with its curve's outside neighbours (extrapolated past
    /// the ends so the end stations keep their own shape).
    fn station_ext(&self, i: isize) -> (f32, Vec<Vec2>) {
        let n = self.stations.len() as isize;
        let get = |k: isize| {
            let s = &self.stations[k.clamp(0, n - 1) as usize];
            (s.y, s.points.clone())
        };
        if (0..n).contains(&i) {
            return get(i);
        }
        // Linear extrapolation from the two nearest.
        let (a, b) = if i < 0 {
            (get(0), get(1))
        } else {
            (get(n - 1), get(n - 2))
        };
        let pts = a.1.iter().zip(&b.1).map(|(p, q)| *p * 2.0 - *q).collect();
        (a.0 * 2.0 - b.0, pts)
    }

    /// The half section between stations `seg` and `seg + 1` at `t` (0..1), and its `y`.
    pub fn section_at(&self, seg: usize, t: f32) -> (f32, Vec<Vec2>) {
        let i = seg as isize;
        let (s0, s1, s2, s3) = (
            self.station_ext(i - 1),
            self.station_ext(i),
            self.station_ext(i + 1),
            self.station_ext(i + 2),
        );
        // y along the plain line keeps rows monotonic; the points ride the spline.
        let y = s1.0 + (s2.0 - s1.0) * t;
        let pts = (0..POINTS)
            .map(|k| cr(s0.1[k], s1.1[k], s2.1[k], s3.1[k], t))
            .map(|p| Vec2::new(p.x.max(0.0), p.y))
            .collect::<Vec<_>>();
        let mut pts = pts;
        pts[0].x = 0.0;
        pts[POINTS - 1].x = 0.0;
        (y, pts)
    }

    /// The station gap and fraction at height `y` (clamped to the ends).
    pub fn locate(&self, y: f32) -> (usize, f32) {
        let n = self.stations.len();
        if n < 2 {
            return (0, 0.0);
        }
        for i in 0..n - 1 {
            let (a, b) = (self.stations[i].y, self.stations[i + 1].y);
            if y <= b || i == n - 2 {
                return (i, ((y - a) / (b - a).max(1e-6)).clamp(0.0, 1.0));
            }
        }
        (n - 2, 1.0)
    }

    /// A closed ring through a half section: top, down the right, back up the left.
    pub fn ring(half: &[Vec2], per: usize) -> Vec<Vec2> {
        let n = half.len();
        let mirror = |p: Vec2| Vec2::new(-p.x, p.y);
        let at = |k: isize| -> Vec2 {
            if k < 0 {
                mirror(half[(-k) as usize])
            } else if k >= n as isize {
                mirror(half[2 * (n - 1) - k as usize])
            } else {
                half[k as usize]
            }
        };
        let mut right = Vec::with_capacity((n - 1) * per + 1);
        for e in 0..n - 1 {
            let e = e as isize;
            for k in 0..per {
                let t = k as f32 / per as f32;
                let mut p = cr(at(e - 1), at(e), at(e + 1), at(e + 2), t);
                p.x = p.x.max(0.0);
                right.push(p);
            }
        }
        right.push(half[n - 1]);
        let mut ring = right.clone();
        for p in right[1..right.len() - 1].iter().rev() {
            ring.push(mirror(*p));
        }
        ring
    }

    /// The skin on a grid: `per_len` rows per station gap, `per_around` samples per point
    /// gap (each side).
    pub fn sample(&self, per_len: usize, per_around: usize) -> Sampled {
        let per_len = per_len.max(1);
        let per_around = per_around.max(1);
        let segs = self.stations.len().saturating_sub(1);
        let mut rows = Vec::new();
        let mut segment = Vec::new();
        for s in 0..segs {
            let last = s + 1 == segs;
            for k in 0..per_len + usize::from(last) {
                let t = k as f32 / per_len as f32;
                let (y, half) = self.section_at(s, t);
                let ring = Self::ring(&half, per_around);
                rows.push(ring.iter().map(|p| Vec3::new(p.x, y, p.y)).collect());
                segment.push(s.min(segs - 1));
            }
        }
        Sampled {
            rows,
            segment,
            per_around,
        }
    }

    /// Skin areas: (metal, glass, open), m².
    pub fn skin_areas(&self) -> (f32, f32, f32) {
        let g = self.sample(4, 2);
        let m = g.ring_len();
        let mut out = (0.0, 0.0, 0.0);
        for i in 0..g.rows.len().saturating_sub(1) {
            for r in 0..m {
                let (a, b) = (g.rows[i][r], g.rows[i][(r + 1) % m]);
                let (c, d) = (g.rows[i + 1][(r + 1) % m], g.rows[i + 1][r]);
                let area = 0.5 * ((c - a).cross(d - b)).length();
                match self.skin(g.segment[i], g.edge(r)) {
                    Skin::Paint => out.0 += area,
                    Skin::Glass => out.1 += area,
                    Skin::Open => out.2 += area,
                }
            }
        }
        out
    }

    /// Whole skin area, m² (the end faces left out: noses and tails close to points, and
    /// whatever meets an open end covers it).
    pub fn area(&self) -> f32 {
        let (a, b, c) = self.skin_areas();
        a + b + c
    }

    /// Volume, m³, and its centroid (part frame).
    pub fn volume_centroid(&self) -> (f32, Vec3) {
        let segs = self.stations.len().saturating_sub(1);
        let mut v = 0.0;
        let mut m = Vec3::ZERO;
        let steps = 6;
        let mut prev: Option<(f32, f32, f32)> = None;
        for s in 0..segs {
            for k in 0..=steps {
                if s > 0 && k == 0 {
                    continue;
                }
                let (y, half) = self.section_at(s, k as f32 / steps as f32);
                let st = Station {
                    y,
                    points: half.clone(),
                };
                let a = st.area();
                let c = st.center();
                if let Some((y0, a0, c0)) = prev {
                    let dv = (a + a0) * 0.5 * (y - y0);
                    v += dv;
                    m += Vec3::new(0.0, (y + y0) * 0.5, (c + c0) * 0.5) * dv;
                }
                prev = Some((y, a, c));
            }
        }
        if v > 1e-9 {
            (v, m / v)
        } else {
            (0.0, Vec3::ZERO)
        }
    }

    /// Bounds, part frame.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let g = self.sample(3, 2);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for row in &g.rows {
            for p in row {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
        }
        if lo.x > hi.x {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        (lo, hi)
    }

    /// Projected areas seen along the part's axes: x from the side, y along the stack
    /// (the biggest section), z from above, m².
    pub fn projected(&self) -> Vec3 {
        let segs = self.stations.len().saturating_sub(1);
        let (mut side, mut top, mut front) = (0.0, 0.0, 0.0f32);
        let mut prev: Option<(f32, Vec2)> = None;
        for s in 0..segs {
            for k in 0..=4 {
                let (y, half) = self.section_at(s, k as f32 / 4.0);
                let st = Station {
                    y,
                    points: half.clone(),
                };
                let size = st.half_size();
                front = front.max(st.area());
                if let Some((y0, s0)) = prev {
                    let dy = (y - y0).abs();
                    side += dy * (size.y + s0.y);
                    top += dy * (size.x + s0.x);
                }
                prev = Some((y, size));
            }
        }
        Vec3::new(side, front, top)
    }

    /// Equivalent radius of the end sections (bottom, top), for stack nodes.
    pub fn end_radii(&self) -> (f32, f32) {
        let r = |s: &Station| (s.area() / PI).sqrt();
        match (self.stations.first(), self.stations.last()) {
            (Some(a), Some(b)) => (r(a), r(b)),
            _ => (0.0, 0.0),
        }
    }

    /// The point and outward normal on the skin at `along` (0 tail .. 1 nose) and
    /// `around_deg` (from +X toward −Z, the stack parts' convention: with the nose
    /// forward, 90° is the belly and 270° the top).
    pub fn surface(&self, along: f32, around_deg: f32) -> (Vec3, Vec3) {
        let (y0, y1) = match (self.stations.first(), self.stations.last()) {
            (Some(a), Some(b)) => (a.y, b.y),
            _ => return (Vec3::ZERO, Vec3::X),
        };
        let at = |y: f32| {
            let (s, t) = self.locate(y);
            let (_, half) = self.section_at(s, t);
            let ring = Self::ring(&half, 6);
            let center = (half[0].y + half[POINTS - 1].y) * 0.5;
            (ring, center)
        };
        let a = around_deg.to_radians();
        let dir = Vec2::new(a.cos(), -a.sin());
        let hit = |y: f32| -> (Vec2, Vec2) {
            let (ring, center) = at(y);
            let o = Vec2::new(0.0, center);
            let m = ring.len();
            // Smooth normals at the ring's points (outward), blended along each edge, so
            // the normal is the same from either side of a point (the top and bottom stay
            // square to the centre plane).
            let vn: Vec<Vec2> = (0..m)
                .map(|k| {
                    let e = ring[(k + 1) % m] - ring[(k + m - 1) % m];
                    let n = Vec2::new(e.y, -e.x).normalize_or(dir);
                    if n.dot(ring[k] - o) < 0.0 { -n } else { n }
                })
                .collect();
            let mut best = (o, dir);
            let mut best_t = f32::MAX;
            for k in 0..m {
                let (p, q) = (ring[k], ring[(k + 1) % m]);
                let e = q - p;
                let den = dir.perp_dot(e);
                if den.abs() < 1e-9 {
                    continue;
                }
                let t = (p - o).perp_dot(e) / den;
                let u = (p - o).perp_dot(dir) / den;
                if t >= 0.0 && (-1e-4..=1.0 + 1e-4).contains(&u) && t < best_t {
                    best_t = t;
                    let n = vn[k]
                        .lerp(vn[(k + 1) % m], u.clamp(0.0, 1.0))
                        .normalize_or(dir);
                    best = (o + dir * t, n);
                }
            }
            best
        };
        let y = y0 + (y1 - y0) * along.clamp(0.0, 1.0);
        let (p, n2) = hit(y);
        // The skin's slope along the length (it narrows, widens, rises) tilts the normal:
        // the normal is square to the tangent along the length and the one round.
        let dy = ((y1 - y0) * 0.01).max(1e-3);
        let (ya, yb) = ((y - dy).max(y0), (y + dy).min(y1));
        let (pa, pb) = (hit(ya).0, hit(yb).0);
        let d = (pb - pa) / (yb - ya).max(1e-6);
        let along_t = Vec3::new(d.x, 1.0, d.y);
        let round_t = Vec3::new(-n2.y, 0.0, n2.x);
        let flat = Vec3::new(n2.x, 0.0, n2.y);
        let n = along_t.cross(round_t).normalize_or(flat);
        let n = if n.dot(flat) < 0.0 { -n } else { n };
        (Vec3::new(p.x, y, p.y), n)
    }

    /// A station put in halfway along gap `seg`, shaped like the skin there. Returns its
    /// index.
    pub fn insert_station(&mut self, seg: usize) -> usize {
        let seg = seg.min(self.stations.len().saturating_sub(2));
        let (y, points) = self.section_at(seg, 0.5);
        // Panels of the split gap carry over to both halves; later gaps move up one.
        let mut skins = Vec::new();
        for m in &self.skins {
            let s = m.segment as usize;
            if s < seg {
                skins.push(*m);
            } else if s == seg {
                skins.push(*m);
                skins.push(SkinMark {
                    segment: m.segment + 1,
                    ..*m
                });
            } else {
                skins.push(SkinMark {
                    segment: m.segment + 1,
                    ..*m
                });
            }
        }
        self.skins = skins;
        self.stations.insert(seg + 1, Station { y, points });
        seg + 1
    }

    /// Remove station `i` (keeping at least [`MIN_STATIONS`]).
    pub fn remove_station(&mut self, i: usize) -> bool {
        if self.stations.len() <= MIN_STATIONS || i >= self.stations.len() {
            return false;
        }
        self.stations.remove(i);
        let gone = i.saturating_sub(1);
        self.skins = self
            .skins
            .iter()
            .filter_map(|m| {
                let s = m.segment as usize;
                if s < gone {
                    Some(*m)
                } else if s == gone {
                    None
                } else {
                    Some(SkinMark {
                        segment: m.segment - 1,
                        ..*m
                    })
                }
            })
            .collect();
        let segs = self.stations.len() - 1;
        self.skins.retain(|m| (m.segment as usize) < segs);
        true
    }

    /// Scale station `i`'s section about its centre.
    pub fn scale_station(&mut self, i: usize, sx: f32, su: f32) {
        if let Some(s) = self.stations.get_mut(i) {
            let c = s.center();
            for p in &mut s.points {
                p.x *= sx;
                p.y = c + (p.y - c) * su;
            }
        }
    }

    /// Move station `i` along by `dy` (between its neighbours) and up by `du`.
    pub fn move_station(&mut self, i: usize, dy: f32, du: f32) {
        let n = self.stations.len();
        if i >= n {
            return;
        }
        let lo = if i > 0 {
            self.stations[i - 1].y + 0.02
        } else {
            f32::MIN
        };
        let hi = if i + 1 < n {
            self.stations[i + 1].y - 0.02
        } else {
            f32::MAX
        };
        let s = &mut self.stations[i];
        s.y = (s.y + dy).clamp(lo, hi.max(lo));
        for p in &mut s.points {
            p.y += du;
        }
    }

    /// Put point `k` of station `i` at `p` (`(x, up)`); the top and bottom points stay on
    /// the centre line.
    pub fn set_point(&mut self, i: usize, k: usize, p: Vec2) {
        if let Some(s) = self.stations.get_mut(i)
            && k < s.points.len()
        {
            let x = if k == 0 || k + 1 == s.points.len() {
                0.0
            } else {
                p.x.max(0.0)
            };
            s.points[k] = Vec2::new(x, p.y);
        }
    }

    /// A stable hash of the shape (mesh caches key on it).
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut mix = |v: u32| {
            h ^= v as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        for s in &self.stations {
            mix(s.y.to_bits());
            for p in &s.points {
                mix(p.x.to_bits());
                mix(p.y.to_bits());
            }
        }
        for m in &self.skins {
            mix(((m.segment as u32) << 16) | ((m.edge as u32) << 4) | m.skin as u32);
        }
        h
    }

    /// The panel (station gap, point gap) nearest a part-frame point on the skin.
    pub fn panel_at(&self, p: Vec3) -> (usize, usize) {
        let (seg, t) = self.locate(p.y);
        let (_, half) = self.section_at(seg, t);
        let q = Vec2::new(p.x.abs(), p.z);
        let mut best = (0, f32::MAX);
        for e in 0..POINTS - 1 {
            // Distance to the gap's chord (good enough to pick a panel).
            let (a, b) = (half[e], half[e + 1]);
            let ab = b - a;
            let u = ((q - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let d = (a + ab * u).distance(q);
            if d < best.1 {
                best = (e, d);
            }
        }
        (seg, best.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_section_has_its_area() {
        let s = Station::ellipse(0.0, 1.0, 1.0, 0.0, 0.0);
        // A 16-gon in a unit circle: 16/2 sin(2π/16) ≈ 3.06.
        assert!((s.area() - 3.06).abs() < 0.02, "{}", s.area());
        let ring = Loft::ring(&s.points, 8);
        assert_eq!(ring.len(), 2 * 8 * 8);
        // The spline ring stays close to the circle.
        for p in &ring {
            assert!((p.length() - 1.0).abs() < 0.02, "{p:?}");
        }
    }

    #[test]
    fn a_cylinder_loft_has_the_volume_and_area_of_a_cylinder() {
        let loft = Loft {
            stations: (0..4)
                .map(|k| Station::ellipse(k as f32, 0.5, 0.5, 0.0, 0.0))
                .collect(),
            skins: Vec::new(),
        };
        let (v, c) = loft.volume_centroid();
        let want = PI * 0.25 * 3.0;
        assert!((v - want).abs() / want < 0.03, "{v} vs {want}");
        assert!((c.y - 1.5).abs() < 0.01);
        let a = loft.area();
        let want = PI * 1.0 * 3.0;
        assert!((a - want).abs() / want < 0.03, "{a} vs {want}");
        let p = loft.projected();
        assert!(
            (p.x - 3.0).abs() < 0.05 && (p.z - 3.0).abs() < 0.05,
            "{p:?}"
        );
    }

    #[test]
    fn the_default_fuselage_is_a_smooth_closed_body() {
        let loft = Loft::default();
        let (lo, hi) = loft.bounds();
        assert!((hi.y - lo.y - 8.0).abs() < 0.01);
        assert!(hi.x > 0.3 && hi.x < 0.45, "{hi:?}");
        let (v, _) = loft.volume_centroid();
        assert!(v > 1.5 && v < 4.0, "{v}");
        // The surface along the side points outward.
        let (p, n) = loft.surface(0.6, 0.0);
        assert!(p.x > 0.3 && n.x > 0.8, "{p:?} {n:?}");
        let (p, n) = loft.surface(0.6, 270.0);
        assert!(p.z > 0.3 && n.z > 0.8, "top {p:?} {n:?}");
    }

    #[test]
    fn stations_go_in_and_out_with_their_panels() {
        let mut loft = Loft::default();
        loft.set_skin(3, 0, Skin::Glass);
        loft.set_skin(4, 1, Skin::Open);
        let n = loft.stations.len();
        let i = loft.insert_station(3);
        assert_eq!(i, 4);
        assert_eq!(loft.stations.len(), n + 1);
        assert_eq!(loft.skin(3, 0), Skin::Glass);
        assert_eq!(loft.skin(4, 0), Skin::Glass);
        assert_eq!(loft.skin(5, 1), Skin::Open);
        assert!(loft.remove_station(4));
        assert_eq!(loft.stations.len(), n);
        assert_eq!(loft.skin(4, 1), Skin::Open);
        let (g, _, o) = loft.skin_areas();
        assert!(g > 0.0 && o > 0.0);
    }

    #[test]
    fn panels_are_found_where_they_are() {
        let loft = Loft::default();
        let (p, _) = loft.surface(0.62, 270.0);
        let (seg, edge) = loft.panel_at(p);
        assert_eq!(edge, 0);
        assert_eq!(seg, loft.locate(p.y).0);
        let (p, _) = loft.surface(0.62, 90.0);
        assert_eq!(loft.panel_at(p).1, POINTS - 2);
    }
}
