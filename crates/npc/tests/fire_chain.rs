//! A bucket chain (RPG fire): when a barn catches by the yard, enough villagers fetch water from
//! the one well that they stand in a line from it to the fire instead of each running there and
//! back. The full buckets go up the line hand to hand, the last one throws, and the children
//! carry the empties back to the well. When the fire is out they fetch their own buckets from
//! the pile, come up to look at what is left, and then go back to their day.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::errands::{self, FireRole, Hand};
use engine_npc::*;
use engine_world::animation::AnimationParams;
use engine_world::{
    Douse, GameClock, HeatField, SimulationFocus, StoryEvent, UseSpot, WorldPlugin,
};

const FIRE: DVec3 = DVec3::new(0.0, 0.0, 0.0);
const WELL: DVec3 = DVec3::new(0.0, 0.0, 26.0);

#[derive(Resource, Default)]
struct Told(Vec<StoryEvent>);

fn listen(mut r: MessageReader<StoryEvent>, mut told: ResMut<Told>) {
    told.0.extend(r.read().cloned());
}

/// A barn burning at [`FIRE`] that takes this many buckets on its flames to put out.
#[derive(Resource)]
struct Blaze {
    left: f32,
    buckets: u32,
    out_at: Option<f64>,
}

fn blaze(
    mut doused: MessageReader<Douse>,
    mut b: ResMut<Blaze>,
    mut heat: ResMut<HeatField>,
    time: Res<Time>,
) {
    for d in doused.read() {
        if DVec2::new(d.at.x - FIRE.x, d.at.z - FIRE.z).length() < 6.0 && b.left > 0.0 {
            b.left -= d.water_kg / errands::BUCKET_KG;
            b.buckets += 1;
        }
    }
    if b.left <= 0.0 && b.out_at.is_none() {
        heat.grid.fill(0.0);
        b.out_at = Some(time.elapsed_secs_f64());
    }
}

/// Heat round `at` (°C over the air), as the fire module writes it.
fn burn(app: &mut App, at: DVec3, radius: f64, c: f32) {
    let mut heat = app.world.resource_mut::<HeatField>();
    let r = radius.ceil() as i32;
    let center = heat.grid.cell_at(at);
    for dx in -r..=r {
        for dz in -r..=r {
            let cell = center + IVec2::new(dx, dz);
            let p = heat.grid.cell_center(cell);
            let d = DVec2::new(p.x - at.x, p.y - at.z).length();
            if d <= radius {
                heat.grid
                    .set(cell, c * (1.0 - (d / (radius + 1.0)) as f32 * 0.5));
            }
        }
    }
}

fn app(buckets: f32) -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    app.init_resource::<Told>();
    app.insert_resource(Blaze {
        left: buckets,
        buckets: 0,
        out_at: None,
    });
    app.add_systems(Last, (listen, blaze));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 19.0)
    });
    app.world.spawn((
        Transform::from_translation(WELL),
        UseSpot::new(errands::well_kind()),
    ));
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 40.0)),
        SimulationFocus::default(),
    ));
    app
}

