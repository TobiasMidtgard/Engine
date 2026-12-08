//! The sea cove west of the tarn's hill: a sandy bay of clear salt water with a swell running
//! in, boulders standing in the surf and a beach backing onto the hill.
//!
//! It is the test area's place for the surf zone ([`crate::swash`]): the swell shoals over the
//! shoreface, steepens and breaks into bores, the bores throw spray and leave foam, run up the
//! sand, wrap round the boulders and drain back. The showcase's valley has no sea, so the cove
//! stands as a raised basin on the plain: its still water [`LEVEL`] m above it, held by a rock
//! rim on the three seaward sides and by its own beach on the fourth.

use std::sync::{Arc, OnceLock};

use engine_core::math::noise;
use engine_core::prelude::*;
use engine_render::{Mesh, Vertex};
use engine_world::physics::{Fit, FitCollider};

use super::materials::Surface;
use super::props::{Part, cobble, seaweed};
use super::scenery::{merged, spawn_buoy, spawn_prop};
use super::{art, rock_for, rock_relief, shore_rock, smooth, smooth_min, srgb, tarn_height};
use crate::body::{WaterBed, WaterBody, WaterExtent, WaterOptics, WaveSettings};
use crate::swash::{BeachGround, RockRelief, ShoreRock};

/// The cove's still water, m above the plain.
pub const LEVEL: f32 = 3.8;
/// The middle of the bay along the shore (the area's z), and half its width.
const MID_Z: f32 = 4.0;
const HALF_Z: f32 = 22.0;
/// The seaward rim's inner foot and the waterline in the middle of the bay (the area's x).
const WALL_X: f32 = -84.0;
const SHORE_X: f32 = -52.0;
/// Depth of the flat floor off the shoreface, m.
const DEPTH: f32 = 3.2;
/// The beach's berm over the still water, m, and the rock rim's top.
const BERM: f32 = 0.9;
const RIM: f32 = 1.5;
/// The beach's slope in the swash and the surf, and the shoreface's below 0.6 m of water.
const BEACH_SLOPE: f32 = 1.0 / 9.0;
const FACE_SLOPE: f32 = 1.0 / 7.0;
/// Where the shoreface takes over from the beach, m of water.
const FACE_FROM: f32 = 0.6;
/// The mesh's corners (the area's x, z): the bay, its rim's outer slope and the backshore up
/// to the hill.
const LO: Vec2 = Vec2::new(-95.5, -30.0);
const HI: Vec2 = Vec2::new(-30.0, 38.0);
/// Below the plain the rim's outer slope stops, m (it goes under the ground like a root).
const FOOT: f32 = -1.5;

/// The swell that runs into the cove: its height, m, and period, s.
pub const SWELL_M: f32 = 1.0;
pub const SWELL_S: f32 = 5.5;

/// The wrack line: how high over the still water the swell's run-up leaves its seaweed, m
/// (Hunt's run-up for [`SWELL_M`] at [`SWELL_S`] on this beach is 0.45 m).
pub const WRACK_M: f32 = 0.42;
/// Weed grows on stone to this far over the still water, m.
const WEED_M: f32 = 0.05;
/// Barnacles crowd stone to this far over the still water, m.
const BARNACLE_M: f32 = 0.32;
/// The splash zone's black band (a tar-like lichen) ends this far over the still water, m.
const SPLASH_M: f32 = 0.58;

/// What the sea makes of stone `above` m over its still water (negative: under it), as the
/// tone its own color is multiplied by: green with weed under the water and at its line,
/// pale where the barnacles are, a black band above them where only spray reaches, and its
/// dry self over that.
fn tide_tone(above: f32) -> Vec3 {
    let under = Vec3::new(0.5, 0.6, 0.42);
    let weed = Vec3::new(0.34, 0.48, 0.16);
    let barnacle = Vec3::new(1.0, 0.99, 0.94);
    let black = Vec3::new(0.2, 0.2, 0.195);
    let mut c = under.lerp(weed, smooth(-0.4, -0.08, above));
    c = c.lerp(barnacle, smooth(WEED_M - 0.06, WEED_M + 0.08, above));
    c = c.lerp(black, smooth(BARNACLE_M - 0.1, BARNACLE_M + 0.02, above));
    c.lerp(
        Vec3::new(1.12, 1.1, 1.06),
        smooth(SPLASH_M - 0.1, SPLASH_M + 0.06, above),
    )
}

