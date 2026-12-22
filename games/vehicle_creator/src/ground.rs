//! The test ground around the hangar, where Fly takes a design: a grass field with the
//! concrete apron in the middle, a 3 km runway straight ahead, a racing circuit with kerbs to
//! the east, a harbour basin with quay walls and a slipway to the west, and a launch pad with
//! a service tower behind. Each kind of craft starts where it belongs, facing −Z, and the
//! test pilot follows that site's course (a lap of the circuit, a loop of the basin).
//!
//! Everything is data in [`Site`] and [`Course`], so the pilot, the shots and the drawing
//! agree on one layout.

use engine::prelude::*;
use engine::render::{Mesh, Vertex};
use engine::world::SurfaceMaterials;
use engine::world::physics::{Collider, RigidBody};
use engine_vehicles::craft::{CraftDesign, CraftKind, PartKind};

/// The runway: centre line at x = 0, from the apron's edge toward −Z.
pub const RUNWAY_HALF_WIDTH: f32 = 22.5;
pub const RUNWAY_START_Z: f32 = -100.0;
pub const RUNWAY_LEN: f32 = 3000.0;
/// The concrete apron the hangar stands on (half size).
pub const APRON_HALF: f32 = 100.0;
/// The circuit: a stadium east of the runway.
pub const TRACK: Course = Course {
    center: Vec2::new(520.0, -420.0),
    half_straight: 260.0,
    radius: 120.0,
};
pub const TRACK_HALF_WIDTH: f32 = 7.0;
/// The harbour basin west of the runway, and the loop a boat sails in it.
pub const BASIN_CENTER: Vec2 = Vec2::new(-520.0, -420.0);
pub const BASIN_HALF: Vec2 = Vec2::new(230.0, 330.0);
pub const WATER_Y: f32 = -1.2;
pub const BASIN_DEPTH: f32 = 4.5;
pub const BOAT_LOOP: Course = Course {
    center: Vec2::new(-520.0, -420.0),
    half_straight: 170.0,
    radius: 110.0,
};
/// The launch pad behind the hangar.
pub const PAD_CENTER: Vec2 = Vec2::new(0.0, 520.0);
pub const PAD_HALF: f32 = 16.0;
pub const PAD_TOP: f32 = 1.4;
const TOWER_HEIGHT: f32 = 78.0;

/// A closed stadium-shaped course: two straights along Z joined by half circles, driven
/// clockwise seen from above (north along the west straight, turning right).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Course {
    pub center: Vec2,
    pub half_straight: f32,
    pub radius: f32,
}

impl Course {
    /// Points along the centre line every `step` metres or so, starting at the south end of
    /// the west straight, in the driving direction (x, z).
    pub fn points(&self, step: f32) -> Vec<Vec2> {
        let (c, l, r) = (self.center, self.half_straight, self.radius);
        let mut out = Vec::new();
        let n = ((2.0 * l) / step).ceil().max(1.0) as usize;
        let m = ((std::f32::consts::PI * r) / step).ceil().max(2.0) as usize;
        for i in 0..n {
            out.push(Vec2::new(c.x - r, c.y + l - 2.0 * l * i as f32 / n as f32));
        }
        for i in 0..m {
            let a = std::f32::consts::PI * (1.0 - i as f32 / m as f32);
            out.push(Vec2::new(c.x + r * a.cos(), c.y - l - r * a.sin()));
        }
        for i in 0..n {
            out.push(Vec2::new(c.x + r, c.y - l + 2.0 * l * i as f32 / n as f32));
        }
        for i in 0..m {
            let a = -std::f32::consts::PI * i as f32 / m as f32;
            out.push(Vec2::new(c.x + r * a.cos(), c.y + l - r * a.sin()));
        }
        out
    }

    /// Where a car (or boat) starts: on the west straight, a little way up from its south end.
    pub fn start(&self) -> Vec2 {
        Vec2::new(
            self.center.x - self.radius,
            self.center.y + self.half_straight * 0.6,
        )
    }

    /// Whether (x, z) is on a turn (beyond the straights).
    pub fn on_turn(&self, p: Vec2) -> bool {
        (p.y - self.center.y).abs() > self.half_straight
    }

