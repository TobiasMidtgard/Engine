//! Animals in the weather: sheep go to the lee of a wall in wind and rain and lie down there,
//! horses stand with their rumps to a gale, horses go into a barn's shade on a hot noon, and
//! birds on the ground sit facing into the wind and hunched in the rain.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{WeatherState, WorldPlugin};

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
    // A mild morning, the sun up.
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 9.0;
        w.sun_direction = Vec3::new(0.4, 0.6, -0.4).normalize();
        w.temperature_c = 14.0;
        w.wind = Vec3::ZERO;
        w.precipitation_mm_h = 0.0;
        w.cloud_cover = 0.3;
    }
    app
}

fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

fn herd(app: &mut App, species: Species, n: usize, at: DVec3, id: u32) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 1.5 + 1.2 * (k as f64).sqrt();
            app.world
                .spawn((
                    Transform::from_translation(at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)),
                    Animal {
                        range: 30.0,
                        ..Animal::new(species)
                    },
                    Herd(id),
                ))
                .id()
        })
        .collect()
}

fn weather(app: &mut App, f: impl FnOnce(&mut WeatherState)) {
    f(&mut app.world.resource_mut::<WeatherState>());
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn state(app: &App, e: Entity) -> AnimalState {
    app.world.get::<AnimalMind>(e).unwrap().state
}

fn forward(app: &App, e: Entity) -> Vec3 {
    let f = app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z;
    Vec3::new(f.x, 0.0, f.z).normalize_or_zero()
}

#[test]
fn sheep_go_to_the_lee_of_a_wall_in_wind_and_rain_and_lie_down_there() {
    let mut a = app();
    // A drystone wall along X, 25 m north of the flock.
    solid(
        &mut a,
        DVec3::new(-18.0, 0.0, 25.0),
        DVec3::new(18.0, 1.2, 25.7),
    );
    let sheep = herd(&mut a, Species::Sheep, 12, DVec3::ZERO, 1);
    a.update_n(60 * 30);
    let calm: f64 = sheep.iter().map(|&s| pos(&a, s).z).sum::<f64>() / 12.0;
    // A gale from the north with rain, and cold.
    weather(&mut a, |w| {
        w.wind = Vec3::new(0.0, 0.0, -13.0);
        w.precipitation_mm_h = 5.0;
        w.temperature_c = 6.0;
    });
    a.update_n(60 * 150);
    let ps: Vec<DVec3> = sheep.iter().map(|&s| pos(&a, s)).collect();
    let mid = ps.iter().sum::<DVec3>() / 12.0;
    let in_lee = ps
        .iter()
        .filter(|p| (17.0..25.0).contains(&p.z) && p.x.abs() < 18.0)
        .count();
    let bunched = ps.iter().map(|p| (*p - mid).length()).fold(0.0, f64::max);
    let lying = sheep
        .iter()
        .filter(|&&s| state(&a, s) == AnimalState::Rest)
        .count();
    let tails = sheep
        .iter()
        .filter(|&&s| forward(&a, s).dot(Vec3::NEG_Z) > 0.6)
        .count();
    eprintln!(
        "calm the flock grazed at z {calm:.1}; in the storm {in_lee} of 12 in the wall's lee \
         (middle z {:.1}), all within {bunched:.1} m, {lying} lying, {tails} with their backs to it",
        mid.z
    );
    assert!(calm < 12.0, "out grazing in the calm: {calm:.1}");
    assert!(in_lee >= 10, "in the lee of the wall: {in_lee}");
    assert!(bunched < 7.0, "bunched: {bunched:.1} m");
    assert!(lying >= 7, "lying down out of it: {lying}");
    assert!(tails >= 8, "backs to the wind: {tails}");
}

#[test]
fn horses_turn_their_rumps_to_a_gale_out_in_the_open() {
    let mut a = app();
    let horses = herd(&mut a, Species::Horse, 6, DVec3::ZERO, 2);
    a.update_n(60 * 20);
    let before = horses
        .iter()
        .filter(|&&h| forward(&a, h).dot(Vec3::X) > 0.7)
        .count();
    // A dry gale blowing toward +X: not rough enough to send them looking for shelter.
    weather(&mut a, |w| w.wind = Vec3::new(9.0, 0.0, 0.0));
    let mut turned = 0usize;
    for _ in 0..60 {
        a.update_n(30);
        turned = turned.max(
            horses
                .iter()
                .filter(|&&h| forward(&a, h).dot(Vec3::X) > 0.7)
                .count(),
        );
    }
    let roamed = horses
        .iter()
        .map(|&h| pos(&a, h).length())
        .fold(0.0, f64::max);
    eprintln!(
        "before the wind {before} of 6 faced downwind; in the gale {turned}; within {roamed:.0} m"
    );
    assert!(turned >= 5, "rumps to the wind: {turned}");
    assert!(
        roamed < 40.0,
        "still at grass, not off to shelter: {roamed:.0} m"
    );
}

#[test]
fn horses_go_into_the_shade_of_a_barn_on_a_hot_noon() {
    let mut a = app();
    // A barn 10 by 10 m, 7 m high; the herd 35 m east of it.
    solid(
        &mut a,
        DVec3::new(-5.0, 0.0, -5.0),
        DVec3::new(5.0, 7.0, 5.0),
    );
    let horses = herd(&mut a, Species::Horse, 5, DVec3::new(35.0, 0.0, 0.0), 3);
    a.update_n(60 * 20);
    // Noon, hot and clear, the sun high in the east.
    weather(&mut a, |w| {
        w.time_of_day_h = 13.0;
        w.sun_direction = Vec3::new(0.55, 0.83, 0.0).normalize();
        w.temperature_c = 31.0;
        w.cloud_cover = 0.1;
    });
    a.update_n(60 * 120);
    // The shade is west of the barn, out to about 7 m from its wall.
    let shaded = horses
        .iter()
        .filter(|&&h| {
            let p = pos(&a, h);
            (-13.0..-5.0).contains(&p.x) && p.z.abs() < 5.0
        })
        .count();
    let resting = horses
        .iter()
        .filter(|&&h| state(&a, h) == AnimalState::Rest)
        .count();
    let where_: Vec<String> = horses
        .iter()
        .map(|&h| format!("{:.0?}", pos(&a, h)))
        .collect();
    eprintln!("{shaded} of 5 in the barn's shade, {resting} resting: {where_:?}");
    assert!(shaded >= 4, "in the shade: {shaded}");
    assert!(resting >= 3, "standing out the heat: {resting}");
}

#[test]
fn birds_on_the_ground_face_into_the_wind_and_sit_hunched_in_rain() {
    let mut a = app();
    let birds: Vec<Entity> = (0..6)
        .map(|k| {
            a.world
                .spawn((
                    Transform::from_translation(DVec3::new(k as f64 * 1.5, 0.0, 0.0)),
                    Animal {
                        breed: Some("gull".into()),
                        scale: 1.9,
                        ..Animal::new(Species::Bird)
                    },
                    Herd(4),
                ))
                .id()
        })
        .collect();
    a.update_n(60 * 5);
    // Wind from the south (blowing toward +Z): into it is -Z... facing where it comes from, +Z
    // is downwind, so they face -Z.
    weather(&mut a, |w| {
        w.wind = Vec3::new(0.0, 0.0, 7.0);
        w.precipitation_mm_h = 4.0;
    });
    a.update_n(60 * 20);
    let into = birds
        .iter()
        .filter(|&&b| forward(&a, b).dot(Vec3::NEG_Z) > 0.8)
        .count();
    let hunched = birds
        .iter()
        .filter(|&&b| {
            a.world
                .get::<engine_world::animation::AnimationParams>(b)
                .is_some_and(|p| p.get("lie") > 0.5)
        })
        .count();
    eprintln!("{into} of 6 face into the wind, {hunched} hunched");
    assert!(into >= 5, "facing into the wind: {into}");
    let any_params = birds.iter().any(|&b| {
        a.world
            .get::<engine_world::animation::AnimationParams>(b)
            .is_some()
    });
    if any_params {
        assert!(hunched >= 5, "hunched in the rain: {hunched}");
    }
}
