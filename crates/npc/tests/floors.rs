//! Navigation over several floors (RPG wave 1, E4): a house of two floors with a staircase,
//! a bridge over a road, and a loft only a ladder reaches. The grid keeps every surface of a
//! column (the ground floor, the floor above, the deck over the road), so paths climb stairs
//! to the room upstairs, come down them again, pass under the bridge or over it, and take a
//! ladder where walking can't go.

use engine_core::prelude::*;
use engine_npc::nav::{NavGrid, NavLink, NavLinkKind, NavLinks, PathStatus};
use engine_npc::world_model::{Obstacle, ObstacleShape, TacticalWorld};
use engine_world::{Ground, Water};

fn solid(i: u32, min: DVec3, max: DVec3) -> Obstacle {
    Obstacle::new(
        Entity::from_raw_u32(i).unwrap(),
        (min + max) * 0.5,
        Quat::IDENTITY,
        ObstacleShape::Box {
            half: ((max - min) * 0.5).as_vec3(),
        },
    )
}

/// A house 10 m by 8 m (x -5..5, z -4..4) of two floors: walls 0.3 m thick and 5.6 m high, a
/// door 1.4 m wide in the front wall (+Z) at x 0, the upper floor's top at 3.0 m with a
/// stairwell over the stairs, which climb along the back wall from x -3.5 to 0.7 (15 steps
/// of 0.2 m), and a roof slab.
fn house() -> Vec<Obstacle> {
    let mut o = Vec::new();
    let mut id = 1;
    let mut add = |min: [f64; 3], max: [f64; 3]| {
        o.push(solid(id, DVec3::from(min), DVec3::from(max)));
        id += 1;
    };
    let (t, top) = (0.3, 5.6);
    // Back and side walls.
    add([-5.0, 0.0, -4.0], [5.0, top, -4.0 + t]);
    add([-5.0, 0.0, -4.0], [-5.0 + t, top, 4.0]);
    add([5.0 - t, 0.0, -4.0], [5.0, top, 4.0]);
    // Front wall either side of the door, and the wall over it.
    add([-5.0, 0.0, 4.0 - t], [-0.7, top, 4.0]);
    add([0.7, 0.0, 4.0 - t], [5.0, top, 4.0]);
    add([-0.7, 2.2, 4.0 - t], [0.7, top, 4.0]);
    // Upper floor (2.8..3.0) round the stairwell (x -4.7..0.7, z -3.7..-2.4).
    add([-4.7, 2.8, -2.4], [4.7, 3.0, 3.7]);
    add([0.7, 2.8, -3.7], [4.7, 3.0, -2.4]);
    // Stairs: solid blocks, each 0.28 m long, rising 0.2 m toward +X.
    for k in 1..=15 {
        let x0 = -3.5 + (k - 1) as f64 * 0.28;
        add([x0, 0.0, -3.7], [x0 + 0.28, 0.2 * k as f64, -2.4]);
    }
    // Roof slab.
    add([-5.0, top, -4.0], [5.0, top + 0.2, 4.0]);
    o
}

fn search(
    obstacles: Vec<Obstacle>,
    links: Option<&NavLinks>,
    from: DVec3,
    to: DVec3,
) -> (PathStatus, Vec<DVec3>) {
    let ground = Ground::default();
    let water = Water::default();
    let world = TacticalWorld::from_obstacles(obstacles, &ground);
    let mut grid = NavGrid::default();
    let mut ctx = grid.ctx(&world, &ground, &water).linked(links);
    let mut path = Vec::new();
    let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
    (status, path)
}

fn len(from: DVec3, path: &[DVec3]) -> f64 {
    let mut p = from;
    path.iter().fold(0.0, |acc, &q| {
        let d = p.distance(q);
        p = q;
        acc + d
    })
}

#[test]
fn a_house_keeps_both_its_floors_and_its_roof() {
    let ground = Ground::default();
    let water = Water::default();
    let world = TacticalWorld::from_obstacles(house(), &ground);
    let mut grid = NavGrid::default();
    let mut ctx = grid.ctx(&world, &ground, &water);
    let col = ctx.surfaces(DVec3::new(2.0, 0.0, 1.0));
    let floors: Vec<(f64, bool)> = col.iter().collect();
    eprintln!("surfaces at (2, 1): {floors:?}");
    assert_eq!(col.n, 3, "ground floor, upper floor, roof: {floors:?}");
    assert!(floors[0].0.abs() < 0.01 && floors[0].1);
    assert!((floors[1].0 - 3.0).abs() < 0.01 && floors[1].1);
    assert!((floors[2].0 - 5.8).abs() < 0.01);
    // Someone standing on either floor is on that floor.
    assert!(ctx.sample(DVec3::new(2.0, 0.0, 1.0)).0.abs() < 0.01);
    assert!((ctx.sample(DVec3::new(2.0, 3.0, 1.0)).0 - 3.0).abs() < 0.01);
    assert!(ctx.walkable(DVec3::new(2.0, 3.0, 1.0)));
    assert!(ctx.walkable(DVec3::new(2.0, 0.0, 1.0)));
}

