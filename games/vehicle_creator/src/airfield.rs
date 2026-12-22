//! The airfield round the apron: an arched steel hangar off its south-west corner with its
//! doors open toward the apron, a control tower with a glass cab to the north-east, and a
//! red and white windsock by the runway's threshold. They are what the hangar view sees
//! behind a craft (the 3/4 view looks south-west, the rear view north-east), and solid: a
//! test drive that runs into one hits it.

use engine::prelude::*;
use engine::render::{Mesh, Vertex};
use engine::world::physics::{Collider, RigidBody};

/// Where the hangar stands (its floor's centre) and which way its doors face (yaw about Y:
/// the hangar's own +Z, its front, turned to face the apron's middle).
pub const HANGAR_AT: Vec2 = Vec2::new(-150.0, 140.0);
/// Half width, half depth, wall height and ridge height, m.
const HANGAR_HALF: Vec2 = Vec2::new(32.0, 24.0);
const HANGAR_WALL: f32 = 6.0;
const HANGAR_RIDGE: f32 = 20.0;
/// The doors' height and the posts' width either side.
const DOOR_TOP: f32 = 14.0;
const DOOR_POST: f32 = 2.5;
/// The forecourt slab runs this far out of the doors toward the apron, m.
const FORECOURT: f32 = 40.0;
/// The control tower, north-east of the apron.
pub const TOWER_AT: Vec2 = Vec2::new(170.0, -180.0);
const TOWER_BASE: f32 = 4.5;
const TOWER_HEIGHT: f32 = 9.0;
const CAB_RADIUS: f32 = 5.5;
const CAB_HEIGHT: f32 = 3.6;
/// The windsock, beside the runway's threshold.
const SOCK_AT: Vec2 = Vec2::new(-52.0, -135.0);

/// The hangar's yaw: its front (+Z) toward the apron's middle.
pub fn hangar_yaw() -> f32 {
    let to = -HANGAR_AT;
    to.x.atan2(to.y)
}

/// (x, z) in the hangar's own frame (x across, z out of the doors).
pub fn hangar_local(p: Vec2) -> Vec2 {
    let (s, c) = hangar_yaw().sin_cos();
    let d = p - HANGAR_AT;
    Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
}

/// Metres from (x, z) to the hangar, its forecourt or the tower's yard (0 on them), for the
/// wild grass.
pub fn paved_m(x: f32, z: f32) -> f32 {
    let l = hangar_local(Vec2::new(x, z));
    let c = Vec2::new(0.0, FORECOURT * 0.5);
    let half = HANGAR_HALF + Vec2::new(4.0, FORECOURT * 0.5 + 2.0);
    let hangar = ((l - c).abs() - half).max(Vec2::ZERO).length();
    let tower = ((Vec2::new(x, z) - TOWER_AT).abs() - Vec2::new(18.0, 12.0))
        .max(Vec2::ZERO)
        .length();
    hangar.min(tower)
}

/// Circles nothing wild may grow in (centre, radius), world X/Z.
pub fn clearings() -> [(Vec2, f32); 2] {
    let front = Vec2::new(hangar_yaw().sin(), hangar_yaw().cos());
    [
        (HANGAR_AT + front * (FORECOURT * 0.5), 62.0),
        (TOWER_AT, 26.0),
    ]
}

#[derive(Default)]
struct Build {
    v: Vec<Vertex>,
    i: Vec<u32>,
}

impl Build {
    /// A flat quad a, b, c, d (counter-clockwise seen from its front).
    fn quad(&mut self, q: [Vec3; 4], color: Vec4) {
        let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y);
        let base = self.v.len() as u32;
        for (k, p) in q.iter().enumerate() {
            let uv = Vec2::new((k == 1 || k == 2) as u32 as f32, (k >= 2) as u32 as f32);
            self.v.push(Vertex::new(*p, n, uv).with_color(color));
        }
        self.i
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A flat polygon fanned from its first point (counter-clockwise seen from its front).
    fn fan(&mut self, pts: &[Vec3], color: Vec4) {
        if pts.len() < 3 {
            return;
        }
        let n = (pts[1] - pts[0])
            .cross(pts[2] - pts[0])
            .normalize_or(Vec3::Y);
        let base = self.v.len() as u32;
        for p in pts {
            self.v
                .push(Vertex::new(*p, n, Vec2::new(p.x, p.y)).with_color(color));
        }
        for k in 1..pts.len() as u32 - 1 {
            self.i.extend([base, base + k, base + k + 1]);
        }
    }

