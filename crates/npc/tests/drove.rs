//! Droves: a working dog walks a flock down the road (Strömbom's shepherding model), brings a
//! straggler back in, keeps the flock on the lane, and the flock parts round someone standing
//! in the road; ambient life sends droves down the farm roads of sheep country.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::drove::{DriveMode, Drove, Droven, LANE_M, Shepherd};
use engine_npc::habitat::AmbientLife;
use engine_npc::roads::NavRoads;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::{
    Biome, BiomeMap, BiomeQuery, BiomeSample, CoverCell, CoverKind, GameClock, GroundCover,
    LocomotionState, SimulationFocus, WorldPlugin,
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
    // A farm road along +X.
    app.world
        .resource_mut::<NavRoads>()
        .add_road(&[DVec2::new(-300.0, 0.0), DVec2::new(700.0, 0.0)]);
    app
}

const FLOCK: u32 = 0x8000_0123;

/// A flock of `n` on the road about the origin, the dog behind it, going +X; `stray` puts one
/// sheep out in the field.
fn drove(app: &mut App, n: u32, stray: Option<DVec3>) -> (Entity, Vec<Entity>) {
    let dog = app
        .world
        .spawn((
            Transform::from_xyz(-16.0, 0.0, 1.0),
            Animal::new(Species::Dog),
            Drove::new(FLOCK, DVec2::X, 400.0),
        ))
        .id();
    let mut sheep = Vec::new();
    for i in 0..n {
        let p = stray.filter(|_| i == 0).unwrap_or(DVec3::new(
            -(i as f64 % 6.0) * 1.6,
            0.0,
            ((i / 6) as f64 - 1.5) * 1.4,
        ));
        sheep.push(
            app.world
                .spawn((
                    Transform::from_translation(p),
                    Animal::new(Species::Sheep),
                    Herd(FLOCK),
                    Droven::new(dog, Vec3::X, 0x5eed ^ (i as u64 * 0x9e37_79b9)),
                ))
                .id(),
        );
    }
    (dog, sheep)
}

fn spots(app: &App, sheep: &[Entity]) -> Vec<DVec3> {
    sheep
        .iter()
        .filter_map(|e| app.world.get::<Transform>(*e).map(|t| t.translation))
        .collect()
}

fn middle(p: &[DVec3]) -> DVec3 {
    p.iter().copied().sum::<DVec3>() / p.len() as f64
}

fn spread(p: &[DVec3]) -> f64 {
    let m = middle(p);
    p.iter()
        .map(|q| DVec2::new(q.x - m.x, q.z - m.z).length())
        .fold(0.0, f64::max)
}

#[test]
fn a_dog_walks_the_flock_down_the_road() {
    let mut a = app();
    let (dog, sheep) = drove(&mut a, 20, None);
    let start = middle(&spots(&a, &sheep));
    let mut widest = 0.0f64;
    let mut off_lane = 0.0f64;
    let mut modes = Vec::new();
    for f in 0..60 * 75 {
        a.update();
        if f % 30 == 0 {
            let p = spots(&a, &sheep);
            widest = widest.max(spread(&p));
            off_lane = off_lane.max(p.iter().map(|q| q.z.abs()).fold(0.0, f64::max));
            let m = a.world.get::<Drove>(dog).unwrap().mode;
            if !modes.contains(&m) {
                modes.push(m);
            }
        }
    }
    let p = spots(&a, &sheep);
    let end = middle(&p);
    let went = end.x - start.x;
    eprintln!(
        "flock went {went:.1} m, widest {widest:.1} m, off the lane {off_lane:.1} m, modes {:?}",
        modes
    );
    // Driven at a sheep's walk (about a meter a second), for a minute and a quarter.
    assert!(went > 40.0, "the flock went on down the road: {went:.1} m");
    assert!(went < 140.0, "at a walk, not a run: {went:.1} m");
    assert!(widest < 16.0, "the flock kept together: {widest:.1} m");
    assert!(
        off_lane < LANE_M as f64 + 3.0,
        "and on the lane: {off_lane:.1} m off the road"
    );
    // The dog behind them, not in front.
    let d = a.world.get::<Transform>(dog).unwrap().translation;
    assert!(
        d.x < end.x,
        "the dog drives from behind ({:.1} vs {:.1})",
        d.x,
        end.x
    );
    // Not one bitten.
    for e in &sheep {
        assert_ne!(
            a.world.get::<AnimalMind>(*e).unwrap().state,
            AnimalState::Dead
        );
    }
}

