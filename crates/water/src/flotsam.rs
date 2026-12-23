//! Flotsam: what drifts on a town's sump, as real pieces in the water near the camera.
//!
//! A sump's skin ([`WaterScum`](crate::body::WaterScum)) is drawn by the water shader: weed,
//! scum, oil and small litter lie flat on the surface. What sticks out of it, a loose plank,
//! a branch, a cask on its side, a bottle, a sodden sack, an empty crate, dead fish on their sides,
//! a rotting cabbage from the market, a drift of straw, is a mesh: it
//! rides the waves, throws a shadow, shows in the reflections and parts the light.
//!
//! The pieces stand on a grid of [`CELL_M`] cells within [`REACH_M`] of the camera, over the
//! body the [`GatherField`] covers: each cell holds a piece or not by a hash of the cell, so
//! the same piece is back where it was when the camera returns. More where the drift heaps
//! the skin (against walls and piles, in the corners, at the downwind ends) and the more
//! litter the body's skin carries; none in the solid or where the piece would touch a wall.
//! Each piece wanders slowly round its spot and turns, rides the surface height and tilts
//! with its slope ([`engine_world::Water`]).
//!
//! The meshes and their textures are made on a worker the first time a body with litter is in
//! view (six of the demos' surfaces at 256 texels, a fraction of a second), and pieces appear
//! once they are done. `ENGINE_WATER_NO_FLOTSAM=1` turns it off.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy_tasks::Task;
use bevy_tasks::futures::check_ready;
use engine_assets::{Assets, Handle};
use engine_core::math::{DVec2, DVec3, Quat, hash_u64};
use engine_core::prelude::*;
use engine_core::tasks::AsyncComputeTaskPool;
use engine_render::{Image, Mesh, MeshRenderer, StandardMaterial};
use engine_world::Water;

use crate::body::WaterBody;
use crate::demo::materials::{Built, DemoMaterials, Surface, synthesize_some};
use crate::demo::props::{self, Part};
use crate::gather::{DIST_MAX_M, GatherField};
use crate::state::SharedWater;

/// Grid cell a piece may stand in, meters.
pub const CELL_M: f64 = 2.0;
/// How far from the camera pieces stand, meters (over the water, horizontally).
pub const REACH_M: f64 = 48.0;
/// Pieces in a cell where the drift heaps the skin the most, at full litter (a share: 0..1).
pub const HEAPED: f32 = 1.0;
/// ... and over open water (at a quarter, from a boat a canal looked swept).
pub const OPEN: f32 = 0.5;
/// Small pieces drifting along with each piece, at full litter: this many on open water...
pub const CROWD_OPEN: f32 = 1.0;
/// ... more from this heap (`heaped`) on, packing into rafts of rubbish...
pub const CROWD_FROM: f32 = 0.2;
/// ... up to this many where it heaps the most.
pub const CROWD_MAX: usize = 5;
/// The small kinds that crowd round (indices into `KINDS`): stave, bottle, dead fish,
/// refuse, straw.
const CROWD_KINDS: [usize; 6] = [1, 4, 4, 7, 8, 9];
/// How far every piece is lifted over the water as sampled, meters: the drawn water's ripples
/// stand over it here and there, and a piece riding at the sampled height, its top a few
/// millimeters out, was seen through a film of the water (a sodden sack read as a pale stone).
pub const LIFT_M: f64 = 0.01;
/// How far a piece wanders round its spot, meters.
pub const WANDER_M: f32 = 0.35;
/// How many looks of each kind.
pub const VARIANTS: usize = 3;
/// Texels per standard tile of the pieces' textures.
const TEXTURE_SIZE: u32 = 256;

/// A kind of piece: how it is made, how likely it is, its half length (m, for keeping it off
/// walls and for its tilt).
struct Kind {
    make: fn(u64) -> Vec<Part>,
    weight: f32,
    half_len: f32,
}