    /// An axis-aligned box, all six faces outward.
    fn cube(&mut self, lo: Vec3, hi: Vec3, color: Vec4) {
        let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let (a, b) = (lo, hi);
        self.quad(
            [
                p(a.x, a.y, b.z),
                p(b.x, a.y, b.z),
                p(b.x, b.y, b.z),
                p(a.x, b.y, b.z),
            ],
            color,
        );
        self.quad(
            [
                p(b.x, a.y, a.z),
                p(a.x, a.y, a.z),
                p(a.x, b.y, a.z),
                p(b.x, b.y, a.z),
            ],
            color,
        );
        self.quad(
            [
                p(b.x, a.y, b.z),
                p(b.x, a.y, a.z),
                p(b.x, b.y, a.z),
                p(b.x, b.y, b.z),
            ],
            color,
        );
        self.quad(
            [
                p(a.x, a.y, a.z),
                p(a.x, a.y, b.z),
                p(a.x, b.y, b.z),
                p(a.x, b.y, a.z),
            ],
            color,
        );
        self.quad(
            [
                p(a.x, b.y, b.z),
                p(b.x, b.y, b.z),
                p(b.x, b.y, a.z),
                p(a.x, b.y, a.z),
            ],
            color,
        );
        self.quad(
            [
                p(a.x, a.y, a.z),
                p(b.x, a.y, a.z),
                p(b.x, a.y, b.z),
                p(a.x, a.y, b.z),
            ],
            color,
        );
    }

    /// A ring of `n` facets round the Y axis from `y0` to `y1`, radius `r0` at the bottom and
    /// `r1` at the top, with a cap on top when `cap`; smooth-shaded sides.
    #[allow(clippy::too_many_arguments)]
    fn drum(
        &mut self,
        c: Vec3,
        r0: f32,
        r1: f32,
        y0: f32,
        y1: f32,
        n: usize,
        cap: bool,
        color: Vec4,
    ) {
        let base = self.v.len() as u32;
        let slope = (r0 - r1) / (y1 - y0).max(1e-3);
        for k in 0..=n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            let (s, co) = a.sin_cos();
            let nrm = Vec3::new(s, slope, co).normalize();
            let u = k as f32 / n as f32;
            self.v.push(
                Vertex::new(c + Vec3::new(s * r0, y0, co * r0), nrm, Vec2::new(u, 0.0))
                    .with_color(color),
            );
            self.v.push(
                Vertex::new(c + Vec3::new(s * r1, y1, co * r1), nrm, Vec2::new(u, 1.0))
                    .with_color(color),
            );
        }
        for k in 0..n as u32 {
            let (a, b, c2, d) = (
                base + 2 * k,
                base + 2 * k + 2,
                base + 2 * k + 3,
                base + 2 * k + 1,
            );
            self.i.extend([a, b, c2, a, c2, d]);
        }
        if cap {
            let pts: Vec<Vec3> = (0..n)
                .map(|k| {
                    let a = -(k as f32) / n as f32 * std::f32::consts::TAU;
                    c + Vec3::new(a.sin() * r1, y1, a.cos() * r1)
                })
                .collect();
            self.fan(&pts, color);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(self.v, self.i)
    }
}

fn rgb(hex: u32, k: f32) -> Vec4 {
    let c = StandardMaterial::hex(hex).base_color;
    Vec4::new(c[0] * k, c[1] * k, c[2] * k, 1.0)
}

/// The arch's height at `x` across the hangar (the walls' top at ±half width, the ridge in
/// the middle): a circular segment through both.
fn arch(x: f32) -> f32 {
    let (w, rise) = (HANGAR_HALF.x, HANGAR_RIDGE - HANGAR_WALL);
    let r = (rise * rise + w * w) / (2.0 * rise);
    let cy = HANGAR_RIDGE - r;
    cy + (r * r - x * x).max(0.0).sqrt()
}

