//! The renderer's side of seamless interiors: the rooms and portals of
//! [`engine_world::interior`] become indoor volumes, the same boxes a [`SkyLightVolume`] makes.
//!
//! Each box of an indoor [`Room`](engine_world::Room) is a volume with no sky light inside,
//! and each [`Portal`](engine_world::Portal) on it an opening of the face it sits in: a door
//! lets light through by how far it stands open (a gap narrowing toward the frame), a window
//! by its glass, an arch fully. A portal onto another room is an inner opening: lamps shine and
//! probe GI's rays pass through it, but the sky doesn't come in by it. Where two boxes of one
//! room meet (an L-shaped hall), each gets an inner opening over the part they share, and lamps
//! anywhere in the room light all of it (`lamp_reach` in lib_frame.wgsl).
//!
//! So a lamp in the inn lights the street only through its door and windows, the taproom gets
//! no sky light through its walls, and probe GI inside sees the room, not the valley.

use engine_core::math::Frustum;
use engine_core::prelude::*;
use engine_world::interior::{Indoors, PortalKind, RoomBox, RoomEntry};

use crate::components::{BoxFace, SkyLightVolume, SkyOpening};

/// How far sky light from a room's door or window reaches inside, meters.
pub const ROOM_FADE_M: f32 = 4.0;

/// How far a portal's center may sit from a room box's face and still be on it, meters:
/// inside by up to `IN` (a box drawn to the middle of the wall), out by up to `OUT` (a box
/// fitted to the inside of a thick stone wall, the door in its middle).
const PORTAL_ON_FACE_IN_M: f32 = 0.75;
const PORTAL_ON_FACE_OUT_M: f32 = 1.0;

/// Boxes of one room this close count as touching, meters.
const TOUCH_M: f32 = 0.05;

/// One indoor box as the frame shades it.
pub struct IndoorBox {
    pub volume: SkyLightVolume,
    pub center: DVec3,
    pub rotation: Quat,
    /// The room the box belongs to (its index in `Indoors::rooms` plus one), 0 for a
    /// [`SkyLightVolume`] of its own.
    pub group: u32,
}

/// Where a room's box stands: its center (world), rotation and half extents (meters, scaled
/// by the room's transform).
fn box_frame(room: &RoomEntry, b: &RoomBox) -> (DVec3, Quat, Vec3) {
    let to_world = room.to_local.inverse();
    let m = to_world.matrix3;
    let scale =
        DVec3::new(m.x_axis.length(), m.y_axis.length(), m.z_axis.length()).max(DVec3::splat(1e-9));
    let rotation = Quat::from_mat3(
        &DMat3::from_cols(m.x_axis / scale.x, m.y_axis / scale.y, m.z_axis / scale.z).as_mat3(),
    )
    .normalize();
    let center = to_world.transform_point3(b.center.as_dvec3());
    (center, rotation, b.half_extents.abs() * scale.as_vec3())
}

/// The face axes of the faces across `axis`, as `SkyOpening` gives its corners: (z, y) on the
/// x faces, (x, z) on the y faces, (x, y) on the z faces.
fn face_axes(axis: usize) -> (usize, usize) {
    match axis {
        0 => (2, 1),
        1 => (0, 2),
        _ => (0, 1),
    }
}

/// Every indoor room box, with how far the camera at `origin` is from it (0 inside): the
/// distance first, then which room and box.
pub fn room_boxes(indoors: &Indoors, origin: DVec3) -> Vec<(f32, usize, usize)> {
    let mut out = Vec::new();
    for (ri, room) in indoors.rooms.iter().enumerate() {
        if !room.indoor {
            continue;
        }
        for (bi, b) in room.boxes.iter().enumerate() {
            let (center, _, half) = box_frame(room, b);
            let d = (center - origin).length() as f32 - half.length();
            out.push((d.max(0.0), ri, bi));
        }
    }
    out
}

/// Where box `bi` of room `ri` stands: its center (world), rotation and half extents (meters).
pub fn box_placement(indoors: &Indoors, ri: usize, bi: usize) -> (DVec3, Quat, Vec3) {
    let room = &indoors.rooms[ri];
    box_frame(room, &room.boxes[bi])
}

