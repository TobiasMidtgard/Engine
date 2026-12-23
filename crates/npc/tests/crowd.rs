//! A market crowd (wave 3, the Lowmarket): people fill the district in twos and threes, go to
//! the stalls and stand there looking, keep apart, walk abreast with their own, are shoved
//! aside by a runner and shout after him, and run for the ways out from a shot, those right by
//! it cowering first. With `--release` it also says what a step of 400 costs.

use std::time::Instant;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::crowd::{CrowdAgent, CrowdDistrict, Errand, Mood};
use engine_npc::*;
use engine_world::{LocomotionState, NoiseEvent, SimulationFocus, SpotKind, UseSpot, WorldPlugin};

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

const EXITS: [DVec3; 4] = [
    DVec3::new(0.0, 0.0, -40.0),
    DVec3::new(0.0, 0.0, 40.0),
    DVec3::new(-40.0, 0.0, 0.0),
    DVec3::new(40.0, 0.0, 0.0),
];

/// The market: a 70 by 70 m square with six stalls facing its middle, `count` people.
fn market(app: &mut App, count: u32) -> Entity {
    for k in 0..6 {
        let a = k as f64 / 6.0 * std::f64::consts::TAU;
        let at = DVec3::new(a.cos() * 18.0, 0.0, a.sin() * 18.0);
        let face = (-at).normalize().as_vec3();
        app.world.spawn((
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y((-face.x).atan2(-face.z))),
            UseSpot {
                kind: SpotKind::Stall,
                action: "sell".into(),
                ..Default::default()
            },
        ));
    }
    app.world
        .spawn((
            Transform::default(),
            CrowdDistrict {
                name: "lowmarket".into(),
                half: DVec2::new(35.0, 35.0),
                count,
                seed: 7,
                exits: EXITS.to_vec(),
                ..Default::default()
            },
        ))
        .id()
}

fn player(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            SimulationFocus::default(),
            LocomotionState::default(),
        ))
        .id()
}

fn people(app: &mut App) -> Vec<(Entity, DVec3, CrowdAgent)> {
    let mut q = app.world.query::<(Entity, &Transform, &CrowdAgent)>();
    q.iter(&app.world)
        .map(|(e, t, a)| (e, t.translation, a.clone()))
        .collect()
}

#[test]
fn the_market_fills_and_people_shop_keep_apart_and_walk_with_their_own() {
    let mut app = app();
    market(&mut app, 80);
    player(&mut app, DVec3::new(0.0, 1.7, 0.0));
    app.update_n(2);
    let all = people(&mut app);
    assert_eq!(all.len(), 80);
    let in_groups = all.iter().filter(|p| p.2.slot > 0).count();
    assert!(in_groups >= 20, "{in_groups} walk with someone");
    assert!(
        app.world.get::<Faction>(all[0].0).is_none(),
        "no side in a fight"
    );
    let mut overlaps = 0usize;
    let mut kin = 0usize;
    let mut checks = 0usize;
    let mut group_gap = Vec::new();
    for k in 0..(60 * 60) {
        app.update();
        if k % 60 == 0 && k > 60 * 5 {
            let all = people(&mut app);
            for (i, a) in all.iter().enumerate() {
                for b in &all[i + 1..] {
                    checks += 1;
                    if DVec2::new(a.1.x - b.1.x, a.1.z - b.1.z).length() < 0.35 {
                        overlaps += 1;
                        kin += usize::from(a.2.group == b.2.group);
                    }
                }
                if a.2.slot > 0
                    && let Some(l) = all.iter().find(|x| x.2.group == a.2.group && x.2.slot == 0)
                {
                    group_gap.push(DVec2::new(a.1.x - l.1.x, a.1.z - l.1.z).length());
                }
            }
        }
    }
    let all = people(&mut app);
    let shopping = all
        .iter()
        .filter(|p| matches!(p.2.errand, Errand::Browse { until, .. } if until < 1e8))
        .count();
    assert!(shopping >= 8, "{shopping} at a stall");
    assert!(
        overlaps * 1000 < checks,
        "{overlaps} of {checks} pairs on top of each other ({kin} of them walking together)"
    );
    group_gap.sort_by(f64::total_cmp);
    let median = group_gap[group_gap.len() / 2];
    assert!(median < 2.5, "groups keep together: median {median:.1} m");
}

