//! After a building fire: the ruin.
//!
//! A timber room whose boards are nearly all burnt loses them: its walls break down to rows of
//! charred, ragged stubs with gaps between them (the fire burns boards through at their joints
//! and in patches, from the top, where the hot layer was), its ceiling and roof boards fall
//! through, and what fell lies in heaps on the floor below. Fire investigators and photographs
//! of burnt-out houses agree on what is left: masonry chimneys and stone footings, the stubs of
//! thick posts, and debris that glows for hours in piles and cracks where hot surfaces face
//! each other, while single boards open to the sky go dark (Zhang 2023; the 2025 Altadena
//! ruins).
//!
//! The heaps smoulder as long as the room's embers last ([`RoomFire::smoulder`], an hour or
//! more at the world's pace): their cracks glow and breathe with the wind, thin grey wisps rise
//! from them, and a gust now and then fans a small flame. A room whose ceiling has fallen and
//! that has nothing roofed above it is a roofless ruin: fire marks its `Room` as not indoor (as
//! the contract says a ruin is), so rain falls into it, the sky lights it and smoke leaves it;
//! the room's fire is still followed under its name until the embers are out, and
//! `fire.reset` (or loading a save from before) puts the roof back.
//!
//! Only box linings (`Shape::Cuboid`, as the showcase and the RPG build walls) break down;
//! other lining meshes keep their charred look. Floors on the ground don't burn through.

use std::collections::HashMap;

use engine_assets::{Assets, Handle};
use engine_core::math::{DVec3, Quat, Vec2, Vec3, Vec4, hash01};
use engine_core::prelude::*;
use engine_render::{
    Image, MaterialRef, Mesh, MeshRef, MeshRenderer, NoVirtualGeometry, PointLight, Shape,
    StandardMaterial,
};
use engine_world::{Room, SmokeEmission, WindField};

use crate::props::MeshBuilder;
use crate::rooms::{FallingTimber, RoomFire, RoomFires, RoomLining, Timber};

/// Share of a room's boards burnt when they start to break down and fall.
pub const BREAKS_FROM: f32 = 0.7;
/// ... and when they are all down.
pub const ALL_DOWN: f32 = 0.95;
/// Steps a lining's breakdown is drawn in (each a new mesh).
const STEPS: f32 = 12.0;
/// A room whose boards are this far down has lost its ceiling.
const ROOFLESS_FROM: f32 = 0.6;
/// Something whose foot is this far above the floor under it hangs in the air (on a stair, a
/// wall): it falls once its room comes down (`drop_contents`), m.
const HANGING_M: f64 = 0.4;
/// How far down a wall left standing on nothing is broken: past 2 no board keeps a stub.
const UNSUPPORTED: f32 = 2.0;
/// Width of a wall board, of a ceiling board, m.
const WALL_BOARD_M: f32 = 0.16;
const CEILING_BOARD_M: f32 = 0.15;
/// Most pieces in one heap.
const MAX_PIECES: usize = 48;

/// On a lining that is breaking down: its own mesh as built, its box, how far down it is
/// drawn, and the heap of what fell off it.
#[derive(Component, Debug, Clone)]
pub struct BrokenLining {
    pub original: MeshRef,
    pub size: Vec3,
    /// 0..1, in steps of 1/12.
    pub down: f32,
    pub mesh: Option<Handle<Mesh>>,
    pub heap: Option<Entity>,
    /// Where its fallen pieces came from (their middle), and the floor they lie on: when that
    /// floor falls through in turn, the heap goes down with it.
    pub fell_from: DVec3,
    pub floor: f64,
}

/// A heap of charred boards that fell off a lining, on the floor below it.
#[derive(Component, Debug, Clone)]
pub struct RuinHeap {
    /// The room whose embers it is.
    pub room: String,
    /// Where on it embers are, world (the pieces' tops).
    pub points: Vec<DVec3>,
    pub mesh: Option<Handle<Mesh>>,
    /// Glow drawn now (its material's), and when it was last written.
    pub glow: f32,
    pub(crate) written_at: f64,
    pub(crate) wisp: usize,
}

/// On a `Room` that fire unroofed (`indoor` set to false); the roof comes back on a reset.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Unroofed;

/// Small flames a gust fans on the heaps, for the renderer: where, how tall, how strong.
#[derive(Resource, Debug, Clone, Default)]
pub struct RuinFlames(pub Vec<(DVec3, f32, f32, u32)>);

/// The light of each room's heaps.
#[derive(Resource, Debug, Clone, Default)]
pub struct RuinLights(pub HashMap<String, Entity>);