/// Box `bi` of room `ri` of `indoors` as an indoor volume with its openings: its portals, and
/// where it meets the room's other boxes.
pub fn room_box(indoors: &Indoors, ri: usize, bi: usize) -> IndoorBox {
    let room = &indoors.rooms[ri];
    let (center, rotation, half) = box_frame(room, &room.boxes[bi]);
    let inv = rotation.inverse();
    let mut openings = Vec::new();

    // Where the room's other boxes meet or overlap this one.
    for (bj, other) in room.boxes.iter().enumerate() {
        if bj == bi {
            continue;
        }
        let (oc, _, oh) = box_frame(room, other);
        let lc = inv * (oc - center).as_vec3();
        for axis in 0..3 {
            for positive in [true, false] {
                let plane = if positive { half[axis] } else { -half[axis] };
                if plane < lc[axis] - oh[axis] - TOUCH_M || plane > lc[axis] + oh[axis] + TOUCH_M {
                    continue;
                }
                let (u, v) = face_axes(axis);
                let lo = [(-half[u]).max(lc[u] - oh[u]), (-half[v]).max(lc[v] - oh[v])];
                let hi = [half[u].min(lc[u] + oh[u]), half[v].min(lc[v] + oh[v])];
                if hi[0] - lo[0] < TOUCH_M || hi[1] - lo[1] < TOUCH_M {
                    continue;
                }
                openings.push(SkyOpening {
                    face: BoxFace::across(axis, positive),
                    min: lo,
                    max: hi,
                    open: 1.0,
                    light: 1.0,
                    inner: true,
                });
            }
        }
    }

    // Its doors, windows and arches.
    for p in indoors.portals_of(&room.name) {
        let other = if p.portal.front == room.name {
            &p.portal.back
        } else {
            &p.portal.front
        };
        if *other == room.name {
            continue;
        }
        let normal = inv * p.normal;
        let a = normal.abs();
        let axis = if a.x >= a.y && a.x >= a.z {
            0
        } else if a.y >= a.z {
            1
        } else {
            2
        };
        // A portal standing across the face, not in it, is on no face.
        if a[axis] < 0.7 {
            continue;
        }
        let lc = inv * (p.center - center).as_vec3();
        let off = lc[axis].abs() - half[axis];
        if !(-PORTAL_ON_FACE_IN_M..=PORTAL_ON_FACE_OUT_M).contains(&off) {
            continue;
        }
        let (u, v) = face_axes(axis);
        let (lx, ly) = (inv * p.axis_x, inv * p.axis_y);
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for corner in [lc - lx - ly, lc - lx + ly, lc + lx - ly, lc + lx + ly] {
            for (k, c) in [corner[u], corner[v]].into_iter().enumerate() {
                lo[k] = lo[k].min(c);
                hi[k] = hi[k].max(c);
            }
        }
        // On another box's stretch of the wall.
        if hi[0] < -half[u] || lo[0] > half[u] || hi[1] < -half[v] || lo[1] > half[v] {
            continue;
        }
        let portal = &p.portal;
        let (open, light) = match portal.kind {
            // A plain door lets light through the gap it opens; a glazed one through all of it,
            // by its glass where it is shut.
            PortalKind::Door if portal.glass <= 0.0 => (portal.open.clamp(0.0, 1.0), 1.0),
            PortalKind::Door | PortalKind::Window => (1.0, portal.light()),
            PortalKind::Opening => (1.0, 1.0),
        };
        let inner = !other.is_empty() && indoors.room(other).is_some_and(|r| r.indoor);
        openings.push(SkyOpening {
            face: BoxFace::across(axis, lc[axis] >= 0.0),
            min: lo,
            max: hi,
            open,
            light,
            inner,
        });
    }

    IndoorBox {
        volume: SkyLightVolume {
            half_extents: half.to_array(),
            sky_light: 0.0,
            fade: ROOM_FADE_M,
            open_faces: Vec::new(),
            opening: None,
            openings,
        },
        center,
        rotation,
        group: ri as u32 + 1,
    }
}

