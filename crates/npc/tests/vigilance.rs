//! Vigilance at grass: a deer alone looks up far more often than one in a herd, though the herd,
//! with more heads up between them, sees someone coming sooner; those on the edge of a flock watch more
//! than those in the middle; heads go up together; and a deer shut in by cover is warier.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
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
    // A still, mild morning: out at grass.
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 8.0;
        w.sun_direction = Vec3::new(0.4, 0.5, -0.4).normalize();
        w.temperature_c = 12.0;
        w.wind = Vec3::ZERO;
        w.precipitation_mm_h = 0.0;
        w.cloud_cover = 0.3;
    }
    app
}

fn herd(app: &mut App, species: Species, n: usize, at: DVec3, id: u32, spread: f64) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = spread * (k as f64).sqrt();
            app.world
                .spawn((
                    Transform::from_translation(at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)),
                    Animal {
                        range: 25.0,
                        ..Animal::new(species)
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

fn grazing(m: &AnimalMind) -> bool {
    m.state == AnimalState::Graze
}

/// Of the time each spent grazing, the share it spent looking up.
#[derive(Default, Clone, Copy)]
struct Share {
    up: f64,
    all: f64,
}

impl Share {
    fn add(&mut self, m: &AnimalMind) {
        if grazing(m) {
            self.all += 1.0;
            self.up += f64::from(u8::from(m.head_up));
        }
    }
    fn of(&self) -> f64 {
        self.up / self.all.max(1.0)
    }
}

#[test]
fn a_deer_alone_looks_up_far_more_than_one_in_a_herd() {
    let mut a = app();
    let lone = herd(
        &mut a,
        Species::Deer,
        1,
        DVec3::new(-300.0, 0.0, 0.0),
        1,
        2.0,
    )[0];
    let deer = herd(
        &mut a,
        Species::Deer,
        12,
        DVec3::new(300.0, 0.0, 0.0),
        2,
        2.0,
    );
    a.update_n(60 * 10);
    let (mut alone, mut each, mut any) = (Share::default(), Share::default(), 0.0f64);
    let mut samples = 0.0f64;
    for k in 0..60 * 240 {
        a.update();
        if k % 10 != 0 {
            continue;
        }
        alone.add(mind(&a, lone));
        for &d in &deer {
            each.add(mind(&a, d));
        }
        let at_grass = deer.iter().filter(|&&d| grazing(mind(&a, d))).count();
        if at_grass >= 8 {
            samples += 1.0;
            any += f64::from(u8::from(deer.iter().any(|&d| mind(&a, d).head_up)));
        }
    }
    let any = any / samples.max(1.0);
    eprintln!(
        "alone it looked up {:.0}% of its time at grass ({:.0} s), in the herd each {:.0}% \
         ({:.0} s); some head up in the herd {:.0}% of the time",
        alone.of() * 100.0,
        alone.all / 6.0,
        each.of() * 100.0,
        each.all / 6.0 / 12.0,
        any * 100.0
    );
    assert!(alone.all > 600.0, "the lone deer grazed");
    assert!(
        alone.of() > 0.25,
        "alone it keeps looking up: {:.2}",
        alone.of()
    );
    assert!(
        each.of() < alone.of() * 0.55,
        "in a herd each looks up less: {:.2} against {:.2}",
        each.of(),
        alone.of()
    );
    assert!(
        any > alone.of() * 1.3,
        "but between them the herd has a head up more: {any:.2}"
    );
}

#[test]
fn a_herd_sees_someone_coming_sooner_than_a_deer_alone() {
    // Someone walks in on a grazing deer, and on a grazing herd, six times each.
    let mut lone_at = Vec::new();
    let mut herd_at = Vec::new();
    for trial in 0..6 {
        for n in [1usize, 12] {
            let mut a = app();
            let deer = herd(&mut a, Species::Deer, n, DVec3::ZERO, 1, 2.0);
            a.update_n(60 * (20 + trial * 7));
            // Once they are at grass.
            for _ in 0..60 * 120 {
                let at_grass = deer.iter().filter(|&&d| grazing(mind(&a, d))).count();
                if at_grass * 6 >= n * 5 {
                    break;
                }
                a.update();
            }
            let mid = deer.iter().map(|&d| pos(&a, d)).sum::<DVec3>() / n as f64;
            let way = trial as f64 * 1.1;
            let from = mid + DVec3::new(way.cos(), 0.0, way.sin()) * 55.0;
            // Someone walking in on them.
            let walker = a
                .world
                .spawn((
                    Transform::from_translation(from),
                    Faction::PLAYER,
                    LocomotionState {
                        mode: LocomotionMode::Walk,
                        ..Default::default()
                    },
                ))
                .id();
            let mut seen = None;
            for _ in 0..60 * 60 {
                let near = deer
                    .iter()
                    .map(|&d| pos(&a, d))
                    .min_by(|x, y| x.distance(from).total_cmp(&y.distance(from)))
                    .unwrap();
                let w = pos(&a, walker);
                let to = DVec3::new(near.x - w.x, 0.0, near.z - w.z);
                if to.length() > 2.0 {
                    a.world.get_mut::<Transform>(walker).unwrap().translation =
                        w + to.normalize() * 3.5 / 60.0;
                }
                a.update();
                if deer
                    .iter()
                    .any(|&d| matches!(mind(&a, d).state, AnimalState::Alert | AnimalState::Flee))
                {
                    let w = pos(&a, walker);
                    seen = Some(
                        deer.iter()
                            .map(|&d| DVec2::new(pos(&a, d).x - w.x, pos(&a, d).z - w.z).length())
                            .fold(f64::MAX, f64::min),
                    );
                    break;
                }
            }
            let seen = seen.expect("it saw them at last");
            if n == 1 {
                lone_at.push(seen);
            } else {
                herd_at.push(seen);
            }
        }
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    eprintln!(
        "a deer alone saw them at {lone_at:.0?} m (mean {:.1}), a herd at {herd_at:.0?} m \
         (mean {:.1})",
        mean(&lone_at),
        mean(&herd_at)
    );
    assert!(
        mean(&herd_at) > mean(&lone_at) + 2.0,
        "many eyes see it sooner"
    );
}

#[test]
fn sheep_on_the_edge_of_the_flock_watch_more_than_those_in_the_middle() {
    let mut a = app();
    let sheep = herd(&mut a, Species::Sheep, 30, DVec3::ZERO, 3, 1.6);
    a.update_n(60 * 10);
    let (mut edge, mut middle) = (Share::default(), Share::default());
    for k in 0..60 * 300 {
        a.update();
        if k % 10 != 0 {
            continue;
        }
        let ps: Vec<DVec3> = sheep.iter().map(|&s| pos(&a, s)).collect();
        let mid = ps.iter().sum::<DVec3>() / ps.len() as f64;
        let mut by: Vec<(f64, Entity)> = sheep
            .iter()
            .zip(&ps)
            .map(|(&s, p)| (DVec2::new(p.x - mid.x, p.z - mid.z).length(), s))
            .collect();
        by.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (i, (_, s)) in by.iter().enumerate() {
            if i < 10 {
                middle.add(mind(&a, *s));
            } else if i >= 20 {
                edge.add(mind(&a, *s));
            }
        }
    }
    eprintln!(
        "on the edge the sheep looked up {:.1}% of their time at grass, in the middle {:.1}%",
        edge.of() * 100.0,
        middle.of() * 100.0
    );
    assert!(edge.all > 3000.0 && middle.all > 3000.0, "they grazed");
    assert!(
        edge.of() > middle.of() * 1.25,
        "the edge watches more: {:.3} against {:.3}",
        edge.of(),
        middle.of()
    );
}

#[test]
fn heads_go_up_together() {
    let mut a = app();
    let deer = herd(&mut a, Species::Deer, 12, DVec3::ZERO, 4, 1.8);
    a.update_n(60 * 10);
    // How often two grazing neighbours have their heads up at once, against how often they
    // would if each looked up on its own.
    let (mut up, mut pairs, mut both, mut looks) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for k in 0..60 * 300 {
        a.update();
        if k % 15 != 0 {
            continue;
        }
        let at_grass: Vec<(DVec3, bool)> = deer
            .iter()
            .filter(|&&d| grazing(mind(&a, d)))
            .map(|&d| (pos(&a, d), mind(&a, d).head_up))
            .collect();
        for (i, x) in at_grass.iter().enumerate() {
            looks += 1.0;
            up += f64::from(u8::from(x.1));
            for y in &at_grass[i + 1..] {
                if x.0.distance(y.0) < 15.0 {
                    pairs += 1.0;
                    both += f64::from(u8::from(x.1 && y.1));
                }
            }
        }
    }
    let p = up / looks.max(1.0);
    let together = both / pairs.max(1.0);
    eprintln!(
        "each looked up {:.1}% of the time; two neighbours at once {:.2}%, against {:.2}% if \
         each looked up on its own",
        p * 100.0,
        together * 100.0,
        p * p * 100.0
    );
    assert!(pairs > 5000.0, "the herd grazed together: {pairs}");
    assert!(together > p * p * 1.3, "heads go up together");
}

#[test]
fn a_deer_shut_in_by_cover_is_warier_than_one_in_the_open() {
    let mut a = app();
    // A glade: a ring of thicket 10 m out round one deer; another out in the open.
    let glade = DVec3::new(-200.0, 0.0, 0.0);
    for k in 0..16 {
        let ang = k as f64 / 16.0 * std::f64::consts::TAU;
        let c = glade + DVec3::new(ang.cos() * 11.0, 1.5, ang.sin() * 11.0);
        a.world.spawn((
            Transform::from_translation(c),
            Collider::cuboid(Vec3::new(2.4, 1.5, 2.4)),
        ));
    }
    let shut = a
        .world
        .spawn((
            Transform::from_translation(glade),
            Animal {
                range: 4.0,
                ..Animal::new(Species::Deer)
            },
            Herd(5),
        ))
        .id();
    let open = herd(
        &mut a,
        Species::Deer,
        1,
        DVec3::new(200.0, 0.0, 0.0),
        6,
        1.0,
    )[0];
    a.world.get_mut::<Animal>(open).unwrap().range = 4.0;
    a.update_n(60 * 10);
    let (mut in_glade, mut in_open) = (Share::default(), Share::default());
    for k in 0..60 * 240 {
        a.update();
        if k % 10 == 0 {
            in_glade.add(mind(&a, shut));
            in_open.add(mind(&a, open));
        }
    }
    eprintln!(
        "in the glade it looked up {:.0}% of its time at grass, in the open {:.0}%",
        in_glade.of() * 100.0,
        in_open.of() * 100.0
    );
    assert!(in_glade.all > 600.0 && in_open.all > 600.0, "both grazed");
    assert!(
        in_glade.of() > in_open.of() * 1.2,
        "shut in by cover, warier: {:.2} against {:.2}",
        in_glade.of(),
        in_open.of()
    );
}

#[test]
fn a_rook_alone_looks_up_more_than_one_in_a_flock() {
    let mut a = app();
    let bird = |a: &mut App, at: DVec3, herd: u32| {
        a.world
            .spawn((
                Transform::from_translation(at),
                Animal {
                    breed: Some("rook".into()),
                    scale: 1.7,
                    ..Animal::new(Species::Bird)
                },
                Herd(herd),
            ))
            .id()
    };
    let lone = bird(&mut a, DVec3::new(-200.0, 0.0, 0.0), 1);
    let flock: Vec<Entity> = (0..16)
        .map(|k| {
            let ang = k as f64 * 2.4;
            let r = 0.9 * (k as f64).sqrt();
            bird(
                &mut a,
                DVec3::new(200.0 + ang.cos() * r, 0.0, ang.sin() * r),
                2,
            )
        })
        .collect();
    a.update_n(60 * 5);
    let on_ground = |m: &AnimalMind| m.state == AnimalState::Perched;
    let (mut alone, mut each) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64));
    for k in 0..60 * 180 {
        a.update();
        if k % 10 != 0 {
            continue;
        }
        let m = mind(&a, lone);
        if on_ground(m) {
            alone.0 += 1.0;
            alone.1 += f64::from(u8::from(m.head_up));
        }
        for &b in &flock {
            let m = mind(&a, b);
            if on_ground(m) {
                each.0 += 1.0;
                each.1 += f64::from(u8::from(m.head_up));
            }
        }
    }
    let (alone, each) = (alone.1 / alone.0.max(1.0), each.1 / each.0.max(1.0));
    eprintln!(
        "a rook alone looked up {:.0}% of its time feeding, one in a flock {:.0}%",
        alone * 100.0,
        each * 100.0
    );
    assert!(alone > 0.15, "alone it keeps looking up: {alone:.2}");
    assert!(
        each < alone * 0.6,
        "in a flock each looks up less: {each:.2}"
    );
}