/// The hangar in its own frame: corrugated arched roof (ribs as light and shade), walls, a
/// back gable, a front gable above open doors, a dark inside, and the forecourt slab.
fn hangar_mesh() -> (Mesh, Mesh, Mesh, Vec<Vec3>) {
    let (w, d) = (HANGAR_HALF.x, HANGAR_HALF.y);
    let mut out = Build::default();
    let mut inside = Build::default();
    let mut lamps = Build::default();
    let mut lights = Vec::new();
    let roof = |k: f32| rgb(0x9aa3a8, k);
    let wall = rgb(0xc9c4b8, 1.0);
    // Inside: pale insulated panels on the walls, the roof's underside a shade darker.
    let dark = rgb(0xaeb2b4, 1.0);
    let ceiling = rgb(0x8c9499, 1.0);
    // Roof: 64 strips across, alternate ones a shade darker (the corrugation's ribs).
    let n = 64;
    for k in 0..n {
        let (x0, x1) = (
            -w + 2.0 * w * k as f32 / n as f32,
            -w + 2.0 * w * (k + 1) as f32 / n as f32,
        );
        let (y0, y1) = (arch(x0), arch(x1));
        let shade = if k % 2 == 0 { 1.0 } else { 0.86 };
        // Three rows of translucent skylight sheets run over the arch.
        let sky = matches!(k % 16, 7 | 8);
        let sheet = if sky { rgb(0xdfe7ea, 1.0) } else { roof(shade) };
        out.quad(
            [
                Vec3::new(x1, y1, d + 0.6),
                Vec3::new(x1, y1, -d - 0.6),
                Vec3::new(x0, y0, -d - 0.6),
                Vec3::new(x0, y0, d + 0.6),
            ],
            sheet,
        );
        inside.quad(
            [
                Vec3::new(x0, y0 - 0.05, d),
                Vec3::new(x0, y0 - 0.05, -d),
                Vec3::new(x1, y1 - 0.05, -d),
                Vec3::new(x1, y1 - 0.05, d),
            ],
            if sky { rgb(0xf2f5f6, 1.0) } else { ceiling },
        );
    }
    // Side walls, outside and in.
    for s in [-1.0f32, 1.0] {
        let x = s * w;
        let (a, b) = if s > 0.0 { (d, -d) } else { (-d, d) };
        // Vertical cladding ribs: strips 0.8 m wide, every other one a shade darker.
        let strips = ((2.0 * d) / 0.8).round() as usize;
        for k in 0..strips {
            let (t0, t1) = (k as f32 / strips as f32, (k + 1) as f32 / strips as f32);
            let (za, zb) = (a + (b - a) * t0, a + (b - a) * t1);
            out.quad(
                [
                    Vec3::new(x, 0.0, za),
                    Vec3::new(x, 0.0, zb),
                    Vec3::new(x, HANGAR_WALL + 0.01, zb),
                    Vec3::new(x, HANGAR_WALL + 0.01, za),
                ],
                rgb(0xc9c4b8, if k % 2 == 0 { 1.0 } else { 0.9 }),
            );
        }
        // A gutter along the eaves, a band of windows and a door near the front.
        out.cube(
            Vec3::new(x - 0.2, HANGAR_WALL - 0.1, -d - 0.6),
            Vec3::new(x + 0.2, HANGAR_WALL + 0.25, d + 0.6),
            rgb(0x6f777c, 1.0),
        );
        out.cube(
            Vec3::new(x - 0.04, 2.6, -d + 4.0),
            Vec3::new(x + 0.04, 3.6, -d + 20.0),
            rgb(0x26303a, 1.0),
        );
        out.cube(
            Vec3::new(x - 0.04, 0.0, d - 6.0),
            Vec3::new(x + 0.04, 2.3, d - 4.8),
            rgb(0x4b545c, 1.0),
        );
        inside.quad(
            [
                Vec3::new(x - s * 0.05, 0.0, b),
                Vec3::new(x - s * 0.05, 0.0, a),
                Vec3::new(x - s * 0.05, HANGAR_WALL, a),
                Vec3::new(x - s * 0.05, HANGAR_WALL, b),
            ],
            dark,
        );
    }
    // Gables: the back one whole, the front one above the doors, each with its arch.
    let steps = 32;
    let arc = |z: f32, flip: bool, floor: f32| -> Vec<Vec3> {
        let mut pts = vec![Vec3::new(-w, floor, z), Vec3::new(w, floor, z)];
        for k in 0..=steps {
            let x = w - 2.0 * w * k as f32 / steps as f32;
            pts.push(Vec3::new(x, arch(x).max(floor), z));
        }
        if flip {
            pts.reverse();
        }
        pts
    };
    out.fan(&arc(-d, true, 0.0), wall);
    inside.fan(&arc(-d + 0.05, false, 0.0), dark);
    out.fan(&arc(d, false, DOOR_TOP), wall);
    inside.fan(&arc(d - 0.05, true, DOOR_TOP), dark);
    // Door posts, a lintel and the doors slid open beside them.
    for s in [-1.0f32, 1.0] {
        let x0 = s * w;
        let x1 = s * (w - DOOR_POST);
        let (lo, hi) = (x0.min(x1), x0.max(x1));
        out.cube(
            Vec3::new(lo, 0.0, d - 0.4),
            Vec3::new(hi, DOOR_TOP, d + 0.2),
            wall,
        );
        // The slid leaves, stacked outside the posts' line.
        for k in 0..2 {
            let z = d + 0.3 + k as f32 * 0.35;
            let off = s * (w - DOOR_POST - 6.0 * k as f32);
            let (lo, hi) = (off.min(off - s * 6.0), off.max(off - s * 6.0));
            out.cube(
                Vec3::new(lo, 0.0, z),
                Vec3::new(hi, DOOR_TOP - 0.2, z + 0.25),
                rgb(0x8d969c, if k == 0 { 1.0 } else { 0.92 }),
            );
        }
    }
    out.cube(
        Vec3::new(-w, DOOR_TOP - 0.8, d - 0.4),
        Vec3::new(w, DOOR_TOP, d + 0.3),
        rgb(0x6f777c, 1.0),
    );
    // A floor slab inside and the forecourt outside.
    out.quad(
        [
            Vec3::new(-w - 4.0, 0.012, d + FORECOURT),
            Vec3::new(w + 4.0, 0.012, d + FORECOURT),
            Vec3::new(w + 4.0, 0.012, -d - 2.0),
            Vec3::new(-w - 4.0, 0.012, -d - 2.0),
        ],
        rgb(0xb9b4aa, 1.0),
    );
    // Lines on the forecourt: a centre lead-in and the doors' edge.
    out.quad(
        [
            Vec3::new(-0.2, 0.02, d + FORECOURT),
            Vec3::new(0.2, 0.02, d + FORECOURT),
            Vec3::new(0.2, 0.02, d + 1.0),
            Vec3::new(-0.2, 0.02, d + 1.0),
        ],
        rgb(0xe8b020, 1.0),
    );
    // A name band over the doors in the house colours (dark blue, a gold rule).
    out.cube(
        Vec3::new(-11.0, DOOR_TOP + 0.6, d + 0.05),
        Vec3::new(11.0, DOOR_TOP + 2.6, d + 0.25),
        rgb(0x0f3057, 1.0),
    );
    out.cube(
        Vec3::new(-11.0, DOOR_TOP + 0.3, d + 0.05),
        Vec3::new(11.0, DOOR_TOP + 0.5, d + 0.25),
        rgb(0xd7a21e, 1.0),
    );

    // Inside. An epoxy floor with a yellow bay outline.
    inside.quad(
        [
            Vec3::new(-w + 0.1, 0.016, d - 0.5),
            Vec3::new(w - 0.1, 0.016, d - 0.5),
            Vec3::new(w - 0.1, 0.016, -d + 0.1),
            Vec3::new(-w + 0.1, 0.016, -d + 0.1),
        ],
        rgb(0x6d7670, 1.0),
    );
    let yellow = rgb(0xe8b020, 1.0);
    for (lo, hi) in [
        (Vec2::new(-22.0, -17.0), Vec2::new(22.0, -16.75)),
        (Vec2::new(-22.0, 16.75), Vec2::new(22.0, 17.0)),
        (Vec2::new(-22.0, -17.0), Vec2::new(-21.75, 17.0)),
        (Vec2::new(21.75, -17.0), Vec2::new(22.0, 17.0)),
    ] {
        inside.quad(
            [
                Vec3::new(lo.x, 0.024, hi.y),
                Vec3::new(hi.x, 0.024, hi.y),
                Vec3::new(hi.x, 0.024, lo.y),
                Vec3::new(lo.x, 0.024, lo.y),
            ],
            yellow,
        );
    }
    // Arched steel trusses every 6 m, a high-bay lamp hanging from each either side.
    let steel = rgb(0x3e4c59, 1.0);
    let mut z = -d + 3.0;
    while z < d - 1.0 {
        rib(&mut inside, z, 0.45, 0.9, 0.18, steel);
        for x in [-13.0f32, 13.0] {
            let y = arch(x) - 0.45 - 0.9 - 1.6;
            inside.cube(
                Vec3::new(x - 0.04, y, z - 0.04),
                Vec3::new(x + 0.04, y + 1.6, z + 0.04),
                steel,
            );
            inside.cube(
                Vec3::new(x - 0.55, y - 0.3, z - 0.55),
                Vec3::new(x + 0.55, y, z + 0.55),
                rgb(0x2b2f33, 1.0),
            );
            lamps.quad(
                [
                    Vec3::new(x - 0.45, y - 0.31, z + 0.45),
                    Vec3::new(x - 0.45, y - 0.31, z - 0.45),
                    Vec3::new(x + 0.45, y - 0.31, z - 0.45),
                    Vec3::new(x + 0.45, y - 0.31, z + 0.45),
                ],
                Vec4::ONE,
            );
            lights.push(Vec3::new(x, y - 0.8, z));
        }
        z += 6.0;
    }
    // Along the back wall: red tool cabinets, a workbench, racking with boxes, and a
    // glazed office in the corner with a railing on its roof.
    let back = -d + 0.1;
    for k in 0..10 {
        let x = -20.0 + k as f32 * 1.1;
        inside.cube(
            Vec3::new(x, 0.0, back),
            Vec3::new(x + 1.0, if k % 3 == 1 { 1.0 } else { 1.9 }, back + 0.65),
            rgb(0xb0352a, if k % 2 == 0 { 1.0 } else { 0.9 }),
        );
    }
    inside.cube(
        Vec3::new(-7.0, 0.85, back),
        Vec3::new(-2.0, 0.95, back + 1.0),
        rgb(0x7a6a55, 1.0),
    );
    for x in [-6.9f32, -2.1] {
        inside.cube(
            Vec3::new(x - 0.05, 0.0, back + 0.05),
            Vec3::new(x + 0.05, 0.85, back + 0.95),
            steel,
        );
    }
    for bay in 0..4 {
        let x0 = 4.0 + bay as f32 * 3.0;
        for x in [x0, x0 + 2.9] {
            inside.cube(
                Vec3::new(x, 0.0, back),
                Vec3::new(x + 0.1, 5.0, back + 1.2),
                rgb(0x2f5d9a, 1.0),
            );
        }
        for lvl in 0..3 {
            let y = 0.2 + lvl as f32 * 1.6;
            inside.cube(
                Vec3::new(x0, y, back),
                Vec3::new(x0 + 3.0, y + 0.12, back + 1.2),
                rgb(0xd06a1e, 1.0),
            );
            for b in 0..3 {
                if (bay + lvl + b) % 4 == 3 {
                    continue;
                }
                let bx = x0 + 0.2 + b as f32 * 0.9;
                inside.cube(
                    Vec3::new(bx, y + 0.12, back + 0.15),
                    Vec3::new(
                        bx + 0.75,
                        y + 0.12 + 0.55 + 0.2 * ((b + lvl) % 2) as f32,
                        back + 1.0,
                    ),
                    rgb(0xa98458, 0.9 + 0.1 * (b % 2) as f32),
                );
            }
        }
    }
    let (ox0, ox1, oz1) = (w - 11.0, w - 0.2, back + 7.0);
    inside.cube(
        Vec3::new(ox0, 0.0, back),
        Vec3::new(ox1, 3.4, oz1),
        rgb(0xd9d6cf, 1.0),
    );
    inside.cube(
        Vec3::new(ox0 - 0.05, 1.1, back + 0.6),
        Vec3::new(ox0 + 0.05, 2.6, oz1 - 0.6),
        rgb(0x26303a, 1.0),
    );
    inside.cube(
        Vec3::new(ox0 + 0.6, 1.1, oz1 - 0.05),
        Vec3::new(ox1 - 0.6, 2.6, oz1 + 0.05),
        rgb(0x26303a, 1.0),
    );
    for k in 0..12 {
        let x = ox0 + k as f32 * (ox1 - ox0) / 11.0;
        inside.cube(
            Vec3::new(x - 0.03, 3.4, oz1 - 0.03),
            Vec3::new(x + 0.03, 4.5, oz1 + 0.03),
            yellow,
        );
    }
    inside.cube(
        Vec3::new(ox0, 4.45, oz1 - 0.04),
        Vec3::new(ox1, 4.55, oz1 + 0.04),
        yellow,
    );
    // A banner high on the back wall and a yellow aircraft tug parked by the door.
    inside.cube(
        Vec3::new(-14.0, 9.0, back),
        Vec3::new(14.0, 11.5, back + 0.08),
        rgb(0x0f3057, 1.0),
    );
    inside.cube(
        Vec3::new(-14.0, 8.6, back),
        Vec3::new(14.0, 8.9, back + 0.08),
        rgb(0xd7a21e, 1.0),
    );
    let tug = Vec3::new(-w + 7.0, 0.0, d - 9.0);
    inside.cube(
        tug + Vec3::new(-1.0, 0.35, -1.8),
        tug + Vec3::new(1.0, 1.25, 1.8),
        rgb(0xe2b12a, 1.0),
    );
    inside.cube(
        tug + Vec3::new(-0.9, 1.25, 0.3),
        tug + Vec3::new(0.9, 2.3, 1.6),
        rgb(0x26303a, 1.0),
    );
    for (sx, sz) in [(-1.0f32, -1.2f32), (1.0, -1.2), (-1.0, 1.2), (1.0, 1.2)] {
        inside.cube(
            tug + Vec3::new(sx * 1.0 - 0.18, 0.0, sz - 0.4),
            tug + Vec3::new(sx * 1.0 + 0.18, 0.8, sz + 0.4),
            rgb(0x1b1b1b, 1.0),
        );
    }
    (out.mesh(), inside.mesh(), lamps.mesh(), lights)
}