/// How far into a room, meters, its exposure takes over fully from the outside's.
pub const ROOM_EXPOSURE_BLEND_M: f32 = 1.5;

/// The room camera point `p` is in (`Indoors::room_at`): its `exposure_ev`, and how far in the
/// camera is, 0 at its walls (a doorway) .. 1 past [`ROOM_EXPOSURE_BLEND_M`], so the eye
/// adapts as you step in rather than at the threshold. `None` outside.
pub fn camera_room(indoors: &Indoors, p: DVec3) -> Option<(f32, f32)> {
    let room = indoors.room_at(p)?;
    // How far the point is inside the deepest of the room's boxes, across the floor (a low
    // ceiling doesn't make the doorway).
    let depth = room
        .boxes
        .iter()
        .map(|b| {
            let (c, rotation, half) = box_frame(room, b);
            let d = half - (rotation.inverse() * (p - c).as_vec3()).abs();
            d.x.min(d.z)
        })
        .fold(0.0f32, f32::max);
    let inside = (depth / ROOM_EXPOSURE_BLEND_M).clamp(0.0, 1.0);
    Some((room.exposure_ev, inside * inside * (3.0 - 2.0 * inside)))
}

/// How far behind a portal's plane the camera may stand and still see through it, meters (in
/// the doorway, the wall's thickness).
const PORTAL_SIDE_M: f32 = 0.3;

/// Most hidden room boxes the main view culls against, nearest first.
pub const MAX_HIDDEN_BOXES: usize = 64;

/// A room box the camera can't see into, camera-relative: what lies wholly inside it isn't
/// drawn (it still casts shadows).
#[derive(Debug, Clone, Copy)]
pub struct HiddenBox {
    /// Rows of camera-relative → box-local.
    rows: [Vec4; 3],
    half: Vec3,
}

impl HiddenBox {
    /// Whether the sphere lies wholly inside the box.
    pub fn encloses(&self, center: Vec3, radius: f32) -> bool {
        let p = center.extend(1.0);
        (0..3).all(|i| self.rows[i].dot(p).abs() + radius <= self.half[i])
    }
}

/// What the main view sees of the rooms (Doom 3's flow through portals): from the room the
/// camera is in (or the outside), through every portal that lets sight through (open, glazed,
/// an arch) and shows on screen inside the part of the screen it was reached through, into
/// the room behind, and on. Rooms it doesn't reach can't be seen.
#[derive(Debug, Clone, Default)]
pub struct RoomSight {
    /// Each room of `Indoors::rooms`: seen.
    pub seen: Vec<bool>,
    /// The outside is seen.
    pub outside: bool,
    /// The boxes of indoor rooms not seen that touch the view (nearest first, at most
    /// [`MAX_HIDDEN_BOXES`]).
    pub hidden: Vec<HiddenBox>,
}

impl RoomSight {
    /// Whether a lamp at world `p` can light anything in view: one in a room seen, or beside
    /// one through a portal that lets light through (a lamp in a shut house lights nothing
    /// outside; one in a house whose door opens onto the seen street spills out of it).
    pub fn lamp_matters(&self, indoors: &Indoors, p: DVec3) -> bool {
        let Some(room) = indoors.room_at(p) else {
            return true;
        };
        let index = |name: &str| indoors.rooms.iter().position(|r| r.name == name);
        if index(&room.name).is_none_or(|i| self.seen.get(i).copied().unwrap_or(true)) {
            return true;
        }
        indoors.portals_of(&room.name).any(|p| {
            let other = if p.portal.front == room.name {
                &p.portal.back
            } else {
                &p.portal.front
            };
            p.portal.light() > 0.0
                && match index(other) {
                    Some(i) => self.seen.get(i).copied().unwrap_or(true),
                    None => self.outside,
                }
        })
    }
}