#[test]
fn a_straggler_is_brought_back_in() {
    let mut a = app();
    let (dog, sheep) = drove(&mut a, 16, Some(DVec3::new(-4.0, 0.0, 26.0)));
    let mut modes = Vec::new();
    let mut gathered_at = None;
    for f in 0..60 * 60 {
        a.update();
        let m = a.world.get::<Drove>(dog).unwrap().mode;
        if !modes.contains(&m) {
            modes.push(m);
        }
        if gathered_at.is_none() && f % 15 == 0 {
            let p = spots(&a, &sheep);
            let m = middle(&p);
            let d = DVec2::new(p[0].x - m.x, p[0].z - m.z).length();
            if d < 7.0 && p[0].z.abs() < LANE_M as f64 + 3.0 {
                gathered_at = Some(f as f64 / 60.0);
            }
        }
    }
    eprintln!("modes {modes:?}, straggler back after {gathered_at:?} s");
    assert!(
        modes.contains(&DriveMode::Collect),
        "the dog went for the straggler: {modes:?}"
    );
    assert!(
        modes.contains(&DriveMode::Flank),
        "round the flock, not through it: {modes:?}"
    );
    assert!(gathered_at.is_some(), "the straggler was brought back in");
}

#[test]
fn the_flock_parts_round_someone_in_the_road() {
    let mut a = app();
    let (_, sheep) = drove(&mut a, 20, None);
    let person = DVec3::new(30.0, 0.0, 0.5);
    a.world.spawn((
        Transform::from_translation(person),
        engine_world::Faction::PLAYER,
        LocomotionState::default(),
    ));
    let mut closest = f64::INFINITY;
    for f in 0..60 * 80 {
        a.update();
        if f % 5 == 0 {
            for p in spots(&a, &sheep) {
                closest = closest.min(DVec2::new(p.x - person.x, p.z - person.z).length());
            }
        }
    }
    let p = spots(&a, &sheep);
    let past = p.iter().filter(|q| q.x > person.x + 2.0).count();
    eprintln!("closest {closest:.2} m, {past} of {} past", p.len());
    assert!(closest > 0.9, "none walked into them: {closest:.2} m");
    assert!(
        past * 2 >= p.len(),
        "the flock went on past them: {past} of {}",
        p.len()
    );
}

/// Downland everywhere: sheep country.
struct Downs;
impl BiomeQuery for Downs {
    fn sample(&self, _x: f64, _z: f64) -> Option<BiomeSample> {
        Some(BiomeSample {
            biome: Biome::Downland,
            road_m: 10.0,
            ..Default::default()
        })
    }
}