/// An arched truss across the hangar at `z`: `inset` below the roof, `depth` deep, `half`
/// thick, following the arch from wall to wall.
fn rib(b: &mut Build, z: f32, inset: f32, depth: f32, half: f32, color: Vec4) {
    let w = HANGAR_HALF.x - 0.1;
    let n = 40;
    let pt = |k: usize, down: f32| {
        let x = -w + 2.0 * w * k as f32 / n as f32;
        Vec3::new(x, arch(x) - inset - down, 0.0)
    };
    for k in 0..n {
        let (a0, a1) = (pt(k, 0.0), pt(k + 1, 0.0));
        let (b0, b1) = (pt(k, depth), pt(k + 1, depth));
        let zf = Vec3::Z * (z + half);
        let zb = Vec3::Z * (z - half);
        // Front and back faces, then the underside.
        b.quad([b0 + zf, b1 + zf, a1 + zf, a0 + zf], color);
        b.quad([a0 + zb, a1 + zb, b1 + zb, b0 + zb], color);
        b.quad([b0 + zb, b1 + zb, b1 + zf, b0 + zf], color);
    }
    // Down the walls to the floor.
    for x in [-w + 0.25, w - 0.25] {
        b.cube(
            Vec3::new(x - 0.25, 0.0, z - half),
            Vec3::new(x + 0.25, arch(x.signum() * w) - inset, z + half),
            color,
        );
    }
}