    /// The point `ahead` metres along the course from the point nearest `p`.
    pub fn look_ahead(&self, p: Vec2, ahead: f32) -> Vec2 {
        let pts = self.points(4.0);
        let near = pts
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.distance_squared(p).total_cmp(&b.1.distance_squared(p)))
            .map_or(0, |(i, _)| i);
        let k = (ahead / 4.0).round() as usize;
        pts[(near + k) % pts.len()]
    }
}

/// Where a kind of craft starts its test flight, at ground (or water) level, facing −Z.
pub fn start_for(kind: CraftKind) -> Vec3 {
    match kind {
        CraftKind::Car => {
            let s = TRACK.start();
            Vec3::new(s.x, 0.0, s.y)
        }
        CraftKind::Boat => {
            let s = BOAT_LOOP.start();
            Vec3::new(s.x, WATER_Y, s.y)
        }
        CraftKind::Plane => Vec3::new(0.0, 0.0, RUNWAY_START_Z - 40.0),
        CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship => {
            Vec3::new(PAD_CENTER.x, PAD_TOP, PAD_CENTER.y)
        }
        // The airship lifts off where it is moored, over the apron.
        CraftKind::Airship => Vec3::ZERO,
    }
}

/// A plane on floats with no wheels: it flies from the water.
pub fn seaplane(design: &CraftDesign) -> bool {
    design.kind == CraftKind::Plane
        && design.parts.iter().any(|p| p.part == PartKind::Float)
        && !design
            .parts
            .iter()
            .any(|p| matches!(p.part, PartKind::Gear | PartKind::Wheel))
}

/// Where a craft starts its test flight: a seaplane on the basin's long reach, into the
/// basin's length (facing −Z), else by its kind.
pub fn start_of(design: &CraftDesign) -> Vec3 {
    if seaplane(design) {
        return Vec3::new(
            BASIN_CENTER.x + BASIN_HALF.x * 0.55,
            WATER_Y,
            BASIN_CENTER.y + BASIN_HALF.y - 40.0,
        );
    }
    start_for(design.kind)
}

/// The site a craft flies from, for the panel.
pub fn site_of(design: &CraftDesign) -> &'static str {
    if seaplane(design) {
        "the harbour basin"
    } else {
        site_name(design.kind)
    }
}

/// The site a kind of craft flies from, for the panel.
pub fn site_name(kind: CraftKind) -> &'static str {
    match kind {
        CraftKind::Car => "the circuit",
        CraftKind::Boat => "the harbour basin",
        CraftKind::Plane => "the runway",
        CraftKind::Airship => "the mooring",
        _ => "the launch pad",
    }
}

/// Triangles and vertices of one mesh being built.
#[derive(Default)]
struct Buf {
    v: Vec<Vertex>,
    i: Vec<u32>,
}

impl Buf {
    /// A quad a → b → c → d, wound to face `n`.
    fn quad(&mut self, q: [Vec3; 4], n: Vec3, uv: [Vec2; 4], color: Vec4) {
        let base = self.v.len() as u32;
        for k in 0..4 {
            self.v.push(Vertex::new(q[k], n, uv[k]).with_color(color));
        }
        let face = (q[1] - q[0]).cross(q[2] - q[0]);
        if face.dot(n) >= 0.0 {
            self.i
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            self.i
                .extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }

    /// A flat rectangle on the ground at height `y`: centre (x, z), half sizes, turned by
    /// `yaw` about Y.
    fn rect(&mut self, c: Vec2, half: Vec2, y: f32, yaw: f32, color: Vec4) {
        let (s, co) = yaw.sin_cos();
        let ax = Vec2::new(co, -s) * half.x;
        let az = Vec2::new(s, co) * half.y;
        let p = |a: f32, b: f32| {
            let q = c + ax * a + az * b;
            Vec3::new(q.x, y, q.y)
        };
        self.quad(
            [p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)],
            Vec3::Y,
            [
                Vec2::ZERO,
                Vec2::new(half.x * 2.0, 0.0),
                Vec2::new(half.x * 2.0, half.y * 2.0),
                Vec2::new(0.0, half.y * 2.0),
            ],
            color,
        );
    }

