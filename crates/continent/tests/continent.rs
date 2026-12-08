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
        // Over any 100 m no steeper than a quarter, and steeper than 12 % (hard for a cart) for
        // no more than 3 km all told: they wind round the hills rather than climb them.
        let s = engine_continent::lines::arc_lengths(&r.points);
        let mut steep_m = 0.0;
        for k in 0..r.points.len() - 1 {
            let j = s
                .partition_point(|&x| x < s[k] + 100.0)
                .min(r.points.len() - 1);
            let grade = (r.profile[j] - r.profile[k]).abs() / (s[j] - s[k]);
            assert!(
                grade <= 0.25,
                "{} climbs {:.0} % at {:.0} m",
                r.id,
                grade * 100.0,
                s[k]
            );
            if grade > 0.12 {
                steep_m += s[k + 1] - s[k];
            }
        }
        assert!(steep_m <= 3000.0, "{} is steep for {steep_m:.0} m", r.id);
        // The ground on the road is the road's.
        let k = r.points.len() / 3;
        let p = r.points[k];
        assert!((c.height(p.x, p.y) - r.profile[k]).abs() < 0.5, "{}", r.id);
    }
}

#[test]
fn every_place_stands_on_land_but_the_raft_city() {
    // Vantress floats on rafts in a blackwater basin: open water, no pad. The Weeping Tower
    // stands on its sea stack (a hand fix: too small for the trace).
    let c = continent();
    for p in &c.places {
        let water = c.fields(p.at.x, p.at.y).water;
        if p.id == "vantress" {
            assert_ne!(water, Water::Land, "Vantress floats");
            assert_eq!(p.pad_m, 0.0, "Vantress floats");
        } else {
            assert_eq!(water, Water::Land, "{} stands on the water", p.id);
        }
    }
}

