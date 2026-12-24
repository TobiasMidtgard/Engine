//! The mesh builder pieces are made with: shapes added in the piece's frame, merged into one
//! mesh per material, with a tint per stone, tile or plank (vertex colors multiply the
//! material's color) so a wall of a hundred stones is one draw and no two stones look alike.

use std::ops::Range;

use engine_core::math::{Quat, Vec2, Vec3, Vec4};
use engine_render::Mesh;
use engine_render::mesh::{cuboid, cylinder, rounded_cuboid, torus, uv_sphere};

use crate::mats::{Dye, Mat};
use crate::pattern::Art;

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

/// What shape a part was made in, for whoever has to cut it ([`crate::ruin`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Kind {
    #[default]
    Other,
    /// A box, its edges chamfered or not.
    Box,
    /// A flat polygon (counter-clockwise, about the part's middle) made thick along Z.
    Slab(Vec<Vec2>),
    /// A round rod along Y.
    Rod,
    /// A round tower's core, standing along Y.
    Drum,
}

/// One shape of a piece: a stone, a tile, a plank.
#[derive(Debug, Clone)]
pub struct Part {
    /// Which of the builder's meshes it is in, and where.
    pub mesh: usize,
    pub vertices: Range<usize>,
    pub indices: Range<usize>,
    /// The box round it, in the piece's frame: its middle, its turn and half its size.
    pub at: Vec3,
    pub rot: Quat,
    pub half: Vec3,
    pub tint: Vec3,
    pub kind: Kind,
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
    /// The shapes one by one, when they are kept ([`Builder::keep_parts`]).
    pub parts: Option<Vec<Part>>,
    /// What the next shape is.
    kind: Kind,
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
            parts: None,
            kind: Kind::Other,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
        }
    }

    /// Remember every shape that is added from here on, so that the piece can be taken apart.
    pub fn keep_parts(&mut self) {
        self.parts.get_or_insert_default();
    }

    /// Says what the next shape added is.
    pub fn next_is(&mut self, kind: Kind) -> &mut Self {
        self.kind = kind;
        self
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

    /// Beams that stand outside (for `Mat::Beam`), somewhere between brown and the silver
    /// grey that sun and rain leave. With a stain `picked` for them they only vary.
    pub fn outdoors(&mut self, picked: bool, amount: f32) -> &mut Self {
        if picked {
            return self.vary(amount);
        }
        // (Beams come out this colour by themselves.)
        let own = Vec3::new(0.0273, 0.0102, 0.004);
        let brown = Vec3::new(0.075, 0.047, 0.028);
        let grey = Vec3::new(0.15, 0.125, 0.096);
        let old = 0.35 + 0.65 * self.rng.f();
        let light = 1.0 + self.rng.s() * amount;
        self.tinted(brown.lerp(grey, old) / own * light)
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

    fn bucket(&mut self, mat: Mat) -> usize {
        let dye = self.dye;
        match self
            .meshes
            .iter()
            .position(|(m, d, _)| *m == mat && *d == dye)
        {
            Some(i) => i,
            None => {
                self.meshes.push((mat, dye, Mesh::default()));
                self.meshes.len() - 1
            }
        }
    }

    /// Add a mesh at `at` turned by `rot` (in the current frame).
    pub fn add(&mut self, mat: Mat, mesh: &Mesh, at: Vec3, rot: Quat) {
        let (fp, fr) = (self.pos, self.rot);
        let r = fr * rot;
        let p = fp + fr * at;
        let color = Vec4::new(self.tint.x, self.tint.y, self.tint.z, 1.0).to_array();
        let kind = std::mem::take(&mut self.kind);
        let grain = (kind == Kind::Box)
            .then(|| Grain::of(mat, mesh, p))
            .flatten();
        let mat = if grain.is_some() {
            mat.sawn().unwrap_or(mat)
        } else {
            mat
        };
        let i = self.bucket(mat);
        let out = &mut self.meshes[i].2;
        let base = out.vertices.len() as u32;
        out.vertices.extend(mesh.vertices.iter().map(|v| {
            let mut v = *v;
            if let Some(grain) = &grain {
                v.uv = grain.uv(v.position.into(), v.normal.into()).to_array();
            }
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
        let first = out.indices.len();
        out.indices.extend(mesh.indices.iter().map(|i| i + base));
        if let Some(parts) = &mut self.parts {
            let (lo, hi) = mesh
                .vertices
                .iter()
                .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| {
                    let q = Vec3::from(v.position);
                    (lo.min(q), hi.max(q))
                });
            if lo.x <= hi.x {
                let mid = (lo + hi) * 0.5;
                parts.push(Part {
                    mesh: i,
                    vertices: base as usize..base as usize + mesh.vertices.len(),
                    indices: first..first + mesh.indices.len(),
                    at: p + r * mid,
                    rot: r,
                    half: (hi - lo) * 0.5,
                    tint: self.tint,
                    kind: match kind {
                        Kind::Slab(o) => {
                            Kind::Slab(o.iter().map(|q| *q - mid.truncate()).collect())
                        }
                        k => k,
                    },
                });
            }
        }
    }

    /// A sharp box `size` with its middle at `at`.
    pub fn cube(&mut self, mat: Mat, size: Vec3, at: Vec3) -> &mut Self {
        self.cube_r(mat, size, at, Quat::IDENTITY)
    }

    pub fn cube_r(&mut self, mat: Mat, size: Vec3, at: Vec3, rot: Quat) -> &mut Self {
        if size.min_element() > 0.0 {
            self.next_is(Kind::Box).add(mat, &cuboid(size), at, rot);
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
        self.next_is(Kind::Box)
            .add(mat, &chamfer_box(size, c), at, rot);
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
        let mid = base + Vec3::Y * (h * 0.5);
        let (mat, mesh) = self.round(mat, [bottom, top], h, segs, mid);
        self.add(mat, &mesh, mid, Quat::IDENTITY);
    }

    /// A cylinder (its middle at `at`) and what it is made of: a pole of wood has its grain
    /// along it, as a beam has. (A thick or a short one, a tub or a table's top, is planks.)
    fn round(&self, mat: Mat, r: [f32; 2], len: f32, segs: u32, at: Vec3) -> (Mat, Mesh) {
        let mut mesh = cylinder(r[0], r[1], len, segs.max(3));
        let wide = r[0].max(r[1]);
        if mat == Mat::LineRope || (mat == Mat::Rope && wide < 0.09 && len > wide * 3.0) {
            for v in &mut mesh.vertices {
                v.uv[1] = v.position[1] / (wide * 2.0 * crate::twine::LAY);
            }
            return (if mat == Mat::Rope { Mat::Laid } else { mat }, mesh);
        }
        let Some(sawn) = mat.sawn().filter(|_| wide < 0.24 && len > wide * 5.0) else {
            return (mat, mesh);
        };
        let from = Grain::from(self.point(at));
        let wood = crate::grain::LENGTH;
        for v in &mut mesh.vertices {
            let (n, q) = (Vec3::from(v.normal), Vec3::from(v.position));
            let on = if n.y.abs() > 0.9 {
                Vec2::new(q.x, q.z * 0.1)
            } else {
                Vec2::new(v.uv[0] * std::f32::consts::TAU * wide, q.y)
            };
            v.uv = (from + on / wood).to_array();
        }
        (sawn, mesh)
    }

    /// A cylinder of radius `r` from `a` to `b`.
    pub fn rod(&mut self, mat: Mat, a: Vec3, b: Vec3, r: f32, segs: u32) {
        self.length(mat, a, b, r, segs, 0.0);
    }

    /// [`Self::rod`], one length of a rope that has come `run` meters already: its strands go
    /// on where they were.
    fn length(&mut self, mat: Mat, a: Vec3, b: Vec3, r: f32, segs: u32, run: f32) {
        let d = b - a;
        let len = d.length();
        if len < 1e-4 {
            return;
        }
        let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
        let mid = (a + b) * 0.5;
        let (mat, mut mesh) = self.round(mat, [r, r], len, segs, mid);
        if matches!(mat, Mat::Laid | Mat::LineRope) {
            let on = (run + len * 0.5) / (r * 2.0 * crate::twine::LAY);
            for v in &mut mesh.vertices {
                v.uv[1] += on;
            }
        }
        self.next_is(Kind::Rod).add(mat, &mesh, mid, rot);
    }

    /// A loop of rope of radius `r` lying in its XZ plane, `thick` the rope's own radius: a
    /// turn of a coil, a lashing. Its strands go round with it.
    pub fn coil(&mut self, r: f32, thick: f32, segs: u32, at: Vec3, rot: Quat) {
        let mut mesh = torus(r, thick, segs);
        // (A whole number of turns, so that the end meets the start.)
        let long = std::f32::consts::TAU * r;
        let turns = (long / (thick * 2.0 * crate::twine::LAY)).round().max(1.0);
        for v in &mut mesh.vertices {
            v.uv = [v.uv[1], v.uv[0] * turns];
        }
        self.add(Mat::Laid, &mesh, at, rot);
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
        let long = (b - a).length();
        // (One that hangs deep for its length would be a V, or show its corners.)
        let least = match sag / long.max(0.01) {
            deep if deep > 0.12 => 7,
            deep if deep > 0.03 => 5,
            _ => 2,
        };
        let n = ((long / 0.5).ceil() as usize).clamp(least, 40);
        let (mut prev, mut run) = (a, 0.0);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let p = a.lerp(b, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t));
            self.length(mat, prev, p, r, 5, run);
            run += prev.distance(p);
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
        self.next_is(Kind::Slab(poly.to_vec()))
            .add(mat, &m, at, rot);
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

    /// A flat picture `size` that faces +Z and is not there from behind.
    pub fn sheet(&mut self, art: Art, at: Vec3, size: Vec2) {
        let mut m = Mesh::default();
        for (u, v) in [(0.0f32, 0.0f32), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)] {
            let mut p = engine_render::Vertex::new(
                Vec3::new((u - 0.5) * size.x, (0.5 - v) * size.y, 0.0),
                Vec3::Z,
                Vec2::new(u, v),
            );
            p.color = [1.0; 4];
            m.vertices.push(p);
        }
        m.indices = vec![0, 1, 2, 0, 2, 3];
        self.plain();
        self.add(Mat::Drawn(art), &m, at, Quat::IDENTITY);
    }

    /// A small picture (leaves, flowers) on a card `size` bent out like a cushion, facing +Z,
    /// its normals fanned so that the light goes round it. `light` is its brightness.
    pub fn card(&mut self, art: Art, at: Vec3, rot: Quat, size: Vec2, light: f32) {
        let mut m = Mesh::default();
        for j in 0..3 {
            for i in 0..3 {
                let (u, v) = (i as f32 * 0.5, j as f32 * 0.5);
                let (x, y) = (u - 0.5, 0.5 - v);
                let out = 0.16 * (1.0 - (x * x + y * y) * 2.0) * size.min_element();
                let mut p = engine_render::Vertex::new(
                    Vec3::new(x * size.x, y * size.y, out),
                    Vec3::new(x * 0.9, y * 0.9 + 0.25, 1.0).normalize(),
                    Vec2::new(u, v),
                );
                p.color = [light, light, light, 1.0];
                m.vertices.push(p);
            }
        }
        for j in 0..2u32 {
            for i in 0..2u32 {
                let a = j * 3 + i;
                m.indices
                    .extend_from_slice(&[a, a + 3, a + 1, a + 1, a + 3, a + 4]);
            }
        }
        self.plain();
        self.add(Mat::Drawn(art), &m, at, rot);
    }

    pub fn triangles(&self) -> usize {
        self.meshes
            .iter()
            .map(|(_, _, m)| m.indices.len() / 3)
            .sum()
    }
}

/// How the grain lies on a timber: along it, with a stretch of wood of its own.
struct Grain {
    along: Vec3,
    from: Vec2,
}

impl Grain {
    /// Wider than this a wooden box is planks side by side, not one timber, meters.
    const WIDEST: f32 = 0.46;

    /// The grain of box `mesh` at `p` in its piece, if it is a timber.
    fn of(mat: Mat, mesh: &Mesh, p: Vec3) -> Option<Self> {
        mat.sawn()?;
        let mut half = Vec3::ZERO;
        for v in &mesh.vertices {
            half = half.max(Vec3::from(v.position).abs());
        }
        let along = if half.x >= half.y && half.x >= half.z {
            Vec3::X
        } else if half.y >= half.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let across = (half * (Vec3::ONE - along)).max_element();
        if across * 2.0 > Self::WIDEST && !matches!(mat, Mat::Sawn(_)) {
            return None;
        }
        Some(Self {
            along,
            from: Self::from(p),
        })
    }

    /// The stretch of wood a timber at `p` in its piece is cut from: told from where it
    /// stands, so that a piece comes out the same every time.
    fn from(p: Vec3) -> Vec2 {
        let from = |a: Vec3| (p.dot(a) * 7.13 + 0.37).rem_euclid(1.0);
        Vec2::new(
            from(Vec3::new(0.91, 1.7, 1.31)),
            from(Vec3::new(1.23, 0.57, 0.83)),
        )
    }

    /// Where a point of the timber (in the box's own frame) lies on the picture.
    fn uv(&self, at: Vec3, normal: Vec3) -> Vec2 {
        let n = normal * (Vec3::ONE - self.along);
        // Round the timber face by face, each a stretch further across the picture.
        let (across, face) = if n.length_squared() < 0.25 {
            // Its sawn end: the grain end on is taken for a short piece of it.
            let a = Vec3::ONE - self.along;
            return self.from + Vec2::new(at.dot(a * Vec3::new(1.0, 1.0, 0.6)), at.dot(a) * 0.1);
        } else if (n.x.abs() >= n.y.abs() && n.x.abs() >= n.z.abs() && self.along != Vec3::X)
            || self.along == Vec3::X && n.y.abs() >= n.z.abs()
        {
            (
                if self.along == Vec3::Z {
                    Vec3::Y
                } else {
                    Vec3::Z
                },
                0.0,
            )
        } else {
            (
                if self.along == Vec3::X {
                    Vec3::Y
                } else {
                    Vec3::X
                },
                0.37,
            )
        };
        self.from
            + Vec2::new(
                at.dot(across) / crate::grain::LENGTH.x + face,
                at.dot(self.along) / crate::grain::LENGTH.y,
            )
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