impl RoomFire {
    /// Share of the boards burnt, 0..1.
    pub fn used(&self) -> f32 {
        if self.lining0_kg > 0.0 && self.lining_left_kg.is_finite() {
            (1.0 - self.lining_left_kg / self.lining0_kg).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// How far its boards have broken down and fallen, 0..1: none till 70% of them have
    /// burnt, all by 95%.
    pub fn down(&self) -> f32 {
        ((self.used() - BREAKS_FROM) / (ALL_DOWN - BREAKS_FROM)).clamp(0.0, 1.0)
    }

    /// How strongly its fallen embers glow, 0..1: full while there are plenty, then dying
    /// over hours.
    pub fn smoulder(&self) -> f32 {
        if self.lining0_kg <= 0.0 {
            return 0.0;
        }
        (self.embers_kg / (0.06 * self.lining0_kg)).clamp(0.0, 1.0)
    }
}

/// Smooth noise along a line of boards: neighbours burn through about together.
fn along_noise(x: f32, seed: u64) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = hash01(i as i64, 0, 7, seed);
    let b = hash01(i as i64 + 1, 0, 7, seed);
    let f = f * f * (3.0 - 2.0 * f);
    a + (b - a) * f
}

/// A board that fell, in the lining's frame: middle, unit direction along it, length, width,
/// thickness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub center: Vec3,
    pub along: Vec3,
    pub length: f32,
    pub width: f32,
    pub thick: f32,
}

/// Is this box (in its own frame, `size`) a floor, a ceiling or a wall? Walls stand on their
/// thin X or Z; floors and ceilings lie on their thin Y. `ceiling`: it is over its room's
/// middle.
fn thin_axis(size: Vec3) -> usize {
    if size.y <= size.x && size.y <= size.z {
        1
    } else if size.x <= size.z {
        0
    } else {
        2
    }
}

/// Extrude the polygon `poly` (counter-clockwise in the u, v plane: u along `u`, v along `v`)
/// across `n` from -t/2 to +t/2, closed, with flat normals.
fn prism(b: &mut MeshBuilder, poly: &[Vec2], u: Vec3, v: Vec3, n: Vec3, t: f32, offset: Vec3) {
    let at = |p: Vec2, s: f32| offset + u * p.x + v * p.y + n * (s * t * 0.5);
    let white = Vec4::ONE;
    // Make sure u × v = n, so counter-clockwise in (u, v) faces +n.
    let flip = u.cross(v).dot(n) < 0.0;
    for side in [1.0f32, -1.0] {
        let normal = n * side;
        let first = b.mesh.vertices.len() as u32;
        for p in poly {
            let q = at(*p, side);
            b.vertex(q, normal, Vec2::new(p.x, p.y), white);
        }
        for k in 1..poly.len() as u32 - 1 {
            let (a, c, d) = (first, first + k, first + k + 1);
            if (side > 0.0) != flip {
                b.tri(a, c, d);
            } else {
                b.tri(a, d, c);
            }
        }
    }
    for k in 0..poly.len() {
        let (p0, p1) = (poly[k], poly[(k + 1) % poly.len()]);
        let e = p1 - p0;
        if e.length_squared() < 1e-10 {
            continue;
        }
        // Outward in the plane: the edge turned clockwise.
        let out2 = Vec2::new(e.y, -e.x).normalize();
        let normal = (u * out2.x + v * out2.y).normalize_or_zero();
        let s = e.length();
        let a = b.vertex(at(p0, -1.0), normal, Vec2::new(0.0, 0.0), white);
        let c = b.vertex(at(p1, -1.0), normal, Vec2::new(s, 0.0), white);
        let d = b.vertex(at(p1, 1.0), normal, Vec2::new(s, t), white);
        let f = b.vertex(at(p0, 1.0), normal, Vec2::new(0.0, t), white);
        if !flip {
            b.quad(a, c, d, f);
        } else {
            b.quad(a, f, d, c);
        }
    }
}