#[test]
fn roads_lie_on_the_land_not_in_trenches() {
    // Nobody digs a deep trench for a road (snow and water fill it) or banks one high over a
    // dip: past its verges the land either side is seldom both well above it or both well
    // below it (a mountain road up a narrow gully's floor has its walls either side). Pads
    // (towns level their ground) and water aside.
    let c = continent();
    for r in &c.roads {
        let n = r.points.len();
        let mut worst: Vec<f64> = Vec::new();
        for k in (0..n).step_by(2) {
            let p = r.points[k];
            let on_pad = c.places.iter().any(|pl| {
                pl.pad_m > 0.0 && pl.at.distance(p) < pl.pad_m + (pl.pad_m * 0.6).min(400.0)
            });
            if r.widths[k] <= 0.0 || on_pad {
                continue;
            }
            let way = (r.points[(k + 1).min(n - 1)] - r.points[k.saturating_sub(1)]).normalize();
            let side = DVec2::new(-way.y, way.x) * (r.widths[k] * 0.5 + 90.0);
            let (a, b) = (p + side, p - side);
            let (ha, hb, h) = (c.height(a.x, a.y), c.height(b.x, b.y), c.height(p.x, p.y));
            worst.push((ha.min(hb) - h).max(h - ha.max(hb)));
        }
        worst.sort_by(f64::total_cmp);
        let p99 = worst[(worst.len() - 1) * 99 / 100];
        let max = worst[worst.len() - 1];
        assert!(
            p99 < 15.0 && max < 30.0,
            "{}: in a trench or on a bank {p99:.1} m (worst {max:.1} m)",
            r.id
        );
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
    // A town's level is the mean of the ground round it (in its river's valley, if it lies
    // in one), not half of it.
    for id in ["halfbell", "burnt_mill", "wolfsgate"] {
        let place = c.place(id).expect(id);
        let ring = place.pad_m * 1.5 + 20.0;
        let ground = (0..8)
            .map(|k| {
                let a = k as f64 / 8.0 * std::f64::consts::TAU;
                let q = place.at + DVec2::new(a.cos(), a.sin()) * ring;
                c.height(q.x, q.y)
            })
            .sum::<f64>()
            / 8.0;
        assert!(
            (place.height_m - ground).abs() < 0.25 * ground.abs() + 25.0,
            "{id}: pad at {:.0} m, ground {ground:.0} m",
            place.height_m
        );
    }
}

#[test]
fn rivers_run_in_valleys_with_water_in_them() {
    let c = continent();
    for r in &c.rivers {
        assert_eq!(r.water.len(), r.points.len(), "{}", r.id);
        assert!(
            r.water.iter().zip(&r.profile).all(|(w, b)| w > b),
            "{}",
            r.id
        );
    }
    // The Bell River runs from its higher end down to the bay, through the Bell Foothills in
    // a broad valley: its sides no steeper than about 22° above the flood plain.
    let bell = c.rivers.iter().find(|r| r.id == "bell_river").unwrap();
    let (first, last) = (bell.points[0], *bell.points.last().unwrap());
    assert!(c.ground(first.x, first.y) > c.ground(last.x, last.y));
    let k = bell.points.len() / 2;
    let p = bell.points[k];
    let way = (bell.points[k + 1] - bell.points[k - 1]).normalize();
    let side = DVec2::new(-way.y, way.x);
    let half = bell.widths[k] * 0.5;
    for sign in [-1.0, 1.0] {
        let at = |d: f64| {
            let q = p + side * sign * d;
            c.height(q.x, q.y)
        };
        let (bank, near, far) = (at(half + 3.0), at(150.0), at(300.0));
        assert!(
            bank > bell.water[k] && bank < bell.water[k] + 2.5,
            "bank {bank} over water {}",
            bell.water[k]
        );
        assert!(
            (far - near) / 150.0 < 0.45,
            "a wall of {} in 150 m",
            far - near
        );
        // Its water is there to wade in, with a current downstream.
        let w = c.water(p.x, p.y).expect("water");
        assert!((w.level_m - bell.water[k]).abs() < 0.01 && w.flow.dot(way) > 0.2);
    }
}

#[test]
fn the_burnt_mill_has_its_race() {
    let c = continent();
    let race = c
        .races
        .iter()
        .find(|r| r.id == "burnt_mill_race")
        .expect("the race");
    let mill = c.place("burnt_mill").unwrap();
    assert!(race.wheel.distance(mill.at) < 40.0);
    // The headrace falls gently to the pit, the water drops its head there, and the tailrace
    // runs back down to the river.
    let k = race.along.partition_point(|&a| a < race.drop_s);
    let head = &race.water[..k];
    assert!(head.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.01));
    assert!((race.water[k - 1] - race.water[k] - 2.0).abs() < 0.05);
    assert!(race.water[k..].windows(2).all(|w| w[1] <= w[0] + 1e-9));
    // The weir holds the river up to the intake's level.
    let (weir, _, crest) = race.weir.expect("a weir");
    let above = c.water(weir.x, weir.y).unwrap();
    assert!(
        crest >= race.water[0] && above.level_m > crest - 0.1,
        "{above:?}"
    );
    // Its water fills its channel (on the headrace, away from where the Bell Road fords it),
    // its pit lies below the tail water, and its banks stand clear of it.
    let road = c.road_by_id("bell_road").unwrap();
    let off_road = |s: f64| {
        let p = race.points[race.along.partition_point(|&a| a < s)];
        road.points
            .iter()
            .map(|q| q.distance(p))
            .fold(f64::INFINITY, f64::min)
    };
    let head_s = (3..race.drop_s as usize / 10 - 1)
        .map(|k| k as f64 * 10.0)
        .max_by(|a, b| off_road(*a).total_cmp(&off_road(*b)))
        .unwrap();
    for (s, depth) in [(head_s, 0.8), (race.wheel_s, 1.2)] {
        let i = race.along.partition_point(|&a| a < s);
        let p = race.points[i];
        let w = c.water(p.x, p.y).expect("race water");
        let floor = c.height(p.x, p.y);
        assert!(
            w.level_m - floor > depth * 0.9,
            "{} over {floor} at {s}",
            w.level_m
        );
        let way = (race.points[i + 1] - race.points[i - 1]).normalize();
        let bank = p + DVec2::new(-way.y, way.x) * (race.half_width_m + 1.0);
        assert!(
            c.height(bank.x, bank.y) > w.level_m,
            "a bank under water at {s}"
        );
    }
    // The Bell Road dips to cross it: at the ford its ground is just under the race's water.
    let ford = road
        .points
        .iter()
        .filter_map(|p| {
            c.races[0]
                .points
                .iter()
                .map(|q| (q.distance(*p), *q))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("a crossing");
    assert!(ford.0 < 15.0, "the road misses the race by {} m", ford.0);
    let w = c.water(ford.1.x, ford.1.y).unwrap();
    let floor = c.height(ford.1.x, ford.1.y);
    assert!(
        (0.1..0.5).contains(&(w.level_m - floor)),
        "{} over {floor}",
        w.level_m
    );
}

#[test]
fn roads_keep_out_of_the_rivers_beside_them() {
    let c = continent();
    for road in &c.roads {
        for (k, p) in road.points.iter().enumerate() {
            if road.widths[k] == 0.0 {
                continue;
            }
            if let Some(w) = c.water(p.x, p.y)
                && w.reach > 0.5
                && c.races
                    .iter()
                    .all(|r| r.points.iter().all(|q| q.distance(*p) > 30.0))
            {
                assert!(
                    road.profile[k] > w.level_m,
                    "{} under water at {p}: {} < {}",
                    road.id,
                    road.profile[k],
                    w.level_m
                );
            }
        }
    }
}

#[test]
fn the_bell_road_has_banks_not_cliffs_from_halfbell_on() {
    let c = continent();
    let road = c.road_by_id("bell_road").unwrap();
    let halfbell = c.place("halfbell").unwrap();
    let wet = |q: DVec2, h: f64| c.water(q.x, q.y).is_some_and(|w| w.level_m > h);
    let (mut sides, mut steep) = (0, 0);
    let mut s = 0.0;
    for k in 1..road.points.len() - 1 {
        s += road.points[k].distance(road.points[k - 1]);
        let p = road.points[k];
        // Level with the waystation where it passes through it.
        if halfbell.at.distance(p) < halfbell.pad_m {
            assert!(
                (road.profile[k] - halfbell.height_m).abs() < 0.5,
                "the road stands {:.1} m over Halfbell's ground",
                road.profile[k] - halfbell.height_m
            );
        }
        if s < 7_000.0 || road.widths[k] == 0.0 {
            continue;
        }
        // Out to 40 m either side (dry ground only), nothing steeper than 37°.
        let way = (road.points[k + 1] - road.points[k - 1]).normalize();
        let side = DVec2::new(-way.y, way.x);
        let half = road.widths[k] * 0.5;
        for sign in [-1.0, 1.0] {
            let mut most = 0.0f64;
            for i in 0..40 {
                let a = p + side * sign * (half + 1.0 + i as f64);
                let b = a + side * sign;
                let (ha, hb) = (c.height(a.x, a.y), c.height(b.x, b.y));
                if !wet(a, ha) && !wet(b, hb) {
                    most = most.max((hb - ha).abs());
                }
            }
            sides += 1;
            steep += usize::from(most > 0.75);
        }
    }
    assert!(sides > 500, "{sides}");
    assert!(
        steep * 50 < sides,
        "{steep} of {sides} road sides steeper than 37°"
    );
}

#[test]
fn rivers_meander_in_broad_valleys() {
    let c = continent();
    let r = c.rivers.iter().find(|r| r.id == "bell_river").unwrap();
    // Its loops: over each kilometer of river, it gets on less than nine tenths of that.
    let (mut loops, mut reaches) = (0, 0);
    let step = (1000.0 * r.points.len() as f64 / r.length_m).round() as usize;
    for k in (0..r.points.len().saturating_sub(step)).step_by(step) {
        let path: f64 = (k..k + step)
            .map(|i| r.points[i].distance(r.points[i + 1]))
            .sum();
        reaches += 1;
        loops += usize::from(r.points[k].distance(r.points[k + step]) < 0.9 * path);
    }
    assert!(
        loops * 2 > reaches,
        "{loops} of {reaches} km of the Bell River meander"
    );
    // Its valley's sides: from 40 m to 600 m out, the dry ground seldom steeper than 22°.
    let wet = |q: DVec2, h: f64| c.water(q.x, q.y).is_some_and(|w| w.level_m > h);
    let (mut steps, mut steep) = (0, 0);
    for k in (1..r.points.len() - 1).step_by(40) {
        let way = (r.points[k + 1] - r.points[k - 1]).normalize();
        let side = DVec2::new(-way.y, way.x);
        for sign in [-1.0, 1.0] {
            for i in 0..56 {
                let a = r.points[k] + side * sign * (40.0 + 10.0 * i as f64);
                let b = a + side * sign * 10.0;
                let (ha, hb) = (c.height(a.x, a.y), c.height(b.x, b.y));
                if wet(a, ha) || wet(b, hb) || c.fields(a.x, a.y).road > 0.0 {
                    continue;
                }
                steps += 1;
                steep += usize::from((hb - ha).abs() > 4.0);
            }
        }
    }
    assert!(
        steep * 20 < steps,
        "{steep} of {steps} steps beside the Bell River steeper than 22°"
    );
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

#[test]
fn the_map_outline_has_closed_coasts_round_the_valley_and_the_bell_road() {
    let c = continent();
    let o = c.outline(120.0);
    assert!(!o.coasts.is_empty() && !o.lakes.is_empty());
    // The Valley's home lies on land: inside an odd number of coast rings.
    let inside = |r: &Vec<[f64; 2]>, p: [f64; 2]| {
        let mut odd = false;
        for k in 0..r.len() {
            let (a, b) = (r[k], r[(k + 1) % r.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
            {
                odd = !odd;
            }
        }
        odd
    };
    let rings_round = o.coasts.iter().filter(|r| inside(r, [0.0, 0.0])).count();
    assert!(rings_round % 2 == 1, "home in {rings_round} coast rings");
    // Thinned: the whole outline stays small enough to send to a map screen.
    let points: usize = o.coasts.iter().chain(&o.lakes).map(Vec::len).sum();
    assert!((500..60_000).contains(&points), "{points} shore points");
    let bell = o
        .roads
        .iter()
        .find(|r| r.id == "bell_road")
        .expect("the Bell Road");
    assert!(bell.points.len() >= 6 && bell.width_m > 5.0);
    assert!(o.places.iter().any(|p| p.id == "halfbell"));
    let [lo, hi] = o.bounds;
    assert!(lo[0] < 0.0 && hi[0] > 0.0 && lo[1] < 0.0 && hi[1] > 0.0);
}

#[test]
fn each_road_leads_into_its_own_country() {
    let c = continent();
    for r in &c.spec.regions {
        assert!(
            engine_world::Biome::from_key(&r.biome).is_some(),
            "{} has no known biome: {:?}",
            r.id,
            r.biome
        );
    }
    let mut ends = std::collections::HashSet::new();
    for id in [
        "crown_road",
        "tree_road",
        "coast_road",
        "mire_road",
        "downs_road",
        "salt_spur",
        "sun_road",
        "glass_road",
        "basin_road",
        "anchorage_road",
    ] {
        let road = c.road_by_id(id).expect(id);
        // Late on the road, on land (not on a causeway over the sea).
        let n = road.points.len();
        let b = (0..8)
            .find_map(|k| {
                let p = road.points[n * (17 - k) / 20];
                c.biome(p.x, p.y)
            })
            .expect("land under the road");
        assert!(b.road_m < 1.0, "{id}: {} m from its own road", b.road_m);
        ends.insert(b.biome);
    }
    assert!(ends.len() >= 8, "the roads end in {ends:?}");
}

/// A point `s` m along `road` and `side` m to its right.
fn along(road: &engine_continent::Line, s: f64, side: f64) -> DVec2 {
    let mut done = 0.0;
    for w in road.points.windows(2) {
        let len = w[0].distance(w[1]);
        if done + len >= s {
            let way = (w[1] - w[0]) / len.max(1e-9);
            return w[0] + way * (s - done) + DVec2::new(way.y, -way.x) * side;
        }
        done += len;
    }
    *road.points.last().unwrap()
}

#[test]
fn every_road_has_its_own_surface_and_country() {
    let c = continent();
    let mut surfaces: Vec<(String, &str, [i32; 3])> = Vec::new();
    let mut countries = Vec::new();
    let mut formations = 0;
    for road in &c.roads {
        // Its surface, in the middle of the way, two thirds along (out of the valley).
        let mut on = None;
        for k in 0..40 {
            let p = along(road, road.length_m * (0.66 - k as f64 * 0.01), 0.0);
            let s = c.fields(p.x, p.y);
            if s.road > 0.9 && s.river == 0.0 {
                assert_eq!(
                    s.road_line.map(|i| c.roads[i].id.as_str()),
                    Some(road.id.as_str()),
                    "{} at {p:?}",
                    road.id
                );
                on = c.paint(p.x, p.y);
                break;
            }
        }
        let on = on.unwrap_or_else(|| panic!("{} has a way to stand on", road.id));
        let key = on.tint.map(|t| (t * 20.0).round() as i32);
        if let Some(twin) = surfaces
            .iter()
            .find(|(_, l, k)| *l == on.layer && *k == key)
        {
            panic!(
                "{} looks like {}: {} {:?}",
                road.id, twin.0, on.layer, on.tint
            );
        }
        surfaces.push((road.id.clone(), on.layer, key));
        // The country beside it: its ground's tint, averaged over its far half (where it leads).
        let mut tint = [0.0f32; 3];
        let mut n = 0.0;
        for k in 0..40 {
            for side in [-200.0, 200.0] {
                let p = along(road, road.length_m * (0.45 + k as f64 * 0.0125), side);
                if let Some(paint) = c.paint(p.x, p.y) {
                    for (t, v) in tint.iter_mut().zip(paint.tint) {
                        *t += v;
                    }
                    n += 1.0;
                }
                formations += usize::from(c.formations(p.x, p.y).is_some());
                // Never on the way itself.
                let q = along(road, road.length_m * (0.45 + k as f64 * 0.0125), 0.0);
                assert!(c.formations(q.x, q.y).is_none(), "a rock on {}", road.id);
            }
        }
        countries.push((road.id.clone(), tint.map(|t| t / n as f32)));
    }
    // The countries differ: no two roads' ground within a few percent of each other's.
    let mut alike = 0;
    for (i, (a, ta)) in countries.iter().enumerate() {
        for (b, tb) in &countries[i + 1..] {
            let d = ta
                .iter()
                .zip(tb)
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f32::max);
            if d < 0.015 {
                println!("{a} and {b} look alike: {ta:?} {tb:?}");
                alike += 1;
            }
        }
    }
    assert!(
        alike <= 3,
        "{alike} pairs of roads run through the same country"
    );
    assert!(
        formations > 20,
        "rock formations by the roads: {formations}"
    );
}

#[test]
fn rivers_never_run_under_the_sea() {
    let c = continent();
    for r in &c.rivers {
        let lowest = r.water.iter().copied().fold(f64::MAX, f64::min);
        assert!(lowest >= 0.0, "{}'s water falls to {lowest:.1} m", r.id);
        // It stops where it meets the sea, its mouth just out past the shore, rather than
        // running on over the sea floor.
        let furthest = r
            .points
            .iter()
            .map(|p| c.fields(p.x, p.y))
            .filter(|f| f.water == Water::Sea)
            .fold(0.0f64, |m, f| m.max(-f.coast_m));
        assert!(furthest < 100.0, "{} runs {furthest:.0} m out to sea", r.id);
    }
}

#[test]
fn the_regions_grow_their_woods_up_to_the_roads() {
    // Each region's woods cover about its forest share: the Canopy Marches are old forest.
    let c = continent();
    let (mut n, mut woods, mut share) = (0.0, 0.0, 0.0);
    for j in 0..150 {
        for i in 0..225 {
            let p = c.to_world(DVec2::new(i as f64 * 6.8 + 1.0, j as f64 * 6.8 + 1.0));
            let s = c.fields(p.x, p.y);
            if s.water == Water::Land && c.region_at(p.x, p.y).id == "canopy_marches" {
                n += 1.0;
                woods += c.woods(p.x, p.y, &s) as f64;
                share += s.forest as f64;
            }
        }
    }
    assert!(
        n > 100.0 && woods / n > 0.7,
        "the Marches are {:.2} wooded",
        woods / n
    );
    assert!(
        (woods - share).abs() / n < 0.08,
        "woods {:.2}, share {:.2}",
        woods / n,
        share / n
    );
    // Through the Marches the Tree Road runs between trees: 30 m off its edge it is mostly
    // wooded, on it never.
    let r = c.road_by_id("tree_road").unwrap();
    let (mut beside, mut wooded) = (0, 0);
    for k in (0..r.points.len()).step_by(20) {
        let p = r.points[k];
        if c.region_at(p.x, p.y).id != "canopy_marches" {
            continue;
        }
        let on = c.fields(p.x, p.y);
        assert_eq!(c.woods(p.x, p.y, &on), 0.0, "woods on the Tree Road");
        let n = r.points.len();
        let way = (r.points[(k + 1).min(n - 1)] - r.points[k.saturating_sub(1)]).normalize();
        let q = p + DVec2::new(-way.y, way.x) * (r.widths[k] * 0.5 + 30.0);
        beside += 1;
        if c.woods(q.x, q.y, &c.fields(q.x, q.y)) > 0.5 {
            wooded += 1;
        }
    }
    assert!(
        beside > 20 && wooded * 2 > beside,
        "{wooded} of {beside} wooded beside the Tree Road"
    );
}

#[test]
fn a_track_leads_along_the_salt_delta_to_the_tally() {
    // The Tally (a dungeon in the delta) has a way to it, joined to the Salt Spur, and it runs
    // beside the river for its last kilometers so the delta's banks are seen from it.
    let c = continent();
    let track = c.road_by_id("tally_track").expect("the Tally Track");
    let spur = c.road_by_id("salt_spur").unwrap();
    let tally = c.place("the_tally").unwrap().at;
    // (It stops on the flood plain's edge, a stone's throw short of the Tally's door.)
    let short = track.points.last().unwrap().distance(tally);
    assert!(
        short < 200.0,
        "the track stops {short:.0} m short of the Tally"
    );
    let start = track.points[0];
    assert!(
        spur.points.iter().any(|p| p.distance(start) < 30.0),
        "the track leaves the Salt Spur"
    );
    let river = c.rivers.iter().find(|r| r.id == "salt_delta").unwrap();
    let s = engine_continent::lines::arc_lengths(&track.points);
    let mut beside = 0.0;
    for k in 1..track.points.len() {
        let p = track.points[k];
        let near = river
            .points
            .iter()
            .zip(&river.widths)
            .any(|(q, w)| q.distance(p) < w * 0.5 + 400.0);
        if near {
            beside += s[k] - s[k - 1];
        }
        assert!(c.fields(p.x, p.y).water == Water::Land || track.widths[k] == 0.0);
    }
    assert!(beside > 2000.0, "beside the river for {beside:.0} m");
}