#[test]
fn a_runner_shoves_people_aside_and_they_shout_after_him() {
    let mut app = app();
    market(&mut app, 30);
    let p = player(&mut app, DVec3::new(-30.0, 1.7, 0.0));
    app.update_n(60 * 5);
    // Run at someone.
    let (target, at, _) = people(&mut app)
        .into_iter()
        .min_by(|a, b| a.1.length().total_cmp(&b.1.length()))
        .unwrap();
    let mut shoved = false;
    for _ in 0..(60 * 20) {
        let me = app.world.get::<Transform>(p).unwrap().translation;
        let them = app.world.get::<Transform>(target).unwrap().translation;
        let d = (them - me).with_y(0.0);
        let v = d.normalize_or_zero() * 5.0;
        app.world.get_mut::<Transform>(p).unwrap().translation = me + v / 60.0;
        app.world.get_mut::<LocomotionState>(p).unwrap().velocity = v.as_vec3();
        app.update();
        if matches!(
            app.world.get::<CrowdAgent>(target).unwrap().mood,
            Mood::Annoyed { .. }
        ) {
            shoved = true;
            break;
        }
    }
    assert!(shoved, "never reached {at}");
    let said: Vec<_> = app
        .world
        .resource::<bark::Barks>()
        .said
        .iter()
        .filter(|b| b.speaker == target)
        .map(|b| b.line.name())
        .collect();
    assert_eq!(said, ["watch_it"]);
}

#[test]
fn a_shot_sends_them_running_for_the_ways_out_and_the_nearest_cower_first() {
    let mut app = app();
    market(&mut app, 80);
    player(&mut app, DVec3::new(0.0, 1.7, 0.0));
    app.update_n(60 * 10);
    let shot = people(&mut app)
        .iter()
        .min_by(|a, b| a.1.length().total_cmp(&b.1.length()))
        .unwrap()
        .1
        + DVec3::new(1.0, 1.0, 0.0);
    let before = people(&mut app);
    app.world.write_message(NoiseEvent {
        position: shot,
        radius: 120.0,
        source: None,
    });
    app.update_n(10);
    let after = people(&mut app);
    let near_cower = after
        .iter()
        .filter(|p| p.1.distance(shot) < 4.0)
        .all(|p| matches!(p.2.mood, Mood::Panic { cower_until, .. } if cower_until > 0.0));
    assert!(near_cower, "those right by it cower");
    let frightened = after.iter().filter(|p| p.2.frightened()).count();
    assert!(
        frightened * 2 > after.len(),
        "{frightened} of {} run",
        after.len()
    );
    app.update_n(60 * 12);
    let later = people(&mut app);
    // Those who reached a way out (about 40 m off) are gone from the market.
    let gone = before.len() - later.len();
    let away = |v: &[(Entity, DVec3, CrowdAgent)], gone: usize| {
        (v.iter().map(|p| p.1.distance(shot)).sum::<f64>() + gone as f64 * 40.0)
            / (v.len() + gone) as f64
    };
    assert!(gone > 0, "some got out");
    assert!(
        away(&later, gone) > away(&before, 0) + 8.0,
        "they got away: {:.1} m to {:.1} m ({gone} gone)",
        away(&before, 0),
        away(&later, gone)
    );
    let frightened = later.iter().filter(|p| p.2.frightened()).count() + gone;
    assert!(
        frightened * 10 > before.len() * 8,
        "fright spread: {frightened} of {}",
        before.len()
    );
}

#[test]
fn once_the_fright_is_over_people_come_back_in_by_the_ways_out() {
    let mut app = app();
    let d = market(&mut app, 30);
    app.world.get_mut::<CrowdDistrict>(d).unwrap().calm_after_s = Some(15.0);
    player(&mut app, DVec3::new(0.0, 1.7, 0.0));
    app.update_n(60 * 5);
    let first: Vec<Entity> = people(&mut app).iter().map(|p| p.0).collect();
    app.world.write_message(NoiseEvent {
        position: DVec3::new(0.0, 1.0, 0.0),
        radius: 120.0,
        source: None,
    });
    app.update_n(60 * 15);
    let fewest = people(&mut app).len();
    assert!(fewest < 30, "the market emptied: {fewest} left");
    let mut came_in = false;
    for _ in 0..(60 * 60) {
        app.update();
        let n = people(&mut app);
        // Newcomers walk in calm from a way out.
        came_in |= n.iter().any(|p| {
            !first.contains(&p.0)
                && !p.2.frightened()
                && EXITS.iter().any(|x| x.distance(p.1.with_y(0.0)) < 3.0)
        });
    }
    let all = people(&mut app);
    assert!(came_in, "nobody came in by a way out");
    assert_eq!(all.len(), 30, "full again");
    assert!(all.iter().all(|p| !p.2.frightened()), "and calm");
}

#[test]
fn four_hundred_cost_little_a_step() {
    let mut app = app();
    market(&mut app, 400);
    player(&mut app, DVec3::new(0.0, 1.7, 0.0));
    app.update_n(60 * 3);
    let n = 240;
    let t0 = Instant::now();
    app.update_n(n);
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
    eprintln!("400 in the crowd: {ms:.2} ms a step (everything, this build)");
    assert_eq!(people(&mut app).len(), 400);
}

#[test]
fn a_promenade_on_a_ring_keeps_its_strollers_along_the_curve_and_at_its_own_stalls() {
    // Three crowds of 24 (seeds), each kept to the promenade and its own stalls; between
    // them they walk the whole of it, not one part.
    let mut angles: Vec<f64> = [1, 2, 3].into_iter().flat_map(promenade).collect();
    angles.sort_by(f64::total_cmp);
    let (lo, hi) = (angles[angles.len() / 20], angles[angles.len() * 19 / 20]);
    assert!(
        lo < 0.5 && hi > 1.1,
        "keep to one part: {lo:.2}..{hi:.2} rad"
    );
}

