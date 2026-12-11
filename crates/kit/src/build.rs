//! The mesh builder pieces are made with: shapes added in the piece's frame, merged into one
//! mesh per material, with a tint per stone, tile or plank (vertex colors multiply the
//! material's color) so a wall of a hundred stones is one draw and no two stones look alike.

use engine_core::math::{Quat, Vec2, Vec3, Vec4};
use engine_render::Mesh;
use engine_render::mesh::{cuboid, cylinder, rounded_cuboid, uv_sphere};

use crate::mats::{Dye, Mat};

/// A steady random stream (xorshift), so a piece looks the same on every build. It draws
/// through a shared reference, so `b.cube(.., b.rng.s())` reads naturally.
#[derive(Debug, Clone)]
pub struct Rng(std::cell::Cell<u32>);

impl Rng {
    pub fn new(seed: u32) -> Self {
        let mut s = seed.wrapping_mul(0x9e37_79b9) ^ 0x2545_f491;
        if s == 0 {
            s = 0x1234_5678;
        }
        let r = Rng(std::cell::Cell::new(s));
        r.next();
        r
    }

    pub fn next(&self) -> u32 {
        let mut x = self.0.get();
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0.set(x);
        x
    }

    /// 0..1.
    pub fn f(&self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }

    /// -1..1.
    pub fn s(&self) -> f32 {
        self.f() * 2.0 - 1.0
    }

    /// `a..b`.
    pub fn range(&self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }

    /// One of `n`.
    pub fn pick(&self, n: usize) -> usize {
        (self.next() as usize) % n.max(1)
    }
}

/// A collider box in the piece's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solid {
    pub center: Vec3,
    pub rot: Quat,
    pub half: Vec3,
    pub mat: Mat,
}

/// Collects a piece's geometry.
pub struct Builder {
    /// One mesh per material and dye.
    pub meshes: Vec<(Mat, Dye, Mesh)>,
    pub solids: Vec<Solid>,
    pub rng: Rng,
    /// Multiplies the color of what is added next.
    pub tint: Vec3,
    /// The building colour what is added next takes from its material (see [`Dye`]).
    pub dye: Dye,
    pos: Vec3,
    rot: Quat,
}

impl Builder {
    pub fn new(seed: u32) -> Self {
        Self {
            meshes: Vec::new(),
            solids: Vec::new(),
            rng: Rng::new(seed),
            tint: Vec3::ONE,
            dye: Dye::None,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
        }
    }

    /// Build inside a frame moved to `at` and turned by `rot` (frames nest).
    pub fn at(&mut self, at: Vec3, rot: Quat, f: impl FnOnce(&mut Self)) {
        let (p, r) = (self.pos, self.rot);
        self.pos = p + r * at;
        self.rot = r * rot;
        f(self);
        self.pos = p;
        self.rot = r;
    }

