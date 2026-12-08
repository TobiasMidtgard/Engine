//! A brown bear out of its den: it lies up by day in thick cover and is out from dusk; most
//! bears leave quietly before a walker comes near, from further off when up than lying; out,
//! it feeds slowly on from spot to spot; a grown male goes to his marking tree, stepping
//! stiffly up to it, sniffs it, and rubs his back on it standing up.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::bear::MarkStage;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Species};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::physics::Collider;
use engine_world::{WeatherState, WorldPlugin};

const JUNE: f32 = 165.0;
const SEPTEMBER: f32 = 255.0;

fn app(hour: f32, sun_y: f32, doy: f32) -> App {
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
    w.day_of_year = doy;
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

fn bear(app: &mut App, at: DVec3, male: bool) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                male,
                range: 80.0,
                ..Animal::new(Species::Bear)
            },
        ))
        .id()
}

fn trunk(app: &mut App, at: DVec3) {
    app.world.spawn((
        Transform::from_translation(DVec3::new(at.x, 3.0, at.z)),
        Collider::capsule(0.25, 2.8),
    ));
}

/// Trunks `gap` m apart over x0..x1, z0..z1.
fn wood(app: &mut App, x: (f64, f64), z: (f64, f64), gap: f64) {
    let mut px = x.0;
    let mut i = 0;
    while px <= x.1 {
        let mut pz = z.0;
        while pz <= z.1 {
            let jitter = if i % 2 == 0 { 0.5 } else { -0.5 };
            trunk(app, DVec3::new(px + jitter, 0.0, pz));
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
fn a_bear_lies_up_by_day_in_thick_cover_and_is_out_from_dusk() {
    let mut a = app(9.5, 0.6, JUNE);
    wood(&mut a, (60.0, 90.0), (-15.0, 15.0), 3.0);
    let b = bear(&mut a, DVec3::ZERO, false);
    a.update_n(60 * 300);
    let m = mind(&a, b);
    let p = pos(&a, b);
    eprintln!("by day: {:?} at {p:.1?}", m.state);
    assert_eq!(m.state, AnimalState::Rest, "lying up by day");
    assert!(
        (58.0..92.0).contains(&p.x) && p.z.abs() < 17.0,
        "in the wood, not on the open grass: {p:.1?}"
    );
    clock(&mut a, 19.5, 0.05);
    a.update_n(60 * 60);
    let m = mind(&a, b);
    eprintln!("at dusk: {:?}", m.state);
    assert_ne!(m.state, AnimalState::Rest, "up at dusk");
}

/// A walker comes straight at a bear lying up (`resting`) or out feeding: how far off the
/// walker was when it left (None if it let them by), whether it ever ran or charged, and how
/// far it went.
fn walk_at(k: u32, resting: bool) -> (Option<f64>, bool, f64) {
    let (hour, sun) = if resting { (12.0, 0.8) } else { (21.5, -0.2) };
    let mut a = app(hour, sun, JUNE);
    let at = DVec3::new(k as f64 * 37.0, 0.0, k as f64 * 11.0);
    let b = bear(&mut a, at, k.is_multiple_of(2));
    a.update_n(60 * 90);
    let here = pos(&a, b);
    let ang = k as f64 * 0.9;
    let dir = DVec3::new(ang.cos(), 0.0, ang.sin());
    let walker = a
        .world
        .spawn((
            Transform::from_translation(here + dir * 320.0),
            engine_world::Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Walk,
                ..Default::default()
            },
        ))
        .id();
    let (mut left, mut ran) = (None, false);
    for _ in 0..60 * 400 {
        {
            let target = here;
            let mut t = a.world.get_mut::<Transform>(walker).unwrap();
            let to = target - t.translation;
            let to = DVec3::new(to.x, 0.0, to.z);
            if to.length() > 3.0 {
                t.translation += to.normalize() * 1.4 / 60.0;
            }
        }
        a.update();
        let m = mind(&a, b);
        // (Caught close, it may bolt, as before; leaving in good time it walks.)
        ran |= left.is_some_and(|d| d > 35.0)
            && matches!(m.state, AnimalState::Flee | AnimalState::Charge);
        if left.is_none() && m.leaving_for().is_some() {
            left = Some(flat(pos(&a, walker), pos(&a, b)));
        }
        if left.is_none() && flat(pos(&a, walker), here) < 4.0 {
            break;
        }
    }
    (left, ran, flat(pos(&a, b), here))
}

#[test]
fn most_bears_leave_quietly_before_a_walker_comes_near_from_further_off_when_up() {
    let mut out = Vec::new();
    for resting in [true, false] {
        let (mut d, mut stayed) = (Vec::new(), 0);
        for k in 0..10 {
            let (left, ran, went) = walk_at(k, resting);
            assert!(
                !ran,
                "leaving in good time, it walks off, never runs or charges"
            );
            match left {
                Some(m) => {
                    assert!(went > 150.0, "and goes a good way off: {went:.0} m");
                    d.push(m)
                }
                None => stayed += 1,
            }
        }
        let mean = d.iter().sum::<f64>() / d.len().max(1) as f64;
        eprintln!(
            "{}: {} of 10 left, the walker a mean {mean:.0} m off ({d:.0?}); {stayed} let them by",
            if resting { "lying up" } else { "out feeding" },
            d.len()
        );
        assert!(d.len() >= 6, "most leave: {}", d.len());
        out.push(mean);
    }
    assert!(
        (35.0..110.0).contains(&out[0]),
        "lying up, at {:.0} m",
        out[0]
    );
    assert!(out[1] > out[0] * 1.3, "up, from further: {:.0} m", out[1]);
}

#[test]
fn out_feeding_a_bear_moves_slowly_on_from_spot_to_spot() {
    let mut a = app(21.0, -0.15, JUNE);
    wood(&mut a, (-40.0, 40.0), (-40.0, 40.0), 9.0);
    let b = bear(&mut a, DVec3::new(2.0, 0.0, 3.0), false);
    a.update_n(60 * 30);
    let start = pos(&a, b);
    let (mut down, mut n, mut moved) = (0, 0, 0.0);
    let mut last = start;
    for i in 0..60 * 1800 {
        a.update();
        if i % 30 == 0 {
            let m = mind(&a, b);
            n += 1;
            down += usize::from(m.state == AnimalState::Graze);
            let p = pos(&a, b);
            moved += flat(p, last);
            last = p;
        }
    }
    let net = flat(pos(&a, b), start);
    let share = down as f64 / n as f64;
    eprintln!(
        "half an hour out: {net:.0} m from where it started, {moved:.0} m walked, feeding {:.0}% of the time",
        share * 100.0
    );
    assert!((25.0..300.0).contains(&net), "slowly on: {net:.0} m");
    assert!(moved > 60.0, "spot to spot: {moved:.0} m walked");
    assert!(share > 0.5, "mostly feeding: {share:.2}");
}

/// A night for eight bears, each near a lone tree of its own: how many went to mark it, and
/// for one of them the stages, how fast it stepped up to the tree against its walk, and how long it rubbed with its
/// back to the trunk.
fn night_at_the_tree(male: bool, doy: f32) -> (usize, Vec<MarkStage>, f64, f64) {
    let mut a = app(21.0, -0.15, doy);
    let trees: Vec<DVec3> = (0..8)
        .map(|k| DVec3::new((k % 4) as f64 * 320.0, 0.0, (k / 4) as f64 * 320.0))
        .collect();
    let bears: Vec<Entity> = trees
        .iter()
        .enumerate()
        .map(|(k, &t)| {
            trunk(&mut a, t);
            let ang = k as f64 * 0.8;
            bear(
                &mut a,
                t + DVec3::new(ang.cos() * 40.0, 0.0, ang.sin() * 40.0),
                male,
            )
        })
        .collect();
    let mut focus: Option<usize> = None;
    let mut marked = vec![false; bears.len()];
    let mut stages = Vec::new();
    let (mut step, mut walk, mut backed) = ((0.0, 0.0), (0.0, 0.0), 0.0);
    let mut last = DVec3::ZERO;
    for _ in 0..60 * 900 {
        a.update();
        for (k, &b) in bears.iter().enumerate() {
            let m = mind(&a, b);
            if focus.is_none() && m.marking().is_some() {
                focus = Some(k);
                last = pos(&a, b);
            }
            if m.marking() == Some(MarkStage::Rub) && flat(pos(&a, b), trees[k]) < 1.6 {
                marked[k] = true;
            }
        }
        let Some(f) = focus else { continue };
        let (b, tree) = (bears[f], trees[f]);
        let m = mind(&a, b);
        let p = pos(&a, b);
        let v = flat(p, last) * 60.0;
        last = p;
        if let Some(s) = m.marking() {
            if stages.last() != Some(&s) {
                stages.push(s);
            }
            match s {
                MarkStage::Step if v > 0.05 => step = (step.0 + v, step.1 + 1.0),
                MarkStage::Going if v > 0.05 => walk = (walk.0 + v, walk.1 + 1.0),
                MarkStage::Rub => {
                    let fwd = a.world.get::<Transform>(b).unwrap().rotation * Vec3::NEG_Z;
                    let out = (p - tree).as_vec3();
                    let out = Vec3::new(out.x, 0.0, out.z).normalize_or_zero();
                    if fwd.dot(out) > 0.6 && flat(p, tree) < 1.6 {
                        backed += 1.0 / 60.0;
                    }
                }
                _ => {}
            }
        }
    }
    let n = marked.iter().filter(|&&m| m).count();
    let pace = |s: (f64, f64)| if s.1 > 0.0 { s.0 / s.1 } else { 0.0 };
    (n, stages, pace(step) / pace(walk).max(0.01), backed)
}

#[test]
fn a_male_marks_his_tree_in_june_stepping_up_sniffing_then_rubbing_his_back_standing() {
    let (june, stages, step, backed) = night_at_the_tree(true, JUNE);
    let (autumn, _, _, _) = night_at_the_tree(true, SEPTEMBER);
    let (females, _, _, _) = night_at_the_tree(false, JUNE);
    eprintln!(
        "males marked the tree: {june} of 8 in June, {autumn} in September; females {females} of 8; \
         one male: {stages:?}, stepping at {step:.2} of his walk, back to the trunk {backed:.0} s"
    );
    assert_eq!(
        stages,
        vec![
            MarkStage::Going,
            MarkStage::Step,
            MarkStage::Sniff,
            MarkStage::Rub
        ],
        "up to the tree, a sniff, a rub"
    );
    assert!(step < 0.75, "stepping stiffly up to it: {step:.2}");
    assert!(backed > 1.0, "his back to the trunk: {backed:.1} s");
    assert!(june >= 5, "most males mark in June: {june}");
    assert!(autumn < june, "fewer in September: {autumn}");
    assert!(females <= 1, "females hardly: {females}");
}