/// The tower: a concrete shaft, a balcony slab, a glass cab with a roof, and an aerial.
fn tower_mesh() -> (Mesh, Mesh) {
    let mut b = Build::default();
    let mut glass = Build::default();
    let concrete = rgb(0xd5d0c6, 1.0);
    let trim = rgb(0x50585e, 1.0);
    let h = TOWER_HEIGHT;
    b.cube(
        Vec3::new(-TOWER_BASE, 0.0, -TOWER_BASE),
        Vec3::new(TOWER_BASE, h, TOWER_BASE),
        concrete,
    );
    // A low operations block at its foot.
    b.cube(
        Vec3::new(-14.0, 0.0, -8.0),
        Vec3::new(-TOWER_BASE, 4.2, 8.0),
        concrete,
    );
    b.cube(
        Vec3::new(-14.3, 4.2, -8.3),
        Vec3::new(-TOWER_BASE + 0.3, 4.6, 8.3),
        trim,
    );
    let glazing = rgb(0x26303a, 1.0);
    // Window bands down the shaft, a tall glazed stair slot on its apron face, pour lines
    // and a dark plinth.
    for k in 0..2 {
        let y = 2.6 + k as f32 * 3.4;
        b.cube(
            Vec3::new(-TOWER_BASE - 0.05, y, -2.0),
            Vec3::new(TOWER_BASE + 0.05, y + 1.2, 2.0),
            glazing,
        );
    }
    b.cube(
        Vec3::new(-1.3, 0.8, -TOWER_BASE - 0.06),
        Vec3::new(1.3, h - 0.6, -TOWER_BASE + 0.1),
        glazing,
    );
    for k in 1..3 {
        let y = k as f32 * 3.0 + 0.8;
        b.cube(
            Vec3::new(-TOWER_BASE - 0.03, y, -TOWER_BASE - 0.03),
            Vec3::new(TOWER_BASE + 0.03, y + 0.06, TOWER_BASE + 0.03),
            rgb(0xb9b4aa, 1.0),
        );
    }
    b.cube(
        Vec3::new(-TOWER_BASE - 0.15, 0.0, -TOWER_BASE - 0.15),
        Vec3::new(TOWER_BASE + 0.15, 0.5, TOWER_BASE + 0.15),
        rgb(0x7d7a73, 1.0),
    );
    // The operations block: a window band round it, an entrance with a canopy, roof plant
    // and a radar on a mast.
    for (lo, hi) in [
        (Vec3::new(-14.06, 1.5, -6.5), Vec3::new(-13.9, 2.9, 6.5)),
        (Vec3::new(-13.0, 1.5, 7.9), Vec3::new(-6.0, 2.9, 8.06)),
        (Vec3::new(-13.0, 1.5, -8.06), Vec3::new(-6.0, 2.9, -7.9)),
    ] {
        b.cube(lo, hi, glazing);
    }
    b.cube(
        Vec3::new(-13.98, 0.0, -1.2),
        Vec3::new(-13.9, 2.4, 1.2),
        rgb(0x4b545c, 1.0),
    );
    b.cube(
        Vec3::new(-16.0, 2.6, -2.0),
        Vec3::new(-14.0, 2.8, 2.0),
        trim,
    );
    for (x, z) in [(-12.0f32, 4.5f32), (-9.0, 4.5), (-12.0, 1.0)] {
        b.cube(
            Vec3::new(x - 1.0, 4.6, z - 0.8),
            Vec3::new(x + 1.0, 5.6, z + 0.8),
            rgb(0xb7bcbf, 1.0),
        );
        b.drum(
            Vec3::new(x, 5.6, z),
            0.55,
            0.55,
            0.0,
            0.04,
            12,
            true,
            rgb(0x30353a, 1.0),
        );
    }
    let radar = Vec3::new(-10.5, 4.6, -4.5);
    b.drum(radar, 0.18, 0.14, 0.0, 6.0, 8, true, trim);
    b.cube(
        radar + Vec3::new(-0.5, 6.0, -0.5),
        radar + Vec3::new(0.5, 6.6, 0.5),
        trim,
    );
    // The antenna: a wide reflector, bowed back at its ends.
    for (k, x) in [-2.4f32, -1.2, 0.0, 1.2].iter().enumerate() {
        let bow = if k == 0 || k == 3 { 0.25 } else { 0.0 };
        b.cube(
            radar + Vec3::new(*x, 6.6, -0.15 + bow),
            radar + Vec3::new(*x + 1.2, 7.7, 0.12 + bow),
            rgb(0xe9e7e1, 1.0),
        );
    }
    let c = Vec3::ZERO;
    // Balcony, cab (sloped glass leaning out), roof and aerial.
    b.drum(
        c,
        CAB_RADIUS + 1.0,
        CAB_RADIUS + 1.0,
        h,
        h + 0.5,
        12,
        true,
        trim,
    );
    glass.drum(
        c,
        CAB_RADIUS - 0.6,
        CAB_RADIUS,
        h + 0.5,
        h + 0.5 + CAB_HEIGHT,
        12,
        false,
        Vec4::ONE,
    );
    b.drum(
        c,
        CAB_RADIUS + 0.6,
        CAB_RADIUS + 0.4,
        h + 0.5 + CAB_HEIGHT,
        h + 1.1 + CAB_HEIGHT,
        12,
        true,
        trim,
    );
    b.drum(
        c,
        0.08,
        0.05,
        h + 1.1 + CAB_HEIGHT,
        h + 7.0 + CAB_HEIGHT,
        6,
        true,
        trim,
    );
    // A railing round the balcony.
    for k in 0..24 {
        let a = k as f32 / 24.0 * std::f32::consts::TAU;
        let r = CAB_RADIUS + 0.9;
        let p = Vec3::new(a.sin() * r, h + 0.5, a.cos() * r);
        b.cube(
            p + Vec3::new(-0.03, 0.0, -0.03),
            p + Vec3::new(0.03, 1.05, 0.03),
            trim,
        );
    }
    b.drum(
        c,
        CAB_RADIUS + 0.92,
        CAB_RADIUS + 0.92,
        h + 1.5,
        h + 1.58,
        24,
        false,
        trim,
    );
    // Mullions between the panes.
    for k in 0..12 {
        let a = (k as f32 + 0.5) / 12.0 * std::f32::consts::TAU;
        let (s, co) = a.sin_cos();
        let r = CAB_RADIUS - 0.25;
        let p = Vec3::new(s * r, 0.0, co * r);
        b.cube(
            p + Vec3::new(-0.08, h + 0.5, -0.08),
            p + Vec3::new(0.08, h + 0.5 + CAB_HEIGHT, 0.08),
            trim,
        );
    }
    (b.mesh(), glass.mesh())
}