/// The cove's sea (its `WaterBody`).
#[derive(Component, Debug, Clone, Copy)]
pub struct CoveSea;

/// The waterline's x at `z`: the bay bends back toward its ends, with a few cusps.
pub fn waterline(z: f32) -> f32 {
    let v = (z - MID_Z) / HALF_Z;
    SHORE_X - 5.0 * v * v + 0.45 * (z * 0.83 + 1.3).sin()
}

/// How far inside the lines of the bay's three walls `x`, `z` is, m (negative: that far
/// outside them, round the corners).
fn inside_lines(x: f32, z: f32) -> f32 {
    let (z0, z1) = (MID_Z - HALF_Z, MID_Z + HALF_Z);
    let out = Vec2::new((WALL_X - x).max(0.0), (z0 - z).max(z - z1).max(0.0));
    if out == Vec2::ZERO {
        (x - WALL_X).min(z - z0).min(z1 - z)
    } else {
        -out.length()
    }
}

/// How far inside the bay's rock walls `x`, `z` is, m (negative: in the rock or past it).
/// The walls round the bay's two seaward corners off and wander a meter either way, as a
/// rocky shore does.
fn inside(x: f32, z: f32) -> f32 {
    let (z0, z1) = (MID_Z - HALF_Z, MID_Z + HALF_Z);
    let lines = inside_lines(x, z);
    // Inside a corner: the distance to an arc of radius `CORNER` in place of the two lines.
    let c = Vec2::new(
        (CORNER - (x - WALL_X)).max(0.0),
        (CORNER - (z - z0)).max(CORNER - (z1 - z)).max(0.0),
    );
    let round = if lines > 0.0 && c.x > 0.0 && c.y > 0.0 {
        CORNER - c.length()
    } else {
        lines
    };
    round
        + WANDER
            * noise::fbm2(x as f64 * 0.11, z as f64 * 0.11, 0x8A7, 3, 2.0, 0.5).clamp(-1.0, 1.0)
}

/// The radius of the bay's seaward corners, m.
const CORNER: f32 = 11.0;
/// How far the rim's walls wander from their lines, m.
const WANDER: f32 = 1.2;
/// The rim's top is a rock platform this wide, m. Wide enough that the ground the swash is
/// laid over past the sea's edge ([`crate::swash::BEACH_M`]) is all above the water: lower
/// ground there would be taken for part of the bay and filled.
const PLATFORM: f32 = crate::swash::BEACH_M + 2.0;

/// The cove's ground at `x`, `z` (meters from the area's center) above the plain: its bed,
/// beach, backshore and rock rim. Below the plain outside it.
pub fn height(x: f32, z: f32) -> f32 {
    if x < LO.x - 2.0 || x > HI.x + 2.0 || z < LO.y - 2.0 || z > HI.y + 2.0 {
        return FOOT;
    }
    let d = inside(x, z);
    let lumps = noise::fbm2(x as f64 * 0.23, z as f64 * 0.23, 0xC07E, 3, 2.0, 0.5);
    // The rim: a steep inner face, a platform of rock, and a scarp down under the plain. It
    // ends past the beach's berm, where the backshore holds the water.
    let knobs = noise::fbm2(x as f64 * 0.55, z as f64 * 0.55, 0x4B0B, 3, 2.0, 0.5);
    let top = LEVEL + RIM + 0.4 * lumps + 0.3 * knobs.max(-0.4);
    let ends = smooth(SHORE_X + 12.0, SHORE_X + 21.0, x);
    // (The platform by the walls' straight lines, which the sea's rectangle follows.)
    let past = inside_lines(x, z) + 0.9 * lumps;
    let rim = if d >= 0.0 {
        top - d * (1.25 + 0.3 * lumps)
    } else if past > -PLATFORM {
        top
    } else {
        top + (past + PLATFORM) * 1.5
    } - ends * (LEVEL + RIM - FOOT);
    if d < 0.0 {
        return rim.max(FOOT);
    }
    // The sand, by the distance up the beach from the waterline.
    let s = x - waterline(z);
    let face = if s < -FACE_FROM / BEACH_SLOPE {
        -FACE_FROM + (s + FACE_FROM / BEACH_SLOPE) * FACE_SLOPE
    } else {
        s * BEACH_SLOPE
    };
    let mut sand = smooth_min(face.max(-DEPTH), BERM, 0.5);
    // Behind the berm the backshore falls away to the hill's foot.
    if s > 13.0 {
        sand -= (s - 13.0) * 0.2;
    }
    // The swash digs a moat round a boulder's foot, deepest on its seaward side: a pool
    // stands in it when a wave has drained.
    for &(sb, zb, size, _) in &BOULDERS {
        let off = Vec2::new(x - waterline(zb) - sb, z - zb);
        let r = off.length();
        let t = (r - 0.5 * size - 0.25) / (0.35 + 0.1 * size);
        if t.abs() < 2.5 {
            let seaward = 0.6 - 0.4 * off.x / r.max(1e-3);
            sand -= 0.045 * size.min(3.0) * (-t * t).exp() * seaward;
        }
    }
    // Ripple marks and hollows a few centimeters deep: the swash's edge follows them.
    let marks = noise::fbm2(x as f64 * 0.9, z as f64 * 0.9, 0x5A9D, 2, 2.0, 0.5);
    let wet = smooth(0.5, -0.3, sand);
    sand += 0.06 * lumps * smooth(1.2, -0.4, sand) + 0.02 * marks * wet;
    (LEVEL + sand).max(rim).max(FOOT)
}

