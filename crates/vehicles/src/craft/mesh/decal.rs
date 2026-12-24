//! Livery decals: stripes and race numbers projected onto a painted body, and markings
//! (lettering, roundels, stripes, flags) stuck anywhere on any part.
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

// ---------------------------------------------------------------------------------------
// Markings stuck on any part ([`crate::craft::Decal`]).

/// Stroke paths of a letter or sign in a box 0.6 wide and 1 tall (origin bottom left);
/// unknown characters draw nothing.
fn glyph(c: char) -> Vec<Vec<(f32, f32)>> {
    let o = vec![
        (0.15, 0.0),
        (0.0, 0.2),
        (0.0, 0.8),
        (0.15, 1.0),
        (0.45, 1.0),
        (0.6, 0.8),
        (0.6, 0.2),
        (0.45, 0.0),
        (0.15, 0.0),
    ];
    let p = vec![
        (0.0, 0.0),
        (0.0, 1.0),
        (0.45, 1.0),
        (0.6, 0.86),
        (0.6, 0.6),
        (0.45, 0.46),
        (0.0, 0.46),
    ];
    let c_arc = vec![
        (0.6, 0.85),
        (0.45, 1.0),
        (0.15, 1.0),
        (0.0, 0.8),
        (0.0, 0.2),
        (0.15, 0.0),
        (0.45, 0.0),
        (0.6, 0.15),
    ];
    match c {
        '0'..='9' => digit_paths(c as u8 - b'0'),
        'A' => vec![
            vec![(0.0, 0.0), (0.3, 1.0), (0.6, 0.0)],
            vec![(0.1, 0.33), (0.5, 0.33)],
        ],
        'B' => vec![vec![
            (0.0, 0.52),
            (0.42, 0.52),
            (0.55, 0.64),
            (0.55, 0.88),
            (0.42, 1.0),
            (0.0, 1.0),
            (0.0, 0.0),
            (0.45, 0.0),
            (0.6, 0.13),
            (0.6, 0.39),
            (0.45, 0.52),
        ]],
        'C' => vec![c_arc],
        'D' => vec![vec![
            (0.0, 0.0),
            (0.0, 1.0),
            (0.35, 1.0),
            (0.6, 0.75),
            (0.6, 0.25),
            (0.35, 0.0),
            (0.0, 0.0),
        ]],
        'E' => vec![
            vec![(0.6, 1.0), (0.0, 1.0), (0.0, 0.0), (0.6, 0.0)],
            vec![(0.0, 0.52), (0.45, 0.52)],
        ],
        'F' => vec![
            vec![(0.6, 1.0), (0.0, 1.0), (0.0, 0.0)],
            vec![(0.0, 0.52), (0.45, 0.52)],
        ],
        'G' => {
            let mut g = c_arc;
            g.extend([(0.6, 0.45), (0.33, 0.45)]);
            vec![g]
        }
        'H' => vec![
            vec![(0.0, 0.0), (0.0, 1.0)],
            vec![(0.6, 0.0), (0.6, 1.0)],
            vec![(0.0, 0.52), (0.6, 0.52)],
        ],
        'I' => vec![
            vec![(0.3, 0.0), (0.3, 1.0)],
            vec![(0.12, 1.0), (0.48, 1.0)],
            vec![(0.12, 0.0), (0.48, 0.0)],
        ],
        'J' => vec![vec![
            (0.6, 1.0),
            (0.6, 0.2),
            (0.45, 0.0),
            (0.15, 0.0),
            (0.0, 0.2),
        ]],
        'K' => vec![
            vec![(0.0, 0.0), (0.0, 1.0)],
            vec![(0.6, 1.0), (0.0, 0.38)],
            vec![(0.2, 0.58), (0.6, 0.0)],
        ],
        'L' => vec![vec![(0.0, 1.0), (0.0, 0.0), (0.6, 0.0)]],
        'M' => vec![vec![
            (0.0, 0.0),
            (0.0, 1.0),
            (0.3, 0.42),
            (0.6, 1.0),
            (0.6, 0.0),
        ]],
        'N' => vec![vec![(0.0, 0.0), (0.0, 1.0), (0.6, 0.0), (0.6, 1.0)]],
        'O' => vec![o],
        'P' => vec![p],
        'Q' => vec![o, vec![(0.36, 0.24), (0.64, -0.06)]],
        'R' => vec![p, vec![(0.3, 0.46), (0.6, 0.0)]],
        'S' => vec![vec![
            (0.6, 0.85),
            (0.45, 1.0),
            (0.15, 1.0),
            (0.0, 0.86),
            (0.0, 0.66),
            (0.15, 0.53),
            (0.45, 0.47),
            (0.6, 0.34),
            (0.6, 0.14),
            (0.45, 0.0),
            (0.15, 0.0),
            (0.0, 0.15),
        ]],
        'T' => vec![vec![(0.0, 1.0), (0.6, 1.0)], vec![(0.3, 1.0), (0.3, 0.0)]],
        'U' => vec![vec![
            (0.0, 1.0),
            (0.0, 0.2),
            (0.15, 0.0),
            (0.45, 0.0),
            (0.6, 0.2),
            (0.6, 1.0),
        ]],
        'V' => vec![vec![(0.0, 1.0), (0.3, 0.0), (0.6, 1.0)]],
        'W' => vec![vec![
            (0.0, 1.0),
            (0.13, 0.0),
            (0.3, 0.62),
            (0.47, 0.0),
            (0.6, 1.0),
        ]],
        'X' => vec![vec![(0.0, 0.0), (0.6, 1.0)], vec![(0.0, 1.0), (0.6, 0.0)]],
        'Y' => vec![
            vec![(0.0, 1.0), (0.3, 0.5), (0.6, 1.0)],
            vec![(0.3, 0.5), (0.3, 0.0)],
        ],
        'Z' => vec![vec![(0.0, 1.0), (0.6, 1.0), (0.0, 0.0), (0.6, 0.0)]],
        '-' => vec![vec![(0.1, 0.5), (0.5, 0.5)]],
        '.' => vec![vec![(0.28, 0.03), (0.32, 0.03)]],
        '/' => vec![vec![(0.05, 0.0), (0.55, 1.0)]],
        _ => Vec::new(),
    }
}

