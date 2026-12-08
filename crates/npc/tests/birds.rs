//! Each kind of bird's own ways: a heron goes up far ahead of a walker and flies off low to
//! stand somewhere else along the water, while small birds let them close; mallards sit and
//! paddle on the water, go straight up off it and come back down onto it; a grouse sits
//! tight until almost trodden on, then whirrs off low and far.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::BirdFlight;
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{
    AnimalCall, Ground, GroundQuery, GroundSample, SurfaceId, Water, WaterQuery, WaterSample,
    WorldPlugin,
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

/// A long pond along X: open water 1.2 m deep for |z| < 10, shelving to nothing at |z| = 14.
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

/// The pond's bed: the ground under the water, level with it beyond the banks.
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

fn pond(app: &mut App) {
    app.world.insert_resource(Water(Arc::new(Pond)));
    app.world.insert_resource(Ground(Arc::new(PondBed)));
}

fn bird(app: &mut App, breed: &str, at: DVec3, herd: u32) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                breed: (!breed.is_empty()).then(|| breed.to_string()),
                scale: match breed {
                    "heron" => 3.0,
                    "mallard" => 1.5,
                    "grouse" => 1.3,
                    _ => 1.0,
                },
                ..Animal::new(Species::Bird)
            },
            Herd(herd),
        ))
        .id()
}

fn state(app: &App, e: Entity) -> AnimalState {
    app.world.get::<AnimalMind>(e).unwrap().state
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(d: DVec3) -> f64 {
    DVec2::new(d.x, d.z).length()
}

fn walker(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Walk,
                ..Default::default()
            },
        ))
        .id()
}

/// One step (1/60 s) of a walk toward `to` at 1.4 m/s.
fn walk(app: &mut App, who: Entity, to: DVec3) {
    let at = pos(app, who);
    let d = DVec3::new(to.x - at.x, 0.0, to.z - at.z);
    let v = if d.length() > 0.5 {
        d.normalize() * 1.4
    } else {
        DVec3::ZERO
    };
    app.world.get_mut::<Transform>(who).unwrap().translation += v / 60.0;
    app.world.get_mut::<LocomotionState>(who).unwrap().velocity = v.as_vec3();
}

fn calls(app: &App) -> Vec<AnimalCall> {
    let msgs = app.world.resource::<Messages<AnimalCall>>();
    let mut cursor = msgs.get_cursor();
    cursor.read(msgs).cloned().collect()
}

#[test]
fn a_heron_goes_up_far_ahead_of_a_walker_and_flies_off_low_along_the_water() {
    let mut a = app();
    pond(&mut a);
    // A heron in the shallows by the bank; a few starlings on the bank further on.
    let heron = bird(&mut a, "heron", DVec3::new(0.0, 0.0, 12.6), 1);
    let starlings: Vec<Entity> = (0..5)
        .map(|k| bird(&mut a, "", DVec3::new(40.0 + k as f64, 0.0, 18.0), 2))
        .collect();
    a.update_n(120);
    assert_eq!(state(&a, heron), AnimalState::Perched);
    let start = pos(&a, heron);
    // Someone walks along the bank toward them.
    let who = walker(&mut a, DVec3::new(-120.0, 0.0, 18.0));
    let goal = DVec3::new(80.0, 0.0, 18.0);
    let mut heron_went = None;
    let mut starlings_went = None;
    let mut highest = 0.0f64;
    let mut croaked = false;
    for _ in 0..60 * 150 {
        walk(&mut a, who, goal);
        a.update();
        let me = pos(&a, who);
        if heron_went.is_none() && state(&a, heron) == AnimalState::Flying {
            heron_went = Some(flat(me - start));
        }
        if heron_went.is_some() && state(&a, heron) == AnimalState::Flying {
            highest = highest.max(pos(&a, heron).y);
        }
        croaked |= calls(&a)
            .iter()
            .any(|c| c.species == "heron" && c.call == "croak");
        if starlings_went.is_none()
            && starlings
                .iter()
                .any(|&s| state(&a, s) == AnimalState::Flying)
        {
            starlings_went = Some(flat(me - pos(&a, starlings[0])));
        }
    }
    let heron_went = heron_went.expect("the heron went up");
    let starlings_went = starlings_went.expect("the starlings went up");
    let settled = pos(&a, heron);
    let moved = flat(settled - start);
    eprintln!(
        "heron up at {heron_went:.0} m, starlings at {starlings_went:.0} m; heron flew {moved:.0} m, \
         at most {highest:.1} m up, now {:?}",
        state(&a, heron)
    );
    assert!(
        heron_went > 35.0,
        "the heron goes far ahead: {heron_went:.0} m"
    );
    assert!(
        starlings_went < 16.0,
        "small birds let you close: {starlings_went:.0} m"
    );
    assert!(croaked, "the heron croaks as it goes up");
    assert!(highest < 12.0, "it flies off low: {highest:.1} m");
    assert_eq!(state(&a, heron), AnimalState::Perched, "and stands again");
    assert!(moved > 60.0, "somewhere else: {moved:.0} m off");
    // By the water, not out in a field.
    assert!(
        settled.z.abs() < 20.0,
        "by the water again: {:.1} m from the middle",
        settled.z
    );
}

