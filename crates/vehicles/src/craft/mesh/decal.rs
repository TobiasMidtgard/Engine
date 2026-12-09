//! Livery decals: stripes and race numbers projected onto a painted body.
//!
//! A decal is a 2D shape given as a signed distance (negative inside) over a rectangle in
//! a projection plane. Rays cast from the plane along `dir` find the body's surface; each
//! grid cell is clipped to the shape by marching squares, so edges stay crisp curves at
//! any size, and the pieces sit a millimetre or two proud of the paint along its normal.

use engine_core::math::{Vec2, Vec3};
use engine_render::{Mesh, Vertex};

/// Where and how to project: the rectangle centred on `origin` spanned by unit vectors
/// `u` and `v` (half sizes `half`), shot along `dir`, cells about `cell` metres.
#[derive(Debug, Clone, Copy)]
pub struct Projector {
    pub origin: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub dir: Vec3,
    pub half: Vec2,
    pub cell: f32,
    /// How far proud of the surface, m.
    pub lift: f32,
    /// The steepest surface it lands on: the cosine between the surface normal and −dir.
    pub min_facing: f32,
}

/// The triangles of `target` that face the projector, binned over its rectangle.
struct Bins {
    n: usize,
    cells: Vec<Vec<usize>>,
    tris: Vec<[(Vec3, Vec3); 3]>,
}

impl Bins {
    fn new(target: &Mesh, pr: &Projector) -> Self {
        let n = 48;
        let mut cells = vec![Vec::new(); n * n];
        let mut tris = Vec::new();
        let at = |p: Vec3| {
            let d = p - pr.origin;
            Vec2::new(d.dot(pr.u), d.dot(pr.v))
        };
        let to_bin = |q: Vec2| {
            let x = ((q.x + pr.half.x) / (2.0 * pr.half.x) * n as f32).floor();
            let y = ((q.y + pr.half.y) / (2.0 * pr.half.y) * n as f32).floor();
            (x as isize, y as isize)
        };
        for t in target.indices.as_chunks::<3>().0 {
            let vtx = |k: u32| {
                let v = &target.vertices[k as usize];
                (Vec3::from(v.position), Vec3::from(v.normal))
            };
            let tri = [vtx(t[0]), vtx(t[1]), vtx(t[2])];
            let face = (tri[1].0 - tri[0].0).cross(tri[2].0 - tri[0].0);
            if face.dot(pr.dir) >= 0.0 {
                continue;
            }
            let qs = tri.map(|(p, _)| at(p));
            let lo = qs[0].min(qs[1]).min(qs[2]);
            let hi = qs[0].max(qs[1]).max(qs[2]);
            if hi.x < -pr.half.x || hi.y < -pr.half.y || lo.x > pr.half.x || lo.y > pr.half.y {
                continue;
            }
            let (x0, y0) = to_bin(lo);
            let (x1, y1) = to_bin(hi);
            let k = tris.len();
            tris.push(tri);
            for by in y0.max(0)..=y1.min(n as isize - 1) {
                for bx in x0.max(0)..=x1.min(n as isize - 1) {
                    cells[by as usize * n + bx as usize].push(k);
                }
            }
        }
        Self { n, cells, tris }
    }