/// The windsock: a white pole and a red and white sock streaming downwind (from the west).
fn sock_mesh() -> Mesh {
    let mut b = Build::default();
    b.drum(
        Vec3::ZERO,
        0.09,
        0.06,
        0.0,
        7.0,
        8,
        true,
        rgb(0xf2f2ee, 1.0),
    );
    // The sock built along +Y, then laid over: five bands tapering to the tail.
    let mut sock = Build::default();
    for k in 0..5 {
        let (t0, t1) = (k as f32 / 5.0, (k + 1) as f32 / 5.0);
        let r = |t: f32| 0.45 - 0.22 * t;
        let color = if k % 2 == 0 {
            rgb(0xe0451f, 1.0)
        } else {
            rgb(0xf4f1ea, 1.0)
        };
        sock.drum(
            Vec3::ZERO,
            r(t0),
            r(t1),
            t0 * 3.6,
            t1 * 3.6,
            14,
            false,
            color,
        );
    }
    // Laid along +X, drooping a little, at the pole's top.
    let turn = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2 + 0.12);
    for v in &mut sock.v {
        v.position = (turn * Vec3::from(v.position) + Vec3::new(0.1, 6.8, 0.0)).into();
        v.normal = (turn * Vec3::from(v.normal)).into();
    }
    let base = b.v.len() as u32;
    b.v.extend(sock.v);
    b.i.extend(sock.i.iter().map(|i| i + base));
    b.mesh()
}