/// Lettering `text` one unit tall (capital height) as a signed distance, centred on the
/// origin; with its width.
pub fn text_sdf(text: &str) -> (impl Fn(Vec2) -> f32 + use<>, f32) {
    let chars: Vec<char> = text.to_uppercase().chars().collect();
    let (w, gap) = (0.6, 0.24);
    let n = chars.len().max(1) as f32;
    let total = n * w + (n - 1.0) * gap;
    let mut segs: Vec<(Vec2, Vec2)> = Vec::new();
    for (k, ch) in chars.iter().enumerate() {
        let x0 = -total * 0.5 + k as f32 * (w + gap);
        for path in glyph(*ch) {
            for pair in path.windows(2) {
                let p = |(x, y): (f32, f32)| Vec2::new(x0 + x, y - 0.5);
                segs.push((p(pair[0]), p(pair[1])));
            }
        }
    }
    let stroke = 0.09;
    (
        move |q: Vec2| {
            segs.iter()
                .map(|(a, b)| seg(q, *a, *b))
                .fold(f32::MAX, f32::min)
                - stroke
        },
        total + 2.0 * stroke,
    )
}

/// A five-pointed star of outer radius `r` (inner `r·rf`), point up.
fn star5(p: Vec2, r: f32, rf: f32) -> f32 {
    let k1 = Vec2::new(0.809_017, -0.587_785);
    let k2 = Vec2::new(-k1.x, k1.y);
    let mut p = Vec2::new(p.x.abs(), p.y);
    p -= 2.0 * k1.dot(p).max(0.0) * k1;
    p -= 2.0 * k2.dot(p).max(0.0) * k2;
    p.x = p.x.abs();
    p.y -= r;
    let ba = rf * Vec2::new(-k1.y, k1.x) - Vec2::new(0.0, 1.0);
    let h = (p.dot(ba) / ba.dot(ba)).clamp(0.0, r);
    (p - ba * h).length() * (p.y * ba.x - p.x * ba.y).signum()
}