    /// The current frame's point `p` in the piece's frame.
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.pos + self.rot * p
    }

    /// Plain color for what follows.
    pub fn plain(&mut self) -> &mut Self {
        self.tint = Vec3::ONE;
        self.dye = Dye::None;
        self
    }

    /// A random brightness within ±`amount` (and a hint of warmth) for what follows.
    pub fn vary(&mut self, amount: f32) -> &mut Self {
        let b = 1.0 + self.rng.s() * amount;
        let w = self.rng.s() * amount * 0.25;
        self.tint = Vec3::new(b * (1.0 + w), b, b * (1.0 - w));
        self.dye = Dye::None;
        self
    }

    /// An exact tint for what follows.
    pub fn tinted(&mut self, t: Vec3) -> &mut Self {
        self.tint = t;
        self.dye = Dye::None;
        self
    }

    /// What follows takes one of its building's colours (plaster, paint) from its material,
    /// times `shade` in the mesh. Any other tint call ends it.
    pub fn dyed(&mut self, dye: Dye, shade: Vec3) -> &mut Self {
        self.tint = shade;
        self.dye = dye;
        self
    }

    fn bucket(&mut self, mat: Mat) -> &mut Mesh {
        let dye = self.dye;
        let i = match self
            .meshes
            .iter()
            .position(|(m, d, _)| *m == mat && *d == dye)
        {
            Some(i) => i,
            None => {
                self.meshes.push((mat, dye, Mesh::default()));
                self.meshes.len() - 1
            }
        };
        &mut self.meshes[i].2
    }

    /// Add a mesh at `at` turned by `rot` (in the current frame).
    pub fn add(&mut self, mat: Mat, mesh: &Mesh, at: Vec3, rot: Quat) {
        let (fp, fr) = (self.pos, self.rot);
        let r = fr * rot;
        let p = fp + fr * at;
        let color = Vec4::new(self.tint.x, self.tint.y, self.tint.z, 1.0).to_array();
        let out = self.bucket(mat);
        let base = out.vertices.len() as u32;
        out.vertices.extend(mesh.vertices.iter().map(|v| {
            let mut v = *v;
            v.position = (p + r * Vec3::from(v.position)).to_array();
            v.normal = (r * Vec3::from(v.normal)).to_array();
            v.color = [
                v.color[0] * color[0],
                v.color[1] * color[1],
                v.color[2] * color[2],
                v.color[3],
            ];
            v
        }));
        out.indices.extend(mesh.indices.iter().map(|i| i + base));
    }

    /// A sharp box `size` with its middle at `at`.
    pub fn cube(&mut self, mat: Mat, size: Vec3, at: Vec3) -> &mut Self {
        self.cube_r(mat, size, at, Quat::IDENTITY)
    }

    pub fn cube_r(&mut self, mat: Mat, size: Vec3, at: Vec3, rot: Quat) -> &mut Self {
        if size.min_element() > 0.0 {
            self.add(mat, &cuboid(size), at, rot);
        }
        self
    }

    /// A box with chamfered edges (beams, stones big enough to catch the light on an edge):
    /// 44 triangles, where a rounded box would take over a hundred.
    pub fn bevel(&mut self, mat: Mat, size: Vec3, at: Vec3, rot: Quat) -> &mut Self {
        let c = (size.min_element() * 0.12).min(0.03);
        if c < 0.004 {
            return self.cube_r(mat, size, at, rot);
        }
        self.add(mat, &chamfer_box(size, c), at, rot);
        self
    }

    /// A box with rounded edges (sacks, bales, cushions).
    pub fn soft(&mut self, mat: Mat, size: Vec3, radius: f32, at: Vec3, rot: Quat) -> &mut Self {
        self.add(mat, &rounded_cuboid(size, radius, 2), at, rot);
        self
    }

    /// A collider box (no mesh), in the current frame.
    pub fn solid(&mut self, mat: Mat, size: Vec3, at: Vec3, rot: Quat) -> &mut Self {
        self.solids.push(Solid {
            center: self.point(at),
            rot: self.rot * rot,
            half: size * 0.5,
            mat,
        });
        self
    }

    /// A box that is also solid.
    pub fn wall(&mut self, mat: Mat, size: Vec3, at: Vec3) -> &mut Self {
        self.cube(mat, size, at);
        self.solid(mat, size, at, Quat::IDENTITY)
    }

    /// A cylinder (cone when `top` is 0) standing from `base` up `h`.
    pub fn post(&mut self, mat: Mat, bottom: f32, top: f32, h: f32, base: Vec3, segs: u32) {
        self.add(
            mat,
            &cylinder(bottom, top, h, segs.max(3)),
            base + Vec3::Y * (h * 0.5),
            Quat::IDENTITY,
        );
    }

    /// A cylinder of radius `r` from `a` to `b`.
    pub fn rod(&mut self, mat: Mat, a: Vec3, b: Vec3, r: f32, segs: u32) {
        let d = b - a;
        let len = d.length();
        if len < 1e-4 {
            return;
        }
        let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
        self.add(mat, &cylinder(r, r, len, segs.max(3)), (a + b) * 0.5, rot);
    }

    /// A box `w` wide and `d` deep from `a` to `b`, its width kept level where it can be.
    pub fn beam(&mut self, mat: Mat, a: Vec3, b: Vec3, w: f32, d: f32) {
        let dir = b - a;
        let len = dir.length();
        if len < 1e-4 {
            return;
        }
        let x = dir / len;
        let up = if x.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
        let z = x.cross(up).normalize();
        let y = z.cross(x);
        let rot = Quat::from_mat3(&engine_core::math::Mat3::from_cols(x, y, z));
        self.bevel(mat, Vec3::new(len, w, d), (a + b) * 0.5, rot);
    }

    pub fn ball(&mut self, mat: Mat, r: f32, at: Vec3, segs: u32) {
        self.add(mat, &uv_sphere(r, segs.max(4)), at, Quat::IDENTITY);
    }

    /// A rope or chain of radius `r` hanging from `a` to `b`, `sag` meters at its lowest.
    pub fn rope(&mut self, mat: Mat, a: Vec3, b: Vec3, sag: f32, r: f32) {
        let n = (((b - a).length() / 0.5).ceil() as usize).clamp(2, 40);
        let mut prev = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let p = a.lerp(b, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t));
            self.rod(mat, prev, p, r, 5);
            prev = p;
        }
    }

    /// A convex polygon in the XY plane (counter-clockwise seen from +Z) made `depth` thick
    /// along Z, centered on `at`.
    pub fn prism(&mut self, mat: Mat, poly: &[Vec2], depth: f32, at: Vec3, rot: Quat) {
        if poly.len() < 3 {
            return;
        }
        let mut m = Mesh::default();
        let hz = depth * 0.5;
        let v = |p: Vec3, n: Vec3, uv: Vec2| engine_render::Vertex::new(p, n, uv);
        // Caps.
        for (z, n) in [(hz, Vec3::Z), (-hz, Vec3::NEG_Z)] {
            let base = m.vertices.len() as u32;
            for p in poly {
                m.vertices.push(v(Vec3::new(p.x, p.y, z), n, *p));
            }
            for i in 1..poly.len() as u32 - 1 {
                if n.z > 0.0 {
                    m.indices.extend_from_slice(&[base, base + i, base + i + 1]);
                } else {
                    m.indices.extend_from_slice(&[base, base + i + 1, base + i]);
                }
            }
        }
        // Sides.
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let e = b - a;
            let n = Vec3::new(e.y, -e.x, 0.0).normalize_or(Vec3::X);
            let base = m.vertices.len() as u32;
            let l = e.length();
            m.vertices
                .push(v(Vec3::new(a.x, a.y, hz), n, Vec2::new(0.0, 0.0)));
            m.vertices
                .push(v(Vec3::new(b.x, b.y, hz), n, Vec2::new(l, 0.0)));
            m.vertices
                .push(v(Vec3::new(b.x, b.y, -hz), n, Vec2::new(l, depth)));
            m.vertices
                .push(v(Vec3::new(a.x, a.y, -hz), n, Vec2::new(0.0, depth)));
            m.indices
                .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
        self.add(mat, &m, at, rot);
    }

    /// A ring of `n` box segments around Y (a round tower's course, a well's rim): radius `r`
    /// to the middle of the boxes, each `h` high and `t` thick, starting at angle `a0`.
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&mut self, mat: Mat, r: f32, n: usize, h: f32, t: f32, y: f32, a0: f32, gap: f32) {
        let step = std::f32::consts::TAU / n as f32;
        let w = 2.0 * r * (step * 0.5).tan() + t * (step * 0.5).tan() - gap;
        for i in 0..n {
            let a = a0 + step * i as f32;
            let at = Vec3::new(a.cos() * r, y, -a.sin() * r);
            let rot = Quat::from_rotation_y(a + std::f32::consts::FRAC_PI_2);
            self.vary(0.08);
            self.cube_r(mat, Vec3::new(w.max(0.02), h, t), at, rot);
        }
        self.plain();
    }

    pub fn triangles(&self) -> usize {
        self.meshes
            .iter()
            .map(|(_, _, m)| m.indices.len() / 3)
            .sum()
    }
}