#[test]
fn from_the_street_a_path_goes_in_at_the_door_and_up_the_stairs() {
    let from = DVec3::new(0.0, 0.0, 9.0);
    let to = DVec3::new(3.0, 3.0, 1.0);
    let (status, path) = search(house(), None, from, to);
    eprintln!("up: {status:?} {path:?}");
    assert_eq!(status, PathStatus::Complete, "{path:?}");
    let end = *path.last().unwrap();
    assert!((end.y - 3.0).abs() < 0.05, "ends upstairs: {end:?}");
    // In through the doorway.
    let mut prev = from;
    let mut door = false;
    for &p in &path {
        if (prev.z > 3.7) != (p.z > 3.7) {
            let t = (3.85 - prev.z) / (p.z - prev.z);
            let x = prev.x + (p.x - prev.x) * t;
            assert!(
                x.abs() < 0.7,
                "crosses the front wall at the door, x {x:.2}"
            );
            door = true;
        }
        prev = p;
    }
    assert!(door, "goes through the front wall's door");
    // Up the stairs (a waypoint on them, part way up).
    assert!(
        path.iter()
            .any(|p| p.z < -2.3 && p.x < 0.6 && p.y > 0.3 && p.y < 2.8),
        "climbs the stairs: {path:?}"
    );
}

#[test]
fn from_upstairs_to_the_room_below_a_path_takes_the_stairs_down() {
    let from = DVec3::new(3.0, 3.0, 1.0);
    let to = DVec3::new(3.0, 0.0, 1.0);
    let (status, path) = search(house(), None, from, to);
    let l = len(from, &path);
    eprintln!("down: {status:?} {l:.1} m {path:?}");
    assert_eq!(status, PathStatus::Complete, "{path:?}");
    assert!(path.last().unwrap().y.abs() < 0.05);
    // The stairs are some 7 m away: round there and back.
    assert!(l > 14.0, "walks round by the stairs, {l:.1} m");
    assert!(path.iter().any(|p| p.z < -2.3 && p.y > 0.3 && p.y < 2.8));
}

/// A deck 3 m over a road along X (x -1.5..1.5, z -4..4, top at 3.0), on two piers either
/// side of the road, with ramps up to it at either end along Z.
fn bridge() -> Vec<Obstacle> {
    let angle = (3.0f64 / 9.0).atan();
    let ramp_len = (9.0f64 * 9.0 + 9.0).sqrt();
    let mut o = vec![
        solid(1, DVec3::new(-1.5, 2.7, -4.0), DVec3::new(1.5, 3.0, 4.0)),
        solid(2, DVec3::new(-1.5, 0.0, -4.0), DVec3::new(1.5, 2.7, -3.4)),
        solid(3, DVec3::new(-1.5, 0.0, 3.4), DVec3::new(1.5, 2.7, 4.0)),
    ];
    for (i, side) in [(4u32, 1.0f64), (5, -1.0)] {
        // From the deck's end at z ±4 down to the ground at z ±13.
        let center = DVec3::new(0.0, 1.5 - 0.15, side * (4.0 + 4.5));
        o.push(Obstacle::new(
            Entity::from_raw_u32(i).unwrap(),
            center,
            Quat::from_rotation_x((side * angle) as f32),
            ObstacleShape::Box {
                half: Vec3::new(1.5, 0.15, ramp_len as f32 * 0.5),
            },
        ));
    }
    o
}

#[test]
fn a_path_along_the_road_passes_under_the_bridge() {
    let from = DVec3::new(-12.0, 0.0, 0.0);
    let to = DVec3::new(12.0, 0.0, 0.0);
    let (status, path) = search(bridge(), None, from, to);
    eprintln!("under: {status:?} {path:?}");
    assert_eq!(status, PathStatus::Complete);
    assert!(
        path.iter().all(|p| p.y < 0.5),
        "stays on the road: {path:?}"
    );
    assert!((len(from, &path) - 24.0).abs() < 0.5, "straight under it");
}

#[test]
fn the_deck_is_reached_by_its_ramps_and_left_by_them() {
    // From the road at one end up a ramp to a spot on the deck: the path ends on the deck,
    // not on the road below it, and climbs the ramp on the way.
    let from = DVec3::new(0.0, 0.0, -15.0);
    let (status, path) = search(bridge(), None, from, DVec3::new(0.0, 3.0, 0.5));
    eprintln!("over: {status:?} {path:?}");
    assert_eq!(status, PathStatus::Complete, "{path:?}");
    assert!((path.last().unwrap().y - 3.0).abs() < 0.05, "{path:?}");
    // And from the deck down to the road right under it: down a ramp and back.
    let (status, path) = search(
        bridge(),
        None,
        DVec3::new(0.0, 3.0, 0.5),
        DVec3::new(-4.0, 0.0, 0.5),
    );
    let l = len(DVec3::new(0.0, 3.0, 0.5), &path);
    eprintln!("off: {status:?} {l:.1} m {path:?}");
    assert_eq!(status, PathStatus::Complete, "{path:?}");
    assert!(path.last().unwrap().y.abs() < 0.05);
    assert!(l > 20.0, "round by a ramp, {l:.1} m");
}