// One plain colour a kind under `ENGINE_WATER_FLOTSAM_TINT`: red, orange, yellow, green, cyan,
// blue, purple, magenta, white, black.
const TINTS: [[f32; 4]; 10] = [
    [1.0, 0.0, 0.0, 1.0],
    [1.0, 0.5, 0.0, 1.0],
    [1.0, 1.0, 0.0, 1.0],
    [0.0, 1.0, 0.0, 1.0],
    [0.0, 1.0, 1.0, 1.0],
    [0.0, 0.2, 1.0, 1.0],
    [0.5, 0.0, 1.0, 1.0],
    [1.0, 0.0, 1.0, 1.0],
    [1.0, 1.0, 1.0, 1.0],
    [0.0, 0.0, 0.0, 1.0],
];
const KINDS: [Kind; 10] = [
    Kind {
        make: props::plank,
        weight: 0.26,
        half_len: 0.8,
    },
    Kind {
        make: props::stave,
        weight: 0.12,
        half_len: 0.4,
    },
    Kind {
        make: props::branch,
        weight: 0.24,
        half_len: 1.0,
    },
    Kind {
        make: props::barrel,
        weight: 0.07,
        half_len: 0.35,
    },
    Kind {
        make: props::bottle,
        weight: 0.13,
        half_len: 0.15,
    },
    Kind {
        make: props::sack,
        weight: 0.1,
        half_len: 0.4,
    },
    Kind {
        make: props::floating_crate,
        weight: 0.08,
        half_len: 0.35,
    },
    Kind {
        make: props::dead_fish,
        weight: 0.2,
        half_len: 0.55,
    },
    Kind {
        make: props::refuse,
        weight: 0.12,
        half_len: 0.3,
    },
    Kind {
        make: props::straw,
        weight: 0.12,
        half_len: 0.35,
    },
];

const SURFACES: [Surface; 8] = [
    Surface::Planks,
    Surface::Skin,
    Surface::Bark,
    Surface::EndGrain,
    Surface::PaintedMetal,
    Surface::Glass,
    Surface::Fabric,
    Surface::Pine,
];