/// The boards left of a box lining `size` (its own frame, centered) `down` of the way to
/// gone, and the pieces that fell off it. `ceiling`: a floor or ceiling box over its room's
/// middle (one under it, a floor, doesn't break down: it returns `None`).
pub fn broken_boards(
    size: Vec3,
    down: f32,
    ceiling: bool,
    seed: u64,
) -> Option<(Mesh, Vec<Piece>)> {
    let mut b = MeshBuilder::default();
    let mut fell = Vec::new();
    let h = |i: i64, k: i64| hash01(i, k, 3, seed);
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let thin = thin_axis(size);
    if thin == 1 {
        if !ceiling {
            return None;
        }
        // Boards run along the box's long side, side by side across the short one; burnt
        // through, they fall out one by one, the ones left ragged at their ends.
        let (la, ca) = if size.x >= size.z { (0, 2) } else { (2, 0) };
        let (len, wide, t) = (size[la], size[ca], size.y);
        let n = (wide / CEILING_BOARD_M).round().max(1.0) as i64;
        let w = wide / n as f32;
        for i in 0..n {
            let o = 0.5 * along_noise(i as f32 * 0.3, seed) + 0.5 * h(i, 1);
            let c = -0.5 * wide + (i as f32 + 0.5) * w;
            if o < down * 1.15 - 0.12 {
                // Fallen, broken in two or three.
                let parts = 2 + (h(i, 2) * 2.0) as i64;
                for k in 0..parts {
                    let l = len / parts as f32;
                    let m = -0.5 * len + (k as f32 + 0.5) * l;
                    fell.push(Piece {
                        center: axes[la] * m + axes[ca] * c,
                        along: axes[la],
                        length: l * (0.75 + 0.2 * h(i, 10 + k)),
                        width: w * 0.9,
                        thick: t * 0.7,
                    });
                }
                continue;
            }
            let cut0 = len * down * 0.35 * h(i, 3);
            let cut1 = len * down * 0.35 * h(i, 4);
            let (a0, a1) = (-0.5 * len + cut0, 0.5 * len - cut1);
            let g = 0.004 + 0.02 * down * h(i, 5);
            let (c0, c1) = (c - 0.5 * w + 0.5 * g, c + 0.5 * w - 0.5 * g);
            // Ragged ends: a point at each.
            let tip0 = (0.03 + 0.1 * h(i, 6)) * down;
            let tip1 = (0.03 + 0.1 * h(i, 7)) * down;
            let poly = [
                Vec2::new(a0, c0),
                Vec2::new(a1, c0),
                Vec2::new(a1 + tip1, 0.5 * (c0 + c1) + (h(i, 8) - 0.5) * w * 0.5),
                Vec2::new(a1 - tip1 * 0.5, c1),
                Vec2::new(a0 + tip0 * 0.5, c1),
                Vec2::new(a0 - tip0, 0.5 * (c0 + c1) + (h(i, 9) - 0.5) * w * 0.5),
            ];
            let thick = t * (1.0 - 0.35 * down * h(i, 11));
            prism(
                &mut b,
                &poly,
                axes[la],
                axes[ca],
                Vec3::Y,
                thick,
                Vec3::ZERO,
            );
        }
        return Some((b.finish(), fell));
    }
    // A wall: vertical boards along it, burnt down from the top (the hot layer was there),
    // through at the joints and in patches; some keep a piece hanging from the plate.
    let la = if thin == 0 { 2 } else { 0 };
    let (len, height, t) = (size[la], size.y, size[thin]);
    let n = (len / WALL_BOARD_M).round().max(1.0) as i64;
    let w = len / n as f32;
    let bottom = -0.5 * height;
    for i in 0..n {
        let o = 0.55 * along_noise(i as f32 * 0.3, seed) + 0.45 * h(i, 1);
        let left = (1.0 - down * (0.5 + 1.1 * o)).clamp(0.0, 1.0);
        let x = -0.5 * len + i as f32 * w;
        let g = 0.003 + 0.025 * down * h(i, 2);
        let (x0, x1) = (x + 0.5 * g, x + w - 0.5 * g);
        let thick = t * (1.0 - 0.4 * down * h(i, 3));
        let stub = left * height;
        if left >= 0.999 {
            let poly = [
                Vec2::new(x0, bottom),
                Vec2::new(x1, bottom),
                Vec2::new(x1, -bottom),
                Vec2::new(x0, -bottom),
            ];
            prism(
                &mut b,
                &poly,
                axes[la],
                Vec3::Y,
                axes[thin],
                thick,
                Vec3::ZERO,
            );
            continue;
        }
        if stub > 0.04 {
            let top = bottom + stub;
            let dip = |k: i64| (0.04 + 0.14 * h(i, k)) * down.max(0.3);
            let poly = [
                Vec2::new(x0, bottom),
                Vec2::new(x1, bottom),
                Vec2::new(x1, (top - dip(4)).max(bottom + 0.02)),
                Vec2::new(
                    x0 + (x1 - x0) * (0.3 + 0.4 * h(i, 5)),
                    top + 0.06 * down * h(i, 6),
                ),
                Vec2::new(x0, (top - dip(7)).max(bottom + 0.02)),
            ];
            prism(
                &mut b,
                &poly,
                axes[la],
                Vec3::Y,
                axes[thin],
                thick,
                Vec3::ZERO,
            );
        }
        // Hanging from the plate.
        let mut hang = 0.0;
        if h(i, 8) > 0.55 && down < 0.6 {
            hang = height * (0.06 + 0.2 * h(i, 9)) * (1.0 - down / 0.6);
            if stub + hang > height - 0.2 {
                hang = 0.0;
            }
        }
        if hang > 0.05 {
            let lo = -bottom - hang;
            let poly = [
                Vec2::new(x0, lo + 0.08 * h(i, 12)),
                Vec2::new(x0 + (x1 - x0) * (0.3 + 0.4 * h(i, 13)), lo - 0.08 * down),
                Vec2::new(x1, lo + 0.06 * h(i, 14)),
                Vec2::new(x1, -bottom),
                Vec2::new(x0, -bottom),
            ];
            prism(
                &mut b,
                &poly,
                axes[la],
                Vec3::Y,
                axes[thin],
                thick,
                Vec3::ZERO,
            );
        }
        // What burnt off it fell, in pieces of up to a meter or so.
        let lost = height - stub - hang;
        if lost > 0.15 {
            let parts = (lost / 1.1).ceil() as i64;
            let l = lost / parts as f32;
            for k in 0..parts {
                fell.push(Piece {
                    center: axes[la] * (x + 0.5 * w)
                        + Vec3::Y * (bottom + stub + (k as f32 + 0.5) * l),
                    along: Vec3::Y,
                    length: l * (0.7 + 0.25 * h(i, 20 + k)),
                    width: w * 0.85,
                    thick: thick * 0.8,
                });
            }
        }
    }
    Some((b.finish(), fell))
}