    /// The nearest surface hit along the ray through (a, b): position and normal.
    fn hit(&self, pr: &Projector, q: Vec2) -> Option<(Vec3, Vec3)> {
        let bx = ((q.x + pr.half.x) / (2.0 * pr.half.x) * self.n as f32) as isize;
        let by = ((q.y + pr.half.y) / (2.0 * pr.half.y) * self.n as f32) as isize;
        let bx = bx.clamp(0, self.n as isize - 1) as usize;
        let by = by.clamp(0, self.n as isize - 1) as usize;
        let o = pr.origin + pr.u * q.x + pr.v * q.y;
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        for &k in &self.cells[by * self.n + bx] {
            let [(p0, n0), (p1, n1), (p2, n2)] = self.tris[k];
            // Möller–Trumbore.
            let (e1, e2) = (p1 - p0, p2 - p0);
            let h = pr.dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let inv = 1.0 / det;
            let s = o - p0;
            let bu = s.dot(h) * inv;
            if !(-1e-5..=1.0 + 1e-5).contains(&bu) {
                continue;
            }
            let qv = s.cross(e1);
            let bv = pr.dir.dot(qv) * inv;
            if bv < -1e-5 || bu + bv > 1.0 + 1e-5 {
                continue;
            }
            let t = e2.dot(qv) * inv;
            if t > 0.0 && best.is_none_or(|b| t < b.0) {
                let nrm = (n0 * (1.0 - bu - bv) + n1 * bu + n2 * bv).normalize_or(-pr.dir);
                best = Some((t, o + pr.dir * t, nrm));
            }
        }
        best.and_then(|(_, p, n)| (n.dot(-pr.dir) >= pr.min_facing).then_some((p, n)))
    }
}

/// Project the shape `sdf` (in the projector's (u, v) metres, negative inside) onto
/// `target`. Returns an empty mesh when nothing lands.
pub fn project(target: &Mesh, pr: &Projector, sdf: impl Fn(Vec2) -> f32) -> Mesh {
    let bins = Bins::new(target, pr);
    let nx = ((2.0 * pr.half.x / pr.cell).ceil() as usize).max(1);
    let ny = ((2.0 * pr.half.y / pr.cell).ceil() as usize).max(1);
    let (dx, dy) = (2.0 * pr.half.x / nx as f32, 2.0 * pr.half.y / ny as f32);
    let q = |i: usize, j: usize| Vec2::new(-pr.half.x + i as f32 * dx, -pr.half.y + j as f32 * dy);
    let mut d = vec![0.0f32; (nx + 1) * (ny + 1)];
    let mut hits = vec![None; (nx + 1) * (ny + 1)];
    for j in 0..=ny {
        for i in 0..=nx {
            let k = j * (nx + 1) + i;
            d[k] = sdf(q(i, j));
            // Only where the shape is near: far outside corners need no ray.
            if d[k] < dx.max(dy) * 2.0 {
                hits[k] = bins.hit(pr, q(i, j));
            }
        }
    }
    let mut verts: Vec<Vertex> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    // Cells whose corners land far apart along the ray straddle an edge of the body.
    let jump = dx.max(dy) * 4.0;
    for j in 0..ny {
        for i in 0..nx {
            let ks = [
                j * (nx + 1) + i,
                j * (nx + 1) + i + 1,
                (j + 1) * (nx + 1) + i + 1,
                (j + 1) * (nx + 1) + i,
            ];
            if ks.iter().all(|&k| d[k] >= 0.0) {
                continue;
            }
            let Some(c) = ks.map(|k| hits[k]).into_iter().collect::<Option<Vec<_>>>() else {
                continue;
            };
            let depth = |p: Vec3| (p - pr.origin).dot(pr.dir);
            let (lo, hi) = c.iter().fold((f32::MAX, f32::MIN), |(lo, hi), (p, _)| {
                (lo.min(depth(*p)), hi.max(depth(*p)))
            });
            if hi - lo > jump {
                continue;
            }
            let uv = [q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j + 1)];
            // Marching squares: the corners inside and the crossings on each edge, in order.
            let mut poly: Vec<(Vec3, Vec3, Vec2)> = Vec::new();
            for e in 0..4 {
                let (a, b) = (e, (e + 1) % 4);
                let (da, db) = (d[ks[a]], d[ks[b]]);
                if da < 0.0 {
                    poly.push((c[a].0, c[a].1, uv[a]));
                }
                if (da < 0.0) != (db < 0.0) {
                    let t = da / (da - db);
                    poly.push((
                        c[a].0.lerp(c[b].0, t),
                        c[a].1.lerp(c[b].1, t).normalize_or(c[a].1),
                        uv[a].lerp(uv[b], t),
                    ));
                }
            }
            if poly.len() < 3 {
                continue;
            }
            let base = verts.len() as u32;
            for (p, n, t) in &poly {
                verts.push(Vertex::new(*p + *n * pr.lift, *n, *t));
            }
            for k in 1..poly.len() as u32 - 1 {
                let (a, b, cc) = (base, base + k, base + k + 1);
                let pa = Vec3::from(verts[a as usize].position);
                let face = (Vec3::from(verts[b as usize].position) - pa)
                    .cross(Vec3::from(verts[cc as usize].position) - pa);
                if face.dot(Vec3::from(verts[a as usize].normal)) >= 0.0 {
                    idx.extend([a, b, cc]);
                } else {
                    idx.extend([a, cc, b]);
                }
            }
        }
    }
    Mesh::new(verts, idx)
}