static OFF: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("ENGINE_WATER_NO_FLOTSAM").is_some());
/// How many of the [`KINDS`] drift, from the first: `ENGINE_WATER_FLOTSAM_KINDS=n` keeps only
/// the first n (to compare a picture with and without the kinds added last).
/// [`LIFT_M`], or `ENGINE_WATER_FLOTSAM_LIFT` (meters) to see what a piece hides under.
static LIFT: LazyLock<f64> = LazyLock::new(|| {
    std::env::var("ENGINE_WATER_FLOTSAM_LIFT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(LIFT_M)
});
static KINDS_USED: LazyLock<usize> = LazyLock::new(|| {
    std::env::var("ENGINE_WATER_FLOTSAM_KINDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(KINDS.len())
        .clamp(1, KINDS.len())
});

/// Meshes and textures being made, then made.
struct Made {
    parts: Vec<Vec<Part>>,
    textures: Vec<Built>,
}

/// The pieces' looks, once made: per kind and variant, its parts as (mesh, material).
#[derive(Resource, Default)]
pub struct FlotsamLook {
    looks: Vec<Vec<(Handle<Mesh>, StandardMaterial)>>,
}

/// What [`flotsam_system`] keeps: the looks being made and the pieces standing, by cell.
#[derive(Resource, Default)]
pub struct Flotsam {
    making: Option<Task<Made>>,
    asked: bool,
    logged: usize,
    pieces: HashMap<(i64, i64), Entity>,
}

impl Flotsam {
    /// Pieces standing now.
    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    /// Whether no piece stands.
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }
}

/// One piece of flotsam: where it drifts round and how.
#[derive(Component, Debug, Clone, Copy)]
pub struct FlotsamPiece {
    /// Its spot on the water (world x/z).
    pub spot: DVec2,
    /// Heading round y, radians.
    pub yaw: f32,
    /// Half its length, meters.
    pub half_len: f32,
    /// Its own phase for the wander.
    pub phase: f32,
    /// How far it wanders round its spot, meters (less against a wall).
    pub wander: f32,
}

fn hash01(cell: (i64, i64), salt: u64) -> f32 {
    let h = hash_u64(
        (cell.0 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (cell.1 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ salt,
    );
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// How much the drift heaps the skin at a gather texel (the water shader's `heap` and its
/// rubbish weight `junk_here`, without the noise): 0 open water .. 1 packed.
pub fn heaped(t: [f32; 4]) -> f32 {
    let wall_d = t[0] * DIST_MAX_M;
    let at_wall = (-wall_d / 1.8).exp();
    let lane = smooth(1.2, 3.5, wall_d);
    let heap =
        0.6 * at_wall + 0.2 * (t[1] - 0.3) + 0.35 * t[2] * (-wall_d / 8.0).exp() - 0.42 * lane;
    (1.6 * heap + 0.8 * (1.0 - smooth(0.0, 2.5, wall_d)) - 0.25).clamp(0.0, 1.0)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The kind a draw of 0..1 picks, by weight.
fn pick(u: f32) -> usize {
    let kinds = &KINDS[..*KINDS_USED];
    let total: f32 = kinds.iter().map(|k| k.weight).sum();
    let mut acc = 0.0;
    for (i, k) in kinds.iter().enumerate() {
        acc += k.weight / total;
        if u < acc {
            return i;
        }
    }
    kinds.len() - 1
}

/// Where a piece wanders round its spot at water time `t` (s): a slow loop.
fn wander(p: &FlotsamPiece, t: f64) -> (DVec2, f32) {
    let a = t * 0.045 + p.phase as f64;
    let b = t * 0.031 + p.phase as f64 * 1.7;
    let off = DVec2::new(a.sin(), b.cos()) * p.wander as f64;
    let turn = 0.25 * (t * 0.02 + p.phase as f64 * 2.3).sin() as f32;
    (p.spot + off, p.yaw + turn)
}

/// Stand pieces of flotsam round the camera over the skinned body, take away the ones out of
/// reach, and ride the rest on the waves.
#[allow(clippy::too_many_arguments)]
pub fn flotsam_system(
    mut commands: Commands,
    mut flotsam: ResMut<Flotsam>,
    look: Option<Res<FlotsamLook>>,
    field: Res<GatherField>,
    bodies: Query<&WaterBody>,
    cameras: Query<(&engine_render::Camera, &GlobalTransform), Without<engine_render::ExtraView>>,
    water: Option<Res<Water>>,
    shared: Option<Res<SharedWater>>,
    mut pieces: Query<(&FlotsamPiece, &mut Transform)>,
) {
    let litter = field
        .body
        .and_then(|b| bodies.get(b).ok())
        .filter(|b| b.visible)
        .map_or(0.0, |b| b.scum.litter);
    if *OFF || litter <= 0.0 {
        for (_, e) in flotsam.pieces.drain() {
            commands.entity(e).try_despawn();
        }
        return;
    }
    // The looks: made once, on a worker.
    let Some(look) = look else {
        if !flotsam.asked {
            flotsam.asked = true;
            engine_core::tasks::init_task_pools();
            flotsam.making = Some(AsyncComputeTaskPool::get().spawn(async {
                // `ENGINE_WATER_FLOTSAM_TINT=1` paints each kind one plain colour, to tell in a
                // picture which piece is which.
                let tint = std::env::var_os("ENGINE_WATER_FLOTSAM_TINT").is_some();
                let parts = KINDS
                    .iter()
                    .enumerate()
                    .flat_map(|(i, k)| {
                        (0..VARIANTS).map(move |v| {
                            let mut parts = (k.make)(v as u64 * 7 + 3);
                            if tint {
                                for p in &mut parts {
                                    for vx in &mut p.mesh.vertices {
                                        vx.color = TINTS[i];
                                    }
                                }
                            }
                            parts
                        })
                    })
                    .collect();
                Made {
                    parts,
                    textures: synthesize_some(&SURFACES, TEXTURE_SIZE),
                }
            }));
        }
        if let Some(made) = flotsam.making.as_mut().and_then(check_ready) {
            flotsam.making = None;
            commands.queue(move |world: &mut World| {
                if !world.contains_resource::<Assets<Mesh>>()
                    || !world.contains_resource::<Assets<Image>>()
                {
                    return;
                }
                let materials = DemoMaterials::from_built(
                    &mut world.resource_mut::<Assets<Image>>(),
                    made.textures,
                );
                let looks = made
                    .parts
                    .into_iter()
                    .map(|parts| {
                        parts
                            .into_iter()
                            .map(|p| {
                                let mut m = materials.get(p.surface);
                                m.double_sided |= p.double_sided;
                                (world.resource_mut::<Assets<Mesh>>().add(p.mesh), m)
                            })
                            .collect()
                    })
                    .collect();
                tracing::debug!("flotsam: looks made");
                world.insert_resource(FlotsamLook { looks });
            });
        }
        return;
    };
    let (Some(water), Some(shared)) = (water, shared) else {
        return;
    };
    let Some(eye) = cameras
        .iter()
        .filter(|(c, _)| c.active)
        .max_by_key(|(c, _)| c.order)
        .map(|(_, g)| g.translation())
    else {
        return;
    };
    let t = shared.0.read().time;
    let eye2 = DVec2::new(eye.x, eye.z);
    // Stand the pieces in reach, take the rest away.
    let r = (REACH_M / CELL_M).ceil() as i64;
    let (cx, cz) = (
        (eye2.x / CELL_M).floor() as i64,
        (eye2.y / CELL_M).floor() as i64,
    );
    let mut keep = Vec::new();
    let mut why = [0usize; 3];
    for iz in cz - r..=cz + r {
        for ix in cx - r..=cx + r {
            let cell = (ix, iz);
            let spot = DVec2::new(
                (ix as f64 + 0.15 + 0.7 * hash01(cell, 1) as f64) * CELL_M,
                (iz as f64 + 0.15 + 0.7 * hash01(cell, 2) as f64) * CELL_M,
            );
            if spot.distance(eye2) > REACH_M {
                continue;
            }
            let Some(tex) = field.at(spot.x, spot.y) else {
                why[0] += 1;
                continue;
            };
            let kind = pick(hash01(cell, 4));
            let half_len = KINDS[kind].half_len;
            // Not in the solid. Against a wall a piece lies along it (the drift lines them up)
            // and barely wanders; one that wouldn't fit even so isn't there.
            let wall_d = tex[0] * DIST_MAX_M;
            if tex[3] > 0.5 || wall_d < 0.3 {
                why[1] += 1;
                continue;
            }
            let free = wall_d - 0.25;
            let along = free < half_len + WANDER_M;
            let tangent = along.then(|| {
                let c = field.cell as f64;
                let d = |dx: f64, dz: f64| {
                    field
                        .at(spot.x + dx, spot.y + dz)
                        .map_or(1.0, |t| t[0] as f64)
                };
                let g = DVec2::new(d(c, 0.0) - d(-c, 0.0), d(0.0, c) - d(0.0, -c));
                g.try_normalize().map(|g| DVec2::new(-g.y, g.x))
            });
            let yaw = match tangent.flatten() {
                // (Heading `yaw` points the piece's +x at (cos, -sin) on x/z.)
                Some(t) => (-t.y).atan2(t.x) as f32 + (hash01(cell, 6) - 0.5) * 0.4,
                None if along => {
                    why[1] += 1;
                    continue;
                }
                None => hash01(cell, 6) * std::f32::consts::TAU,
            };
            if along && free < 0.15 + 0.12 {
                why[1] += 1;
                continue;
            }
            let wander = if along {
                ((free - 0.15) * 0.5).clamp(0.05, WANDER_M)
            } else {
                WANDER_M
            };
            let heap = heaped(tex);
            let share = (0.1 + 1.5 * litter).min(1.0) * (OPEN + (HEAPED - OPEN) * heap);
            if hash01(cell, 3) >= share {
                why[2] += 1;
                continue;
            }
            keep.push(cell);
            if flotsam.pieces.contains_key(&cell) {
                continue;
            }
            let variant = (hash01(cell, 5) * VARIANTS as f32) as usize % VARIANTS;
            let parts = &look.looks[kind * VARIANTS + variant];
            let piece = FlotsamPiece {
                spot,
                yaw,
                wander,
                half_len,
                phase: hash01(cell, 7) * 100.0,
            };
            let at = water
                .sample(DVec3::new(spot.x, eye.y, spot.y))
                .map_or(field.level, |w| w.surface_height);
            let e = commands
                .spawn((
                    Name::new("Flotsam"),
                    piece,
                    Transform::from_translation(DVec3::new(spot.x, at, spot.y)),
                ))
                .id();
            for (mesh, material) in parts {
                commands.spawn((
                    Name::new("Flotsam part"),
                    Transform::default(),
                    ChildOf(e),
                    MeshRenderer::new(*mesh, *material),
                ));
            }
            // Rubbish drifts in company: out on the water a board has a bottle or a fish by it,
            // and where the drift heaps it, it packs into rafts against the quays and in the
            // corners, bottles, straw, cabbages and fish jammed round the timber, riding
            // together. (One piece to a cell, from a boat the sump looked swept: a board here
            // and there.) They ride with the piece, so they cost no more sampling of the water.
            let crowd = (CROWD_OPEN
                + smooth(CROWD_FROM, 0.8, heap) * (CROWD_MAX as f32 - CROWD_OPEN))
                * (0.1 + 1.5 * litter).min(1.0);
            let n = (crowd + hash01(cell, 9)).floor() as usize;
            // (Out on the open water what drifts together lies looser.)
            let loose = 1.0 + (1.0 - smooth(CROWD_FROM, 0.8, heap)) * 0.8;
            let reach_z = if along {
                (free - 0.2).clamp(0.0, 0.45)
            } else {
                0.45 * loose
            };
            for k in 0..n.min(CROWD_MAX) {
                let salt = 10 + 4 * k as u64;
                let small = CROWD_KINDS
                    [(hash01(cell, salt) * CROWD_KINDS.len() as f32) as usize % CROWD_KINDS.len()];
                if small >= *KINDS_USED {
                    continue;
                }
                let v = (hash01(cell, salt + 1) * VARIANTS as f32) as usize % VARIANTS;
                let side = if hash01(cell, salt + 2) < 0.5 {
                    -1.0
                } else {
                    1.0
                };
                let off = DVec3::new(
                    ((hash01(cell, salt + 3) - 0.5) * 2.0 * (half_len + 0.2) * loose) as f64,
                    0.0,
                    (side * (0.12 + reach_z * hash01(cell, salt + 102))) as f64,
                );
                let c = commands
                    .spawn((
                        Name::new("Flotsam crowd"),
                        Transform::from_translation(off).with_rotation(Quat::from_rotation_y(
                            hash01(cell, salt + 5) * std::f32::consts::TAU,
                        )),
                        ChildOf(e),
                    ))
                    .id();
                for (mesh, material) in &look.looks[small * VARIANTS + v] {
                    commands.spawn((
                        Name::new("Flotsam part"),
                        Transform::default(),
                        ChildOf(c),
                        MeshRenderer::new(*mesh, *material),
                    ));
                }
            }
            flotsam.pieces.insert(cell, e);
        }
    }
    if flotsam.logged != flotsam.pieces.len() {
        flotsam.logged = flotsam.pieces.len();
        if tracing::enabled!(tracing::Level::TRACE) {
            let mut near: Vec<_> = flotsam
                .pieces
                .iter()
                .filter_map(|(cell, e)| {
                    let (p, tf) = pieces.get(*e).ok()?;
                    Some((
                        p.spot.distance(eye2),
                        p.spot,
                        tf.translation.y,
                        pick(hash01(*cell, 4)),
                    ))
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (d, s, y, kind) in near.iter().take(16) {
                let h = water
                    .sample(DVec3::new(s.x, eye.y, s.y))
                    .map(|w| w.surface_height);
                tracing::trace!(
                    "flotsam near: {d:.1} m at {:.1} {:.1}: kind {kind}, rides {y:.3}, water {h:?}, field level {:.3}, eye {:.2}",
                    s.x,
                    s.y,
                    field.level,
                    eye.y
                );
            }
        }
        tracing::debug!(
            "flotsam: {} pieces in reach (litter {litter:.2}) round {:.1} {:.1}; cells off the field {}, solid or at a wall {}, by chance {}",
            flotsam.pieces.len(),
            eye2.x,
            eye2.y,
            why[0],
            why[1],
            why[2]
        );
    }
    if keep.len() != flotsam.pieces.len() {
        keep.sort_unstable();
        flotsam.pieces.retain(|cell, e| {
            let stay = keep.binary_search(cell).is_ok();
            if !stay {
                commands.entity(*e).try_despawn();
            }
            stay
        });
    }
    // Ride the waves.
    for (piece, mut tf) in &mut pieces {
        let (at, yaw) = wander(piece, t);
        let dir = DVec2::new(yaw.cos() as f64, -(yaw.sin() as f64));
        let l = piece.half_len as f64 * 0.8;
        let h = |p: DVec2| {
            water
                .sample(DVec3::new(p.x, eye.y, p.y))
                .map(|w| w.surface_height)
        };
        let Some(y) = h(at) else {
            continue;
        };
        let (front, back) = (h(at + dir * l).unwrap_or(y), h(at - dir * l).unwrap_or(y));
        let pitch = ((front - back) / (2.0 * l)).atan() as f32;
        let side = DVec2::new(-dir.y, dir.x) * 0.15;
        let roll =
            ((h(at + side).unwrap_or(y) - h(at - side).unwrap_or(y)) / 0.3).atan() as f32 * 0.5;
        tf.translation = DVec3::new(at.x, (y + (front + back) * 0.5) * 0.5 + *LIFT, at.y);
        tf.rotation = Quat::from_rotation_y(yaw)
            * Quat::from_rotation_z(pitch)
            * Quat::from_rotation_x(-roll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_pieces_heap_against_walls_than_on_open_water() {
        // Against a wall in a shut-in canal, and out in the open.
        let wall = heaped([0.3 / DIST_MAX_M, 0.7, 0.5, 0.0]);
        let open = heaped([1.0, 0.1, 0.0, 0.0]);
        assert!(wall > 0.6, "{wall}");
        assert!(open < 0.05, "{open}");
    }

    #[test]
    fn every_kind_is_picked_and_makes_a_closed_mesh() {
        let mut seen = [0usize; KINDS.len()];
        for i in 0..1000 {
            seen[pick(i as f32 / 1000.0)] += 1;
        }
        assert!(seen.iter().all(|&n| n > 20), "{seen:?}");
        for k in &KINDS {
            for v in 0..VARIANTS {
                let parts = (k.make)(v as u64);
                assert!(!parts.is_empty());
                for p in parts {
                    assert!(!p.mesh.indices.is_empty());
                    assert!(
                        p.mesh
                            .vertices
                            .iter()
                            .all(|v| v.position.iter().all(|c| c.is_finite()))
                    );
                    // Rides the water: something above it and something under it.
                    let (lo, hi) = p
                        .mesh
                        .vertices
                        .iter()
                        .fold((f32::MAX, f32::MIN), |(lo, hi), v| {
                            (lo.min(v.position[1]), hi.max(v.position[1]))
                        });
                    assert!(lo < 0.0 && hi > -0.02, "{lo} {hi}");
                }
            }
        }
    }

    #[test]
    fn a_piece_wanders_round_its_spot() {
        let p = FlotsamPiece {
            spot: DVec2::new(10.0, -4.0),
            yaw: 0.3,
            half_len: 0.5,
            phase: 1.0,
            wander: WANDER_M,
        };
        for i in 0..200 {
            let (at, _) = wander(&p, i as f64 * 7.0);
            assert!(at.distance(p.spot) <= WANDER_M as f64 * 1.5);
        }
    }
}