/// Where something falling from `p` comes to rest: the floor of the room it is over, or of the
/// room under that if that one's floor has fallen through too; outside every room, the ground
/// level of the lowest room around (or `p` itself, failing that).
pub fn floor_under(fires: &RoomFires, p: DVec3) -> f64 {
    // Over a room: within its walls, or close enough outside them that a falling wall board
    // lands on its floor or at its foot (walls stand outside the room's box).
    let over = |r: &RoomFire, reach: f64| {
        p.x >= r.min.x - reach
            && p.x <= r.max.x + reach
            && p.z >= r.min.z - reach
            && p.z <= r.max.z + reach
    };
    let mut best: Option<(usize, f64)> = None;
    for (i, r) in fires.rooms.iter().enumerate() {
        if r.floor_y <= p.y + 0.05 && over(r, 0.6) && best.is_none_or(|(_, y)| r.floor_y > y) {
            best = Some((i, r.floor_y));
        }
    }
    let Some((mut i, mut y)) = best else {
        return p.y;
    };
    // Down through floors that have fallen.
    for _ in 0..4 {
        let floor = fires.rooms[i].floor_y;
        let below = fires
            .rooms
            .iter()
            .enumerate()
            .filter(|(j, r)| *j != i && (r.ceiling_y - floor).abs() < 0.5 && over(r, 0.6))
            .max_by(|a, b| a.1.floor_y.total_cmp(&b.1.floor_y));
        match below {
            Some((j, r)) if r.down() >= ROOFLESS_FROM => {
                i = j;
                y = r.floor_y;
            }
            _ => break,
        }
    }
    y
}

/// A heap of `pieces` (world middles, directions and sizes) fallen onto `floor`, as a mesh
/// around `center` (world), and the points where it glows.
pub fn heap_mesh(
    pieces: &[(DVec3, Piece)],
    floor: &[f64],
    center: DVec3,
    seed: u64,
) -> (Mesh, Vec<DVec3>) {
    let mut b = MeshBuilder::default();
    let mut tops = Vec::new();
    let mut placed: Vec<Vec2> = Vec::new();
    for (k, (p, piece)) in pieces.iter().enumerate().take(MAX_PIECES) {
        let h = |j: i64| hash01(k as i64, j, 11, seed);
        // It lands near where it was, scattered by its fall, at any angle.
        let spread = 0.25 + 0.5 * h(1);
        let a = std::f32::consts::TAU * h(2);
        let at = Vec2::new(p.x as f32 + spread * a.cos(), p.z as f32 + spread * a.sin());
        // On what fell before it.
        let under = placed.iter().filter(|q| (**q - at).length() < 0.35).count() as f32;
        placed.push(at);
        let y = floor[k] + (0.5 * piece.thick + under * piece.thick * 0.7) as f64;
        let yaw = std::f32::consts::TAU * h(3);
        let tilt = (h(4) - 0.5) * 0.5;
        let roll = (h(5) - 0.5) * 0.6;
        let rot =
            Quat::from_rotation_y(yaw) * Quat::from_rotation_z(tilt) * Quat::from_rotation_x(roll);
        let l = piece.length.min(1.4);
        let local = DVec3::new(at.x as f64, y, at.y as f64) - center;
        let u = rot * Vec3::X;
        let v = rot * Vec3::Z;
        let n = rot * Vec3::Y;
        let w = piece.width;
        let tip = 0.08 * h(6);
        let poly = [
            Vec2::new(-0.5 * l, -0.5 * w),
            Vec2::new(0.5 * l - tip, -0.5 * w),
            Vec2::new(0.5 * l, (h(7) - 0.5) * w * 0.6),
            Vec2::new(0.5 * l - tip * 0.5, 0.5 * w),
            Vec2::new(-0.5 * l + tip, 0.5 * w),
            Vec2::new(-0.5 * l - 0.05 * h(8), (h(9) - 0.5) * w * 0.6),
        ];
        prism(
            &mut b,
            &poly,
            u,
            v,
            n,
            piece.thick.max(0.015),
            local.as_vec3(),
        );
        tops.push(DVec3::new(at.x as f64, y + piece.thick as f64, at.y as f64));
    }
    (b.finish(), tops)
}

