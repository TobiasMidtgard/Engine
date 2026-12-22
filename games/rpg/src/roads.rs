//! The game's roads through the Valley: stand-ins until the continent's are walked (on the map
//! Halfbell is 7 km down the Bell Road; in the Valley it stands 250 m south of the farm).
//!
//! - The river road: from the farm's yard (where the yard's road from the market ends) south
//!   to Halfbell's gate.
//! - The Bell Road: from Halfbell's gate south round the caravanserai's wall, then along the
//!   flats south of the lake to the Burnt Mill's yard under the falls.
//! - Halfbell's lane: from the gate west to the Valley's south road.
//!
//! NPCs' long walks follow them (the [`NavRoads`] graph, with the Valley's own roads joined in),
//! and in the Valley they are laid into the landscape like its own roads (the ground smoothed
//! across them, dirt on them, no grass or trees; [`showcase::Valley::roads`]).

use engine::prelude::*;
use engine_npc::roads::NavRoads;

use crate::stage::Site;

/// A road of the game's, in the farm's frame.
#[derive(Debug, Clone, Copy)]
pub struct Road {
    pub name: &'static str,
    /// Its course (x, z), smoothed through these points like the Valley's roads.
    pub points: &'static [[f64; 2]],
    /// Across, m.
    pub width: f64,
}

/// The river road, the farm's yard to Halfbell's gate (world 90, -30 to 24, -250).
pub const RIVER_ROAD: Road = Road {
    name: "the river road",
    points: &[
        [-35.0, 5.0],
        [-39.0, -20.0],
        [-45.0, -50.0],
        [-55.0, -83.0],
        [-68.0, -125.0],
        [-81.0, -165.0],
        [-93.0, -193.0],
        [-100.0, -208.0],
        [-101.0, -215.0],
    ],
    width: 4.5,
};

/// The Bell Road, Halfbell's gate to the Burnt Mill's yard (world 24, -250 to 205, -288.5).
pub const BELL_ROAD: Road = Road {
    name: "the Bell Road",
    points: &[
        [-101.0, -215.0],
        [-102.0, -230.0],
        [-93.0, -241.0],
        [-65.0, -246.0],
        [-25.0, -244.0],
        [15.0, -244.0],
        [50.0, -248.0],
        [75.0, -252.0],
        [80.0, -253.5],
    ],
    width: 5.0,
};

/// Halfbell's lane, the gate to the Valley's south road (world 24, -250 to a point of the
/// south road's, -3.95, -251.98, where the road graph joins them).
pub const HALFBELL_LANE: Road = Road {
    name: "Halfbell lane",
    points: &[[-101.0, -215.0], [-115.0, -215.5], [-128.95, -216.98]],
    width: 4.0,
};

/// The market street past the tavern's steps: the Valley's north-east road runs up to the
/// market's ground from both sides (world 55, 52 and 94, 88), and the game, which leaves the
/// market's own ground out, joins the two in front of the tavern.
pub const MARKET_STREET: Road = Road {
    name: "the market street",
    points: &[
        [-70.0, 87.0],
        [-57.0, 94.0],
        [-45.0, 96.5],
        [-35.0, 103.0],
        [-31.0, 115.0],
        [-31.0, 123.0],
    ],
    width: 5.0,
};

pub const ROADS: [Road; 4] = [RIVER_ROAD, BELL_ROAD, HALFBELL_LANE, MARKET_STREET];

/// `road`'s smoothed course in the world (the line the landscape lays and walkers follow).
pub fn course(site: &Site, road: &Road) -> Vec<DVec2> {
    let world: Vec<[f64; 2]> = road
        .points
        .iter()
        .map(|p| [p[0] + site.origin.x, p[1] + site.origin.z])
        .collect();
    showcase::landscape::Road::new(&world, road.width, false).points
}

/// `road` as the Valley lays it: world X and Z, dirt.
pub fn game_road(site: &Site, road: &Road) -> showcase::GameRoad {
    showcase::GameRoad {
        points: road
            .points
            .iter()
            .map(|p| [p[0] + site.origin.x, p[1] + site.origin.z])
            .collect(),
        width: road.width,
        paved: false,
    }
}

/// Startup, after the stage is built: the game's roads, and in the Valley its own, into the
/// NPCs' road graph (long walks follow it).
pub fn join_up(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let lines = lines(&site);
    if !world.contains_resource::<NavRoads>() {
        world.init_resource::<NavRoads>();
    }
    let mut graph = world.resource_mut::<NavRoads>();
    for line in &lines {
        graph.add_road(line);
    }
    let names: Vec<&str> = ROADS.iter().map(|r| r.name).collect();
    engine::core::log::info!(
        "roads: {} and {} more into the road graph",
        names.join(", "),
        lines.len() - names.len()
    );
}

