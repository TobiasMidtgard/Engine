//! Ambient life (the Valley's roads): animals placed round the player by what the land is,
//! the season and the hour. Birds and hares in the open by day, foxes and deer at night, sheep
//! and horses at grass in summer but not in snow, nothing popping up beside the player, the
//! same animals for the same place and hour, and those far behind let go.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::habitat::{Ambient, AmbientLife};
use engine_npc::wildlife::{Animal, Species};
use engine_npc::*;
use engine_world::{
    Biome, BiomeMap, BiomeQuery, BiomeSample, CoverCell, CoverKind, ForestCover, ForestQuery,
    ForestSample, GameClock, GroundCover, LocomotionState, PrecipitationKind, SimulationFocus,
    WeatherState, WorldPlugin, WorldShift, WorldShiftSet,
};

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

/// Woods east of x = 80 (broadleaf), open land west of it.
struct EastWoods;
impl ForestQuery for EastWoods {
    fn sample(&self, p: DVec3) -> Option<ForestSample> {
        (p.x > 80.0).then_some(ForestSample {
            density: 0.85,
            conifer: 0.1,
        })
    }
}

/// June (`summer`) or January, at `hour`, frozen.
fn clock(summer: bool, hour: f64) -> GameClock {
    // The first day is the spring equinox (day of year 80): June is ~85 days on, January ~295.
    GameClock {
        timescale: 0.0,
        ..GameClock::at(if summer { 85 } else { 295 }, hour)
    }
}

fn world(app: &mut App, clock: GameClock, woods: bool, turf: bool) -> Entity {
    app.world.insert_resource(AmbientLife::default());
    app.world.insert_resource(clock);
    if woods {
        app.world.insert_resource(ForestCover(Arc::new(EastWoods)));
    }
    if turf {
        let mut cover = GroundCover::around(DVec2::ZERO, 600.0, 4.0);
        cover.grid.fill(CoverCell {
            kind: CoverKind::Turf,
            height_m: 0.08,
            density: 0.9,
            ..Default::default()
        });
        app.world.insert_resource(cover);
    }
    app.world
        .spawn((
            Transform::default(),
            SimulationFocus::default(),
            LocomotionState::default(),
        ))
        .id()
}

/// Every ambient animal: where it appeared, its species.
#[derive(Default)]
struct Seen {
    first: Vec<(Entity, Species, DVec3)>,
}

fn run(app: &mut App, frames: u32, seen: &mut Seen, focus: Entity) -> f64 {
    let mut nearest = f64::INFINITY;
    for _ in 0..frames {
        app.update();
        let f = app.world.get::<Transform>(focus).unwrap().translation;
        let mut q = app.world.query::<(Entity, &Transform, &Animal, &Ambient)>();
        for (e, t, a, _) in q.iter(&app.world) {
            if !seen.first.iter().any(|s| s.0 == e) {
                let p = t.translation;
                nearest = nearest.min(DVec2::new(p.x - f.x, p.z - f.z).length());
                seen.first.push((e, a.species, p));
            }
        }
    }
    nearest
}

fn count(seen: &Seen, s: Species) -> usize {
    seen.first.iter().filter(|x| x.1 == s).count()
}

fn census(seen: &Seen) -> String {
    let mut out = String::new();
    for s in Species::ALL {
        let n = count(seen, s);
        if n > 0 {
            out += &format!("{} {n}, ", s.name());
        }
    }
    out
}