/// Break down linings as their rooms burn out, and heap what fell off them.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn break_linings(
    mut commands: Commands,
    fires: Res<RoomFires>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut linings: Query<(
        Entity,
        &RoomLining,
        &GlobalTransform,
        &mut MeshRenderer,
        Option<&mut BrokenLining>,
    )>,
    mut heaps: Query<(&mut RuinHeap, &mut MeshRenderer), Without<RoomLining>>,
) {
    let Some(mut meshes) = meshes else {
        return;
    };
    for (e, lining, gt, mut renderer, broken) in &mut linings {
        let Some(r) = fires.room(&lining.room) else {
            continue;
        };
        let mut down = (r.down() * STEPS).floor() / STEPS;
        let now = broken.as_ref().map_or(0.0, |b| b.down);
        let size = match (&broken, &renderer.mesh) {
            (Some(b), _) => b.size,
            (None, MeshRef::Shape(Shape::Cuboid { size })) => Vec3::from_array(*size),
            _ => continue,
        };
        let center = gt.translation();
        // A wall whose floor has fallen out from under it keeps no stubs standing on nothing:
        // all of it comes down (`broken_boards` burns a wall down to nothing past 2).
        if down > 0.0 && thin_axis(size) != 1 {
            let base = center - DVec3::Y * (size.y as f64 * 0.5);
            if floor_under(&fires, base) < base.y - 0.3 {
                down = UNSUPPORTED;
            }
        }
        let floor_fell = broken
            .as_ref()
            .is_some_and(|b| b.heap.is_some() && floor_under(&fires, b.fell_from) < b.floor - 0.3);
        if down == now && !floor_fell {
            continue;
        }
        // Back as built (a reset, a load from before the fire).
        if down == 0.0 {
            if let Some(b) = broken {
                renderer.mesh = b.original.clone();
                if let Some(m) = b.mesh {
                    meshes.remove(m);
                }
                if let Some(h) = b.heap {
                    if let Ok((heap, _)) = heaps.get(h)
                        && let Some(m) = heap.mesh
                    {
                        meshes.remove(m);
                    }
                    commands.entity(h).despawn();
                }
                commands.entity(e).remove::<BrokenLining>();
            }
            continue;
        }
        // (A scaled box would need its boards drawn unscaled: such linings keep their look.)
        if !gt.scale().abs_diff_eq(Vec3::ONE, 1e-4) {
            continue;
        }
        let ceiling = center.y > 0.5 * (r.floor_y + r.ceiling_y);
        let seed = (e.index_u32() as u64).wrapping_mul(0x9E37_79B9) ^ 0xB0A2D;
        let Some((mesh, fell)) = broken_boards(size, down, ceiling, seed) else {
            continue;
        };
        let handle = meshes.add(mesh);
        // The heap: what fell, where it landed.
        let rot = gt.rotation();
        let world: Vec<(DVec3, Piece)> = fell
            .iter()
            .map(|p| (center + (rot * p.center).as_dvec3(), *p))
            .collect();
        let floors: Vec<f64> = world.iter().map(|(p, _)| floor_under(&fires, *p)).collect();
        let mut heap_entity = broken.as_ref().and_then(|b| b.heap);
        let mut fell_from = center;
        let mut floor = center.y;
        if !world.is_empty() {
            let mid = world.iter().map(|(p, _)| *p).sum::<DVec3>() / world.len() as f64;
            let base = floors.iter().copied().fold(f64::INFINITY, f64::min);
            fell_from = mid;
            floor = floor_under(&fires, mid);
            let at = DVec3::new(mid.x, base, mid.z);
            let (mesh, points) = heap_mesh(&world, &floors, at, seed ^ 0x4EA9);
            let hm = meshes.add(mesh);
            // A heap that moved (its floor fell through) is made anew where it lands.
            let moved = broken
                .as_ref()
                .is_some_and(|b| (b.floor - floor).abs() > 0.3);
            if moved && let Some(h) = heap_entity.take() {
                if let Ok((heap, _)) = heaps.get(h)
                    && let Some(m) = heap.mesh
                {
                    meshes.remove(m);
                }
                commands.entity(h).despawn();
            }
            match heap_entity.and_then(|h| heaps.get_mut(h).ok()) {
                Some((mut heap, mut hr)) => {
                    if let Some(old) = heap.mesh.replace(hm) {
                        meshes.remove(old);
                    }
                    heap.points = points;
                    hr.mesh = MeshRef::Handle(hm);
                }
                None => {
                    heap_entity = Some(
                        commands
                            .spawn((
                                Name::new("ruin heap"),
                                Transform::from_translation(at),
                                MeshRenderer::new(
                                    MeshRef::Handle(hm),
                                    StandardMaterial::hex(0x141210).with_roughness(0.95),
                                ),
                                NoVirtualGeometry,
                                RuinHeap {
                                    room: lining.room.clone(),
                                    points,
                                    mesh: Some(hm),
                                    glow: -1.0,
                                    written_at: -1.0,
                                    wisp: 0,
                                },
                            ))
                            .id(),
                    );
                }
            }
        }
        let original = broken
            .as_ref()
            .map_or_else(|| renderer.mesh.clone(), |b| b.original.clone());
        if let Some(b) = broken.as_ref().and_then(|b| b.mesh) {
            meshes.remove(b);
        }
        renderer.mesh = MeshRef::Handle(handle);
        commands.entity(e).insert((
            BrokenLining {
                original,
                size,
                down,
                mesh: Some(handle),
                heap: heap_entity,
                fell_from,
                floor,
            },
            NoVirtualGeometry,
        ));
    }
}