/// What the cove's ground is made of at `x`, `z` and height `h`, with its normal.
/// The ground's color at a point, and how far it is from bare sand there (0: sand; 1: the
/// backshore's grass or the rim's rock and turf).
fn shade(x: f32, z: f32, h: f32, normal: Vec3) -> (Vec3, f32) {
    let d = inside(x, z);
    let n = noise::fbm2(x as f64 * 0.21, z as f64 * 0.21, 0xC0105, 3, 2.0, 0.5);
    let fine = noise::fbm2(x as f64 * 1.7, z as f64 * 1.7, 0xF19E, 2, 2.0, 0.5);
    let above = h - LEVEL;
    // Pale shell sand: darker and greyer where it is damp, cool and a little green under water.
    // Damp to the wrack line, the edge of what the last high swash wetted ragged.
    let dry = srgb(0xe6dcc5).lerp(srgb(0xd8caa9), smooth(-0.3, 0.4, n));
    let damp = srgb(0xbfb08e);
    let bed = srgb(0xcfc3a0).lerp(srgb(0xa9a488), smooth(0.4, 2.4, -above));
    let edge = WRACK_M + 0.05 * n + 0.03 * fine;
    let mut sand = dry.lerp(damp, smooth(edge + 0.03, edge - 0.05, above));
    if above < 0.0 {
        sand = damp.lerp(bed, smooth(0.0, 0.25, -above));
    }
    sand *= 1.0 + 0.05 * fine;
    // Marram grass takes over up the backshore.
    let s = x - waterline(z);
    let grass = srgb(0x7c8446).lerp(srgb(0x5f7438), smooth(-0.2, 0.5, n));
    let grown = smooth(11.0, 16.0, s + 3.0 * n) * smooth(0.5, 0.8, above);
    sand = sand.lerp(grass, grown);
    // The rim's rock: grey above the water, a dark band where the swell wets it, weed below.
    let stone = srgb(0x8b867d).lerp(srgb(0x69645c), smooth(-0.3, 0.5, -n)) * (1.0 + 0.08 * fine);
    let band = smooth(0.75, 0.15, above) * smooth(-0.9, -0.2, above);
    let mut rock = stone.lerp(srgb(0x3a3936), band * 0.75);
    rock = rock.lerp(srgb(0x4a5238), smooth(-0.2, -1.2, above) * 0.7);
    // Turf on the rim's top and down its outer slope to the plain.
    let turf = srgb(0x55743a).lerp(srgb(0x6f7d3d), smooth(-0.2, 0.6, n));
    let past = inside_lines(x, z);
    let outer = smooth(-2.5, -4.5, past + 0.8 * n) * smooth(0.45, 0.2, 1.0 - normal.y + 0.1 * n);
    rock = rock.lerp(
        turf,
        (outer * 0.8).max(smooth(-PLATFORM - 1.5, -PLATFORM - 4.0, past)),
    );
    // Rock where the rim stands over the sand; sand lies in against its foot.
    let slope = 1.0 - normal.y;
    let on_rim = if d < 0.0 {
        1.0
    } else {
        smooth(0.18, 0.4, slope + 0.08 * n) * smooth(4.5, 2.5, d)
    };
    (sand.lerp(rock, on_rim), grown.max(on_rim))
}

