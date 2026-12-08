//! Birds through the day, and other animals heeding them: rooks fly to their roost at dusk,
//! gathering short of it first, and out again at dawn; gulls go in a V; starlings wheel over
//! the roost before dropping in; deer near a heron lift their heads at its croak and keep
//! further off from whatever it fled.

use std::f32::consts::PI;
use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::birds::{Roost, RoostPhase};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{
    Ground, GroundQuery, GroundSample, SurfaceId, Water, WaterQuery, WaterSample, WeatherState,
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

/// Sets the world's clock to `hour`, the sun where it would be then (up from 6 to 18 h, at
/// most 0.85 high at noon), as the day/night cycle writes them.
fn set_clock(app: &mut App, hour: f32) {
    let mut w = app.world.resource_mut::<WeatherState>();
    w.time_of_day_h = hour;
    let up = ((hour - 6.0) / 12.0 * PI).sin() * 0.85;
    w.sun_direction = Vec3::new(0.3, up, -(1.0 - up * up).max(0.0).sqrt()).normalize();
}

fn bird(app: &mut App, breed: &str, at: DVec3, herd: u32, scale: f32) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                breed: (!breed.is_empty()).then(|| breed.to_string()),
                scale,
                ..Animal::new(Species::Bird)
            },
            Herd(herd),
        ))
        .id()
}

fn flock(
    app: &mut App,
    breed: &str,
    n: usize,
    at: DVec3,
    roost: DVec3,
    herd: u32,
    scale: f32,
) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 1.0 + 0.5 * (k as f64).sqrt();
            let e = bird(
                app,
                breed,
                at + DVec3::new(a.cos() * r, 0.0, a.sin() * r),
                herd,
                scale,
            );
            app.world.entity_mut(e).insert(Roost::new(roost));
            e
        })
        .collect()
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

fn phase(app: &App, e: Entity) -> RoostPhase {
    app.world.get::<Roost>(e).unwrap().phase
}

/// Runs the clock from `from` to `to` (hours) over `secs` seconds, calling `each` every step.
fn run_clock(app: &mut App, from: f32, to: f32, secs: f32, mut each: impl FnMut(&mut App, f32)) {
    let steps = (secs * 60.0) as usize;
    for k in 0..steps {
        let h = from + (to - from) * k as f32 / steps as f32;
        set_clock(app, h);
        app.update();
        each(app, h);
    }
}

#[test]
fn rooks_gather_short_of_their_roost_at_dusk_go_in_late_and_out_again_at_dawn() {
    let mut a = app();
    let feed = DVec3::ZERO;
    let roost = DVec3::new(240.0, 0.0, 0.0);
    let rooks = flock(&mut a, "rook", 10, feed, roost, 5, 1.7);
    set_clock(&mut a, 15.0);
    a.update_n(120);
    assert!(rooks.iter().all(|&r| state(&a, r) == AnimalState::Perched));
    // Through the afternoon into the night.
    let mut staged_at = None;
    let mut highest = 0.0f64;
    let mut left_at = None;
    run_clock(&mut a, 16.6, 19.2, 420.0, |a, h| {
        let up = rooks
            .iter()
            .filter(|&&r| state(a, r) == AnimalState::Flying)
            .count();
        if left_at.is_none() && up > 0 {
            left_at = Some(h);
        }
        for &r in &rooks {
            if state(a, r) == AnimalState::Flying {
                highest = highest.max(pos(a, r).y);
            }
        }
        let gathered = rooks
            .iter()
            .filter(|&&r| {
                state(a, r) == AnimalState::Perched
                    && phase(a, r) == RoostPhase::Staging
                    && flat(pos(a, r) - feed) > 100.0
                    && flat(pos(a, r) - roost) > 40.0
            })
            .count();
        if staged_at.is_none() && gathered >= 8 {
            staged_at = Some(h);
        }
    });
    let in_roost = rooks
        .iter()
        .filter(|&&r| {
            state(&a, r) == AnimalState::Perched
                && flat(pos(&a, r) - roost) < 15.0
                && phase(&a, r) == RoostPhase::In
        })
        .count();
    eprintln!(
        "rooks left at {:.2} h, gathered short of the roost at {:?} h, at most {highest:.0} m \
         up; {in_roost} of 10 in the roost by 19.2 h",
        left_at.unwrap_or(0.0),
        staged_at
    );
    let left_at = left_at.expect("they went");
    assert!(left_at > 17.0, "not before the light goes: {left_at:.2} h");
    assert!(staged_at.is_some(), "they gather short of the roost first");
    assert!(
        (15.0..45.0).contains(&highest),
        "up over the fields: {highest:.0} m"
    );
    assert!(in_roost >= 9, "in the roost by dark: {in_roost}");
    // Out again at first light, back to where they fed.
    run_clock(&mut a, 4.5, 7.5, 300.0, |_, _| {});
    let out = rooks
        .iter()
        .filter(|&&r| {
            state(&a, r) == AnimalState::Perched
                && flat(pos(&a, r) - feed) < 20.0
                && phase(&a, r) == RoostPhase::Out
        })
        .count();
    eprintln!("{out} of 10 back on their field after dawn");
    assert!(out >= 9, "back out to feed at dawn: {out}");
}