/// The screen rectangle (NDC min x, min y, max x, max y) a portal covers, cut to `within`;
/// `None` where it doesn't show there. A portal the camera stands in covers all of `within`.
fn portal_rect(
    p: &engine_world::interior::PortalEntry,
    origin: DVec3,
    view_proj: &Mat4,
    within: [f32; 4],
) -> Option<[f32; 4]> {
    let c = (p.center - origin).as_vec3();
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    let mut behind = 0;
    for (sx, sy) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        let clip = *view_proj * (c + p.axis_x * sx + p.axis_y * sy).extend(1.0);
        if clip.w <= 1e-3 {
            behind += 1;
            continue;
        }
        let ndc = clip.truncate().truncate() / clip.w;
        lo = lo.min(ndc);
        hi = hi.max(ndc);
    }
    if behind == 4 {
        return None;
    }
    let rect = if behind > 0 {
        within
    } else {
        [
            lo.x.max(within[0]),
            lo.y.max(within[1]),
            hi.x.min(within[2]),
            hi.y.min(within[3]),
        ]
    };
    (rect[0] < rect[2] && rect[1] < rect[3]).then_some(rect)
}

/// What the camera at `origin` sees of the rooms (`RoomSight`), `view_proj` its unjittered
/// camera-relative view-projection.
pub fn room_sight(
    indoors: &Indoors,
    origin: DVec3,
    view_proj: &Mat4,
    frustum: &Frustum,
) -> RoomSight {
    let n = indoors.rooms.len();
    if n == 0 {
        return RoomSight {
            outside: true,
            ..Default::default()
        };
    }
    // Node n is the outside (and any room not found).
    let index = |name: &str| {
        indoors
            .rooms
            .iter()
            .position(|r| r.name == name)
            .unwrap_or(n)
    };
    let start = indoors.room_at(origin).map_or(n, |r| index(&r.name));
    let mut rects: Vec<Option<[f32; 4]>> = vec![None; n + 1];
    rects[start] = Some([-1.0, -1.0, 1.0, 1.0]);
    let mut queue = vec![start];
    let mut steps = 0;
    while let Some(at) = queue.pop() {
        steps += 1;
        if steps > 512 {
            break;
        }
        let Some(within) = rects[at] else { continue };
        let name = if at == n {
            ""
        } else {
            indoors.rooms[at].name.as_str()
        };
        let portals = indoors.portals.iter().filter(|p| {
            if at == n {
                index(&p.portal.front) == n || index(&p.portal.back) == n
            } else {
                p.portal.front == name || p.portal.back == name
            }
        });
        for p in portals {
            let sight = p.portal.kind == PortalKind::Opening || p.portal.light() > 0.0;
            if !sight {
                continue;
            }
            let (front, back) = (index(&p.portal.front), index(&p.portal.back));
            let other = if front == at { back } else { front };
            if other == at {
                continue;
            }
            // Seen only from its own side (the room it is reached from): the back of a house's
            // door doesn't show from behind the house.
            let side = (origin - p.center).dot(p.normal.as_dvec3()) as f32;
            let on_front = front == at;
            if (on_front && side < -PORTAL_SIDE_M) || (!on_front && side > PORTAL_SIDE_M) {
                continue;
            }
            let Some(rect) = portal_rect(p, origin, view_proj, within) else {
                continue;
            };
            let grown = match rects[other] {
                None => rect,
                Some(r) => [
                    r[0].min(rect[0]),
                    r[1].min(rect[1]),
                    r[2].max(rect[2]),
                    r[3].max(rect[3]),
                ],
            };
            if rects[other] != Some(grown) {
                rects[other] = Some(grown);
                queue.push(other);
            }
        }
    }
    let seen: Vec<bool> = rects[..n].iter().map(Option::is_some).collect();
    let mut hidden: Vec<(f32, HiddenBox)> = Vec::new();
    for (ri, room) in indoors.rooms.iter().enumerate() {
        if seen[ri] || !room.indoor {
            continue;
        }
        for b in &room.boxes {
            let (center, rotation, half) = box_frame(room, b);
            let rel = (center - origin).as_vec3();
            if !frustum.intersects_sphere(rel, half.length()) {
                continue;
            }
            let inv = Mat3::from_quat(rotation.inverse());
            let row = |i: usize| {
                let r = inv.row(i);
                r.extend(-r.dot(rel))
            };
            hidden.push((
                rel.length(),
                HiddenBox {
                    rows: [row(0), row(1), row(2)],
                    half,
                },
            ));
        }
    }
    hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
    hidden.truncate(MAX_HIDDEN_BOXES);
    RoomSight {
        seen,
        outside: rects[n].is_some(),
        hidden: hidden.into_iter().map(|(_, h)| h).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::FocusPoints;
    use engine_world::interior::{Portal, Room, gather_indoors_system};

    fn indoors(world: &mut World) -> Indoors {
        world.init_resource::<Indoors>();
        world.init_resource::<FocusPoints>();
        let mut s = IntoSystem::into_system(gather_indoors_system);
        s.initialize(world);
        s.run((), world).unwrap();
        world.resource::<Indoors>().clone()
    }

    fn spawn(world: &mut World, t: Transform, c: impl Bundle) {
        world.spawn((GlobalTransform::from(t), t, c));
    }

    /// A 4 x 2.5 x 4 m room turned a quarter round y, its door in the wall that faces +x in
    /// the world, and an L's second box.
    #[test]
    fn portals_land_on_the_faces_they_sit_in() {
        let mut world = World::new();
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mut room = Room::new("house", Vec3::new(2.0, 1.25, 2.0));
        room.boxes.push(RoomBox {
            center: Vec3::new(3.0, 0.0, 0.0),
            half_extents: Vec3::new(1.0, 1.25, 1.0),
        });
        spawn(
            &mut world,
            Transform::from_translation(DVec3::new(10.0, 1.25, 0.0)).with_rotation(turn),
            room,
        );
        // The door, 0.1 m out from the box in the wall 0.2 m thick, facing out: the room's
        // local +z is the world's +x.
        spawn(
            &mut world,
            Transform::from_translation(DVec3::new(12.1, 1.0, 0.0)).with_rotation(turn),
            Portal {
                kind: PortalKind::Door,
                half_size: Vec2::new(0.5, 1.0),
                open: 0.5,
                back: "house".into(),
                ..Default::default()
            },
        );
        // A window onto the hall next door, in the wall facing -x in the world (local -z).
        spawn(
            &mut world,
            Transform::from_translation(DVec3::new(7.9, 1.5, 0.5)).with_rotation(turn),
            Portal {
                kind: PortalKind::Window,
                half_size: Vec2::new(0.4, 0.3),
                glass: 0.8,
                front: "house".into(),
                back: "hall".into(),
                ..Default::default()
            },
        );
        spawn(
            &mut world,
            Transform::from_translation(DVec3::new(5.0, 1.25, 0.0)),
            Room::new("hall", Vec3::new(1.9, 1.25, 2.0)),
        );
        let indoors = indoors(&mut world);
        let ri = indoors
            .rooms
            .iter()
            .position(|r| r.name == "house")
            .unwrap();
        let b = room_box(&indoors, ri, 0);
        assert!((b.center - DVec3::new(10.0, 1.25, 0.0)).length() < 1e-6);
        assert_eq!(b.group, ri as u32 + 1);
        let door = b
            .volume
            .openings
            .iter()
            .find(|o| !o.inner)
            .expect("the door");
        assert_eq!(door.face, BoxFace::PosZ);
        assert!((door.open - 0.5).abs() < 1e-6 && door.light == 1.0);
        // Local x is world -z: the door's x runs -0.5..0.5 either way; y from 1.0 - 1.25.
        assert!((door.min[0] + 0.5).abs() < 1e-4 && (door.max[0] - 0.5).abs() < 1e-4);
        assert!((door.min[1] + 1.25).abs() < 1e-4 && (door.max[1] - 0.75).abs() < 1e-4);
        let window = b
            .volume
            .openings
            .iter()
            .find(|o| o.inner && o.face == BoxFace::NegZ)
            .expect("the window onto the hall");
        assert!((window.light - 0.8).abs() < 1e-6 && window.open == 1.0);
        // The L's second box, centered 3 m along local x: they meet on the +x face over
        // z -1..1.
        let meet = b
            .volume
            .openings
            .iter()
            .find(|o| o.inner && o.face == BoxFace::PosX)
            .expect("where the boxes meet");
        assert!((meet.min[0] + 1.0).abs() < 1e-4 && (meet.max[0] - 1.0).abs() < 1e-4);
        let second = room_box(&indoors, ri, 1);
        assert!(
            second
                .volume
                .openings
                .iter()
                .any(|o| o.inner && o.face == BoxFace::NegX)
        );
        // Outdoor rooms make no boxes.
        assert_eq!(room_boxes(&indoors, DVec3::ZERO).len(), 3);
        // Its exposure, eased in from the walls: none in the doorway, all of it in the middle.
        assert_eq!(camera_room(&indoors, DVec3::new(12.5, 1.25, 0.0)), None);
        let (ev, door) = camera_room(&indoors, DVec3::new(11.99, 1.25, 0.0)).unwrap();
        assert!(ev == -1.0 && door < 0.01, "{door}");
        assert_eq!(
            camera_room(&indoors, DVec3::new(10.0, 1.25, 0.0)),
            Some((-1.0, 1.0))
        );
    }

    /// A house with a door in its +z wall (and a pantry behind a door in its -x wall), seen
    /// from the street in front, from behind, and from inside.
    #[test]
    fn the_camera_sees_into_rooms_only_through_their_open_portals() {
        let sight = |open: f32, eye: DVec3, at: DVec3| {
            let mut world = World::new();
            spawn(
                &mut world,
                Transform::from_xyz(0.0, 1.25, 0.0),
                Room::new("house", Vec3::new(2.0, 1.25, 2.0)),
            );
            spawn(
                &mut world,
                Transform::from_xyz(-3.0, 1.25, 0.0),
                Room::new("pantry", Vec3::new(0.9, 1.25, 1.0)),
            );
            spawn(
                &mut world,
                Transform::from_xyz(0.0, 1.0, 2.1),
                Portal {
                    half_size: Vec2::new(0.5, 1.0),
                    open,
                    back: "house".into(),
                    ..Default::default()
                },
            );
            spawn(
                &mut world,
                Transform::from_xyz(-2.05, 1.0, 0.0)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                Portal {
                    half_size: Vec2::new(0.4, 1.0),
                    open: 1.0,
                    front: "house".into(),
                    back: "pantry".into(),
                    ..Default::default()
                },
            );
            let indoors = indoors(&mut world);
            let turn = Transform::default().looking_at(at - eye, Vec3::Y).rotation;
            let view = Mat4::from_quat(turn.inverse());
            let vp = crate::frame::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.05) * view;
            let s = room_sight(&indoors, eye, &vp, &Frustum::from_view_proj(&vp));
            let seen =
                |name: &str| s.seen[indoors.rooms.iter().position(|r| r.name == name).unwrap()];
            let lamp = s.lamp_matters(&indoors, DVec3::new(0.0, 1.5, 0.0));
            (
                seen("house"),
                seen("pantry"),
                s.outside,
                s.hidden.len(),
                lamp,
            )
        };
        let street = (DVec3::new(5.5, 1.7, 8.0), DVec3::new(0.0, 1.0, 1.0));
        // The door open: the house is seen through it, and the pantry through both doors.
        assert_eq!(sight(1.0, street.0, street.1), (true, true, true, 0, true));
        // Shut: neither, and their boxes are culled; the lamp lights nothing in view.
        assert_eq!(
            sight(0.0, street.0, street.1),
            (false, false, true, 2, false)
        );
        // From behind the house the door doesn't show, but its lamp spills out of it onto the
        // street.
        let behind = (DVec3::new(0.0, 1.7, -8.0), DVec3::new(0.0, 1.0, 0.0));
        let (house, _, outside, hidden, lamp) = sight(1.0, behind.0, behind.1);
        assert!(!house && outside && hidden == 2 && lamp);
        // From inside, looking at the shut door: the house only, the pantry culled.
        let inside = (DVec3::new(0.5, 1.6, -1.0), DVec3::new(0.0, 1.0, 2.0));
        assert_eq!(
            sight(0.0, inside.0, inside.1),
            (true, false, false, 1, true)
        );
    }
}