/// One crowd of 24 on a promenade 3 m up a ring: where they were, as angles round it, once
/// a second for 90 s.
fn promenade(seed: u64) -> Vec<f64> {
    use engine_npc::crowd::CrowdArc;
    let mut app = app();
    // Stalls on the promenade, and one far off in the middle of the ring that is not theirs.
    let mut stall = |at: DVec3| {
        let face = (-at).normalize_or(DVec3::Z).as_vec3();
        app.world.spawn((
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y((-face.x).atan2(-face.z))),
            UseSpot {
                kind: SpotKind::Stall,
                action: "sell".into(),
                ..Default::default()
            },
        ));
    };
    for a in [0.35f64, 0.8, 1.25] {
        stall(DVec3::new(a.cos() * 43.5, 3.0, a.sin() * 43.5));
    }
    stall(DVec3::new(0.0, 0.0, 0.0));
    let arc = CrowdArc {
        inner: 40.0,
        outer: 44.0,
        from: 0.2,
        to: 1.4,
    };
    // The terrace, 3 m up: its floor in pieces round the ring, a drop on either side.
    for k in 0..32 {
        let a = -0.1 + 1.8 * (k as f64 + 0.5) / 32.0;
        let mid = (arc.inner + arc.outer) * 0.5;
        app.world.spawn((
            Transform {
                translation: DVec3::new(a.cos() * mid, 2.75, a.sin() * mid),
                rotation: Quat::from_rotation_y(-a as f32),
                ..Default::default()
            },
            engine_world::physics::Collider::cuboid(Vec3::new(2.0, 0.25, 1.5)),
        ));
    }
    app.world.spawn((
        Transform::from_xyz(0.0, 3.0, 0.0),
        CrowdDistrict {
            name: "promenade".into(),
            count: 24,
            seed,
            arc: Some(arc),
            ..Default::default()
        },
    ));
    player(
        &mut app,
        DVec3::new(0.8f64.cos() * 42.0, 4.7, 0.8f64.sin() * 42.0),
    );
    app.update_n(2);
    let start = people(&mut app);
    assert_eq!(start.len(), 24);
    let mut worst = 0.0f64;
    let mut angles = Vec::new();
    let mut far_stall = 0;
    for k in 0..(60 * 90) {
        app.update();
        if k % 60 == 0 {
            for (_, p, a) in people(&mut app) {
                let r = p.with_y(0.0).length();
                worst = worst.max((arc.inner - r).max(r - arc.outer));
                angles.push(p.z.atan2(p.x));
                if let Errand::Browse { at, .. } = a.errand {
                    far_stall += usize::from(at.with_y(0.0).length() < 10.0);
                }
            }
        }
    }
    assert!(worst < 1.0, "strayed {worst:.2} m off the promenade");
    assert_eq!(
        far_stall, 0,
        "went to a stall that is not on their promenade"
    );
    let end = people(&mut app);
    let walked = start
        .iter()
        .filter(|s| {
            end.iter()
                .find(|e| e.0 == s.0)
                .is_some_and(|e| e.1.distance(s.1) > 8.0)
        })
        .count();
    assert!(walked >= 12, "{walked} of 24 strolled along");
    angles
}

#[test]
fn on_a_deck_high_over_the_street_nobody_walks_off_its_edge_not_even_in_a_fright() {
    let mut app = app();
    // A deck 40 by 6 m with its top 12 m up, no railing that stops anyone; the crowd's box
    // runs right to its edges, and its ways out are down in the street either side. The
    // player watches from the street 90 m off (the crowd steers less often out there).
    app.world.spawn((
        Transform::from_xyz(0.0, 11.75, 0.0),
        engine_world::physics::Collider::cuboid(Vec3::new(20.0, 0.25, 3.0)),
    ));
    app.world.spawn((
        Transform::from_xyz(0.0, 12.0, 0.0),
        CrowdDistrict {
            name: "deck".into(),
            half: DVec2::new(19.0, 2.6),
            count: 30,
            seed: 5,
            exits: vec![DVec3::new(0.0, 0.0, -30.0), DVec3::new(0.0, 0.0, 30.0)],
            ..Default::default()
        },
    ));
    player(&mut app, DVec3::new(0.0, 1.7, 90.0));
    app.update_n(2);
    assert_eq!(people(&mut app).len(), 30);
    app.update_n(60 * 30);
    let fell = |app: &mut App| people(app).iter().filter(|p| p.1.y < 11.0).count();
    assert_eq!(fell(&mut app), 0, "walked off the deck");
    // A shot: they run for the ways out, and stop at the edge.
    app.world.write_message(NoiseEvent {
        position: DVec3::new(0.0, 13.0, 0.0),
        radius: 120.0,
        source: None,
    });
    app.update_n(60 * 15);
    assert_eq!(fell(&mut app), 0, "ran off the deck");
}