#[test]
fn gulls_fly_to_their_roost_in_a_v() {
    let mut a = app();
    let feed = DVec3::ZERO;
    let roost = DVec3::new(0.0, 0.0, -400.0);
    let gulls = flock(&mut a, "gull", 9, feed, roost, 6, 1.9);
    set_clock(&mut a, 15.0);
    a.update_n(120);
    // Off at dusk; look at them once they are well on their way.
    let mut seen = None;
    run_clock(&mut a, 17.4, 18.2, 160.0, |a, _| {
        if seen.is_some() {
            return;
        }
        let ps: Vec<DVec3> = gulls.iter().map(|&g| pos(a, g)).collect();
        let all_up = gulls.iter().all(|&g| state(a, g) == AnimalState::Flying);
        let mid = ps.iter().map(|p| p.z).sum::<f64>() / ps.len() as f64;
        if all_up && mid < -180.0 {
            seen = Some(ps);
        }
    });
    let ps = seen.expect("the gulls went to the roost together");
    // Ahead is -Z: the leader is the one furthest on.
    let lead = ps
        .iter()
        .cloned()
        .fold(ps[0], |l, p| if p.z < l.z { p } else { l });
    let mut angles = Vec::new();
    let (mut left, mut right) = (0, 0);
    let mut furthest_back = 0.0f64;
    for p in &ps {
        let back = p.z - lead.z;
        let out = p.x - lead.x;
        if back < 0.05 && out.abs() < 0.05 {
            continue;
        }
        furthest_back = furthest_back.max(back);
        angles.push(out.abs().atan2(back).to_degrees());
        if out < -0.3 {
            left += 1;
        } else if out > 0.3 {
            right += 1;
        }
    }
    angles.sort_by(f64::total_cmp);
    let median = angles[angles.len() / 2];
    eprintln!(
        "V: {left} on one arm, {right} on the other, half-angle {median:.0} degrees, last bird \
         {furthest_back:.1} m back; angles {angles:.0?}"
    );
    assert!(left >= 3 && right >= 3, "two arms: {left} and {right}");
    assert!(
        (25.0..65.0).contains(&median),
        "each about 45 degrees back off the one ahead: {median:.0}"
    );
    assert!(furthest_back < 25.0, "in a tight V: {furthest_back:.1} m");
}

#[test]
fn starlings_wheel_over_the_roost_before_dropping_in() {
    let mut a = app();
    let feed = DVec3::ZERO;
    let roost = DVec3::new(-200.0, 0.0, 60.0);
    let birds = flock(&mut a, "", 14, feed, roost, 7, 1.0);
    set_clock(&mut a, 15.0);
    a.update_n(60);
    let mut wheeling = 0.0f32;
    run_clock(&mut a, 16.8, 19.0, 360.0, |a, _| {
        let over = birds
            .iter()
            .filter(|&&b| {
                let p = pos(a, b);
                state(a, b) == AnimalState::Flying && flat(p - roost) < 45.0 && p.y > 8.0
            })
            .count();
        if over * 2 > birds.len() {
            wheeling += 1.0 / 60.0;
        }
    });
    let down = birds
        .iter()
        .filter(|&&b| state(&a, b) == AnimalState::Perched && flat(pos(&a, b) - roost) < 20.0)
        .count();
    eprintln!("starlings wheeled over the roost {wheeling:.0} s, {down} of 14 down in it");
    assert!(wheeling > 20.0, "they wheel over it first: {wheeling:.0} s");
    assert!(down >= 12, "and drop into it: {down}");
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

/// Someone walks along the bank toward deer grazing by a pond, with or without a heron
/// fishing beside them: how far off they were when the deer looked up, and when they ran.
fn deer_by_the_pond(heron: bool) -> (f64, f64) {
    let mut a = app();
    a.world.insert_resource(Water(Arc::new(Pond)));
    a.world.insert_resource(Ground(Arc::new(PondBed)));
    set_clock(&mut a, 10.0);
    let deer: Vec<Entity> = (0..4)
        .map(|k| {
            a.world
                .spawn((
                    Transform::from_translation(DVec3::new(k as f64 * 2.0, 0.0, 20.0)),
                    Animal::new(Species::Deer),
                    Herd(1),
                ))
                .id()
        })
        .collect();
    if heron {
        bird(&mut a, "heron", DVec3::new(-6.0, 0.0, 12.6), 2, 3.0);
    }
    a.update_n(120);
    let who = a
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-140.0, 0.0, 22.0)),
            Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Walk,
                ..Default::default()
            },
        ))
        .id();
    let (mut looked, mut ran) = (None, None);
    for _ in 0..60 * 120 {
        let at = pos(&a, who);
        let v = DVec3::new(1.4, 0.0, 0.0);
        a.world.get_mut::<Transform>(who).unwrap().translation = at + v / 60.0;
        a.world.get_mut::<LocomotionState>(who).unwrap().velocity = v.as_vec3();
        a.update();
        let d = flat(pos(&a, who) - pos(&a, deer[0]));
        let m = a.world.get::<AnimalMind>(deer[0]).unwrap();
        if looked.is_none() && m.danger >= 0.55 {
            looked = Some(d);
        }
        if ran.is_none() && m.state == AnimalState::Flee {
            ran = Some(d);
            break;
        }
    }
    (looked.unwrap_or(0.0), ran.unwrap_or(0.0))
}

#[test]
fn deer_heed_a_herons_croak_and_keep_further_off() {
    let (looked_alone, ran_alone) = deer_by_the_pond(false);
    let (looked, ran) = deer_by_the_pond(true);
    eprintln!(
        "alone the deer looked up at {looked_alone:.0} m and ran at {ran_alone:.0} m; by the \
         heron they looked up at {looked:.0} m and ran at {ran:.0} m"
    );
    assert!(ran_alone > 0.0 && ran > 0.0, "they run in the end");
    assert!(
        looked > looked_alone + 8.0 && looked > 40.0,
        "the heron's croak warns them: {looked:.0} m against {looked_alone:.0} m"
    );
    assert!(
        ran > ran_alone * 1.3,
        "and, warned, they keep further off: {ran:.0} m against {ran_alone:.0} m"
    );
}
