//! Red deer between the woods and the open: a herd keeps to cover by day, walks out in file at
//! dusk to open grass for the night and back into the wood at dawn; a group of stags outside
//! the rut takes its night's grass well away from the hinds'.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::{ForestCover, ForestQuery, ForestSample, WeatherState, WorldPlugin};

const JUNE: f32 = 172.0;

/// Woods east of x = 60, open grass west of it.
struct EastWoods;
impl ForestQuery for EastWoods {
    fn sample(&self, p: DVec3) -> Option<ForestSample> {
        (p.x > 60.0).then_some(ForestSample {
            density: 0.85,
            conifer: 0.3,
        })
    }
}

fn app(hour: f32, sun_y: f32) -> App {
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
    app.insert_resource(ForestCover(std::sync::Arc::new(EastWoods)));
    clock(&mut app, hour, sun_y);
    let mut w = app.world.resource_mut::<WeatherState>();
    w.day_of_year = JUNE;
    w.temperature_c = 14.0;
    w.wind = Vec3::ZERO;
    w.precipitation_mm_h = 0.0;
    w.cloud_cover = 0.3;
    app
}

fn clock(app: &mut App, hour: f32, sun_y: f32) {
    let mut w = app.world.resource_mut::<WeatherState>();
    w.time_of_day_h = hour;
    w.sun_direction = Vec3::new(0.6, sun_y, -0.4).normalize();
}

/// A herd of `n` red deer round `at`, all hinds or all stags.
fn herd(app: &mut App, at: DVec3, n: usize, stags: bool, id: u32) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 1.5 + 1.3 * k as f64;
            app.world
                .spawn((
                    Transform::from_translation(at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)),
                    Animal {
                        male: stags,
                        range: 50.0,
                        ..Animal::new(Species::Deer)
                    },
                    Herd(id),
                ))
                .id()
        })
        .collect()
}

fn mind(app: &App, e: Entity) -> &AnimalMind {
    app.world.get::<AnimalMind>(e).unwrap()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn in_wood(app: &App, deer: &[Entity]) -> usize {
    deer.iter().filter(|&&d| pos(app, d).x > 60.0).count()
}

#[test]
fn a_herd_keeps_to_the_wood_by_day_and_goes_out_to_the_open_at_dusk_in_file() {
    let mut a = app(11.0, 0.7);
    let hinds = herd(&mut a, DVec3::new(70.0, 0.0, 0.0), 5, false, 1);
    a.update_n(60 * 240);
    let wood_by_day = in_wood(&a, &hinds);
    let cover = hinds.iter().find_map(|&h| mind(&a, h).lair());
    eprintln!("by day: {wood_by_day} of 5 in the wood; cover {cover:.0?}");
    assert_eq!(wood_by_day, 5, "in the wood by day");
    assert!(
        cover.is_some_and(|c| c.x > 60.0),
        "its cover is in the wood"
    );

    // Dusk: out to the open, in file.
    clock(&mut a, 20.8, 0.05);
    let (mut gaps, mut moving_samples) = (Vec::new(), 0);
    for i in 0..60 * 480 {
        a.update();
        if i % 30 != 0 {
            continue;
        }
        let walking: Vec<Entity> = hinds
            .iter()
            .copied()
            .filter(|&h| {
                mind(&a, h).state == AnimalState::Wander
                    && a.world
                        .get::<engine_world::locomotion::LocomotionState>(h)
                        .is_some_and(|l| l.velocity.length() > 0.6)
            })
            .collect();
        if walking.len() >= 4 {
            moving_samples += 1;
            for &h in &walking {
                let p = pos(&a, h);
                let near = hinds
                    .iter()
                    .filter(|&&o| o != h)
                    .map(|&o| flat(pos(&a, o), p))
                    .fold(f64::MAX, f64::min);
                gaps.push(near);
            }
        }
    }
    let field = hinds.iter().find_map(|&h| mind(&a, h).night_field());
    let out = hinds.len() - in_wood(&a, &hinds);
    gaps.sort_by(f64::total_cmp);
    let median = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    let spread = field.map_or(f64::MAX, |f| {
        hinds
            .iter()
            .map(|&h| flat(pos(&a, h), f))
            .fold(0.0, f64::max)
    });
    eprintln!(
        "at dusk: {out} of 5 out in the open; field {field:.0?}, all within {spread:.0} m of it; \
         walking {moving_samples} samples, median gap to the nearest {median:.1} m"
    );
    let f = field.expect("a field for the night");
    assert!(f.x < 50.0, "the field is open ground: {f:.0?}");
    assert!(
        flat(f, cover.unwrap()) > 100.0,
        "out away from the wood's edge"
    );
    assert_eq!(out, 5, "all out in the open");
    assert!(
        spread < 85.0,
        "on their field (its range is 50 m): {spread:.0} m"
    );
    assert!(moving_samples > 10, "they walked out together");
    assert!((1.5..6.0).contains(&median), "in file: {median:.1} m");

    // Dawn: back into the wood.
    clock(&mut a, 5.0, 0.05);
    a.update_n(60 * 480);
    let back = in_wood(&a, &hinds);
    eprintln!("at dawn: {back} of 5 back in the wood");
    assert_eq!(back, 5, "back in the wood by morning");
}

#[test]
fn stags_take_their_nights_grass_well_away_from_the_hinds() {
    let mut a = app(11.0, 0.7);
    let hinds = herd(&mut a, DVec3::new(75.0, 0.0, 0.0), 4, false, 1);
    let stags = herd(&mut a, DVec3::new(90.0, 0.0, 60.0), 3, true, 2);
    a.update_n(60 * 120);
    clock(&mut a, 20.8, 0.05);
    a.update_n(60 * 420);
    let hf = hinds.iter().find_map(|&h| mind(&a, h).night_field());
    let sf = stags.iter().find_map(|&s| mind(&a, s).night_field());
    let (Some(hf), Some(sf)) = (hf, sf) else {
        panic!("both out: hinds {hf:?}, stags {sf:?}");
    };
    let apart = flat(hf, sf);
    let nearest = stags
        .iter()
        .flat_map(|&s| hinds.iter().map(move |&h| (s, h)))
        .map(|(s, h)| flat(pos(&a, s), pos(&a, h)))
        .fold(f64::MAX, f64::min);
    eprintln!(
        "hinds' field {hf:.0?}, stags' {sf:.0?}: {apart:.0} m apart; nearest stag to a hind \
         {nearest:.0} m"
    );
    assert!(sf.x < 60.0 && hf.x < 60.0, "both out on open ground");
    assert!(apart > 250.0, "apart: {apart:.0} m");
    assert!(nearest > 150.0, "they keep apart: {nearest:.0} m");
}