#[test]
fn droves_come_down_the_farm_roads_of_sheep_country() {
    let mut a = app();
    a.world.insert_resource(AmbientLife {
        // Every cell rolls its drove (only one is let out at a time).
        density: 30.0,
        ..Default::default()
    });
    a.world.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(85, 11.0)
    });
    a.world.insert_resource(BiomeMap::new(Arc::new(Downs)));
    let mut cover = GroundCover::around(DVec2::ZERO, 600.0, 4.0);
    cover.grid.fill(CoverCell {
        kind: CoverKind::Turf,
        height_m: 0.08,
        density: 0.9,
        ..Default::default()
    });
    a.world.insert_resource(cover);
    let focus = a
        .world
        .spawn((
            Transform::default(),
            SimulationFocus::default(),
            LocomotionState::default(),
        ))
        .id();
    for _ in 0..150 {
        a.update();
    }
    let mut dogs = a.world.query::<(Entity, &Transform, &Drove)>();
    let found: Vec<(Entity, DVec3, DVec2)> = dogs
        .iter(&a.world)
        .map(|(e, t, d)| (e, t.translation, d.heading))
        .collect();
    assert_eq!(found.len(), 1, "one drove out at a time");
    let (dog, at, heading) = found[0];
    let mut flock = a.world.query::<(&Droven, &Transform)>();
    let sheep: Vec<DVec3> = flock
        .iter(&a.world)
        .filter(|(d, _)| d.dog == dog)
        .map(|(_, t)| t.translation)
        .collect();
    let mut herders = a.world.query::<(&Shepherd, &Transform)>();
    let shepherd: Vec<DVec3> = herders
        .iter(&a.world)
        .filter(|(s, _)| s.dog == dog)
        .map(|(_, t)| t.translation)
        .collect();
    eprintln!(
        "drove: dog at {at:.0?} heading {heading:.2?}, {} sheep, shepherd {shepherd:.0?}",
        sheep.len()
    );
    assert!(sheep.len() >= 16, "a flock of sheep: {}", sheep.len());
    assert_eq!(shepherd.len(), 1, "with its shepherd");
    // On the road, clear of the walker.
    let f = a.world.get::<Transform>(focus).unwrap().translation;
    for p in &sheep {
        assert!(p.z.abs() < 4.0, "on the road: {p:.1?}");
        assert!(DVec2::new(p.x - f.x, p.z - f.z).length() > 40.0);
    }
    // The dog behind the flock, the shepherd behind the dog.
    let m = middle(&sheep);
    let back = |p: DVec3| (DVec2::new(p.x, p.z) - DVec2::new(m.x, m.z)).dot(heading);
    assert!(back(at) < -3.0, "the dog behind the flock");
    assert!(back(shepherd[0]) < back(at), "the shepherd behind the dog");
    // And they walk on.
    for _ in 0..60 * 20 {
        a.update();
    }
    let later: Vec<DVec3> = flock
        .iter(&a.world)
        .filter(|(d, _)| d.dog == dog)
        .map(|(_, t)| t.translation)
        .collect();
    let went = (DVec2::new(middle(&later).x, middle(&later).z) - DVec2::new(m.x, m.z)).dot(heading);
    assert!(went > 8.0, "the drove walks on: {went:.1} m");
}

// --- Penning: the farm dog brings the flock into its fold at dusk, lets it out in the morning.

use engine_npc::drove::{FoldDog, FoldGate, Pen};
use engine_npc::raid::{Fold, FoldInfo, Folded};
use engine_world::physics::Collider;

/// A fold 14 by 11 m, turned, its gate in its -X wall.
fn fold(app: &mut App) -> (Entity, Pen) {
    let yaw = 0.5f32;
    let at = DVec3::new(40.0, 0.0, 60.0);
    let half = Vec2::new(7.0, 5.5);
    let gate = FoldGate {
        at: Vec2::new(-7.0, 0.0),
        width: 2.6,
    };
    let e = app
        .world
        .spawn((
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
            Fold { half_extents: half },
            gate,
        ))
        .id();
    let pen = Pen::new(
        FoldInfo {
            center: at,
            yaw,
            half,
        },
        Some(&gate),
    );
    (e, pen)
}

fn clock(app: &mut App, hour: f64) {
    app.world.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(120, hour)
    });
}

/// Did any sheep cross a wall (in or out) anywhere but the gate? Each sheep's last spot.
fn through_walls(pen: &Pen, last: &mut [DVec3], now: &[DVec3]) -> usize {
    let mut bad = 0;
    for (l, p) in last.iter_mut().zip(now) {
        if pen.holds(*l, 0.0) != pen.holds(*p, 0.0) {
            let (_, side) = pen.from_gate((*l + *p) * 0.5);
            if side.abs() > pen.width * 0.5 + 0.4 {
                bad += 1;
            }
        }
        *l = *p;
    }
    bad
}