/// The cove's ground as a vertex-colored mesh every `spacing` m, without the parts the hill
/// stands over.
pub fn mesh(spacing: f32) -> Mesh {
    let (sand, rest) = meshes(spacing);
    let mut indices = sand.indices;
    indices.extend_from_slice(&rest.indices);
    Mesh::new(sand.vertices, indices)
}

/// [`mesh`] in two, sharing their vertices along a ragged border: the bare sand of the beach
/// and the bed (for [`Surface::Sand`]), and the grass of the backshore with the rim's rock
/// and turf (for [`Surface::Ground`]).
pub fn meshes(spacing: f32) -> (Mesh, Mesh) {
    let nx = ((HI.x - LO.x) / spacing).round() as u32 + 1;
    let nz = ((HI.y - LO.y) / spacing).round() as u32 + 1;
    let pos = |i: u32, j: u32| LO + Vec2::new(i as f32, j as f32) * spacing;
    let mut vertices = Vec::with_capacity((nx * nz) as usize);
    let mut heights = Vec::with_capacity((nx * nz) as usize);
    let mut bare = Vec::with_capacity((nx * nz) as usize);
    for j in 0..nz {
        for i in 0..nx {
            let p = pos(i, j);
            let h = height(p.x, p.y);
            let e = spacing;
            let normal = Vec3::new(
                height(p.x - e, p.y) - height(p.x + e, p.y),
                2.0 * e,
                height(p.x, p.y - e) - height(p.x, p.y + e),
            )
            .normalize();
            let (c, other) = shade(p.x, p.y, h, normal);
            heights.push(h);
            bare.push(other < 0.3);
            vertices.push(Vertex::new(Vec3::new(p.x, h, p.y), normal, p).with_color(c.extend(1.0)));
        }
    }
    let (mut sand, mut rest) = (Vec::new(), Vec::new());
    for j in 0..nz - 1 {
        for i in 0..nx - 1 {
            let a = j * nx + i;
            let (b, c, d) = (a + 1, a + nx, a + nx + 1);
            let h = |v: u32| heights[v as usize];
            // Under the hill, or under the plain at the rim's foot.
            let hidden = [a, b, c, d].iter().all(|v| {
                let p = pos(v % nx, v / nx);
                h(*v) < tarn_height(p.x, p.y) - 0.3 || h(*v) <= FOOT + 0.01
            });
            if hidden {
                continue;
            }
            let indices = if [a, b, c, d].iter().all(|v| bare[*v as usize]) {
                &mut sand
            } else {
                &mut rest
            };
            if (h(a) - h(d)).abs() < (h(b) - h(c)).abs() {
                indices.extend_from_slice(&[a, c, d, a, d, b]);
            } else {
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }
    (Mesh::new(vertices.clone(), sand), Mesh::new(vertices, rest))
}

/// A boulder of the cove: where it stands (x, z from the area's center), how big, how far up
/// out of the sand it is pulled, and its turn.
const BOULDERS: [(f32, f32, f32, f32); 7] = [
    // (distance up the beach from the waterline, z, size, turn)
    (-3.2, -3.0, 3.1, 0.4),
    (-6.6, 6.5, 4.2, 2.1),
    (0.6, 15.0, 2.2, 4.0),
    (1.4, -9.5, 1.6, 5.2),
    (-4.8, 17.0, 2.8, 1.2),
    (-7.4, -12.0, 3.6, 3.3),
    (-2.4, -7.0, 1.4, 0.9),
];

/// Which of [`BOULDERS`] are bedded rock the sea has quarried into ledges
/// ([`art::ledge_rocks`]): those the surf washes over. The others are boulders it has rolled
/// round.
const LEDGED: [bool; 7] = [true, true, false, false, false, true, false];

/// A boulder: its place from the area's center, turn, parts, and what the swash is told (its
/// size, and its own surface).
type Made = (Vec3, f32, Vec<Part>, ShoreRock, RockRelief);

/// The cove's boulders.
fn boulders() -> Vec<Made> {
    static MADE: OnceLock<Vec<Made>> = OnceLock::new();
    MADE.get_or_init(|| {
        let rocks = art::rocks();
        let ledged = art::ledge_rocks();
        BOULDERS
            .iter()
            .enumerate()
            .map(|(k, &(s, z, size, turn))| {
                let x = waterline(z) + s;
                let (shape, built) = rock_for(size, k + 3);
                // Taller than the tarn's: they stand out of the water as the swell passes.
                let stretch = Vec3::new(1.0, 1.3, 1.0) * (size / built);
                let whole = if LEDGED[k] {
                    // Low: the surf goes over them. But tall enough to stand a hand out of
                    // the still water where they sit deep.
                    let shape = &ledged[k % ledged.len()];
                    let top = shape
                        .iter()
                        .flat_map(|p| &p.mesh.vertices)
                        .fold(0.0f32, |top, v| top.max(v.position[1]))
                        * (size / 2.0);
                    let foot = height(x, z) - 0.04 * size;
                    let tall = ((LEVEL + 0.25 - foot) / top).clamp(1.0, 1.6);
                    let stretch = Vec3::new(1.0, tall, 1.0) * (size / 2.0);
                    merged([(shape.clone(), Mat4::from_scale(stretch))])
                } else {
                    merged([(rocks[shape].clone(), Mat4::from_scale(stretch))])
                };
                let at = Vec3::new(x, height(x, z) - 0.04 * size, z);
                // The sea's marks on it by height, their lines wandering round the rock; the
                // stone under the splash zone's band is the sea's own (barnacles, no lichen).
                let mut parts = Vec::new();
                for part in whole {
                    let mut mesh = part.mesh;
                    let above: Vec<f32> = mesh
                        .vertices
                        .iter_mut()
                        .map(|v| {
                            let [px, py, pz] = v.position;
                            let wander = noise::fbm2(
                                (px * 1.3 + py * 0.9) as f64 + k as f64 * 7.3,
                                (pz * 1.3 - py * 0.9) as f64,
                                0x71DE,
                                3,
                                2.0,
                                0.5,
                            );
                            let above = at.y + py - LEVEL + 0.08 * wander;
                            // (Its own shading of crevices and facets, without the moss
                            // and soil of an inland boulder.)
                            let own = (v.color[0] + v.color[1] + v.color[2]) / 3.0;
                            let tone = tide_tone(above) * Vec3::new(1.02, 1.0, 0.97) * own;
                            v.color[..3].copy_from_slice(&tone.to_array());
                            above
                        })
                        .collect();
                    let (mut sea, mut dry) = (Vec::new(), Vec::new());
                    for t in mesh.indices.as_chunks::<3>().0 {
                        let mean = t.iter().map(|i| above[*i as usize]).sum::<f32>() / 3.0;
                        if mean < BARNACLE_M + 0.12 {
                            sea.extend_from_slice(t);
                        } else {
                            dry.extend_from_slice(t);
                        }
                    }
                    if !dry.is_empty() {
                        parts.push(Part::new(
                            Mesh::new(mesh.vertices.clone(), dry),
                            part.surface,
                        ));
                    }
                    parts.push(Part::new(Mesh::new(mesh.vertices, sea), Surface::SeaRock));
                }
                let rock = shore_rock(&parts);
                let relief = rock_relief(&parts);
                (at, turn, parts, rock, relief)
            })
            .collect()
    })
    .clone()
}

/// What the sea has left on the cove's beach, in the cove's own frame: cobbles round the
/// boulders' feet and in a patch of shingle, seaweed along the wrack line and a thinner,
/// older line above it.
fn strand() -> Vec<Part> {
    static MADE: OnceLock<Vec<Part>> = OnceLock::new();
    MADE.get_or_init(|| {
        let mut rng = Rng::new(0xC0B1E5);
        // (Built at two sizes, the smaller with fewer triangles.)
        const BUILT: [f32; 2] = [0.1, 0.3];
        let stones: [Vec<Vec<Part>>; 2] =
            BUILT.map(|built| (0..8).map(|k| cobble(40 + k, built)).collect());
        let weeds: Vec<Vec<Part>> = (0..6).map(|k| seaweed(60 + k, 0.6)).collect();
        let normal = |x: f32, z: f32| {
            let e = 0.15;
            Vec3::new(
                height(x - e, z) - height(x + e, z),
                2.0 * e,
                height(x, z - e) - height(x, z + e),
            )
            .normalize()
        };
        let mut placed: Vec<(Vec<Part>, Mat4)> = Vec::new();
        let stone = |x: f32, z: f32, size: f32, rng: &mut Rng| {
            if inside(x, z) < 1.0 {
                return None;
            }
            let set = usize::from(size >= 0.15);
            let mut parts = stones[set][(rng.f32() * 8.0) as usize % 8].clone();
            let ground = height(x, z);
            // Rolled clean by the surf: no weed or barnacle holds on them. Each stone its own
            // shade (the swash darkens the wet ones with the sand they lie on).
            let tone = Vec3::new(1.0, 0.98, 0.94).lerp(Vec3::new(0.8, 0.74, 0.7), rng.f32())
                * rng.range(0.9, 1.5);
            for part in &mut parts {
                for v in &mut part.mesh.vertices {
                    let own = (v.color[0] + v.color[1] + v.color[2]) / 3.0;
                    v.color[..3].copy_from_slice(&(tone * own).to_array());
                }
            }
            let scale =
                Vec3::new(1.0, rng.range(0.7, 1.15), rng.range(0.75, 1.1)) * (size / BUILT[set]);
            let turn = Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU));
            // Sunk a little into the sand.
            let at = Vec3::new(x, ground - 0.05 * size, z);
            Some((
                parts,
                Mat4::from_scale_rotation_translation(scale, turn, at),
            ))
        };
        // Round the boulders' feet, the bigger stones nearer.
        for &(sb, zb, size, _) in &BOULDERS {
            let c = Vec2::new(waterline(zb) + sb, zb);
            for _ in 0..(6.0 + 3.0 * size) as usize {
                let far = rng.range(0.0, 1.0f32).powf(1.6);
                let off = Vec2::from_angle(rng.range(0.0, std::f32::consts::TAU))
                    * (0.5 * size + 0.1 + 1.3 * far);
                let s = (0.42 - 0.32 * far) * rng.range(0.6, 1.2);
                placed.extend(stone(c.x + off.x, c.y + off.y, s, &mut rng));
            }
        }
        // Two patches of shingle across the waterline, toward the beach's ends.
        for (mid, count) in [(MID_Z + 11.0, 150), (MID_Z - 14.0, 60)] {
            for _ in 0..count {
                let z = mid + rng.range(-1.0, 1.0f32) * 3.2 + rng.range(-1.0, 1.0f32) * 1.5;
                let s = rng.range(-2.2, 1.6f32) + rng.range(-1.0, 1.0f32);
                let size = 0.05 + 0.2 * rng.f32().powi(2);
                placed.extend(stone(waterline(z) + s, z, size, &mut rng));
            }
        }
        let weed = |x: f32, z: f32, size: f32, rng: &mut Rng| {
            if inside(x, z) < 1.5 {
                return None;
            }
            let parts = weeds[(rng.f32() * 6.0) as usize % 6].clone();
            let lie = Quat::from_rotation_arc(Vec3::Y, normal(x, z))
                * Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU));
            let at = Vec3::new(x, height(x, z), z);
            Some((
                parts,
                Mat4::from_scale_rotation_translation(Vec3::splat(size / 0.6), lie, at),
            ))
        };
        // The wrack line, and what a higher sea left above it: in drifts with gaps between,
        // a pebble or two among the weed.
        let up = |above: f32| above / BEACH_SLOPE;
        let (z0, z1) = (MID_Z - HALF_Z + 4.0, MID_Z + HALF_Z - 4.0);
        let mut z = z0;
        while z < z1 {
            let drift = noise::fbm2(z as f64 * 0.35, 0.0, 0x3EED, 2, 2.0, 0.5);
            let wander = 0.5 * noise::fbm2(z as f64 * 0.6, 3.0, 0x3EEE, 2, 2.0, 0.5);
            let x = waterline(z) + up(WRACK_M) + wander;
            if drift > -0.15 {
                placed.extend(weed(
                    x + rng.range(-0.15, 0.15),
                    z,
                    rng.range(0.35, 0.8),
                    &mut rng,
                ));
                if rng.f32() < 0.3 {
                    placed.extend(stone(
                        x + rng.range(-0.4, 0.4),
                        z + rng.range(-0.3, 0.3),
                        rng.range(0.05, 0.12),
                        &mut rng,
                    ));
                }
            }
            if drift < -0.1 && rng.f32() < 0.5 {
                placed.extend(weed(
                    x + up(0.22) + rng.range(-0.3, 0.3),
                    z,
                    rng.range(0.3, 0.5),
                    &mut rng,
                ));
            }
            z += rng.range(0.35, 0.75);
        }
        merged(placed)
    })
    .clone()
}