    /// A square-section beam from `a` to `b`, `w` across.
    fn beam(&mut self, a: Vec3, b: Vec3, w: f32, color: Vec4) {
        let d = (b - a).normalize_or(Vec3::Y);
        let s1 = d.any_orthonormal_vector() * (w * 0.5);
        let s2 = d.cross(s1.normalize()) * (w * 0.5);
        let c = |end: Vec3, i: f32, j: f32| end + s1 * i + s2 * j;
        let mid = (a + b) * 0.5;
        let faces = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
        for (i, j) in faces {
            let (u, v) = if i != 0.0 { (0.0, 1.0) } else { (1.0, 0.0) };
            let q = [
                c(a, i + u, j + v),
                c(b, i + u, j + v),
                c(b, i - u, j - v),
                c(a, i - u, j - v),
            ];
            let n = ((q[0] + q[2]) * 0.5 - mid).normalize_or(Vec3::Y);
            self.quad(q, n, [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], color);
        }
        for (end, n) in [(a, -d), (b, d)] {
            let q = [
                c(end, 1.0, 1.0),
                c(end, -1.0, 1.0),
                c(end, -1.0, -1.0),
                c(end, 1.0, -1.0),
            ];
            self.quad(q, n, [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], color);
        }
    }

    /// A strip along a closed line of points, from `l` to `r` metres to the right of it, at
    /// height `y`. `color(i)` colours the segment after point `i`.
    fn ribbon(&mut self, pts: &[Vec2], l: f32, r: f32, y: f32, color: impl Fn(usize) -> Vec4) {
        let n = pts.len();
        let right = |i: usize| {
            let t = (pts[(i + 1) % n] - pts[(i + n - 1) % n]).normalize_or(Vec2::Y);
            // Right of travel: t × Y in (x, z) is (−t.z, t.x) turned … (x, z) → (−z, x).
            Vec2::new(-t.y, t.x)
        };
        let mut along = 0.0;
        for i in 0..n {
            let j = (i + 1) % n;
            let (ri, rj) = (right(i), right(j));
            let p = |q: Vec2| Vec3::new(q.x, y, q.y);
            let seg = pts[i].distance(pts[j]);
            self.quad(
                [
                    p(pts[i] + ri * l),
                    p(pts[i] + ri * r),
                    p(pts[j] + rj * r),
                    p(pts[j] + rj * l),
                ],
                Vec3::Y,
                [
                    Vec2::new(l, along),
                    Vec2::new(r, along),
                    Vec2::new(r, along + seg),
                    Vec2::new(l, along + seg),
                ],
                color(i),
            );
            along += seg;
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(self.v, self.i)
    }
}

fn rgb(hex: u32) -> Vec4 {
    let c = StandardMaterial::hex(hex).base_color;
    Vec4::new(c[0], c[1], c[2], 1.0)
}

/// Builds the test ground.
pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    surfaces: Option<Res<SurfaceMaterials>>,
) {
    let surface = |name: &str| {
        surfaces
            .as_ref()
            .map(|s| s.id_or_default(name))
            .unwrap_or_default()
    };
    let concrete_id = surface("concrete");
    let mut spawn_mesh =
        |commands: &mut Commands, name: &str, mesh: Mesh, mat: StandardMaterial, shadows: bool| {
            let h = meshes.add(mesh);
            let mut r = MeshRenderer::new(h, mat);
            r.cast_shadows = shadows;
            commands.spawn((Name::new(name.to_string()), Transform::default(), r));
        };
    let world_mat = |preset: MaterialPreset, scale: f32, tint: [f32; 4]| {
        let mut m = StandardMaterial::preset(preset);
        m.mapping = TextureMapping::TriplanarWorld;
        m.texture_scale = scale;
        m.base_color = tint;
        m
    };
    let grass = world_mat(MaterialPreset::Grass, 4.0, [0.78, 0.84, 0.7, 1.0]);
    let concrete = world_mat(MaterialPreset::Concrete, 3.0, [0.82, 0.8, 0.77, 1.0]);
    let asphalt = {
        let mut m = world_mat(MaterialPreset::Concrete, 1.5, [0.16, 0.16, 0.17, 1.0]);
        m.perceptual_roughness = 0.9;
        m
    };
    let paint = {
        let mut m = StandardMaterial::hex(0xffffff).with_roughness(0.65);
        m.base_color = [0.92, 0.92, 0.9, 1.0];
        m
    };

    // Grass everywhere but the basin, which is cut out of it, and solid ground under it.
    let (bx0, bx1) = (BASIN_CENTER.x - BASIN_HALF.x, BASIN_CENTER.x + BASIN_HALF.x);
    let (bz0, bz1) = (BASIN_CENTER.y - BASIN_HALF.y, BASIN_CENTER.y + BASIN_HALF.y);
    const EDGE: f32 = 3000.0;
    let tiles = [
        (-EDGE, bx0, -EDGE, EDGE),
        (bx1, EDGE, -EDGE, EDGE),
        (bx0, bx1, -EDGE, bz0),
        (bx0, bx1, bz1, EDGE),
    ];
    for (x0, x1, z0, z1) in tiles {
        let c = Vec3::new((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
        let half = Vec3::new((x1 - x0) * 0.5, 1.0, (z1 - z0) * 0.5);
        commands.spawn((
            Name::new("grass"),
            crate::hangar::Apron,
            Transform::from_translation(c.as_dvec3()),
            MeshRenderer::new(
                Shape::Plane {
                    size: [half.x * 2.0, half.z * 2.0],
                    subdivisions: 1,
                },
                grass,
            ),
        ));
        commands.spawn((
            Name::new("ground"),
            Transform::from_translation((c - Vec3::Y).as_dvec3()),
            RigidBody::fixed(),
            Collider::cuboid(half).with_surface(concrete_id),
        ));
    }

    // The apron, and the runway's concrete shoulders and asphalt.
    // The apron and the pad's yard are laid in slabs (`apron`): tones, joints, cracks, wear.
    let sealant = StandardMaterial::hex(0x2b2a28).with_roughness(0.85);
    for (name, paving) in [
        (
            "apron",
            crate::apron::Paving {
                center: Vec2::ZERO,
                half: Vec2::splat(APRON_HALF),
                y: 0.004,
                seed: 1,
            },
        ),
        (
            "pad yard",
            crate::apron::Paving {
                center: PAD_CENTER,
                half: Vec2::splat(70.0),
                y: 0.004,
                seed: 2,
            },
        ),
    ] {
        let (slabs, joints) = crate::apron::build(paving);
        spawn_mesh(&mut commands, name, slabs, concrete, false);
        spawn_mesh(
            &mut commands,
            &format!("{name} joints"),
            joints,
            sealant,
            false,
        );
    }
    let mut slab = Buf::default();
    // An access road from the apron to the pad.
    let road_z0 = APRON_HALF;
    let road_z1 = PAD_CENTER.y - 70.0;
    slab.rect(
        Vec2::new(0.0, (road_z0 + road_z1) * 0.5),
        Vec2::new(6.0, (road_z1 - road_z0) * 0.5),
        0.004,
        0.0,
        Vec4::ONE,
    );
    let rz_mid = RUNWAY_START_Z - RUNWAY_LEN * 0.5;
    slab.rect(
        Vec2::new(0.0, rz_mid),
        Vec2::new(RUNWAY_HALF_WIDTH + 7.5, RUNWAY_LEN * 0.5 + 60.0),
        0.003,
        0.0,
        Vec4::ONE,
    );
    // Quay coping round the basin.
    for (c, half) in [
        (
            Vec2::new(BASIN_CENTER.x, bz0 - 4.0),
            Vec2::new(BASIN_HALF.x + 8.0, 4.0),
        ),
        (
            Vec2::new(BASIN_CENTER.x, bz1 + 4.0),
            Vec2::new(BASIN_HALF.x + 8.0, 4.0),
        ),
        (
            Vec2::new(bx0 - 4.0, BASIN_CENTER.y),
            Vec2::new(4.0, BASIN_HALF.y),
        ),
        (
            Vec2::new(bx1 + 4.0, BASIN_CENTER.y),
            Vec2::new(4.0, BASIN_HALF.y),
        ),
    ] {
        slab.rect(c, half, 0.004, 0.0, Vec4::ONE);
    }
    spawn_mesh(
        &mut commands,
        "apron and quays",
        slab.mesh(),
        concrete,
        false,
    );

    let mut tar = Buf::default();
    tar.rect(
        Vec2::new(0.0, rz_mid),
        Vec2::new(RUNWAY_HALF_WIDTH, RUNWAY_LEN * 0.5),
        0.008,
        0.0,
        Vec4::ONE,
    );
    let course = TRACK.points(3.0);
    tar.ribbon(&course, -TRACK_HALF_WIDTH, TRACK_HALF_WIDTH, 0.008, |_| {
        Vec4::ONE
    });
    spawn_mesh(&mut commands, "asphalt", tar.mesh(), asphalt, false);

    // Paint: runway centre line, edges, threshold bars, aiming points; circuit edge lines and
    // the start line.
    let mut marks = Buf::default();
    let white = Vec4::ONE;
    let z_top = RUNWAY_START_Z;
    let z_end = RUNWAY_START_Z - RUNWAY_LEN;
    for side in [-1.0f32, 1.0] {
        marks.rect(
            Vec2::new(side * (RUNWAY_HALF_WIDTH - 1.0), rz_mid),
            Vec2::new(0.45, RUNWAY_LEN * 0.5),
            0.012,
            0.0,
            white,
        );
    }
    let mut z = z_top - 120.0;
    while z > z_end + 120.0 {
        marks.rect(
            Vec2::new(0.0, z - 15.0),
            Vec2::new(0.45, 15.0),
            0.012,
            0.0,
            white,
        );
        z -= 50.0;
    }
    for (zt, dir) in [(z_top, -1.0f32), (z_end, 1.0)] {
        // Eight bars each side of the centre line, 30 m long, 6 m in from the threshold.
        for k in 0..8 {
            let x = 3.0 + k as f32 * 2.2;
            for side in [-1.0f32, 1.0] {
                marks.rect(
                    Vec2::new(side * x, zt + dir * 21.0),
                    Vec2::new(0.9, 15.0),
                    0.012,
                    0.0,
                    white,
                );
            }
        }
        // Threshold line across, and the aiming point blocks 400 m in.
        marks.rect(
            Vec2::new(0.0, zt + dir * 3.0),
            Vec2::new(RUNWAY_HALF_WIDTH - 1.5, 0.9),
            0.012,
            0.0,
            white,
        );
        for side in [-1.0f32, 1.0] {
            marks.rect(
                Vec2::new(side * 8.0, zt + dir * 425.0),
                Vec2::new(4.5, 25.0),
                0.012,
                0.0,
                white,
            );
            // Touchdown zone pairs at 150, 300, 600, 750 m.
            for (d, bars) in [(150.0, 3), (300.0, 3), (600.0, 2), (750.0, 2)] {
                for b in 0..bars {
                    marks.rect(
                        Vec2::new(side * (6.0 + b as f32 * 1.8), zt + dir * (d + 11.0)),
                        Vec2::new(0.45, 11.0),
                        0.012,
                        0.0,
                        white,
                    );
                }
            }
        }
    }
    marks.ribbon(
        &course,
        -TRACK_HALF_WIDTH + 0.2,
        -TRACK_HALF_WIDTH + 0.5,
        0.012,
        |_| white,
    );
    marks.ribbon(
        &course,
        TRACK_HALF_WIDTH - 0.5,
        TRACK_HALF_WIDTH - 0.2,
        0.012,
        |_| white,
    );
    // Start line: a chequered band across the west straight.
    let sl = TRACK.start() + Vec2::new(0.0, -20.0);
    for k in 0..14 {
        for row in 0..2 {
            if (k + row) % 2 == 0 {
                marks.rect(
                    Vec2::new(
                        sl.x - TRACK_HALF_WIDTH + 0.5 + k as f32,
                        sl.y + row as f32 * 1.0,
                    ),
                    Vec2::new(0.5, 0.5),
                    0.013,
                    0.0,
                    white,
                );
            }
        }
    }
    spawn_mesh(&mut commands, "markings", marks.mesh(), paint, false);

    // Kerbs on the circuit's turns: red and white blocks, a little proud of the track.
    let mut kerbs = Buf::default();
    let red = rgb(0xc4161c);
    let turn: Vec<Vec2> = course.to_vec();
    let colour = |i: usize| if i.is_multiple_of(2) { red } else { Vec4::ONE };
    let on_turn = |i: usize| TRACK.on_turn(turn[i]);
    let mut inner = Buf::default();
    inner.ribbon(&turn, TRACK_HALF_WIDTH, TRACK_HALF_WIDTH + 1.4, 0.05, |i| {
        colour(i)
    });
    inner.ribbon(
        &turn,
        -TRACK_HALF_WIDTH - 1.4,
        -TRACK_HALF_WIDTH,
        0.05,
        colour,
    );
    // Keep only the segments on turns (four vertices, six indices per segment).
    let n = turn.len();
    for (s, seg) in (0..2 * n).map(|s| (s, s % n)) {
        if on_turn(seg) {
            let base = (s * 4) as u32;
            let vs = &inner.v[s * 4..s * 4 + 4];
            let start = kerbs.v.len() as u32;
            kerbs.v.extend_from_slice(vs);
            for &k in &inner.i[s * 6..s * 6 + 6] {
                kerbs.i.push(k - base + start);
            }
        }
    }
    spawn_mesh(
        &mut commands,
        "kerbs",
        kerbs.mesh(),
        StandardMaterial::hex(0xffffff).with_roughness(0.55),
        false,
    );

    // The basin: water, quay walls, a floor and a slipway down from the south quay.
    commands.spawn((
        Name::new("harbour basin"),
        Transform::from_xyz(BASIN_CENTER.x as f64, WATER_Y as f64, BASIN_CENTER.y as f64),
        engine_water::WaterBody::pool(BASIN_HALF.x, BASIN_HALF.y, BASIN_DEPTH),
    ));
    let floor_y = WATER_Y - BASIN_DEPTH;
    let mut walls = Buf::default();
    let wall = |w: &mut Buf, a: Vec2, b: Vec2, inward: Vec2| {
        let n = Vec3::new(inward.x, 0.0, inward.y);
        w.quad(
            [
                Vec3::new(a.x, floor_y, a.y),
                Vec3::new(b.x, floor_y, b.y),
                Vec3::new(b.x, 0.0, b.y),
                Vec3::new(a.x, 0.0, a.y),
            ],
            n,
            [
                Vec2::ZERO,
                Vec2::new(a.distance(b), 0.0),
                Vec2::new(a.distance(b), -floor_y),
                Vec2::new(0.0, -floor_y),
            ],
            Vec4::ONE,
        );
    };
    let corners = [
        Vec2::new(bx0, bz0),
        Vec2::new(bx1, bz0),
        Vec2::new(bx1, bz1),
        Vec2::new(bx0, bz1),
    ];
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let mid = (a + b) * 0.5;
        wall(&mut walls, a, b, (BASIN_CENTER - mid).normalize());
    }
    walls.rect(BASIN_CENTER, BASIN_HALF, floor_y, 0.0, Vec4::ONE);
    spawn_mesh(&mut commands, "quay walls", walls.mesh(), concrete, false);
    let wall_t = 1.0;
    for (c, half) in [
        (
            Vec3::new(BASIN_CENTER.x, floor_y * 0.5, bz0 - wall_t),
            Vec3::new(BASIN_HALF.x, -floor_y * 0.5, wall_t),
        ),
        (
            Vec3::new(BASIN_CENTER.x, floor_y * 0.5, bz1 + wall_t),
            Vec3::new(BASIN_HALF.x, -floor_y * 0.5, wall_t),
        ),
        (
            Vec3::new(bx0 - wall_t, floor_y * 0.5, BASIN_CENTER.y),
            Vec3::new(wall_t, -floor_y * 0.5, BASIN_HALF.y),
        ),
        (
            Vec3::new(bx1 + wall_t, floor_y * 0.5, BASIN_CENTER.y),
            Vec3::new(wall_t, -floor_y * 0.5, BASIN_HALF.y),
        ),
        (
            Vec3::new(BASIN_CENTER.x, floor_y - 1.0, BASIN_CENTER.y),
            Vec3::new(BASIN_HALF.x, 1.0, BASIN_HALF.y),
        ),
    ] {
        commands.spawn((
            Name::new("quay"),
            Transform::from_translation(c.as_dvec3()),
            RigidBody::fixed(),
            Collider::cuboid(half).with_surface(concrete_id),
        ));
    }
    // Slipway: a 1 in 8 concrete ramp from the south quay into the water.
    let slip_len = 40.0f32;
    let slip_drop = -floor_y;
    let slope = (slip_drop / slip_len).atan();
    let slip_c = Vec3::new(
        BASIN_CENTER.x + BASIN_HALF.x * 0.55,
        -slip_drop * 0.5 - 0.3,
        bz1 - slip_len * 0.5 * slope.cos(),
    );
    let slip_tf =
        Transform::from_translation(slip_c.as_dvec3()).with_rotation(Quat::from_rotation_x(-slope));
    commands.spawn((
        Name::new("slipway"),
        slip_tf,
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(7.0, 0.3, slip_len * 0.5 / slope.cos()))
            .with_surface(concrete_id),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [14.0, 0.6, slip_len / slope.cos()],
            },
            concrete,
        ),
    ));

    // The pad: a raised concrete deck with a flame trench, and a lattice service tower.
    let pad_c = Vec3::new(PAD_CENTER.x, PAD_TOP * 0.5, PAD_CENTER.y);
    commands.spawn((
        Name::new("launch pad"),
        Transform::from_translation(pad_c.as_dvec3()),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(PAD_HALF, PAD_TOP * 0.5, PAD_HALF)).with_surface(concrete_id),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [PAD_HALF * 2.0, PAD_TOP, PAD_HALF * 2.0],
            },
            concrete,
        ),
    ));
    let mut trench = Buf::default();
    trench.rect(
        Vec2::new(PAD_CENTER.x, PAD_CENTER.y + PAD_HALF + 22.0),
        Vec2::new(6.0, 22.0),
        0.01,
        0.0,
        Vec4::ONE,
    );
    trench.rect(
        Vec2::new(PAD_CENTER.x, PAD_CENTER.y),
        Vec2::new(5.0, PAD_HALF * 0.7),
        PAD_TOP + 0.01,
        0.0,
        Vec4::ONE,
    );
    spawn_mesh(
        &mut commands,
        "flame trench",
        trench.mesh(),
        StandardMaterial::hex(0x2a2725).with_roughness(0.95),
        false,
    );
    let mut tower = Buf::default();
    let tc = Vec3::new(PAD_CENTER.x + PAD_HALF + 6.0, 0.0, PAD_CENTER.y);
    let hw = 3.5f32;
    let legs = [
        Vec3::new(-hw, 0.0, -hw),
        Vec3::new(hw, 0.0, -hw),
        Vec3::new(hw, 0.0, hw),
        Vec3::new(-hw, 0.0, hw),
    ];
    let steel = Vec4::ONE;
    for l in legs {
        tower.beam(tc + l, tc + l + Vec3::Y * TOWER_HEIGHT, 0.45, steel);
    }
    let bay = 6.0;
    let levels = (TOWER_HEIGHT / bay) as usize;
    for k in 0..=levels {
        let y = (k as f32 * bay).min(TOWER_HEIGHT);
        for s in 0..4 {
            let (a, b) = (legs[s], legs[(s + 1) % 4]);
            tower.beam(tc + a + Vec3::Y * y, tc + b + Vec3::Y * y, 0.25, steel);
            if k < levels {
                let y1 = ((k + 1) as f32 * bay).min(TOWER_HEIGHT);
                let (p, q) = if k % 2 == 0 { (a, b) } else { (b, a) };
                tower.beam(tc + p + Vec3::Y * y, tc + q + Vec3::Y * y1, 0.18, steel);
            }
        }
        // Swing arms toward the vehicle every fourth bay above the first.
        if k > 0 && k % 4 == 0 && y < TOWER_HEIGHT - 1.0 {
            let x0 = tc.x - hw;
            for z in [-1.2f32, 1.2] {
                tower.beam(
                    Vec3::new(x0, y, tc.z + z),
                    Vec3::new(PAD_CENTER.x + 3.5, y, tc.z + z),
                    0.3,
                    steel,
                );
            }
        }
    }
    // A lightning mast on top.
    tower.beam(
        tc + Vec3::Y * TOWER_HEIGHT,
        tc + Vec3::Y * (TOWER_HEIGHT + 14.0),
        0.3,
        steel,
    );
    spawn_mesh(
        &mut commands,
        "service tower",
        tower.mesh(),
        StandardMaterial::hex(0xb8322a)
            .with_roughness(0.5)
            .with_metallic(0.6),
        true,
    );
}