#[test]
fn birds_by_day_foxes_by_night_and_none_beside_the_player() {
    let mut day = app();
    let focus = world(&mut day, clock(true, 12.0), true, false);
    let mut noon = Seen::default();
    let nearest = run(&mut day, 150, &mut noon, focus);
    let n = census(&noon);
    eprintln!("summer noon: {n}");
    assert!(noon.first.len() >= 8, "a summer noon has life: {n}");
    assert!(count(&noon, Species::Bird) > 0, "birds by day: {n}");
    assert_eq!(count(&noon, Species::Fox), 0, "no fox at noon: {n}");
    assert_eq!(count(&noon, Species::Wolf), 0, "no wolves by day: {n}");
    // Nothing kept grazes open land with no farm or turf.
    assert_eq!(
        count(&noon, Species::Sheep) + count(&noon, Species::Horse),
        0
    );
    assert!(
        nearest >= 40.0 - 4.0,
        "none appears beside the player ({nearest:.1} m)"
    );
    // Small birds count a quarter against the cap; a group that starts below it may end a
    // little over.
    let places = noon.first.len() - count(&noon, Species::Bird) * 3 / 4;
    assert!(
        places <= AmbientLife::default().max_animals + 12,
        "{places}: {n}"
    );

    let mut night = app();
    let focus = world(&mut night, clock(true, 23.5), true, false);
    let mut dark = Seen::default();
    run(&mut night, 150, &mut dark, focus);
    let n = census(&dark);
    eprintln!("summer night: {n}");
    assert_eq!(count(&dark, Species::Bird), 0, "no birds at night: {n}");
    assert!(
        count(&dark, Species::Fox) + count(&dark, Species::Rabbit) + count(&dark, Species::Deer)
            > 0,
        "foxes, hares or deer at night: {n}"
    );
    // The woods (east) hold woodland animals, the open land birds and hares.
    let east = |s: &Seen, sp: Species| s.first.iter().filter(|x| x.1 == sp && x.2.x > 80.0).count();
    assert_eq!(
        east(&noon, Species::Bird),
        0,
        "no field birds in the closed woods: {n}"
    );
}

#[test]
fn stock_grazes_in_summer_and_stays_in_in_snow_and_winter() {
    let mut summer = app();
    let focus = world(&mut summer, clock(true, 11.0), false, true);
    let mut s = Seen::default();
    run(&mut summer, 150, &mut s, focus);
    let n = census(&s);
    eprintln!("summer pasture: {n}");
    assert!(count(&s, Species::Sheep) > 0, "sheep at grass in June: {n}");

    let mut snowy = app();
    let focus = world(&mut snowy, clock(true, 11.0), false, true);
    {
        let mut w = snowy.world.resource_mut::<WeatherState>();
        w.precipitation_kind = PrecipitationKind::Snow;
        w.precipitation_mm_h = 2.0;
    }
    let mut s = Seen::default();
    run(&mut snowy, 150, &mut s, focus);
    let n = census(&s);
    assert_eq!(
        count(&s, Species::Sheep) + count(&s, Species::Horse),
        0,
        "in in snow: {n}"
    );

    let mut winter = app();
    let focus = world(&mut winter, clock(false, 11.0), false, true);
    let mut s = Seen::default();
    run(&mut winter, 150, &mut s, focus);
    let n = census(&s);
    assert_eq!(
        count(&s, Species::Sheep),
        0,
        "no sheep at grass in January: {n}"
    );
}

#[test]
fn the_same_place_and_hour_hold_the_same_animals() {
    let take = || {
        let mut a = app();
        let focus = world(&mut a, clock(true, 6.0), true, false);
        let mut s = Seen::default();
        run(&mut a, 120, &mut s, focus);
        let mut v: Vec<(String, i64, i64)> = s
            .first
            .iter()
            .map(|x| {
                (
                    x.1.name().to_string(),
                    x.2.x.round() as i64,
                    x.2.z.round() as i64,
                )
            })
            .collect();
        v.sort();
        v
    };
    let a = take();
    assert!(!a.is_empty());
    assert_eq!(a, take());
}

#[test]
fn animals_far_behind_are_let_go_and_new_ones_met_ahead() {
    let mut a = app();
    let focus = world(&mut a, clock(true, 12.0), false, false);
    let mut s = Seen::default();
    run(&mut a, 120, &mut s, focus);
    let before: Vec<Entity> = s.first.iter().map(|x| x.0).collect();
    assert!(!before.is_empty());
    a.world.get_mut::<Transform>(focus).unwrap().translation = DVec3::new(900.0, 0.0, 0.0);
    let mut ahead = Seen::default();
    run(&mut a, 120, &mut ahead, focus);
    let left = before
        .iter()
        .filter(|e| a.world.get_entity(**e).is_ok())
        .count();
    assert_eq!(left, 0, "{left} of {} still kept far behind", before.len());
    assert!(
        ahead.first.iter().any(|x| x.2.x > 600.0),
        "new life met ahead: {}",
        census(&ahead)
    );
}

/// A shift to write once, in `WorldShiftSet::Write` as the engine's floating origin does.
#[derive(Resource)]
struct ShiftNow(Option<WorldShift>);

fn shift_now(world: &mut World) {
    if let Some(s) = world
        .get_resource_mut::<ShiftNow>()
        .and_then(|mut n| n.0.take())
    {
        world.write_message(s);
    }
}