#[test]
fn the_farm_dog_pens_its_flock_at_dusk_through_the_gate() {
    let mut a = app();
    let (f, pen) = fold(&mut a);
    clock(&mut a, 19.7);
    // Out at pasture, off to one side of the gate; two behind the fold.
    let mut sheep = Vec::new();
    for i in 0..18u32 {
        let local = if i < 2 {
            Vec2::new(11.0, i as f32 * 3.0 - 1.5)
        } else {
            Vec2::new(-24.0 - (i % 4) as f32 * 1.7, 10.0 + (i / 4) as f32 * 1.6)
        };
        let mut animal = Animal::new(Species::Sheep);
        animal.range = 18.0;
        sheep.push(
            a.world
                .spawn((
                    Transform::from_translation(pen.fold.at(local)),
                    animal,
                    Herd(FLOCK),
                ))
                .id(),
        );
    }
    let dog = a
        .world
        .spawn((
            Transform::from_translation(pen.fold.at(Vec2::new(-34.0, 14.0))),
            Animal::new(Species::Dog),
            FoldDog {
                out: true,
                flock: Some(FLOCK),
                ..FoldDog::new(f, Vec2::new(-26.0, 12.0))
            },
        ))
        .id();
    // Someone standing by the gate, holding it.
    a.world.spawn((
        Transform::from_translation(pen.by_gate(2.0, -3.5)),
        engine_world::Faction::PLAYER,
        LocomotionState::default(),
    ));
    let mut last = spots(&a, &sheep);
    let mut bad = 0;
    let mut penned_at = None;
    for frame in 0..60 * 300 {
        a.update();
        let now = spots(&a, &sheep);
        bad += through_walls(&pen, &mut last, &now);
        if a.world.get::<Drove>(dog).is_none() && frame > 10 {
            penned_at = Some(frame as f32 / 60.0);
            break;
        }
    }
    let p = spots(&a, &sheep);
    let inside = p.iter().filter(|q| pen.holds(**q, 0.0)).count();
    let d = a.world.get::<Transform>(dog).unwrap().translation;
    let (dog_along, _) = pen.from_gate(d);
    eprintln!(
        "penned after {penned_at:?} s: {inside} of {} in, {bad} over a wall, dog {dog_along:.1} m out",
        sheep.len()
    );
    assert!(penned_at.is_some(), "the drove ended: {inside} in");
    assert_eq!(inside, sheep.len(), "every sheep in the fold");
    assert_eq!(bad, 0, "all in through the gate, none over the walls");
    for e in &sheep {
        assert_eq!(a.world.get::<Folded>(*e).map(|x| x.0), Some(f), "folded");
        assert!(a.world.get::<Droven>(*e).is_none(), "no longer droven");
        assert!(a.world.get::<Animal>(*e).unwrap().range < 5.0);
    }
    assert!(
        dog_along > 0.5 && !pen.holds(d, -0.5),
        "the dog stays out by the gate ({dog_along:.1} m)"
    );
    // A while later they are still in.
    for _ in 0..60 * 30 {
        a.update();
    }
    let p = spots(&a, &sheep);
    assert!(
        p.iter().all(|q| pen.holds(*q, -0.3)),
        "they stay in the fold"
    );
}

#[test]
fn the_flock_is_let_out_in_the_morning_and_taken_to_pasture() {
    let mut a = app();
    let (f, pen) = fold(&mut a);
    clock(&mut a, 7.1);
    let mut sheep = Vec::new();
    for i in 0..16u32 {
        let local = Vec2::new(-3.0 + (i % 4) as f32 * 2.0, -3.0 + (i / 4) as f32 * 2.0);
        let mut animal = Animal::new(Species::Sheep);
        animal.range = 3.0;
        animal.home = Some(pen.fold.center);
        sheep.push(
            a.world
                .spawn((
                    Transform::from_translation(pen.fold.at(local)),
                    animal,
                    Herd(FLOCK),
                    Folded(f),
                ))
                .id(),
        );
    }
    let pasture = Vec2::new(-30.0, 8.0);
    let dog = a
        .world
        .spawn((
            Transform::from_translation(pen.by_gate(4.0, -3.0)),
            Animal::new(Species::Dog),
            FoldDog::new(f, pasture),
        ))
        .id();
    let mut last = spots(&a, &sheep);
    let mut bad = 0;
    let mut out_at = None;
    let mut started = false;
    for frame in 0..60 * 240 {
        a.update();
        let now = spots(&a, &sheep);
        bad += through_walls(&pen, &mut last, &now);
        let droving = a.world.get::<Drove>(dog).is_some();
        started |= droving;
        if started && !droving {
            out_at = Some(frame as f32 / 60.0);
            break;
        }
    }
    let p = spots(&a, &sheep);
    let m = middle(&p);
    let from_pasture = (m - pen.fold.at(pasture)).length();
    let out = p.iter().filter(|q| !pen.holds(**q, -0.5)).count();
    eprintln!(
        "out after {out_at:?} s: {out} of {} out, {bad} over a wall, middle {from_pasture:.1} m from pasture",
        sheep.len()
    );
    assert!(out_at.is_some(), "the drove ended");
    assert_eq!(out, sheep.len(), "every sheep out of the fold");
    assert_eq!(bad, 0, "all out through the gate");
    assert!(from_pasture < 14.0, "at pasture: {from_pasture:.1} m off");
    for e in &sheep {
        assert!(a.world.get::<Folded>(*e).is_none());
        assert!(a.world.get::<Droven>(*e).is_none());
        assert!(a.world.get::<Animal>(*e).unwrap().range > 10.0);
    }
    assert!(a.world.get::<FoldDog>(dog).unwrap().out);
}

