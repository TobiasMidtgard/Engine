//! The country around the test ground: the flat grass field ends three kilometres out, and
//! from there to the horizon lies a landscape: a patchwork of farmland and meadows, dark
//! woods and still lakes on the low hills, and a mountain range to the north-east with bare
//! rock and snow on its peaks. It is one ring of ground (polar, its rings closer near the
//! field), coloured per vertex, and solid: a test flight that runs into a hill hits it.

use engine::prelude::*;
use engine::render::{Mesh, Vertex};
use std::sync::Arc;

use engine::world::physics::{Collider, ColliderShape, RigidBody};
use engine::world::{
    Biome, BiomeMap, BiomeQuery, BiomeSample, ForestCover, ForestQuery, ForestSample, Ground,
    GroundQuery, GroundSample, SurfaceId,
};
use engine_foliage::{FarWoods, KeepClear, WildGrass};

/// Where the ring starts and ends, m from the hangar.
const R0: f32 = 2950.0;
const R1: f32 = 90_000.0;
/// Rings and segments around.
const RINGS: usize = 260;
const SEGMENTS: usize = 1440;
/// The flat field's half size (the grass tiles of [`crate::ground`]).
const FIELD: f32 = 3000.0;

pub(crate) fn hash(ix: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x8da6_b343)
        ^ (iz as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// Smooth value noise in 0..1.
pub(crate) fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let (fx, fz) = (x - x.floor(), z - z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sz) = (s(fx), s(fz));
    let a = hash(ix, iz, seed);
    let b = hash(ix + 1, iz, seed);
    let c = hash(ix, iz + 1, seed);
    let d = hash(ix + 1, iz + 1, seed);
    (a + (b - a) * sx) + ((c + (d - c) * sx) - (a + (b - a) * sx)) * sz
}