/// Every road line walkers follow at `site`: the game's, and in the Valley its own.
fn lines(site: &Site) -> Vec<Vec<DVec2>> {
    let mut lines: Vec<Vec<DVec2>> = ROADS.iter().map(|r| course(site, r)).collect();
    if site.valley {
        lines.extend(
            showcase::landscape::shared()
                .roads
                .iter()
                .map(|r| r.points.clone()),
        );
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Valley's road graph and its ground.
    fn graph() -> NavRoads {
        let mut g = NavRoads::default();
        for line in lines(&Site::VALLEY) {
            g.add_road(&line);
        }
        g
    }

    /// Walks `route` a metre at a time over the Valley's ground: no slope steeper than 20
    /// degrees, no water (the lake, the stream) underfoot.
    fn walkable(route: &[DVec2]) -> Result<(), String> {
        let land = showcase::landscape::shared();
        for w in route.windows(2) {
            let n = w[0].distance(w[1]).ceil().max(1.0) as usize;
            for k in 0..=n {
                let p = w[0].lerp(w[1], k as f64 / n as f64);
                let up = land.normal(p.x, p.y, 1.0).y;
                if up < 20f32.to_radians().cos() {
                    return Err(format!("too steep at {p:.1}: normal y {up:.2}"));
                }
                if land.lake_t(p.x, p.y) < 1.0 && land.lake_depth(p.x, p.y) > 0.0 {
                    return Err(format!("in the lake at {p:.1}"));
                }
                if let Some((d, _)) = land.stream_at(p.x, p.y)
                    && d < 3.5
                {
                    return Err(format!("in the stream at {p:.1} ({d:.1} m)"));
                }
            }
        }
        Ok(())
    }

    fn flat(p: DVec3) -> DVec2 {
        DVec2::new(p.x, p.z)
    }

    #[test]
    fn the_roads_walk_from_the_farm_to_halfbell_and_on_to_the_mill() {
        let site = Site::VALLEY;
        let g = graph();
        // Halfbell's gate, outside it on the road side; the mill's yard by the gang's fire.
        let gate = flat(site.at(crate::halfbell::HALFBELL + DVec3::new(-17.0, 0.0, 0.0)));
        let yard = flat(crate::mill::point(&site, None, [-10.0, 0.0, 0.0]));
        let farm = flat(site.at(DVec3::new(-35.0, 0.0, 5.0)));
        for (from, to, what) in [
            (farm, gate, "the farm to Halfbell"),
            (gate, yard, "Halfbell to the mill"),
            (yard, farm, "the mill to the farm"),
        ] {
            let route = g.route(from, to);
            assert!(route.len() > 10, "{what}: no road: {route:?}");
            // Onto the road near each end, no long way round.
            assert!(
                route[0].distance(from) < 12.0,
                "{what}: joins at {:?}",
                route[0]
            );
            let end = *route.last().unwrap();
            assert!(end.distance(to) < 12.0, "{what}: leaves at {end:?}");
            let along: f64 = route.windows(2).map(|w| w[0].distance(w[1])).sum();
            assert!(
                along < from.distance(to) * 1.6,
                "{what}: {along:.0} m for {:.0}",
                from.distance(to)
            );
            let mut whole = vec![from];
            whole.extend(&route);
            whole.push(to);
            walkable(&whole).unwrap_or_else(|e| panic!("{what}: {e}"));
        }
    }

    #[test]
    fn the_bell_road_keeps_off_what_the_game_builds() {
        let site = Site::VALLEY;
        // Halfbell's yard and the mill's tents: the road passes and ends beside them.
        let built: Vec<(DVec2, DVec2, f64)> = crate::stage::BUILT_OVER
            .iter()
            .filter(|(c, _, _)| {
                [crate::halfbell::HALFBELL, crate::mill::MILL]
                    .iter()
                    .any(|p| p.x == c[0] && p.z == c[1])
            })
            .map(|&(c, h, yaw)| {
                (
                    DVec2::new(c[0] + site.origin.x, c[1] + site.origin.z),
                    DVec2::from_array(h),
                    yaw,
                )
            })
            .collect();
        assert_eq!(built.len(), 2);
        for road in ROADS {
            let half = road.width * 0.5;
            for p in course(&site, &road) {
                for &(c, h, yaw) in &built {
                    let (s, co) = yaw.sin_cos();
                    let d = p - c;
                    // Into the footprint's frame (Quat::from_rotation_y turned back).
                    let local = DVec2::new(d.x * co - d.y * s, d.x * s + d.y * co);
                    let mill = (c.x - site.at(crate::mill::MILL).x).abs() < 1e-9;
                    // The mill's footprint holds its yard, where the Bell Road ends: only its
                    // stone storey and the tents (x < -9.5 is the yard) must stay clear.
                    let inside = if mill {
                        local.x > -17.0 - half && local.x < -11.0 + half && local.y.abs() < 8.0
                    } else {
                        local.x.abs() < h.x + half - 2.0 && local.y.abs() < h.y + half
                    };
                    assert!(!inside, "{}: {p:.1} over {c:.1}", road.name);
                }
            }
        }
    }
}