/// A box `size` with its edges cut at 45° by `c`: 6 faces, 12 edge strips and 8 corner
/// triangles, each flat-shaded so the chamfers catch the light like a dressed stone's arris.
pub fn chamfer_box(size: Vec3, c: f32) -> Mesh {
    let h = size * 0.5;
    let c = c.min(h.min_element() * 0.9);
    // The corners of the cut box: one axis at full extent, the other two pulled in by `c`.
    let mut points = Vec::with_capacity(24);
    for full in 0..3 {
        for sx in [-1.0f32, 1.0] {
            for sy in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    let s = [sx, sy, sz];
                    let mut p = [0.0f32; 3];
                    for i in 0..3 {
                        let e = h[i] - if i == full { 0.0 } else { c };
                        p[i] = s[i] * e;
                    }
                    points.push((full, s, Vec3::from(p)));
                }
            }
        }
    }
    let mut m = Mesh::default();
    for dx in -1i32..=1 {
        for dy in -1i32..=1 {
            for dz in -1i32..=1 {
                let d = [dx, dy, dz];
                if d == [0, 0, 0] {
                    continue;
                }
                let n = Vec3::new(dx as f32, dy as f32, dz as f32).normalize();
                let mut poly: Vec<Vec3> = points
                    .iter()
                    .filter(|(full, s, _)| {
                        d[*full] != 0 && (0..3).all(|i| d[i] == 0 || s[i] == d[i] as f32)
                    })
                    .map(|(_, _, p)| *p)
                    .collect();
                if poly.len() < 3 {
                    continue;
                }
                let mid = poly.iter().copied().sum::<Vec3>() / poly.len() as f32;
                let u = (poly[0] - mid).normalize_or(Vec3::X);
                let v = n.cross(u);
                poly.sort_by(|a, b| {
                    let (pa, pb) = (*a - mid, *b - mid);
                    let aa = pa.dot(v).atan2(pa.dot(u));
                    let ab = pb.dot(v).atan2(pb.dot(u));
                    aa.total_cmp(&ab)
                });
                // UVs in meters on the face's plane.
                let (tu, tv) = if n.y.abs() > 0.7 {
                    (Vec3::X, Vec3::Z)
                } else if n.x.abs() > n.z.abs() {
                    (Vec3::Z, Vec3::Y)
                } else {
                    (Vec3::X, Vec3::Y)
                };
                let base = m.vertices.len() as u32;
                for p in &poly {
                    m.vertices.push(engine_render::Vertex::new(
                        *p,
                        n,
                        Vec2::new(p.dot(tu), p.dot(tv)),
                    ));
                }
                for i in 1..poly.len() as u32 - 1 {
                    m.indices.extend_from_slice(&[base, base + i, base + i + 1]);
                }
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chamfered_box_is_closed_and_faces_out() {
        let m = chamfer_box(Vec3::new(1.0, 0.5, 0.3), 0.03);
        assert_eq!(m.indices.len() / 3, 44);
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].position));
            let n = (b - a).cross(c - a);
            let mid = (a + b + c) / 3.0;
            assert!(n.dot(mid) > 0.0, "a triangle faces in");
        }
    }
}