/// A stone fold (walls 0.5 m thick, a gap for the gate), unturned.
fn walled_fold(a: &mut App, gate: FoldGate) -> (Entity, Pen) {
    let at = DVec3::new(40.0, 0.0, 60.0);
    let half = Vec2::new(7.0, 5.5);
    let f = a
        .world
        .spawn((
            Transform::from_translation(at),
            Fold { half_extents: half },
            gate,
        ))
        .id();
    let pen = Pen::new(
        FoldInfo {
            center: at,
            yaw: 0.0,
            half,
        },
        Some(&gate),
    );
    let mut wall = |min: Vec2, max: Vec2| {
        let c = (min + max) * 0.5;
        a.world.spawn((
            Transform::from_translation(at + DVec3::new(c.x as f64, 0.6, c.y as f64)),
            Collider::cuboid(Vec3::new((max.x - min.x) * 0.5, 0.6, (max.y - min.y) * 0.5)),
        ));
    };
    // Each wall, with the gate's gap left in the one it is on.
    let t = 0.25;
    let g = pen.gate;
    let w = pen.width * 0.5;
    for (min, max, on) in [
        (
            Vec2::new(-half.x - t, -half.y - t),
            Vec2::new(half.x + t, -half.y + t),
            g.y <= -half.y + 0.01,
        ),
        (
            Vec2::new(-half.x - t, half.y - t),
            Vec2::new(half.x + t, half.y + t),
            g.y >= half.y - 0.01,
        ),
        (
            Vec2::new(-half.x - t, -half.y),
            Vec2::new(-half.x + t, half.y),
            g.x <= -half.x + 0.01,
        ),
        (
            Vec2::new(half.x - t, -half.y),
            Vec2::new(half.x + t, half.y),
            g.x >= half.x - 0.01,
        ),
    ] {
        if !on {
            wall(min, max);
        } else if pen.out.x == 0.0 {
            wall(min, Vec2::new(g.x - w, max.y));
            wall(Vec2::new(g.x + w, min.y), max);
        } else {
            wall(min, Vec2::new(max.x, g.y - w));
            wall(Vec2::new(min.x, g.y + w), max);
        }
    }
    (f, pen)
}

/// Seconds the dog spent in the fold's walls (anywhere in them but the gate's gap).
fn dog_in_walls(pen: &Pen, d: DVec3) -> f32 {
    let (_, side) = pen.from_gate(d);
    if pen.holds(d, -0.3) && side.abs() > pen.width * 0.5 {
        1.0 / 60.0
    } else {
        0.0
    }
}

/// Seconds the dog spent running round the flock straight at the fold's walls (its way to
/// where it runs cutting through them).
fn aimed_through(pen: &Pen, a: &App, dog: Entity) -> f32 {
    let d = a.world.get::<Transform>(dog).unwrap().translation;
    a.world.get::<Drove>(dog).map_or(0.0, |o| {
        if matches!(o.mode, DriveMode::Flank | DriveMode::Collect) && pen.crosses(d, o.to, 0.0) {
            1.0 / 60.0
        } else {
            0.0
        }
    })
}