/// Things standing on a floor that has fallen through drop with it onto the floor below (a
/// body with physics falls by itself). So do things held up in the air in a room that has
/// come down (a stair's treads, a shelf on the wall): whatever held them burned with it.
#[allow(clippy::type_complexity)]
pub fn drop_contents(
    mut commands: Commands,
    fires: Res<RoomFires>,
    things: Query<
        (
            Entity,
            &GlobalTransform,
            &Transform,
            Option<&crate::objects::FlameShape>,
        ),
        (
            With<engine_world::Combustible>,
            Without<FallingTimber>,
            Without<RoomLining>,
            Without<Timber>,
            Without<engine_world::physics::RigidBody>,
        ),
    >,
) {
    if !fires.rooms.iter().any(|r| r.down() >= ROOFLESS_FROM) {
        return;
    }
    for (e, gt, t, shape) in &things {
        let p = gt.translation();
        let Some(i) = fires.room_at(p) else {
            continue;
        };
        let floor = fires.rooms[i].floor_y;
        let under = floor_under(&fires, p);
        // How far its foot is above its origin (a flame shape's base is its foot).
        let foot = shape.map_or(0.05, |s| (-s.offset[1]).max(0.0) as f64);
        let fall = if under < floor - 0.3 {
            floor - under
        } else if fires.rooms[i].down() >= ROOFLESS_FROM && p.y - foot - under > HANGING_M {
            p.y - foot - under
        } else {
            continue;
        };
        commands.entity(e).insert(FallingTimber {
            pivot: p,
            axis: Vec3::X,
            length: 1.0,
            angle: 0.0,
            speed: 0.0,
            stop: -(fall as f32),
            start: *t,
            rested: 0.0,
        });
    }
}

/// Mark rooms that have lost their roof as not indoor, and roof them again after a reset.
pub fn unroof(
    mut commands: Commands,
    fires: Res<RoomFires>,
    mut rooms: Query<(Entity, &mut Room, Has<Unroofed>)>,
) {
    for (e, mut room, unroofed) in &mut rooms {
        let Some(r) = fires.room(&room.name) else {
            continue;
        };
        if r.roofless && !unroofed && room.indoor {
            room.indoor = false;
            commands.entity(e).insert(Unroofed);
        } else if !r.roofless && unroofed {
            room.indoor = true;
            commands.entity(e).remove::<Unroofed>();
        }
    }
}

/// Which rooms are roofless: their ceiling has fallen, and so has every room's above them.
pub fn roofless(fires: &mut RoomFires) {
    let n = fires.rooms.len();
    let mut open = vec![false; n];
    // Top down: a room is open if its own boards are down and whatever is over it is open.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| fires.rooms[*b].floor_y.total_cmp(&fires.rooms[*a].floor_y));
    for &i in &order {
        let r = &fires.rooms[i];
        if r.down() < ROOFLESS_FROM {
            continue;
        }
        let top = r.point(0, Vec3::new(0.5, 1.0, 0.5)) + DVec3::Y * 0.4;
        let above = fires
            .rooms
            .iter()
            .enumerate()
            .find(|(j, q)| *j != i && q.holds(top))
            .map(|(j, _)| j);
        open[i] = above.is_none_or(|j| open[j]);
    }
    for (r, o) in fires.rooms.iter_mut().zip(open) {
        r.roofless = o;
    }
}