#[test]
fn a_moved_origin_keeps_the_same_fields_and_their_animals() {
    let mut a = app();
    a.add_systems(PostUpdate, shift_now.in_set(WorldShiftSet::Write));
    let focus = world(&mut a, clock(true, 12.0), false, false);
    let mut s = Seen::default();
    run(&mut a, 120, &mut s, focus);
    let before = s.first.len();
    assert!(before > 0);
    a.world
        .insert_resource(ShiftNow(Some(WorldShift::translate(DVec3::new(
            -4000.0, 0.0, 2500.0,
        )))));
    run(&mut a, 120, &mut s, focus);
    let f = a.world.get::<Transform>(focus).unwrap().translation;
    assert!(
        (f.x + 4000.0).abs() < 1.0,
        "the focus moved with the origin: {f}"
    );
    assert_eq!(
        s.first.len(),
        before,
        "nothing new appears where the same fields already hold their animals"
    );
    let kept = s
        .first
        .iter()
        .filter(|x| a.world.get_entity(x.0).is_ok())
        .count();
    assert_eq!(kept, before, "and none is let go");
}

/// West of x = 0 one country, east of it another, each with its season.
struct Halves {
    west: Biome,
    east: Biome,
    season_days: f32,
}
impl BiomeQuery for Halves {
    fn sample(&self, x: f64, _z: f64) -> Option<BiomeSample> {
        Some(BiomeSample {
            biome: if x < 0.0 { self.west } else { self.east },
            season_days: self.season_days,
            road_m: x.abs() as f32,
            ..Default::default()
        })
    }
}

/// Open land of `cover` in two countries, at noon in June; every animal that appears.
fn two_countries(
    west: Biome,
    east: Biome,
    season_days: f32,
    cover: CoverKind,
) -> Vec<(Animal, DVec3)> {
    let mut a = app();
    let focus = world(&mut a, clock(true, 12.0), false, false);
    a.world.insert_resource(BiomeMap::new(Arc::new(Halves {
        west,
        east,
        season_days,
    })));
    let mut grid = GroundCover::around(DVec2::ZERO, 600.0, 4.0);
    grid.grid.fill(CoverCell {
        kind: cover,
        height_m: 0.3,
        density: 0.9,
        ..Default::default()
    });
    a.world.insert_resource(grid);
    let mut s = Seen::default();
    run(&mut a, 150, &mut s, focus);
    let mut q = a.world.query::<(&Animal, &Transform, &Ambient)>();
    q.iter(&a.world)
        .map(|(an, t, _)| (an.clone(), t.translation))
        .collect()
}

fn list(v: &[(Animal, DVec3)]) -> String {
    v.iter()
        .map(|(a, p)| format!("{}x{:.2}@{:.0} ", a.species.name(), a.scale, p.x))
        .collect()
}

#[test]
fn each_country_has_its_own_animals() {
    // Chamois up on the alpine heath (west), wild ponies on the moor (east).
    let v = two_countries(Biome::Alpine, Biome::Moorland, 0.0, CoverKind::Heather);
    let n = list(&v);
    eprintln!("alpine | moor: {n}");
    let chamois: Vec<_> = v
        .iter()
        .filter(|(a, _)| a.species == Species::Deer && a.scale < 0.7)
        .collect();
    let ponies: Vec<_> = v
        .iter()
        .filter(|(a, _)| a.species == Species::Horse)
        .collect();
    assert!(!chamois.is_empty(), "chamois in the mountains: {n}");
    assert!(!ponies.is_empty(), "ponies on the moor: {n}");
    // (They roam a little from where they appeared: the line is the cells', 64 m wide.)
    assert!(
        chamois.iter().all(|(_, p)| p.x < 30.0),
        "chamois only up high: {n}"
    );
    assert!(
        ponies.iter().all(|(_, p)| p.x > -30.0),
        "ponies only on the moor: {n}"
    );
    assert!(
        ponies
            .iter()
            .all(|(a, _)| a.scale < 0.8 && a.skittishness > 2.0),
        "moor ponies are small and wary: {n}"
    );

    // The steppe has its horse herds, the desert next to nothing but vultures.
    let v = two_countries(Biome::Steppe, Biome::Desert, 0.0, CoverKind::Bare);
    let n = list(&v);
    eprintln!("steppe | desert: {n}");
    assert!(
        v.iter()
            .filter(|(_, p)| p.x > 30.0)
            .all(|(a, _)| matches!(a.species, Species::Bird | Species::Rabbit | Species::Fox)),
        "nothing big in the desert: {n}"
    );
    assert!(
        v.iter()
            .any(|(a, p)| a.species == Species::Horse && p.x < 0.0),
        "wild horses on the steppe: {n}"
    );
    // In bodies of their own: the moor's ponies, the steppe's wild (Przewalski's) horses.
    assert!(
        v.iter()
            .filter(|(a, _)| a.species == Species::Horse)
            .all(|(a, _)| a.breed.as_deref() == Some("wild_horse")),
        "{n}"
    );
    assert!(
        ponies
            .iter()
            .all(|(a, _)| a.breed.as_deref() == Some("pony"))
    );

    // Goats on the Sun Road's dry hills and scrub.
    let v = two_countries(
        Biome::Mediterranean,
        Biome::DryHills,
        0.0,
        CoverKind::Heather,
    );
    let n = list(&v);
    eprintln!("mediterranean | dry hills: {n}");
    let goats = v
        .iter()
        .filter(|(a, _)| a.breed.as_deref() == Some("goat"))
        .count();
    assert!(goats > 0, "goats on the Sun Road: {n}");
}