#[test]
fn the_dog_runs_round_a_walled_fold_to_take_the_flock_out() {
    // The gate in the north wall, east of its middle; the pasture north; the dog waiting west
    // of the gate. Out of the gate the flock goes east, and the dog must run round it, wide
    // of the fold.
    let mut a = app();
    let (f, pen) = walled_fold(
        &mut a,
        FoldGate {
            at: Vec2::new(2.0, 5.25),
            width: 3.2,
        },
    );
    clock(&mut a, 7.1);
    let sheep: Vec<Entity> = (0..16u32)
        .map(|i| {
            let local = Vec2::new(-3.0 + (i % 4) as f32 * 2.0, -3.0 + (i / 4) as f32 * 2.0);
            let mut animal = Animal::new(Species::Sheep);
            animal.range = 3.0;
            animal.home = Some(pen.fold.center);
            a.world
                .spawn((
                    Transform::from_translation(pen.fold.at(local)),
                    animal,
                    Herd(FLOCK),
                    Folded(f),
                ))
                .id()
        })
        .collect();
    let pasture = Vec2::new(7.0, 30.0);
    let dog = a
        .world
        .spawn((
            Transform::from_translation(pen.fold.at(Vec2::new(-1.4, 6.5))),
            Animal::new(Species::Dog),
            FoldDog::new(f, pasture),
        ))
        .id();
    let mut last = spots(&a, &sheep);
    let (mut bad, mut dog_in, mut out_at, mut started) = (0, 0.0f32, None, false);
    for frame in 0..60 * 240 {
        a.update();
        let now = spots(&a, &sheep);
        bad += through_walls(&pen, &mut last, &now);
        dog_in += dog_in_walls(&pen, a.world.get::<Transform>(dog).unwrap().translation);
        dog_in += aimed_through(&pen, &a, dog);
        let droving = a.world.get::<Drove>(dog).is_some();
        started |= droving;
        if started && !droving {
            out_at = Some(frame as f32 / 60.0);
            break;
        }
    }
    let p = spots(&a, &sheep);
    let from_pasture = (middle(&p) - pen.fold.at(pasture)).length();
    eprintln!(
        "out after {out_at:?} s, {bad} over a wall, middle {from_pasture:.1} m from pasture; the \
         dog {dog_in:.1} s in the walls"
    );
    assert_eq!(
        dog_in, 0.0,
        "the dog goes round the fold, not into its walls"
    );
    assert!(out_at.is_some(), "the drove ended");
    assert_eq!(bad, 0, "all out through the gate");
    assert!(from_pasture < 14.0, "at pasture: {from_pasture:.1} m off");
}

#[test]
fn the_dog_runs_round_a_walled_fold_to_fetch_a_flock_behind_it() {
    let mut a = app();
    // The gate on the west wall; the flock out behind the fold to the east, the dog by the
    // gate: the short way round the flock runs through the fold.
    let (f, pen) = walled_fold(
        &mut a,
        FoldGate {
            at: Vec2::new(-7.0, 0.0),
            width: 2.6,
        },
    );
    clock(&mut a, 19.7);
    let sheep: Vec<Entity> = (0..12u32)
        .map(|i| {
            let local = Vec2::new(16.0 + (i % 3) as f32 * 1.6, (i / 3) as f32 * 1.6 - 2.4);
            let mut animal = Animal::new(Species::Sheep);
            animal.range = 18.0;
            a.world
                .spawn((
                    Transform::from_translation(pen.fold.at(local)),
                    animal,
                    Herd(FLOCK),
                ))
                .id()
        })
        .collect();
    let dog = a
        .world
        .spawn((
            Transform::from_translation(pen.fold.at(Vec2::new(-9.5, 0.5))),
            Animal::new(Species::Dog),
            FoldDog {
                out: true,
                flock: Some(FLOCK),
                ..FoldDog::new(f, Vec2::new(16.0, 0.0))
            },
        ))
        .id();
    let mut last = spots(&a, &sheep);
    let (mut bad, mut dog_in, mut penned_at) = (0, 0.0f32, None);
    for frame in 0..60 * 300 {
        a.update();
        let now = spots(&a, &sheep);
        bad += through_walls(&pen, &mut last, &now);
        dog_in += dog_in_walls(&pen, a.world.get::<Transform>(dog).unwrap().translation);
        dog_in += aimed_through(&pen, &a, dog);
        if a.world.get::<Drove>(dog).is_none() && frame > 10 {
            penned_at = Some(frame as f32 / 60.0);
            break;
        }
    }
    let inside = spots(&a, &sheep)
        .iter()
        .filter(|q| pen.holds(**q, 0.0))
        .count();
    eprintln!(
        "penned after {penned_at:?} s: {inside} of {} in, {bad} over a wall; the dog {dog_in:.1} s \
         in the walls",
        sheep.len()
    );
    assert_eq!(
        dog_in, 0.0,
        "the dog goes round the fold, not into its walls"
    );
    assert!(penned_at.is_some(), "the drove ended: {inside} in");
    assert_eq!(inside, sheep.len(), "every sheep in the fold");
    assert_eq!(bad, 0, "all in through the gate");
}