/// A loft 3 m up (x 2..6, z -2..2) on solid walls: only a ladder reaches it.
fn loft() -> Vec<Obstacle> {
    vec![solid(
        1,
        DVec3::new(2.0, 0.0, -2.0),
        DVec3::new(6.0, 3.0, 2.0),
    )]
}

#[test]
fn a_ladder_link_takes_a_path_up_to_the_loft() {
    let from = DVec3::new(-6.0, 0.0, 0.0);
    let to = DVec3::new(4.5, 3.0, 0.0);
    // Without the ladder: as near as walking gets.
    let (status, _) = search(loft(), None, from, to);
    assert_eq!(status, PathStatus::Partial);
    let mut links = NavLinks::default();
    let ladder = NavLink {
        a: DVec3::new(1.3, 0.0, 0.0),
        b: DVec3::new(2.6, 3.0, 0.0),
        both_ways: true,
        kind: NavLinkKind::Ladder,
        cost: 4.0,
    };
    links.add(ladder);
    let (status, path) = search(loft(), Some(&links), from, to);
    eprintln!("ladder: {status:?} {path:?}");
    assert_eq!(status, PathStatus::Complete, "{path:?}");
    assert!((path.last().unwrap().y - 3.0).abs() < 0.05);
    // The ladder's two ends are waypoints in a row, where the link puts them.
    let k = path
        .iter()
        .position(|&p| p == ladder.a)
        .expect("the ladder's foot is a waypoint");
    assert_eq!(path[k + 1], ladder.b, "then its top");
    let (found, reverse) = links.at(path[k], path[k + 1]).expect("found by its ends");
    assert_eq!(found.kind, NavLinkKind::Ladder);
    assert!(!reverse);
    // And down again the same way.
    let (status, path) = search(loft(), Some(&links), to, from);
    assert_eq!(status, PathStatus::Complete, "{path:?}");
    let k = path.iter().position(|&p| p == ladder.b).expect("the top");
    assert_eq!(path[k + 1], ladder.a);
}

/// A cottage (x 20..26, z -4..4, walls 0.3 m, roof at 3 m) with an old door 0.8 m wide in
/// its front wall at x 23.
fn cottage() -> Vec<Obstacle> {
    let mut o = Vec::new();
    let mut id = 100;
    let mut add = |min: [f64; 3], max: [f64; 3]| {
        o.push(solid(id, DVec3::from(min), DVec3::from(max)));
        id += 1;
    };
    let (t, top, hw) = (0.3, 3.0, 0.4);
    add([20.0, 0.0, -4.0], [26.0, top, -4.0 + t]);
    add([20.0, 0.0, -4.0], [20.0 + t, top, 4.0]);
    add([26.0 - t, 0.0, -4.0], [26.0, top, 4.0]);
    add([20.0, 0.0, 4.0 - t], [23.0 - hw, top, 4.0]);
    add([23.0 + hw, 0.0, 4.0 - t], [26.0, top, 4.0]);
    add([23.0 - hw, 2.2, 4.0 - t], [23.0 + hw, top, 4.0]);
    add([20.0, top, -4.0], [26.0, top + 0.2, 4.0]);
    o
}

#[test]
fn a_door_narrower_than_the_grid_clearance_is_passed_by_its_doorway_link() {
    let (from, to) = (DVec3::new(23.0, 0.0, 11.0), DVec3::new(23.0, 0.0, -1.5));
    let (status, _) = search(cottage(), None, from, to);
    assert_ne!(status, PathStatus::Complete, "the grid alone can't get in");
    // The link `door_links` makes for a door portal there (0.9 m either side of the sill).
    let mut links = NavLinks::default();
    links.doors.push(NavLink {
        a: DVec3::new(23.0, 0.0, 3.85 + 0.9),
        b: DVec3::new(23.0, 0.0, 3.85 - 0.9),
        both_ways: true,
        kind: NavLinkKind::Door,
        cost: 0.0,
    });
    let (status, path) = search(cottage(), Some(&links), from, to);
    assert_eq!(status, PathStatus::Complete, "{path:.2?}");
    assert!(
        path.iter()
            .any(|p| (p.z - 4.75).abs() < 0.05 && (p.x - 23.0).abs() < 0.05),
        "in by the doorway: {path:.2?}"
    );
    // And out again.
    let (status, path) = search(cottage(), Some(&links), to, from);
    assert_eq!(status, PathStatus::Complete, "{path:.2?}");
}