/// A closed polygon's signed distance (either winding).
fn polygon(p: Vec2, v: &[Vec2]) -> f32 {
    let mut d = (p - v[0]).length_squared();
    let mut s = 1.0;
    let n = v.len();
    let mut j = n - 1;
    for i in 0..n {
        let e = v[j] - v[i];
        let w = p - v[i];
        let b = w - e * (w.dot(e) / e.dot(e)).clamp(0.0, 1.0);
        d = d.min(b.length_squared());
        let c = [p.y >= v[i].y, p.y < v[j].y, e.x * w.y > e.y * w.x];
        if c.iter().all(|x| *x) || c.iter().all(|x| !*x) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

fn rect(p: Vec2, lo: Vec2, hi: Vec2) -> f32 {
    let c = (lo + hi) * 0.5;
    let h = (hi - lo) * 0.5;
    let q = (p - c).abs() - h;
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0)
}

type Sdf = Box<dyn Fn(Vec2) -> f32>;

/// White, for the middles of roundels and flags.
const WHITE: u32 = 0xf2f1ec;

/// A decal shape one unit tall: its width and its colour layers, bottom first.
pub fn layers(d: &crate::craft::Decal) -> (f32, Vec<(u32, Sdf)>) {
    let (c1, c2) = (d.color, d.color2);
    let pts = |v: &[(f32, f32)]| v.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>();
    match d.shape {
        1 => (
            1.0,
            vec![
                (c1, Box::new(|q: Vec2| q.length() - 0.5)),
                (WHITE, Box::new(|q: Vec2| q.length() - 0.34)),
                (c2, Box::new(|q: Vec2| q.length() - 0.17)),
            ],
        ),
        2 => (1.0, vec![(c1, Box::new(|q| star5(q, 0.5, 0.42)))]),
        3 => (
            1.0,
            vec![
                (c1, Box::new(|q: Vec2| q.length() - 0.5)),
                (c2, Box::new(|q| star5(q, 0.4, 0.42))),
            ],
        ),
        4 => {
            let segs = [
                (Vec2::new(-0.48, 0.28), Vec2::new(0.0, -0.22)),
                (Vec2::new(0.0, -0.22), Vec2::new(0.48, 0.28)),
            ];
            (
                1.1,
                vec![(
                    c1,
                    Box::new(move |q| {
                        seg(q, segs[0].0, segs[0].1).min(seg(q, segs[1].0, segs[1].1)) - 0.11
                    }),
                )],
            )
        }
        5 => {
            let w = 12.0;
            (
                w,
                vec![
                    (
                        c1,
                        Box::new(move |q| {
                            rect(q, Vec2::new(-w * 0.5, -0.1), Vec2::new(w * 0.5, 0.5))
                        }),
                    ),
                    (
                        c2,
                        Box::new(move |q| {
                            rect(q, Vec2::new(-w * 0.5, -0.42), Vec2::new(w * 0.5, -0.26))
                        }),
                    ),
                ],
            )
        }
        6 => {
            let w = 4.0;
            let outer = move |q: Vec2| rect(q, Vec2::new(-w * 0.5, -0.5), Vec2::new(w * 0.5, 0.5));
            (
                w,
                vec![
                    (c2, Box::new(outer)),
                    (
                        c1,
                        Box::new(move |q: Vec2| {
                            let c = (q + Vec2::new(w * 0.5, 0.5)) / 0.5;
                            let f = c - c.floor() - Vec2::splat(0.5);
                            let on = (c.x.floor() + c.y.floor()).rem_euclid(2.0) < 0.5;
                            let edge = (0.5 - f.x.abs()).min(0.5 - f.y.abs()) * 0.5;
                            (if on { -edge } else { edge }).max(outer(q))
                        }),
                    ),
                ],
            )
        }
        7 => {
            let (w, t) = (1.5, 0.5);
            (
                w,
                vec![
                    (
                        WHITE,
                        Box::new(move |q| rect(q, Vec2::new(-w * 0.5, -t), Vec2::new(w * 0.5, t))),
                    ),
                    (
                        c1,
                        Box::new(move |q| rect(q, Vec2::new(-w * 0.5, -t), Vec2::new(-w / 6.0, t))),
                    ),
                    (
                        c2,
                        Box::new(move |q| rect(q, Vec2::new(w / 6.0, -t), Vec2::new(w * 0.5, t))),
                    ),
                ],
            )
        }
        8 => {
            let v = pts(&[
                (-0.04, 0.5),
                (0.22, 0.5),
                (0.05, 0.1),
                (0.24, 0.1),
                (-0.17, -0.5),
                (-0.02, -0.04),
                (-0.22, -0.04),
            ]);
            (0.6, vec![(c1, Box::new(move |q| polygon(q, &v)))])
        }
        9 => {
            let v = pts(&[
                (-0.8, 0.17),
                (0.22, 0.17),
                (0.22, 0.45),
                (0.8, 0.0),
                (0.22, -0.45),
                (0.22, -0.17),
                (-0.8, -0.17),
            ]);
            (1.6, vec![(c1, Box::new(move |q| polygon(q, &v)))])
        }
        _ => {
            let (f, w) = text_sdf(if d.text.is_empty() { "TEXT" } else { &d.text });
            (w, vec![(c1, Box::new(f))])
        }
    }
}

/// What markings are stuck on: everything a part draws except glass, lamps, cells and
/// spinning discs.
pub fn paint_target(pieces: &[super::parts::Piece]) -> Mesh {
    use super::materials::Mat;
    let mut m = Mesh::default();
    for pc in pieces {
        if !matches!(
            pc.mat,
            Mat::Glass
                | Mat::CarGlass
                | Mat::Blur
                | Mat::Lamp
                | Mat::TailLamp
                | Mat::LampLens
                | Mat::TailLens
                | Mat::Solar
        ) {
            m.merge(&pc.mesh);
        }
    }
    m
}

/// Project `d` onto `target` (both in the part's frame, mirrored in X when `mirrored`):
/// one mesh per colour layer, each a little prouder than the one below.
pub fn stick(target: &Mesh, d: &crate::craft::Decal, mirrored: bool) -> Vec<(u32, Mesh)> {
    let m = |a: [f32; 3]| {
        let v = Vec3::from(a);
        if mirrored {
            Vec3::new(-v.x, v.y, v.z)
        } else {
            v
        }
    };
    let n = m(d.normal).normalize_or(Vec3::Z);
    let up = m(d.up);
    let mut v = up - n * up.dot(n);
    if v.length_squared() < 1e-6 {
        v = n.any_orthonormal_vector();
    }
    let v = v.normalize();
    let dir = -n;
    let u = dir.cross(v);
    let turn = engine_core::math::Quat::from_axis_angle(n, d.turn.to_radians());
    let (u, v) = (turn * u, turn * v);
    let size = d.size.max(0.01);
    let stretch = d.stretch.clamp(0.1, 20.0);
    let (w, layers) = layers(d);
    let margin = 0.08 * size;
    let half = Vec2::new(w * stretch * 0.5 * size + margin, 0.5 * size + margin);
    let back = size + half.x * 0.3;
    // Fine enough for a letter's stroke, at most about 200k cells.
    let mut cell = size / if d.shape == 0 { 40.0 } else { 30.0 };
    let cells = 4.0 * half.x * half.y / (cell * cell);
    if cells > 200_000.0 {
        cell *= (cells / 200_000.0).sqrt();
    }
    let lift = (0.002 + 0.004 * size).min(0.02);
    let at = m(d.at);
    layers
        .into_iter()
        .enumerate()
        .filter_map(|(k, (color, sdf))| {
            let pr = Projector {
                origin: at + n * back,
                u,
                v,
                dir,
                half,
                cell,
                lift: lift * (1.0 + k as f32 * 0.8),
                min_facing: 0.2,
            };
            let mesh = project(target, &pr, |q| {
                let q = Vec2::new(q.x / (size * stretch), q.y / size);
                sdf(q) * size
            });
            (!mesh.indices.is_empty()).then_some((color, mesh))
        })
        .collect()
}

/// Where a ray from `origin` along `dir` first meets `target`: the point and its normal.
pub fn aim(target: &Mesh, origin: Vec3, dir: Vec3) -> Option<(Vec3, Vec3)> {
    let dir = dir.normalize_or(Vec3::NEG_Z);
    let u = dir.any_orthonormal_vector();
    let pr = Projector {
        origin,
        u,
        v: dir.cross(u),
        dir,
        half: Vec2::splat(0.01),
        cell: 0.01,
        lift: 0.0,
        min_facing: 0.0,
    };
    Bins::new(target, &pr).hit(&pr, Vec2::ZERO)
}

/// What a part's markings go on, in the part's own frame ([`paint_target`] of it drawn).
pub fn skin_of(kind: crate::craft::PartKind, params: &crate::craft::Params) -> Mesh {
    let paint = super::parts::Paint {
        own: 1,
        primary: 2,
        secondary: 3,
        accent: 4,
        trim: 5,
    };
    let drawn = super::parts::draw(kind, params, paint, Default::default());
    paint_target(&drawn.fixed)
}

/// Half a marking's width and height, m.
pub fn half(d: &crate::craft::Decal) -> Vec2 {
    let size = d.size.max(0.01);
    Vec2::new(layers(d).0 * d.stretch.clamp(0.1, 20.0), 1.0) * size * 0.5
}

/// A marking `draft` stuck where a ray (in the part's own frame) meets the part, upright
/// along `up`. `None` when the ray misses it.
pub fn place(
    kind: crate::craft::PartKind,
    params: &crate::craft::Params,
    origin: Vec3,
    dir: Vec3,
    up: Vec3,
    draft: &crate::craft::Decal,
) -> Option<crate::craft::Decal> {
    place_on(&skin_of(kind, params), origin, dir, up, draft)
}

/// [`place`] on a skin already drawn ([`skin_of`]).
pub fn place_on(
    skin: &Mesh,
    origin: Vec3,
    dir: Vec3,
    up: Vec3,
    draft: &crate::craft::Decal,
) -> Option<crate::craft::Decal> {
    let (at, n) = aim(skin, origin, dir)?;
    Some(crate::craft::Decal {
        at: at.to_array(),
        normal: n.normalize_or(-dir).to_array(),
        up: up.to_array(),
        ..draft.clone()
    })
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

    #[test]
    fn every_letter_and_sign_draws() {
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-./".chars() {
            let (f, w) = text_sdf(&c.to_string());
            let inside = (0..60)
                .flat_map(|j| (0..60).map(move |i| (i, j)))
                .filter(|(i, j)| {
                    f(Vec2::new(
                        (*i as f32 / 59.0 - 0.5) * w,
                        *j as f32 / 59.0 - 0.5,
                    )) < 0.0
                })
                .count();
            assert!(inside > 30, "{c}: {inside}");
        }
    }

    #[test]
    fn markings_land_on_a_part_and_read_the_right_way_on_its_mirror() {
        use crate::craft::{Decal, Part, PartKind};
        let part = Part::new(PartKind::Tube)
            .with("length", 6.0)
            .with("radius_top", 1.0)
            .with("radius_bottom", 1.0);
        let params = part.all_params();
        let draft = Decal::text("LN-ABC", 0.5, 0x112233);
        // From +X toward the axis: it lands on the side, its normal +X.
        let d = place(
            PartKind::Tube,
            &params,
            Vec3::new(5.0, 0.5, 0.0),
            Vec3::NEG_X,
            Vec3::Z,
            &draft,
        )
        .unwrap();
        assert!((d.at[0] - 1.0).abs() < 0.05, "{:?}", d.at);
        assert!(d.normal[0] > 0.9);
        let drawn = super::super::parts::draw(
            PartKind::Tube,
            &params,
            super::super::parts::Paint {
                own: 1,
                primary: 2,
                secondary: 3,
                accent: 4,
                trim: 5,
            },
            Default::default(),
        );
        let target = paint_target(&drawn.fixed);
        for mirrored in [false, true] {
            let t = if mirrored {
                crate::models::aircraft::toolkit::mirrored_x(&target)
            } else {
                target.clone()
            };
            let out = stick(&t, &d, mirrored);
            assert_eq!(out.len(), 1);
            let m = &out[0].1;
            assert!(m.indices.len() > 300, "{}", m.indices.len());
            // On the +X side, or the −X side for the mirror.
            let x: f32 =
                m.vertices.iter().map(|v| v.position[0]).sum::<f32>() / m.vertices.len() as f32;
            assert!(if mirrored { x < -0.9 } else { x > 0.9 }, "{x}");
            // It runs along the tube (Z is up), the words' width long.
            let (lo, hi) = m.vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
                (lo.min(v.position[1]), hi.max(v.position[1]))
            });
            assert!(hi - lo > 2.0 && hi - lo < 2.8, "{}", hi - lo);
        }
        // Every shape lands.
        for k in 0..crate::craft::DECALS.len() as u8 {
            let s = Decal {
                shape: k,
                ..d.clone()
            };
            assert!(!stick(&target, &s, false).is_empty(), "{}", s.name());
        }
    }
}