/// Distance from `p` to the segment `a`–`b`.
fn seg(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Stroke paths of the digits 0–9 in a box 0.6 wide and 1 tall (origin bottom left).
fn digit_paths(n: u8) -> Vec<Vec<(f32, f32)>> {
    let six = vec![
        (0.52, 0.94),
        (0.34, 1.0),
        (0.14, 0.94),
        (0.03, 0.72),
        (0.0, 0.32),
        (0.08, 0.08),
        (0.3, 0.0),
        (0.52, 0.08),
        (0.6, 0.28),
        (0.52, 0.5),
        (0.3, 0.58),
        (0.08, 0.5),
        (0.01, 0.36),
    ];
    match n {
        0 => vec![vec![
            (0.3, 0.0),
            (0.52, 0.1),
            (0.6, 0.32),
            (0.6, 0.68),
            (0.52, 0.9),
            (0.3, 1.0),
            (0.08, 0.9),
            (0.0, 0.68),
            (0.0, 0.32),
            (0.08, 0.1),
            (0.3, 0.0),
        ]],
        1 => vec![vec![(0.1, 0.78), (0.34, 1.0), (0.34, 0.0)]],
        2 => vec![vec![
            (0.02, 0.78),
            (0.12, 0.94),
            (0.3, 1.0),
            (0.48, 0.94),
            (0.58, 0.78),
            (0.55, 0.6),
            (0.0, 0.0),
            (0.6, 0.0),
        ]],
        3 => vec![
            vec![
                (0.02, 0.9),
                (0.2, 1.0),
                (0.42, 1.0),
                (0.56, 0.88),
                (0.56, 0.66),
                (0.42, 0.55),
                (0.22, 0.55),
            ],
            vec![
                (0.42, 0.55),
                (0.58, 0.42),
                (0.58, 0.14),
                (0.42, 0.0),
                (0.18, 0.0),
                (0.0, 0.1),
            ],
        ],
        4 => vec![vec![(0.46, 0.0), (0.46, 1.0), (0.0, 0.3), (0.62, 0.3)]],
        5 => vec![vec![
            (0.56, 1.0),
            (0.06, 1.0),
            (0.02, 0.56),
            (0.3, 0.62),
            (0.5, 0.56),
            (0.6, 0.38),
            (0.58, 0.14),
            (0.42, 0.0),
            (0.18, 0.0),
            (0.0, 0.1),
        ]],
        6 => vec![six],
        7 => vec![vec![(0.0, 1.0), (0.6, 1.0), (0.18, 0.0)]],
        8 => vec![
            vec![
                (0.3, 0.56),
                (0.08, 0.66),
                (0.06, 0.86),
                (0.3, 1.0),
                (0.54, 0.86),
                (0.52, 0.66),
                (0.3, 0.56),
            ],
            vec![
                (0.3, 0.56),
                (0.04, 0.44),
                (0.0, 0.2),
                (0.12, 0.03),
                (0.3, 0.0),
                (0.48, 0.03),
                (0.6, 0.2),
                (0.56, 0.44),
                (0.3, 0.56),
            ],
        ],
        _ => vec![six.into_iter().map(|(x, y)| (0.6 - x, 1.0 - y)).collect()],
    }
}

/// A bold race number `n` (1–999) as a signed distance: `h` tall, centred on the origin.
pub fn number_sdf(n: u16, h: f32) -> impl Fn(Vec2) -> f32 {
    let digits: Vec<u8> = n.to_string().bytes().map(|b| b - b'0').collect();
    let (w, gap) = (0.6, 0.22);
    let total = digits.len() as f32 * w + (digits.len() as f32 - 1.0) * gap;
    let mut segs: Vec<(Vec2, Vec2)> = Vec::new();
    for (k, dgt) in digits.iter().enumerate() {
        let x0 = -total * 0.5 + k as f32 * (w + gap);
        for path in digit_paths(*dgt) {
            for pair in path.windows(2) {
                let p = |(x, y): (f32, f32)| Vec2::new((x0 + x) * h, (y - 0.5) * h);
                segs.push((p(pair[0]), p(pair[1])));
            }
        }
    }
    let stroke = 0.085 * h;
    move |q: Vec2| {
        segs.iter()
            .map(|(a, b)| seg(q, *a, *b))
            .fold(f32::MAX, f32::min)
            - stroke
    }
}

/// Paint a car body's livery decals: `stripes` (an index into [`crate::craft::STRIPES`])
/// in the accent colour and the race `number` in white roundels.
pub fn car_livery(
    d: &mut super::parts::Drawn,
    p: &crate::craft::Params,
    paint: super::parts::Paint,
    stripes: u8,
    number: u16,
) {
    use super::materials::Mat;
    use crate::craft::geometry::BodyShape;
    if stripes == 0 && number == 0 {
        return;
    }
    let mut body = Mesh::default();
    for pc in d.fixed.iter().filter(|pc| pc.mat == Mat::Gloss(paint.own)) {
        body.merge(&pc.mesh);
    }
    if body.indices.is_empty() {
        return;
    }
    let b = BodyShape::of(p);
    let (zf, zr) = b.axles();
    let (l, w, h, c) = (b.length, b.width, b.height, b.clearance);
    let buggy = b.style == 4;
    let stripe = Mat::Gloss(paint.accent);
    let mut add = |mat: Mat, m: Mesh| {
        if !m.indices.is_empty() {
            d.fixed.push(super::parts::Piece { mat, mesh: m });
        }
    };
    let over =
        |origin: Vec3, u: Vec3, v: Vec3, dir: Vec3, half: Vec2, cell: f32, lift: f32| Projector {
            origin,
            u,
            v,
            dir,
            half,
            cell,
            lift,
            min_facing: 0.45,
        };
    if stripes & 1 == 1 {
        // Twin stripes nose to tail: from above, then down the nose and the tail.
        let twin = |q: Vec2| (q.x.abs() - 0.105).abs() - 0.07;
        let top = c + h + 1.0;
        for pr in [
            over(
                Vec3::new(0.0, top, 0.0),
                Vec3::X,
                Vec3::Z,
                Vec3::NEG_Y,
                Vec2::new(0.25, l * 0.5 + 0.05),
                0.012,
                0.0012,
            ),
            over(
                Vec3::new(0.0, c + h * 0.5, -l),
                Vec3::X,
                Vec3::Y,
                Vec3::Z,
                Vec2::new(0.25, h * 0.6),
                0.012,
                0.0012,
            ),
            over(
                Vec3::new(0.0, c + h * 0.5, l),
                Vec3::X,
                Vec3::Y,
                Vec3::NEG_Z,
                Vec2::new(0.25, h * 0.6),
                0.012,
                0.0012,
            ),
        ] {
            add(stripe, project(&body, &pr, twin));
        }
    }
    let side_y = if buggy { c + 0.13 } else { c + h * 0.36 };
    if stripes & 2 == 2 {
        // A side stripe with a pinstripe above it, rising slightly toward the tail.
        for s in [-1.0f32, 1.0] {
            let pr = over(
                Vec3::new(s * (w * 0.5 + 1.0), side_y, 0.0),
                Vec3::Z,
                Vec3::Y,
                Vec3::X * -s,
                Vec2::new(l * 0.5 + 0.05, 0.2),
                0.01,
                0.0012,
            );
            let rise = 0.04 / l;
            add(
                stripe,
                project(&body, &pr, move |q| {
                    let y = q.y - q.x * rise;
                    (y.abs() - 0.035).min((y - 0.075).abs() - 0.009)
                }),
            );
        }
    }
    if number > 0 {
        let white = Mat::Satin(0xf3f2ee);
        let ink = Mat::Satin(0x121315);
        let r = if buggy {
            0.19
        } else {
            (h * 0.21).clamp(0.16, 0.26)
        };
        let disc = move |q: Vec2| q.length() - r;
        let digits = number_sdf(number, r * 1.12);
        let mut spots = Vec::new();
        // On the bonnet, reading from the front, and on the roof for the buggy.
        let bonnet_z = if buggy { zf + 0.1 } else { zf + 0.12 };
        spots.push(over(
            Vec3::new(0.0, c + h + 1.0, bonnet_z),
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::NEG_Y,
            Vec2::splat(r + 0.02),
            0.006,
            0.0022,
        ));
        if buggy {
            spots.push(over(
                Vec3::new(0.0, c + h + 1.0, (zf + zr) * 0.5 - 0.1),
                Vec3::NEG_X,
                Vec3::Z,
                Vec3::NEG_Y,
                Vec2::splat(r + 0.02),
                0.006,
                0.0022,
            ));
        } else {
            // On both doors, reading from beside the car.
            let z = zf + (zr - zf) * 0.42;
            for s in [-1.0f32, 1.0] {
                spots.push(over(
                    Vec3::new(s * (w * 0.5 + 1.0), c + h * 0.42, z),
                    Vec3::Z * -s,
                    Vec3::Y,
                    Vec3::X * -s,
                    Vec2::splat(r + 0.02),
                    0.006,
                    0.0022,
                ));
            }
        }
        for pr in spots {
            add(white, project(&body, &pr, disc));
            let ink_pr = Projector {
                lift: pr.lift + 0.0012,
                ..pr
            };
            add(ink, project(&body, &ink_pr, |q| digits(q).max(disc(q))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::mesh::shapes::rbox;

    #[test]
    fn a_disc_lands_on_a_box_top_and_follows_it() {
        let target = rbox(Vec3::ZERO, Vec3::new(1.0, 0.2, 1.0), 0.05);
        let pr = Projector {
            origin: Vec3::new(0.0, 1.0, 0.0),
            u: Vec3::X,
            v: Vec3::Z,
            dir: Vec3::NEG_Y,
            half: Vec2::splat(0.5),
            cell: 0.02,
            lift: 0.002,
            min_facing: 0.3,
        };
        let m = project(&target, &pr, |q| q.length() - 0.4);
        assert!(m.triangle_count() > 500);
        let area: f32 = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let p = |k: u32| Vec3::from(m.vertices[k as usize].position);
                (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length() * 0.5
            })
            .sum();
        let want = std::f32::consts::PI * 0.16;
        assert!((area - want).abs() < want * 0.02, "area {area} vs {want}");
        for v in &m.vertices {
            assert!((v.position[1] - 0.202).abs() < 1e-3);
            assert!(v.normal[1] > 0.99);
        }
    }

    #[test]
    fn every_number_draws() {
        for n in [1u16, 7, 10, 42, 88, 199, 360] {
            let f = number_sdf(n, 1.0);
            let inside = (0..200)
                .flat_map(|i| (0..100).map(move |j| (i, j)))
                .filter(|&(i, j)| {
                    f(Vec2::new(i as f32 / 100.0 - 1.0, j as f32 / 100.0 - 0.5)) < 0.0
                })
                .count();
            assert!(inside > 400, "{n}: {inside}");
        }
    }
}
