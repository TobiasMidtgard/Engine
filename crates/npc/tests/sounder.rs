//! Wild boar by day and night: a sounder lies up through the day in the thickest cover round
//! it and comes back to that bed; it is out from dusk; on a warm night it goes down to the
//! water to wallow, and each rubs the mud off on a tree after.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{
    AnimalCall, Ground, GroundQuery, GroundSample, SurfaceId, Water, WaterQuery, WaterSample,
    WeatherState, WorldPlugin,
};

fn app(hour: f32, sun_y: f32, temperature_c: f32) -> App {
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
    clock(&mut app, hour, sun_y);
    let mut w = app.world.resource_mut::<WeatherState>();
    w.temperature_c = temperature_c;
    w.day_of_year = 200.0;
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

/// A sounder of `n` round `at`.
fn sounder(app: &mut App, at: DVec3, n: usize, herd: u32) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 1.5 + 0.8 * k as f64;
            app.world
                .spawn((
                    Transform::from_translation(at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)),
                    Animal::new(Species::Boar),
                    Herd(herd),
                ))
                .id()
        })
        .collect()
}

/// Trunks 3 m apart over x0..x1, z0..z1.
fn wood(app: &mut App, x: (f64, f64), z: (f64, f64), gap: f64) {
    let mut px = x.0;
    let mut i = 0;
    while px <= x.1 {
        let mut pz = z.0;
        while pz <= z.1 {
            let jitter = if i % 2 == 0 { 0.5 } else { -0.5 };
            app.world.spawn((
                Transform::from_translation(DVec3::new(px + jitter, 3.0, pz)),
                Collider::capsule(0.22, 2.8),
            ));
            pz += gap;
            i += 1;
        }
        px += gap;
    }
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

#[test]
fn a_sounder_lies_up_by_day_in_the_thickest_cover_and_comes_back_to_it() {
    let mut a = app(9.0, 0.6, 14.0);
    // A wood 60 m off across open grass.
    wood(&mut a, (60.0, 90.0), (-15.0, 15.0), 3.0);
    let s = sounder(&mut a, DVec3::ZERO, 4, 3);
    a.update_n(60 * 240);
    let resting = s
        .iter()
        .filter(|&&b| mind(&a, b).state == AnimalState::Rest)
        .count();
    let in_wood = s
        .iter()
        .filter(|&&b| (58.0..92.0).contains(&pos(&a, b).x) && pos(&a, b).z.abs() < 17.0)
        .count();
    let lair = mind(&a, s[0]).lair().expect("its leader chose a bed");
    eprintln!("by day: {resting} of 4 lying up, {in_wood} in the wood; the bed at {lair:.1?}");
    assert!(resting >= 3, "lying up by day: {resting}");
    assert!(
        in_wood >= 3,
        "in the wood, not on the open grass nearer: {in_wood}"
    );

    // Out at dusk.
    clock(&mut a, 19.5, 0.05);
    a.update_n(60 * 60);
    let up = s
        .iter()
        .filter(|&&b| mind(&a, b).state != AnimalState::Rest)
        .count();
    eprintln!("at dusk {up} of 4 up");
    assert!(up >= 3, "out at dusk: {up}");

    // The next day it lies up in the same place.
    a.update_n(60 * 120);
    {
        let mut w = a.world.resource_mut::<WeatherState>();
        w.day_of_year += 1.0;
    }
    clock(&mut a, 9.0, 0.6);
    a.update_n(60 * 240);
    let again = mind(&a, s[0]).lair().unwrap();
    eprintln!(
        "the next day's bed {:.1} m from the first",
        flat(again, lair)
    );
    assert!(flat(again, lair) < 1.0, "back to the same bed");
    let resting = s
        .iter()
        .filter(|&&b| mind(&a, b).state == AnimalState::Rest && flat(pos(&a, b), lair) < 6.0)
        .count();
    assert!(resting >= 3, "lying up there again: {resting}");
}

/// A long pond along X: open water for |z| < 10, shelving to nothing at |z| = 14.
struct Pond;
impl WaterQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        let z = p.z.abs() as f32;
        let depth = if z < 10.0 {
            1.2
        } else {
            1.2 * (14.0 - z) / 4.0
        };
        (depth > 0.0 && p.x.abs() < 400.0).then_some(WaterSample {
            surface_height: 0.0,
            depth,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

struct PondBed;
impl GroundQuery for PondBed {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        Some(GroundSample {
            height: -(Pond.sample(p).map_or(0.0, |s| s.depth) as f64),
            normal: Vec3::Y,
            surface: SurfaceId(3),
        })
    }
}

/// A night by a pond with a row of trees along its bank, and four sounders feeding up the
/// field from it: how many boar wallowed at the water's edge, how many rubbed on a tree after,
/// and how far one went back and forth along the bark.
fn night_by_the_pond(temperature_c: f32) -> (usize, usize, f64) {
    let mut a = app(21.5, -0.3, temperature_c);
    a.world.insert_resource(Water(Arc::new(Pond)));
    a.world.insert_resource(Ground(Arc::new(PondBed)));
    wood(&mut a, (-90.0, 90.0), (21.0, 21.0), 6.0);
    let s: Vec<Entity> = (0..4)
        .flat_map(|k| {
            sounder(
                &mut a,
                DVec3::new(-60.0 + 40.0 * k as f64, 0.0, 38.0),
                4,
                3 + k,
            )
        })
        .collect();
    let mut wallowed = vec![false; s.len()];
    let mut rubbed = vec![false; s.len()];
    let mut stroke = vec![(f64::MAX, f64::MIN); s.len()];
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let (mut wallow_calls, mut rub_calls) = (0, 0);
    for _ in 0..60 * 900 {
        a.update();
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        for c in cursor.read(msgs) {
            if s.contains(&c.entity) {
                wallow_calls += (c.call == "wallow") as usize;
                rub_calls += (c.call == "rub") as usize;
            }
        }
        for (k, &b) in s.iter().enumerate() {
            let m = mind(&a, b);
            let p = pos(&a, b);
            if m.wallowing() && (8.0..17.0).contains(&p.z.abs()) {
                wallowed[k] = true;
            }
            if let Some(t) = m.rubbing()
                && wallowed[k]
                && flat(p, t) < 1.3
            {
                rubbed[k] = true;
                stroke[k] = (stroke[k].0.min(p.x), stroke[k].1.max(p.x));
            }
        }
    }
    let w = wallowed.iter().filter(|&&w| w).count();
    let r = rubbed.iter().filter(|&&r| r).count();
    let along = stroke
        .iter()
        .filter(|s| s.1 > s.0)
        .map(|s| s.1 - s.0)
        .fold(0.0, f64::max);
    eprintln!(
        "at {temperature_c} °C: {w} of 16 wallowed at the water's edge, {r} rubbed on a tree \
         after, strokes along the bark up to {along:.2} m; {wallow_calls} wallow and \
         {rub_calls} rub calls"
    );
    // Audio hears each wallow and each rub begin, once.
    assert!(
        wallow_calls >= w,
        "a call as each wallows: {wallow_calls} for {w}"
    );
    assert!(rub_calls >= r, "a call as each rubs: {rub_calls} for {r}");
    (w, r, along)
}

#[test]
fn sounders_wallow_on_a_warm_night_then_rub_on_a_tree() {
    let (wallowed, rubbed, along) = night_by_the_pond(24.0);
    let (cool, _, _) = night_by_the_pond(6.0);
    assert!(wallowed >= 8, "they wallow: {wallowed} of 16");
    assert!(
        rubbed >= wallowed * 2 / 3,
        "and rub on a tree after: {rubbed}"
    );
    assert!(along > 0.15, "back and forth along the bark: {along:.2} m");
    assert!(
        cool < wallowed,
        "fewer on a cool night: {cool} against {wallowed}"
    );
}
