//! The traced continent: its scale, its places, its coasts and mountains, and rivers and roads
//! that behave (rivers run downhill, roads hold their grade).

use std::path::Path;
use std::sync::OnceLock;

use engine_continent::{Continent, Water};
use engine_core::math::DVec2;

fn continent() -> &'static Continent {
    static C: OnceLock<Continent> = OnceLock::new();
    C.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/world/continent");
        Continent::load(&dir).expect("load the continent")
    })
}

#[test]
fn the_bell_road_is_forty_km_from_the_valley_to_the_gilded_ascent() {
    let c = continent();
    let road = c.road_by_id("bell_road").expect("the Bell Road");
    assert!(
        (road.length_m - 40_000.0).abs() < 1_500.0,
        "the Bell Road is {:.1} km",
        road.length_m / 1000.0
    );
    // It starts at home and runs south (−Z) to the city.
    assert!(road.points[0].length() < 1.0);
    let city = c.place("gilded_ascent").expect("the city");
    assert!(
        city.at.y < -30_000.0,
        "the Gilded Ascent is south: {:?}",
        city.at
    );
    // Halfbell lies about 7 km south-south-east (east is −X).
    let halfbell = c.place("halfbell").expect("Halfbell");
    assert!((6_000.0..8_500.0).contains(&halfbell.at.length()));
    assert!(halfbell.at.x < 0.0 && halfbell.at.y < 0.0);
    // The map is about 190 by 127 km.
    let size = c.size_m();
    assert!((size.x - 190_000.0).abs() < 1_000.0 && (size.y - 126_700.0).abs() < 1_000.0);
}

#[test]
fn the_west_is_sea_the_north_is_mountains_and_the_middle_is_farmland() {
    let c = continent();
    let at_px = |px: f64, py: f64| {
        let p = c.to_world(DVec2::new(px, py));
        c.sample(p.x, p.y)
    };
    let sea = at_px(40.0, 500.0);
    assert_eq!(sea.water, Water::Sea);
    assert!(sea.height_m < -2.0, "sea floor {}", sea.height_m);
    let crowns = at_px(900.0, 90.0);
    let tollands = at_px(700.0, 600.0);
    assert_eq!(c.regions[crowns.region].id, "whitecrowns");
    assert_eq!(c.regions[tollands.region].id, "tollands");
    assert!(
        crowns.height_m > 800.0,
        "the Whitecrowns at {}",
        crowns.height_m
    );
    assert!(
        (5.0..300.0).contains(&tollands.height_m),
        "the Tollands at {}",
        tollands.height_m
    );
    let desert = at_px(1250.0, 930.0);
    assert!(
        desert.arid > 0.7,
        "the Sifting Desert's dryness {}",
        desert.arid
    );
    let swamp = at_px(150.0, 780.0);
    assert!(
        swamp.wet > 0.6 && swamp.height_m < 6.0,
        "the Saltmire: {swamp:?}"
    );
}

#[test]
fn rivers_run_downhill_and_roads_hold_their_grade() {
    let c = continent();
    for r in &c.rivers {
        assert!(
            r.profile.windows(2).all(|w| w[1] <= w[0] + 1e-9),
            "{} runs uphill",
            r.id
        );
        // Its bed is below the ground beside it.
        let mid = r.points.len() / 2;
        let p = r.points[mid];
        assert!(c.height(p.x, p.y) <= c.ground(p.x, p.y) + 0.01, "{}", r.id);
    }
    for r in &c.roads {
        for k in 1..r.points.len() {
            let run = r.points[k].distance(r.points[k - 1]);
            let rise = (r.profile[k] - r.profile[k - 1]).abs();
            assert!(
                rise <= run * 0.0701 + 1e-6,
                "{} climbs {rise} m in {run} m",
                r.id
            );
        }
        // The ground on the road is the road's.
        let k = r.points.len() / 3;
        let p = r.points[k];
        assert!((c.height(p.x, p.y) - r.profile[k]).abs() < 0.5, "{}", r.id);
    }
}

#[test]
fn roads_stop_at_open_water_and_towns_sit_on_their_ground() {
    let c = continent();
    for road in &c.roads {
        for (k, p) in road.points.iter().enumerate() {
            if c.fields(p.x, p.y).water != Water::Land {
                assert_eq!(road.widths[k], 0.0, "{} builds a causeway at {p}", road.id);
                assert_eq!(c.fields(p.x, p.y).road, 0.0, "{} paints water", road.id);
            }
        }
    }
    // A town's level is the mean of the ground round it, not half of it.
    for id in ["halfbell", "burnt_mill", "wolfsgate"] {
        let place = c.place(id).expect(id);
        let ground = c.fields(place.at.x, place.at.y).height_m;
        assert!(
            (place.height_m - ground).abs() < 0.25 * ground.abs() + 25.0,
            "{id}: pad at {:.0} m, ground {ground:.0} m",
            place.height_m
        );
    }
}

#[test]
fn the_ground_is_continuous() {
    let c = continent();
    // Walk the Bell Road's line 10 m at a time beside the road: no cliffs from the bake.
    let road = c.road_by_id("bell_road").unwrap();
    let mut last: Option<f64> = None;
    for p in road.points.iter().step_by(4) {
        let q = *p + DVec2::new(60.0, 0.0);
        let h = c.ground(q.x, q.y);
        if let Some(l) = last {
            assert!((h - l).abs() < 60.0, "a step of {} m at {q:?}", h - l);
        }
        last = Some(h);
    }
}

#[test]
#[ignore]
fn print_heights() {
    let c = continent();
    for (name, px, py) in [
        ("bell foothills", 700.0, 260.0),
        ("hushlands", 1300.0, 400.0),
        ("tollands", 700.0, 600.0),
        ("canopy", 420.0, 250.0),
    ] {
        let p0 = c.to_world(DVec2::new(px, py));
        let hs: Vec<f64> = (0..200)
            .map(|i| {
                let p = p0 + DVec2::new(i as f64 * 100.0, 0.0);
                c.height(p.x, p.y)
            })
            .collect();
        let lo = hs.iter().cloned().fold(f64::MAX, f64::min);
        let hi = hs.iter().cloned().fold(f64::MIN, f64::max);
        println!(
            "{name}: {lo:.0}..{hi:.0} m over 20 km; region {}",
            c.region_at(p0.x, p0.y).id
        );
    }
}