/// Thirty villagers about the yard of an evening, four of them children.
fn villagers(app: &mut App) -> Vec<Entity> {
    (0..30)
        .map(|k| {
            let a = k as f64 * 2.39;
            let r = 9.0 + (k % 6) as f64 * 2.0;
            let at = FIRE + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
            let mut who = Resident::new(
                format!("npc.yard{k:02}"),
                Schedule {
                    blocks: vec![Block::new(0.0, 0.0, Activity::Wander)],
                    week: 7,
                },
            );
            if k % 8 == 3 {
                who = who.of("child");
            }
            app.world.spawn((Transform::from_translation(at), who)).id()
        })
        .collect()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn state(app: &App, e: Entity) -> ResidentState {
    app.world.get::<ResidentState>(e).unwrap().clone()
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn param(app: &App, e: Entity, p: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .map_or(0.0, |a| a.get(p))
}

#[test]
fn villagers_put_a_barn_fire_out_with_a_bucket_chain_then_fetch_their_buckets_and_look() {
    let mut app = app(60.0);
    let folk = villagers(&mut app);
    for _ in 0..60 {
        app.update();
    }
    burn(&mut app, FIRE, 4.0, 400.0);
    let start = app.world.resource::<Time>().elapsed_secs_f64();
    let mut cursor = app.world.resource::<Messages<Douse>>().get_cursor();
    let mut throws: Vec<(f64, Entity)> = Vec::new();
    let (mut most_links, mut carried_back, mut passing) = (0usize, false, 0usize);
    let mut gaps: Vec<f64> = Vec::new();
    let mut line_at = None;
    let (mut empty_line, mut tossed) = (0usize, false);
    for i in 0..(60 * 60 * 8) {
        app.update();
        let now = app.world.resource::<Time>().elapsed_secs_f64();
        for d in cursor.read(app.world.resource::<Messages<Douse>>()) {
            throws.push((now - start, d.source.unwrap()));
        }
        if app.world.resource::<Blaze>().out_at.is_some() {
            break;
        }
        if i % 30 != 0 {
            continue;
        }
        let mut line: Vec<(u16, DVec3, Entity, Hand)> = folk
            .iter()
            .filter_map(|&e| {
                let l = state(&app, e).alarm?.link?;
                Some((l.slot, l.at, e, l.hand))
            })
            .collect();
        line.sort_by_key(|l| l.0);
        carried_back |= line.iter().any(|l| l.0 == u16::MAX && l.3 == Hand::Empties);
        let hands: Vec<_> = line.iter().filter(|l| l.0 < 1000).collect();
        empty_line = empty_line.max(
            line.iter()
                .filter(|l| (1000..u16::MAX).contains(&l.0))
                .count(),
        );
        tossed |= line
            .iter()
            .any(|l| (1000..u16::MAX).contains(&l.0) && l.3 == Hand::Giving);
        // Buckets in several hands along the line at once, going up it.
        passing = passing.max(
            hands
                .iter()
                .filter(|l| matches!(l.3, Hand::Full | Hand::Giving))
                .count(),
        );
        if hands.len() > most_links {
            most_links = hands.len();
            gaps = hands
                .windows(2)
                .filter(|w| w[0].1.distance(WELL) > 1.5)
                .map(|w| flat(w[0].1, w[1].1))
                .collect();
            line_at = Some(now - start);
        }
    }
    let b = app.world.resource::<Blaze>();
    let out = b.out_at.map(|t| t - start);
    let chain_throws: Vec<f64> = throws.iter().map(|t| t.0).collect();
    // Buckets a minute once the chain is going (from its first throw).
    let first = chain_throws.first().copied().unwrap_or(0.0);
    let rate = |from: f64, to: f64| {
        chain_throws
            .iter()
            .filter(|&&t| t >= from && t < to)
            .count() as f64
            / (to - from)
            * 60.0
    };
    let steady = rate(first + 20.0, out.unwrap_or(first + 80.0));
    eprintln!(
        "chain of {most_links} at {line_at:.0?} s, gaps {gaps:.1?}; {} buckets, first at \
         {first:.0} s, {steady:.1} a minute after; {passing} buckets in hand at once; out at \
         {out:.0?} s; empties carried back: {carried_back}, an empty line of {empty_line} \
         tossing them: {tossed}",
        b.buckets
    );
    assert!(most_links >= 10, "a chain of ten or more: {most_links}");
    assert!(
        gaps.iter()
            .all(|g| (errands::CHAIN_GAP_M[0] - 0.05..errands::CHAIN_GAP_M[1] + 0.05).contains(g)),
        "an arm's reach apart: {gaps:.2?}"
    );
    assert!(passing >= 3, "several buckets going up the line at once");
    assert!(carried_back, "the children carry the empties back");
    assert!(
        empty_line >= 2 && tossed,
        "the rest toss the empties back down a line of their own"
    );
    assert!(steady >= 12.0, "buckets a minute: {steady:.1}");
    let out = out.expect("the fire is put out");
    assert!(out < 6.0 * 60.0, "out in {out:.0} s");

    // Out: told once, with the buckets thrown.
    steps(&mut app, 2.0);
    let fought: Vec<Entity> = folk
        .iter()
        .copied()
        .filter(|&e| {
            state(&app, e)
                .alarm
                .is_some_and(|a| a.role == FireRole::Water)
        })
        .collect();
    steps(&mut app, 35.0);
    let told: Vec<StoryEvent> = app
        .world
        .resource::<Told>()
        .0
        .iter()
        .filter(|e| e.kind == "fire_out")
        .cloned()
        .collect();
    let looking = folk
        .iter()
        .filter(|&&e| {
            let p = pos(&app, e);
            let d = flat(p, FIRE);
            let face = (app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z).with_y(0.0);
            let to = (FIRE - p).as_vec3().with_y(0.0).normalize_or_zero();
            (errands::LOOK_M[0] - 2.0..errands::LOOK_M[1] + 2.0).contains(&d)
                && face.normalize_or_zero().dot(to) > 0.7
        })
        .count();
    let with_bucket = fought
        .iter()
        .filter(|&&e| param(&app, e, "carry") > 0.5)
        .count();
    eprintln!(
        "told {:?}; after: {looking} of 30 looking at it from {:?} m, {with_bucket} of {} who \
         fought it with their bucket",
        told.iter().map(|t| t.amount).collect::<Vec<_>>(),
        errands::LOOK_M,
        fought.len()
    );
    assert_eq!(told.len(), 1, "told once");
    assert!(told[0].amount >= 50.0, "with the buckets thrown");
    assert!(looking >= 24, "they come up to look at it: {looking}");
    assert!(
        with_bucket * 10 >= fought.len() * 8,
        "each fetched its own bucket: {with_bucket} of {}",
        fought.len()
    );
    // And then back to their day.
    steps(&mut app, errands::ALARM_END_S);
    assert!(folk.iter().all(|&e| state(&app, e).alarm.is_none()));
}

fn steps(app: &mut App, secs: f64) {
    for _ in 0..(secs * 60.0) as usize {
        app.update();
    }
}