/// The heaps smoulder: their cracks glow and breathe with the wind, thin wisps rise off them, a
/// gust now and then fans a little flame; each room's heaps light the ruin a dull red.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn smoulder(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<crate::sim::FireClock>,
    fires: Res<RoomFires>,
    wind: Option<Res<WindField>>,
    images: Option<ResMut<Assets<Image>>>,
    mut flames: ResMut<RuinFlames>,
    mut lights: ResMut<RuinLights>,
    mut heaps: Query<(Entity, &mut RuinHeap, &mut MeshRenderer, &GlobalTransform)>,
    mut lamps: Query<(&mut PointLight, &Transform), Without<RuinHeap>>,
    mut smoke: MessageWriter<SmokeEmission>,
) {
    let t = time.elapsed_secs_f64();
    let mut images = images;
    let calm = wind
        .as_ref()
        .map_or(1.0, |w| w.prevailing.length().max(1.0));
    flames.0.clear();
    // Per room: the glow and where its heaps are.
    let mut rooms: HashMap<String, (f32, DVec3, f32)> = HashMap::new();
    for (e, mut heap, mut renderer, gt) in &mut heaps {
        let Some(r) = fires.room(&heap.room) else {
            continue;
        };
        let at = gt.translation();
        let seed = e.index_u32() as u64;
        let ember = r.smoulder();
        // While the room still burns, the heap is in its flames.
        let hot = r.fierce().max(ember);
        // Breathing: a slow swell, and the wind blowing on it (a gust over the mean brightens
        // it; char glows from about 500 °C up and the wind feeds it air).
        let w = wind.as_ref().map_or(Vec3::ZERO, |w| w.sample(at)).length();
        let gust = ((w / calm) - 1.0).clamp(-0.5, 1.0);
        let swell = along_noise((t * 0.25) as f32 + seed as f32 * 0.37, seed);
        let breath = (0.8 + 0.25 * swell + 0.3 * gust).clamp(0.5, 1.4);
        let glow = hot * breath;
        // Rewrite the material a few times a second, and only when it changed.
        if (glow - heap.glow).abs() > 0.03 && t - heap.written_at > 0.2 {
            heap.glow = glow;
            heap.written_at = t;
            // Ash over cracked char, not boards: the boards' joints glow along every edge of a
            // small piece, and a heap of them read as lit box outlines. A heap is mostly grey
            // and black and glows in a few hot pockets.
            let set = images.as_deref_mut().and_then(crate::props::ash_embers);
            let mut m = match set {
                Some(set) => {
                    let mut m = crate::props::textured(&set);
                    m.mapping = engine_render::TextureMapping::TriplanarWorld;
                    m.texture_scale = 1.4;
                    m
                }
                None => StandardMaterial::hex(0x141210).with_roughness(0.95),
            };
            if glow > 0.01 {
                m.emissive = [1.0, 0.28, 0.06];
                m.emissive_strength = 70.0 * glow;
            }
            renderer.material = MaterialRef::Inline(m);
        }
        if ember <= 0.0 || heap.points.is_empty() {
            continue;
        }
        let entry = rooms
            .entry(heap.room.clone())
            .or_insert((0.0, DVec3::ZERO, 0.0));
        let pieces = heap.points.len() as f32;
        entry.0 = entry.0.max(ember * breath);
        entry.1 += at * pieces as f64;
        entry.2 += pieces;
        // Wisps: cool grey smoke off a few points at a time.
        if clock.stepped > 0.0 {
            let k = heap.wisp % heap.points.len();
            heap.wisp = heap.wisp.wrapping_add(7);
            let p = heap.points[k];
            smoke.write(SmokeEmission {
                position: p + DVec3::Y * 0.05,
                velocity: Vec3::Y * 0.25,
                radius: 0.25,
                mass_kg: 0.000015 * pieces.sqrt() * ember * clock.stepped,
                temperature_c: r.ambient_c + 40.0 + 160.0 * ember,
                darkness: 0.3,
            });
        }
        // A gust fans small flames on the hottest heaps (or now and then, by themselves).
        let fan = ember * (gust * 1.6 + (swell - 0.7) * 2.0).clamp(0.0, 1.0);
        if fan > 0.15 {
            let n = (1.0 + fan * 3.0) as usize;
            for j in 0..n.min(heap.points.len()) {
                let i = (j * 5 + (t * 0.2) as usize) % heap.points.len();
                flames.0.push((
                    heap.points[i],
                    0.15 + 0.45 * fan,
                    fan,
                    (seed as u32) ^ (i as u32 * 31),
                ));
            }
        }
    }
    // The ruin's light: one per room, dull red, breathing with its heaps.
    lights.0.retain(|room, e| {
        if rooms.contains_key(room) {
            true
        } else {
            commands.entity(*e).despawn();
            false
        }
    });
    for (room, (glow, sum, pieces)) in rooms {
        // High over its heaps, so the boards in them throw short shadows.
        let at = sum / pieces.max(1.0) as f64 + DVec3::Y * 1.6;
        let lm = 70.0 * pieces.sqrt() * glow;
        match lights.0.get(&room).copied() {
            Some(e) => {
                if let Ok((mut l, tr)) = lamps.get_mut(e) {
                    l.intensity_lm = lm;
                    // Heaps moved (fell further): light them from their new place next step.
                    if (tr.translation - at).length() > 1.0 {
                        commands.entity(e).despawn();
                        lights.0.remove(&room);
                    }
                }
            }
            None => {
                let e = commands
                    .spawn((
                        Name::new("ruin glow"),
                        Transform::from_translation(at),
                        PointLight {
                            color: [1.0, 0.36, 0.12],
                            intensity_lm: lm,
                            range: 7.0,
                            radius: 1.0,
                        },
                    ))
                    .id();
                lights.0.insert(room, e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(m: &Mesh, n: Vec3) -> f32 {
        m.indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] =
                    [0, 1, 2].map(|k| Vec3::from_array(m.vertices[t[k] as usize].position));
                let cr = (b - a).cross(c - a);
                if cr.normalize_or_zero().dot(n) > 0.9 {
                    0.5 * cr.length()
                } else {
                    0.0
                }
            })
            .sum()
    }

    #[test]
    fn a_wall_breaks_down_to_ragged_stubs_and_what_burnt_off_falls() {
        let size = Vec3::new(4.0, 2.8, 0.2);
        let (whole, fell0) = broken_boards(size, 0.0, false, 7).unwrap();
        assert!(fell0.is_empty());
        let face = area(&whole, Vec3::Z);
        assert!((face - 4.0 * 2.8).abs() < 0.3, "whole: {face}");
        let (half, fell_half) = broken_boards(size, 0.5, false, 7).unwrap();
        let (gone, fell) = broken_boards(size, 1.0, false, 7).unwrap();
        let (a_half, a_gone) = (area(&half, Vec3::Z), area(&gone, Vec3::Z));
        eprintln!(
            "wall face: whole {face:.1}, half {a_half:.1}, down {a_gone:.1} m²; {} and {} pieces fell",
            fell_half.len(),
            fell.len()
        );
        assert!(a_half < 0.8 * face && a_half > 0.3 * face);
        // Stubs, mostly: about a fifth of the wall stands.
        assert!(a_gone < 0.35 * face && a_gone > 0.05 * face);
        assert!(fell.len() > fell_half.len());
        // The pieces come from where the boards were.
        assert!(
            fell.iter()
                .all(|p| p.center.x.abs() <= 2.0 && p.center.y.abs() <= 1.4)
        );
        // Same seed, same wall.
        assert_eq!(broken_boards(size, 1.0, false, 7).unwrap().1, fell);
        // With its floor gone from under it, nothing of it stands: it all lies in the heap.
        let (none, all) = broken_boards(size, UNSUPPORTED, false, 7).unwrap();
        assert!(none.vertices.is_empty(), "{} vertices", none.vertices.len());
        assert!(all.len() > fell.len());
    }

    #[test]
    fn a_ceiling_falls_in_but_a_floor_stays() {
        let size = Vec3::new(6.0, 0.2, 4.0);
        assert!(broken_boards(size, 1.0, false, 3).is_none(), "a floor");
        let (m, fell) = broken_boards(size, 1.0, true, 3).unwrap();
        let left = area(&m, Vec3::Y);
        assert!(left < 0.15 * 24.0, "most of the ceiling fell: {left} m²");
        assert!(fell.len() > 40);
    }

    #[test]
    fn a_room_is_roofless_only_once_the_rooms_over_it_are_too() {
        let mk = |name: &str, y: f64| RoomFire {
            name: name.into(),
            floor_y: y,
            ceiling_y: y + 2.8,
            area: 24.0,
            perimeter: 20.0,
            min: DVec3::new(0.0, y, 0.0),
            max: DVec3::new(6.0, y + 2.8, 4.0),
            lining0_kg: 100.0,
            lining_left_kg: 2.0,
            boxes: vec![engine_world::RoomBox {
                center: Vec3::new(3.0, y as f32 + 1.4, 2.0),
                half_extents: Vec3::new(3.0, 1.4, 2.0),
            }],
            ..RoomFire::default()
        };
        let mut fires = RoomFires::default();
        fires.rooms = vec![mk("down", 0.0), mk("up", 3.0)];
        fires.rooms[1].lining_left_kg = 60.0;
        roofless(&mut fires);
        assert!(!fires.rooms[0].roofless, "the floor above still stands");
        assert!(!fires.rooms[1].roofless);
        fires.rooms[1].lining_left_kg = 3.0;
        roofless(&mut fires);
        assert!(fires.rooms[0].roofless && fires.rooms[1].roofless);
        // What falls from the top room lands on the ground floor.
        assert_eq!(floor_under(&fires, DVec3::new(3.0, 5.5, 2.0)), 0.0);
    }
}