#[test]
fn mallards_paddle_on_the_water_and_come_back_down_onto_it() {
    let mut a = app();
    pond(&mut a);
    let ducks: Vec<Entity> = (0..5)
        .map(|k| bird(&mut a, "mallard", DVec3::new(k as f64 * 1.5, 0.0, -2.0), 3))
        .collect();
    let mut moved = 0.0f64;
    let start: Vec<DVec3> = ducks.iter().map(|&d| pos(&a, d)).collect();
    a.update_n(60 * 30);
    for (k, &d) in ducks.iter().enumerate() {
        let p = pos(&a, d);
        moved = moved.max(flat(p - start[k]));
        assert_eq!(state(&a, d), AnimalState::Perched);
        assert!(a.world.get::<BirdFlight>(d).unwrap().afloat, "on the water");
        assert!(p.y.abs() < 0.05, "at the surface: {:.2}", p.y);
        assert!(p.z.abs() < 10.5, "on open water: z {:.1}", p.z);
    }
    assert!(moved > 0.5, "paddling about: {moved:.2} m");
    // A gunshot on the bank: straight up off the water.
    a.world.write_message(engine_world::NoiseEvent {
        position: DVec3::new(0.0, 1.0, 20.0),
        radius: 90.0,
        source: None,
    });
    let mut quacked = false;
    for _ in 0..30 {
        a.update();
        quacked |= calls(&a)
            .iter()
            .any(|c| c.species == "mallard" && c.call == "quack");
    }
    let up: Vec<f64> = ducks.iter().map(|&d| pos(&a, d).y).collect();
    let across: f64 = ducks
        .iter()
        .zip(&start)
        .map(|(&d, s)| flat(pos(&a, d) - *s))
        .fold(0.0, f64::max);
    eprintln!("half a second after the shot: heights {up:.1?}, quacked {quacked}");
    assert!(quacked, "they quack as they go");
    assert!(
        up.iter().all(|&y| y > 1.5),
        "straight up off the water: {up:.1?} ({across:.1} m across)"
    );
    // Back down onto the water once it is quiet.
    a.update_n(60 * 50);
    let down = ducks
        .iter()
        .filter(|&&d| {
            state(&a, d) == AnimalState::Perched && a.world.get::<BirdFlight>(d).unwrap().afloat
        })
        .count();
    eprintln!("{down} of {} back on the water", ducks.len());
    assert!(down >= 4, "back on the water: {down}");
}

#[test]
fn a_grouse_sits_tight_until_almost_trodden_on_then_whirrs_off_low() {
    let mut a = app();
    let grouse = bird(&mut a, "grouse", DVec3::ZERO, 4);
    a.update_n(60);
    let who = walker(&mut a, DVec3::new(-60.0, 0.0, 0.3));
    let mut went = None;
    let mut crouched = false;
    let mut highest = 0.0f64;
    for _ in 0..60 * 120 {
        walk(&mut a, who, DVec3::new(30.0, 0.0, 0.3));
        a.update();
        let d = flat(pos(&a, who) - DVec3::ZERO);
        if went.is_none() {
            if state(&a, grouse) == AnimalState::Flying {
                went = Some(d);
            } else if d < 20.0
                && a.world.get::<AnimalMind>(grouse).unwrap().danger
                    >= engine_npc::birds::ALERT_DANGER
            {
                crouched = true;
            }
        } else if state(&a, grouse) == AnimalState::Flying {
            highest = highest.max(pos(&a, grouse).y);
        }
    }
    let went = went.expect("it went up in the end");
    let far = flat(pos(&a, grouse));
    eprintln!(
        "grouse up at {went:.1} m, at most {highest:.1} m up, settled {far:.0} m off, {:?}",
        state(&a, grouse)
    );
    assert!(crouched, "it saw the walker coming and sat tight");
    assert!(went < 8.0, "up only when almost trodden on: {went:.1} m");
    assert!(highest < 6.0, "low over the heather: {highest:.1} m");
    assert!(far > 80.0, "and far: {far:.0} m");
    assert_eq!(state(&a, grouse), AnimalState::Perched);
}