/// Builds the airfield.
pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let painted = |rough: f32, metal: f32| {
        StandardMaterial::hex(0xffffff)
            .with_roughness(rough)
            .with_metallic(metal)
    };
    let yaw = hangar_yaw();
    let at = Vec3::new(HANGAR_AT.x, 0.0, HANGAR_AT.y);
    let place =
        Transform::from_translation(at.as_dvec3()).with_rotation(Quat::from_rotation_y(yaw));
    let (outer, inner, lamp_faces, lamp_at) = hangar_mesh();
    commands.spawn((
        Name::new("hangar"),
        place,
        MeshRenderer::new(meshes.add(outer), painted(0.5, 0.35)),
    ));
    commands.spawn((
        Name::new("hangar inside"),
        place,
        MeshRenderer::new(meshes.add(inner), painted(0.9, 0.0)),
    ));
    // High-bay lamps: glowing faces and real light on the floor below.
    let mut glow = StandardMaterial::hex(0xffffff).with_roughness(0.4);
    glow.emissive = [1.0, 0.95, 0.85];
    glow.emissive_strength = 30_000.0;
    let mut r = MeshRenderer::new(meshes.add(lamp_faces), glow);
    r.cast_shadows = false;
    commands.spawn((Name::new("hangar lamps"), place, r));
    for p in lamp_at {
        let world = at + Quat::from_rotation_y(yaw) * p;
        commands.spawn((
            Name::new("hangar lamp light"),
            Transform::from_translation(world.as_dvec3()),
            PointLight {
                color: [1.0, 0.94, 0.84],
                intensity_lm: 22_000.0,
                range: 40.0,
                radius: 0.4,
            },
        ));
    }
    // Solid: its back and side walls (the doors stand open).
    let (w, d) = (HANGAR_HALF.x, HANGAR_HALF.y);
    for (c, half) in [
        (Vec3::new(0.0, 8.0, -d), Vec3::new(w, 8.0, 0.4)),
        (Vec3::new(-w, 4.0, 0.0), Vec3::new(0.4, 4.0, d)),
        (Vec3::new(w, 4.0, 0.0), Vec3::new(0.4, 4.0, d)),
    ] {
        let p = at + Quat::from_rotation_y(yaw) * c;
        commands.spawn((
            Name::new("hangar wall"),
            Transform::from_translation(p.as_dvec3()).with_rotation(Quat::from_rotation_y(yaw)),
            RigidBody::fixed(),
            Collider::cuboid(half),
        ));
    }

    let tower_at = Vec3::new(TOWER_AT.x, 0.0, TOWER_AT.y);
    let (shaft, glass) = tower_mesh();
    commands.spawn((
        Name::new("control tower"),
        Transform::from_translation(tower_at.as_dvec3()),
        MeshRenderer::new(meshes.add(shaft), painted(0.85, 0.0)),
    ));
    let mut pane = StandardMaterial::hex(0x1d2a33)
        .with_roughness(0.05)
        .with_metallic(0.6);
    pane.base_color[3] = 1.0;
    commands.spawn((
        Name::new("control tower glass"),
        Transform::from_translation(tower_at.as_dvec3()),
        MeshRenderer::new(meshes.add(glass), pane),
    ));
    commands.spawn((
        Name::new("control tower body"),
        Transform::from_translation((tower_at + Vec3::Y * TOWER_HEIGHT * 0.5).as_dvec3()),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(TOWER_BASE, TOWER_HEIGHT * 0.5, TOWER_BASE)),
    ));

    let mut r = MeshRenderer::new(meshes.add(sock_mesh()), painted(0.8, 0.0));
    r.cast_shadows = true;
    commands.spawn((
        Name::new("windsock"),
        Transform::from_xyz(SOCK_AT.x as f64, 0.0, SOCK_AT.y as f64),
        r,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hangar_faces_the_apron_and_stays_off_it() {
        // Its doors' middle is nearer the apron's than its back is.
        let front = Vec2::new(hangar_yaw().sin(), hangar_yaw().cos());
        let doors = HANGAR_AT + front * HANGAR_HALF.y;
        let back = HANGAR_AT - front * HANGAR_HALF.y;
        assert!(doors.length() < back.length());
        // In its own frame the doors look out along +Z.
        let l = hangar_local(doors + front * 5.0);
        assert!(l.x.abs() < 1e-3 && l.y > HANGAR_HALF.y, "{l}");
        // No corner of it reaches onto the apron or the runway's line.
        let (s, c) = hangar_yaw().sin_cos();
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let lx = x * HANGAR_HALF.x;
            let lz = z * HANGAR_HALF.y;
            let p = HANGAR_AT + Vec2::new(lx * c + lz * s, -lx * s + lz * c);
            let on_apron =
                p.x.abs() < crate::ground::APRON_HALF && p.y.abs() < crate::ground::APRON_HALF;
            assert!(!on_apron, "{p}");
            assert!(p.x.abs() > 60.0 || p.y > 0.0, "{p}");
        }
        // The arch meets the walls and peaks at the ridge.
        assert!((arch(HANGAR_HALF.x) - HANGAR_WALL).abs() < 1e-3);
        assert!((arch(0.0) - HANGAR_RIDGE).abs() < 1e-3);
        assert_eq!(paved_m(HANGAR_AT.x, HANGAR_AT.y), 0.0);
        assert!(paved_m(0.0, 600.0) > 100.0);
    }
}