/// Fractal noise in about 0..1.
pub(crate) fn fbm(x: f32, z: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves {
        // Each octave turned a little, so the grid never lines up.
        let (c, s) = (0.8f32.cos(), 0.8f32.sin());
        let (rx, rz) = (x * c - z * s, x * s + z * c);
        sum += amp * noise(rx * f + o as f32 * 17.3, rz * f - o as f32 * 9.1, seed + o);
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm
}

/// Ridged noise for mountain crests, 0..1.
fn ridged(x: f32, z: f32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..5 {
        let n = 1.0 - (2.0 * noise(x * f, z * f, seed + o) - 1.0).abs();
        sum += amp * n * n;
        norm += amp;
        amp *= 0.5;
        f *= 2.1;
    }
    sum / norm
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the ground is like at (x, z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// Height of the ground, m (the woods' trees stand on it).
    pub height: f32,
    /// 0..1: how much of it is wood.
    pub wood: f32,
    /// 0..1: mountain (rock and snow above the trees).
    pub mountain: f32,
}

/// The ground at (x, z), metres from the hangar.
pub fn spot(x: f32, z: f32) -> Spot {
    if x.abs() < FIELD && z.abs() < FIELD {
        // Under the grass field: out of sight.
        return Spot {
            height: -0.8,
            wood: 0.0,
            mountain: 0.0,
        };
    }
    let d = (x * x + z * z).sqrt();
    let ramp = smoothstep(3300.0, 9000.0, d);
    let hills = (fbm(x / 3200.0, z / 3200.0, 5, 11) - 0.38).max(0.0) * 420.0
        + fbm(x / 800.0, z / 800.0, 3, 23) * 30.0;
    // A range to the north-east (−Z is north), and lower ones round the rest.
    let theta = x.atan2(-z);
    let side = (0.5 + 0.5 * (theta - 0.7).cos()).powf(2.5) * 0.9
        + 0.22 * (0.5 + 0.5 * (3.0 * theta + 1.3).cos());
    let mountain = smoothstep(13_000.0, 27_000.0, d) * side;
    let peaks = mountain * ridged(x / 9000.0, z / 9000.0, 41) * 3200.0;
    let ground = ramp * hills + peaks;
    // Woods on the low ground, in patches, thinning out up the mountains; nearer in, the
    // field's own copses run on out past its edge.
    let country =
        smoothstep(0.54, 0.6, fbm(x / 1500.0, z / 1500.0, 4, 57)) * smoothstep(3600.0, 4400.0, d);
    let wood = country.max(field_woods(x, z) * (1.0 - smoothstep(3600.0, 4400.0, d)))
        * (1.0 - smoothstep(700.0, 1100.0, ground))
        * (1.0 - lake(x, z, ground));
    Spot {
        height: ground,
        wood,
        mountain,
    }
}

/// 0..1: copses and tree belts on the test field itself, clear of everything flown or
/// driven: nothing within 900 m either side of the runway's line (its approaches, the
/// circuit and the basin) unless 800 m behind the hangar, past the launch pad.
pub fn field_woods(x: f32, z: f32) -> f32 {
    let open = (1.0 - smoothstep(900.0, 1100.0, x.abs())) * (1.0 - smoothstep(800.0, 1000.0, z));
    smoothstep(0.5, 0.56, fbm(x / 700.0, z / 700.0, 4, 83)) * (1.0 - open)
}

/// 0..1: how much of (x, z) is wood, on the field or out in the country.
pub fn woods(x: f32, z: f32) -> f32 {
    if x.abs() < FIELD && z.abs() < FIELD {
        field_woods(x, z)
    } else {
        spot(x, z).wood
    }
}

/// The ground under the woods, for foliage: the field at y = 0, the country beyond.
struct CountryGround;

impl GroundQuery for CountryGround {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        let (x, z) = (p.x as f32, p.z as f32);
        let h = |x: f32, z: f32| ground_height(x, z);
        let step = 4.0;
        let normal = Vec3::new(
            h(x - step, z) - h(x + step, z),
            2.0 * step,
            h(x, z - step) - h(x, z + step),
        )
        .normalize_or(Vec3::Y);
        Some(GroundSample {
            height: ground_height(x, z) as f64,
            normal,
            surface: SurfaceId::default(),
        })
    }

    fn height(&self, p: DVec3) -> Option<f64> {
        Some(ground_height(p.x as f32, p.z as f32) as f64)
    }
}

/// The height trees stand at: the grass field's y = 0 inside it.
fn ground_height(x: f32, z: f32) -> f32 {
    if x.abs() < FIELD && z.abs() < FIELD {
        0.0
    } else {
        spot(x, z).height
    }
}

/// Where the woods are, for foliage: broadleaf on the plain (oak, birch), more spruce and
/// pine up the hills.
struct CountryWoods;

impl ForestQuery for CountryWoods {
    fn sample(&self, p: DVec3) -> Option<ForestSample> {
        let (x, z) = (p.x as f32, p.z as f32);
        let density = woods(x, z);
        (density > 0.05).then(|| ForestSample {
            density,
            conifer: (0.3
                + 0.45 * smoothstep(120.0, 600.0, ground_height(x, z))
                + 0.3 * (noise(x / 400.0, z / 400.0, 91) - 0.5))
                .clamp(0.0, 1.0),
        })
    }
}

/// Metres from (x, z) to the nearest paved or built edge on the test field (0 on it): the
/// apron, the pad and its road, the runway with its shoulders, the circuit with its kerbs,
/// the harbour basin with its quays, and the hangar's and tower's yards. Wild grass leaves them bare and grows a trodden verge.
pub fn paved_m(x: f32, z: f32) -> f32 {
    use crate::ground::{
        APRON_HALF, BASIN_CENTER, BASIN_HALF, PAD_CENTER, RUNWAY_HALF_WIDTH, RUNWAY_LEN,
        RUNWAY_START_Z, TRACK, TRACK_HALF_WIDTH,
    };
    let p = Vec2::new(x, z);
    let rect = |c: Vec2, half: Vec2| {
        let d = (p - c).abs() - half;
        d.max(Vec2::ZERO).length()
    };
    let rz_mid = RUNWAY_START_Z - RUNWAY_LEN * 0.5;
    let road_z1 = PAD_CENTER.y - 70.0;
    let mut m = rect(Vec2::ZERO, Vec2::splat(APRON_HALF))
        .min(rect(PAD_CENTER, Vec2::splat(70.0)))
        .min(rect(
            Vec2::new(0.0, (APRON_HALF + road_z1) * 0.5),
            Vec2::new(6.0, (road_z1 - APRON_HALF) * 0.5),
        ))
        .min(rect(
            Vec2::new(0.0, rz_mid),
            Vec2::new(RUNWAY_HALF_WIDTH + 7.5, RUNWAY_LEN * 0.5 + 60.0),
        ))
        .min(rect(BASIN_CENTER, BASIN_HALF + Vec2::splat(8.0)));
    // The circuit: a stadium round two straights along Z, with a metre of kerb.
    let c = TRACK.center;
    let along = (p.y - c.y).clamp(-TRACK.half_straight, TRACK.half_straight);
    let off = p.distance(Vec2::new(c.x, c.y + along));
    m = m.min(((off - TRACK.radius).abs() - TRACK_HALF_WIDTH - 1.0).max(0.0));
    m.min(crate::airfield::paved_m(x, z))
}

/// The country, for foliage's wild grass and the woods' kinds: short, flowery downland
/// turf on the test field (an airfield's mown grass, low enough to see wheels in), mild
/// meadows beyond.
struct CountryBiomes;

impl BiomeQuery for CountryBiomes {
    fn sample(&self, x: f64, z: f64) -> Option<BiomeSample> {
        let (x, z) = (x as f32, z as f32);
        let field = x.abs() < FIELD && z.abs() < FIELD;
        Some(BiomeSample {
            biome: if field {
                Biome::Downland
            } else {
                Biome::Temperate
            },
            dry: 0.25,
            wet: 0.0,
            woods: 0.35,
            mountain: if field { 0.0 } else { spot(x, z).mountain },
            road_m: self.road_m(x as f64, z as f64),
            season_days: 0.0,
        })
    }

    fn road_m(&self, x: f64, z: f64) -> f32 {
        let (x, z) = (x as f32, z as f32);
        if x.abs() < FIELD + 200.0 && z.abs() < FIELD + 200.0 {
            paved_m(x, z)
        } else {
            f32::INFINITY
        }
    }
}

/// Install the country's ground and woods for foliage, which draws them as trees: real ones
/// near the camera, crown cards out to 7 km. Picture runs wait for the woods to stream in.
pub fn install(app: &mut App, shooting: bool) {
    app.insert_resource(Ground(Arc::new(CountryGround)))
        .insert_resource(ForestCover(Arc::new(CountryWoods)))
        .insert_resource(BiomeMap::new(Arc::new(CountryBiomes)));
    // Grass blades out to 160 m round the camera (85 by default): the hangar view sees past
    // the apron's edge.
    let mut grass = app.world.resource_mut::<WildGrass>();
    grass.reach_m = 160.0;
    grass.chunks_per_frame = if shooting { 64 } else { 8 };
    grass.background = !shooting;
    // Wild flora (flowers, ferns and lone trees) keeps off the runway's strip and the apron:
    // nothing stands where a plane rolls or climbs out.
    use crate::ground::{RUNWAY_LEN, RUNWAY_START_Z};
    let mut flora = app.world.resource_mut::<engine_foliage::flora::WildFlora>();
    flora.keep_clear = (0..=8)
        .map(|k| KeepClear {
            center: DVec3::new(
                0.0,
                0.0,
                (RUNWAY_START_Z - RUNWAY_LEN * k as f32 / 8.0) as f64,
            ),
            radius: 260.0,
        })
        .chain([KeepClear {
            center: DVec3::ZERO,
            radius: 180.0,
        }])
        .chain(crate::airfield::clearings().map(|(c, r)| KeepClear {
            center: DVec3::new(c.x as f64, 0.0, c.y as f64),
            radius: r,
        }))
        .collect();
    flora.cells_per_frame = if shooting { 64 } else { 6 };
    flora.background = !shooting;
    // Cells of 768 m, not 256: some 260 of them out to 7 km, rather than 3,900 to 9 km, which
    // took minutes to stream in. Picture runs build them all in the first frames.
    let mut far = app.world.resource_mut::<FarWoods>();
    far.end_m = 7000.0;
    far.cell_m = 768.0;
    far.cells_per_frame = if shooting { 400 } else { 12 };
    far.background_builds = if shooting { 0 } else { 6 };
    far.hold_loading = shooting;
}

/// Put the country's ground and woods back as the world's (after a space flight, whose
/// planets answered them).
pub fn reinstall_ground(world: &mut World) {
    world.insert_resource(Ground(Arc::new(CountryGround)));
    world.insert_resource(ForestCover(Arc::new(CountryWoods)));
}

/// 0..1: how much of the low plain at (x, z) is lake.
fn lake(x: f32, z: f32, ground: f32) -> f32 {
    let d = (x * x + z * z).sqrt();
    smoothstep(0.66, 0.68, fbm(x / 2600.0, z / 2600.0, 3, 71))
        * smoothstep(4500.0, 5500.0, d)
        * (1.0 - smoothstep(25.0, 45.0, ground))
}

/// Linear colour of the ground at a spot (`slope` = 1 − n.y).
fn colour(x: f32, z: f32, s: Spot, slope: f32) -> Vec4 {
    let meadow = Vec3::new(0.105, 0.16, 0.06);
    let crops = [
        Vec3::new(0.34, 0.28, 0.11),  // ripe wheat
        Vec3::new(0.15, 0.23, 0.06),  // young crop
        Vec3::new(0.11, 0.075, 0.05), // ploughed
        Vec3::new(0.27, 0.23, 0.14),  // stubble
        Vec3::new(0.10, 0.18, 0.065), // pasture
        Vec3::new(0.40, 0.36, 0.06),  // rapeseed in flower
    ];
    let d = (x * x + z * z).sqrt();
    // Fields: blocks of farmland on a turned grid, out on the plain.
    let (c, sn) = (0.35f32.cos(), 0.35f32.sin());
    let (u, v) = (x * c - z * sn, x * sn + z * c);
    let (iu, iv) = ((u / 520.0).floor() as i32, (v / 380.0).floor() as i32);
    let pick = hash(iu, iv, 7);
    let field = crops[(pick * crops.len() as f32) as usize % crops.len()];
    let farmland = smoothstep(3300.0, 4200.0, d)
        * (1.0 - smoothstep(30_000.0, 45_000.0, d))
        * (1.0 - smoothstep(160.0, 320.0, s.height));
    let shade = 0.85 + 0.3 * noise(x / 90.0, z / 90.0, 3);
    let mut col = meadow.lerp(field, farmland * 0.85) * shade;
    // Hill pasture, darker and greener with height.
    col = col.lerp(
        Vec3::new(0.08, 0.13, 0.05),
        smoothstep(100.0, 600.0, s.height) * 0.6,
    );
    // Woods.
    let wood = Vec3::new(0.042, 0.072, 0.03) * (0.8 + 0.4 * noise(x / 40.0, z / 40.0, 5));
    col = col.lerp(wood, s.wood);
    // Lakes in the hollows of the plain: still dark water.
    col = col.lerp(Vec3::new(0.025, 0.04, 0.055), lake(x, z, s.height));
    // Bare rock on steep and high ground, snow on the peaks.
    let rock = Vec3::new(0.16, 0.15, 0.14) * (0.8 + 0.4 * noise(x / 300.0, z / 300.0, 9));
    let bare = (smoothstep(0.25, 0.5, slope) + smoothstep(1200.0, 1800.0, s.height)).min(1.0)
        * s.mountain.min(1.0).max(smoothstep(0.35, 0.6, slope));
    col = col.lerp(rock, bare);
    let snow_line = 2100.0 + 300.0 * noise(x / 2000.0, z / 2000.0, 13);
    let snow =
        smoothstep(snow_line, snow_line + 250.0, s.height) * (1.0 - smoothstep(0.55, 0.8, slope));
    col = col.lerp(Vec3::new(0.82, 0.85, 0.9), snow);
    col.extend(1.0)
}

/// The ring of country: its mesh, and its points and triangles for the collider.
pub fn build() -> (Mesh, Vec<Vec3>, Vec<[u32; 3]>) {
    let ratio = (R1 / R0).powf(1.0 / RINGS as f32);
    let mut verts = Vec::with_capacity((RINGS + 1) * SEGMENTS);
    let mut points = Vec::with_capacity((RINGS + 1) * SEGMENTS);
    for i in 0..=RINGS {
        let r = R0 * ratio.powi(i as i32);
        let step = (r * (ratio - 1.0)).max(20.0) * 0.5;
        for k in 0..SEGMENTS {
            let a = k as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let (x, z) = (r * a.sin(), -r * a.cos());
            let s = spot(x, z);
            let h = |x: f32, z: f32| spot(x, z).height;
            let n = Vec3::new(
                h(x - step, z) - h(x + step, z),
                2.0 * step,
                h(x, z - step) - h(x, z + step),
            )
            .normalize_or(Vec3::Y);
            let p = Vec3::new(x, s.height, z);
            points.push(p);
            verts.push(Vertex::new(p, n, Vec2::new(x, z) * 0.01).with_color(colour(
                x,
                z,
                s,
                1.0 - n.y,
            )));
        }
    }
    let mut tris = Vec::with_capacity(RINGS * SEGMENTS * 2);
    for i in 0..RINGS {
        for k in 0..SEGMENTS {
            let a = (i * SEGMENTS + k) as u32;
            let b = (i * SEGMENTS + (k + 1) % SEGMENTS) as u32;
            let c = a + SEGMENTS as u32;
            let d = b + SEGMENTS as u32;
            // Counter-clockwise seen from above, so they face up.
            tris.push([a, b, c]);
            tris.push([b, d, c]);
        }
    }
    let idx = tris.iter().flatten().copied().collect();
    (Mesh::new(verts, idx), points, tris)
}

/// Lay the country round the test ground.
pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let (mesh, points, tris) = build();
    let mut r = MeshRenderer::new(
        meshes.add(mesh),
        StandardMaterial::hex(0xffffff).with_roughness(0.95),
    );
    r.cast_shadows = false;
    commands.spawn((
        Name::new("country"),
        crate::hangar::Apron,
        crate::space_flight::CountryRing,
        Transform::default(),
        r,
        RigidBody::fixed(),
        Collider {
            shape: ColliderShape::TriMesh {
                vertices: points.into(),
                indices: tris.into(),
            },
            ..Default::default()
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_stays_flat_and_the_mountains_rise_to_the_north_east() {
        // The runway's far end and everything on the field: flat (hidden under the grass).
        assert!(spot(0.0, -2900.0).height < 0.0);
        assert!(spot(2500.0, 2500.0).height < 0.0);
        // Just past the field the ground barely rises; the climb-out is clear.
        assert!(spot(0.0, -4500.0).height < 40.0, "{:?}", spot(0.0, -4500.0));
        // The range: peaks of a couple of kilometres 25 km to the north-east.
        let top = (0..40)
            .map(|k| {
                let a = 0.7 + (k as f32 - 20.0) * 0.02;
                spot(30_000.0 * a.sin(), -30_000.0 * a.cos()).height
            })
            .fold(0.0, f32::max);
        assert!(top > 1200.0 && top < 3500.0, "{top}");
        let (mesh, points, tris) = build();
        assert_eq!(points.len(), (RINGS + 1) * SEGMENTS);
        assert_eq!(mesh.indices.len(), tris.len() * 3);
        // Grass stays off the tarmac and the water, and grows on the open field.
        assert_eq!(paved_m(0.0, -1500.0), 0.0);
        assert_eq!(paved_m(0.0, 0.0), 0.0);
        assert_eq!(paved_m(-520.0, -420.0), 0.0);
        assert_eq!(paved_m(400.0, -420.0), 0.0);
        assert!(paved_m(520.0, -420.0) > 100.0);
        assert!(paved_m(-1500.0, 1500.0) > 500.0);
        // Every triangle faces up (front faces are counter-clockwise), or the ground is culled
        // from above and the sky shows through.
        for t in tris.iter().step_by(97) {
            let [a, b, c] = t.map(|i| points[i as usize]);
            assert!((b - a).cross(c - a).y > 0.0, "{t:?}");
        }
    }
}