/// The cove's ground mesh (0.5 m spacing), made once.
fn ground() -> (Mesh, Mesh) {
    static MESH: OnceLock<(Mesh, Mesh)> = OnceLock::new();
    MESH.get_or_init(|| meshes(0.5)).clone()
}

/// Build the cove for the test area centered at `origin`; with `ground_mesh` its ground too
/// (off when the world's terrain has it, from [`super::area_height`]).
pub fn spawn(commands: &mut Commands, origin: DVec3, ground_mesh: bool) {
    let at = |x: f32, y: f32, z: f32| origin + DVec3::new(x as f64, y as f64, z as f64);
    if ground_mesh {
        spawn_prop(commands, "Cove", Transform::from_translation(origin), {
            let (sand, rest) = ground();
            vec![
                Part::new(sand, Surface::Sand),
                Part::new(rest, Surface::Ground),
            ]
        });
        // The swash and the water's depths read the drawn ground (the world's doesn't know
        // it).
        let mid = (LO + HI) * 0.5;
        let half = ((HI - LO) * 0.5).max_element();
        commands.spawn((
            Name::new("Cove beach"),
            Transform::from_translation(at(mid.x, 0.0, mid.y)),
            BeachGround {
                half_size: half,
                height: Arc::new(move |x, z| height(x + mid.x, z + mid.y).max(0.0)),
            },
        ));
    }
    // The sea: over the bay to just past its walls' lines, and under the beach to the
    // berm's foot (the run-up past it is the swash's).
    let (x0, x1) = (WALL_X - 0.4, SHORE_X + 6.0);
    commands.spawn((
        Name::new("Cove sea"),
        CoveSea,
        Transform::from_translation(at((x0 + x1) * 0.5, LEVEL, MID_Z)),
        WaterBody {
            extent: WaterExtent::Rect {
                half_size: [(x1 - x0) * 0.5, HALF_Z + 0.4],
            },
            bed: WaterBed::Ground,
            // (Its caustics toned down: over pale sand two meters down the full network
            // reads as a net laid on the bed.)
            optics: WaterOptics {
                caustics: 0.18,
                ..WaterOptics::tropical()
            },
            waves: WaveSettings {
                fetch_m: 300.0,
                swell_height_m: SWELL_M,
                swell_period_s: SWELL_S,
                // Onto the beach (+x).
                swell_direction_deg: 0.0,
                ..WaveSettings::default()
            },
            ..WaterBody::default()
        },
    ));
    for (p, turn, parts, rock, relief) in boulders() {
        let e = spawn_prop(
            commands,
            "Cove boulder",
            Transform::from_translation(origin + p.as_dvec3())
                .with_rotation(Quat::from_rotation_y(turn)),
            parts,
        );
        commands
            .entity(e)
            .insert((rock, relief, FitCollider::new(Fit::Hull)));
    }
    spawn_prop(
        commands,
        "Cove strand",
        Transform::from_translation(origin),
        strand(),
    );
    // A marker buoy out past the break.
    let (bx, bz) = (WALL_X + 9.0, MID_Z - 6.0);
    spawn_buoy(commands, at(bx, LEVEL, bz), at(bx, height(bx, bz), bz), 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bay_holds_its_water() {
        // Deep off the shoreface, the waterline where it is said to be, the berm above it.
        let deep = height(WALL_X + 8.0, MID_Z);
        assert!((deep - (LEVEL - DEPTH)).abs() < 0.2, "floor at {deep}");
        let w = waterline(MID_Z);
        assert!((height(w, MID_Z) - LEVEL).abs() < 0.1);
        assert!(height(w + 9.0, MID_Z) > LEVEL + 0.7);
        // The rim stands over the swell all the way round the three seaward sides, and no
        // ground within the swash's reach of the sea's edge lies under the water outside it.
        for k in 0..400 {
            let t = k as f32 / 399.0;
            let z = MID_Z - HALF_Z - 1.0 + t * (2.0 * HALF_Z + 2.0);
            for out in [1.5, 2.5, crate::swash::BEACH_M + 0.4] {
                let h = height(WALL_X - out, z);
                assert!(h > LEVEL + 0.5, "west rim {out} m out at z {z}: {h}");
            }
            let x = WALL_X + t * (SHORE_X + 10.0 - WALL_X);
            for out in [1.5, 2.5, crate::swash::BEACH_M + 0.4] {
                for z in [MID_Z - HALF_Z - out, MID_Z + HALF_Z + out] {
                    let h = height(x, z).max(tarn_height(x, z));
                    assert!(h > LEVEL + 0.5, "side rim at {x}, {z}: {h}");
                }
            }
        }
    }

    #[test]
    fn the_sea_marks_stone_in_bands() {
        // Weed green at the waterline, pale barnacles over it, the black band, dry stone.
        let lum = |c: Vec3| (c.x + c.y + c.z) / 3.0;
        let weed = tide_tone(0.0);
        assert!(weed.y > weed.x && weed.y > weed.z, "{weed}");
        let barnacle = lum(tide_tone(0.5 * (WEED_M + BARNACLE_M)));
        let black = lum(tide_tone(0.5 * (BARNACLE_M + SPLASH_M)));
        let dry = lum(tide_tone(SPLASH_M + 0.5));
        assert!(
            barnacle > 3.0 * black && dry > 3.0 * black,
            "{barnacle} {black} {dry}"
        );
        // A boulder that stands over the splash zone has both stones on it.
        let tops: Vec<f32> = boulders()
            .iter()
            .map(|(at, _, _, rock, _)| at.y + rock.top_m - LEVEL)
            .collect();
        let tall = tops.iter().filter(|t| **t > SPLASH_M + 0.2).count();
        assert!(tall >= 2, "tops over the water: {tops:?}");
        for (at, _, parts, rock, _) in boulders() {
            assert!(parts.iter().any(|p| p.surface == Surface::SeaRock));
            let crown = parts.iter().any(|p| p.surface == Surface::Rock);
            let top = at.y + rock.top_m - LEVEL;
            assert!(
                crown || top < BARNACLE_M + 0.4,
                "{at}: no dry stone, top {top}"
            );
            assert!(!crown || top > BARNACLE_M, "{at}: dry stone, top {top}");
        }
    }

    #[test]
    fn the_strand_lies_on_the_beach() {
        let parts = strand();
        let tris: usize = parts.iter().map(|p| p.mesh.indices.len() / 3).sum();
        assert!((20_000..200_000).contains(&tris), "{tris} triangles");
        assert!(
            parts
                .iter()
                .any(|p| p.surface == Surface::Kelp && p.double_sided)
        );
        for part in &parts {
            for v in &part.mesh.vertices {
                let [x, y, z] = v.position;
                let ground = height(x, z);
                // A cobble stands at most its own height over the sand and is sunk a
                // little; weed lies on it (a blade over a ripple mark).
                let (lo, hi) = if part.surface == Surface::Kelp {
                    (-0.06, 0.15)
                } else {
                    (-0.2, 0.45)
                };
                assert!(
                    (lo..hi).contains(&(y - ground)),
                    "{:?} at {x}, {z}: {} over the sand",
                    part.surface,
                    y - ground
                );
            }
        }
    }

    #[test]
    fn the_boulders_stand_in_the_surf() {
        for (at, _, _, rock, _) in boulders() {
            let depth = LEVEL - height(at.x, at.z);
            assert!(
                depth < 1.3,
                "a boulder in {depth} m of water (the strip's side)"
            );
            assert!(
                at.y + rock.top_m > LEVEL + 0.1,
                "a boulder under the water: top {}",
                at.y + rock.top_m
            );
            assert!(rock.half_m.min_element() > 0.25);
        }
    }

    #[test]
    fn the_swash_is_told_each_boulders_own_shape() {
        for (at, _, _, rock, relief) in boulders() {
            // Out to the mesh's own edge (wider than the dome), up to its own top, and its
            // sunk bed nowhere standing over that.
            assert!(relief.half_m.cmpge(rock.half_m).all(), "{at}");
            let top = relief
                .heights
                .iter()
                .fold(f32::NEG_INFINITY, |top, h| top.max(*h));
            assert!(
                (top - rock.top_m).abs() < 0.02,
                "{at}: {top}, {}",
                rock.top_m
            );
            assert!(relief.height(Vec2::ZERO).is_some());
            assert!(relief.height(relief.half_m * 1.01).is_none());
            // Read finely enough for the swash's cells.
            let step = 2.0 * relief.half_m / Vec2::new(relief.n[0] as f32, relief.n[1] as f32);
            assert!(step.max_element() < 0.09, "{at}: a height every {step}");
        }
        // The ledged ones' tops are level slabs: much of what stands out of the still water
        // lies within two hands of the top.
        for (k, (at, _, _, rock, relief)) in boulders().into_iter().enumerate() {
            let dry: Vec<f32> = relief
                .heights
                .iter()
                .copied()
                .filter(|h| at.y + h > LEVEL)
                .collect();
            let flat = dry.iter().filter(|h| **h > rock.top_m - 0.2).count() as f32
                / dry.len().max(1) as f32;
            assert!(
                !LEDGED[k] || flat > 0.2,
                "boulder {k}: {flat} of its top is flat"
            );
        }
    }
}