#[test]
fn a_region_keeps_its_own_season() {
    // The downs' sheep are out in June; on downs whose season runs eight months on (February)
    // they are in.
    let summer = two_countries(Biome::Downland, Biome::Downland, 0.0, CoverKind::Turf);
    let sheep = |v: &[(Animal, DVec3)]| {
        v.iter()
            .filter(|(a, _)| a.species == Species::Sheep)
            .count()
    };
    assert!(sheep(&summer) > 0, "{}", list(&summer));
    let late = two_countries(Biome::Downland, Biome::Downland, 240.0, CoverKind::Turf);
    assert_eq!(sheep(&late), 0, "{}", list(&late));
}

#[test]
fn deer_cross_the_road_ahead_at_dusk() {
    let mut a = app();
    let focus = world(&mut a, clock(true, 19.8), true, false);
    a.world
        .resource_mut::<engine_npc::roads::NavRoads>()
        .add_road(&[DVec2::new(0.0, -400.0), DVec2::new(0.0, 400.0)]);
    let mut s = Seen::default();
    run(&mut a, 150, &mut s, focus);
    // Those set to cross: their home is across the road from where they appeared.
    let crossers: Vec<(Entity, f64)> = {
        let mut q = a.world.query::<(Entity, &Animal, &Transform, &Ambient)>();
        q.iter(&a.world)
            .filter_map(|(e, an, t, _)| {
                let home = an.home?;
                (home.x.signum() != t.translation.x.signum()).then_some((e, t.translation.x))
            })
            .collect()
    };
    assert!(
        !crossers.is_empty(),
        "some set out to cross: {}",
        census(&s)
    );
    // A minute on, most are over.
    run(&mut a, 60 * 60, &mut s, focus);
    let over = crossers
        .iter()
        .filter(|(e, x0)| {
            a.world
                .get::<Transform>(*e)
                .is_some_and(|t| t.translation.x.signum() != x0.signum())
        })
        .count();
    assert!(
        over * 2 >= crossers.len(),
        "{over} of {} crossed the road",
        crossers.len()
    );
}

#[test]
fn an_eagle_goes_up_circles_high_and_comes_down() {
    let mut a = app();
    world(&mut a, clock(true, 12.0), false, false);
    a.world.remove_resource::<AmbientLife>();
    let home = DVec3::new(60.0, 0.0, 0.0);
    let eagle = a
        .world
        .spawn((
            Transform::from_translation(home),
            Animal {
                scale: 3.4,
                soars: true,
                ..Animal::new(Species::Bird)
            },
        ))
        .id();
    let (mut top, mut wide, mut landed_after_top) = (0.0f64, 0.0f64, false);
    for k in 0..(60 * 260) {
        a.update();
        let p = a.world.get::<Transform>(eagle).unwrap().translation;
        top = top.max(p.y);
        wide = wide.max(DVec2::new(p.x - home.x, p.z - home.z).length());
        if top > 30.0 && p.y < 0.2 && k > 60 {
            landed_after_top = true;
            break;
        }
    }
    assert!(top > 30.0, "up high: {top:.1} m");
    assert!(wide > 25.0, "circling wide: {wide:.1} m");
    assert!(landed_after_top, "and down again");
}
