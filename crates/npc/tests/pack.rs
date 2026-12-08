//! A wolf pack between hunts: it lies up together by day; out at night its leader takes it
//! along the roads in single file, travelling and resting by turns; the breeding pair mark as
//! they go, more often on roads than in the bush; the pack howls together of an evening, more
//! in late summer than in winter, and now and then answers another pack from where it stands;
//! one cut off howls alone till it finds them, and greets the leader at its muzzle.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::pack::{Bout, MarkAct};
use engine_npc::roads::NavRoads;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

const AUGUST: f32 = 225.0;
const FEBRUARY: f32 = 45.0;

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
    w.temperature_c = 10.0;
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

/// A pack of `n` round `at`: the breeding pair first (he, then she), then their young of
/// last year.
fn pack(app: &mut App, at: DVec3, n: usize, herd: u32) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 1.5 + 1.2 * k as f64;
            app.world
                .spawn((
                    Transform::from_translation(at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)),
                    Animal {
                        male: k != 1,
                        ..Animal::new(Species::Wolf)
                    },
                    Herd(herd),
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

/// The pack's leader: the one that keeps its night's bouts.
fn leader(app: &App, wolves: &[Entity]) -> Option<Entity> {
    wolves
        .iter()
        .copied()
        .find(|&w| mind(app, w).pack_bout().is_some())
}

/// A straight track along X through `z`, `len` m either side of 0.
fn road(app: &mut App, z: f64, len: f64) {
    app.world
        .resource_mut::<NavRoads>()
        .add_road(&[DVec2::new(-len, z), DVec2::new(len, z)]);
}

#[test]
fn by_night_the_pack_travels_the_road_in_single_file() {
    let mut a = app(1.0, -0.5, AUGUST);
    road(&mut a, 0.0, 1500.0);
    let wolves = pack(&mut a, DVec3::new(0.0, 0.0, 40.0), 4, 1);
    a.update_n(60 * 20);
    let lead = leader(&a, &wolves).expect("a leader keeping its bouts");
    assert_eq!(mind(&a, lead).pack_bout(), Some(Bout::Travel));
    let start = pos(&a, lead);
    let (mut on_road, mut samples, mut in_file, mut file_samples) = (0, 0, 0, 0);
    let mut gaps = Vec::new();
    for i in 0..60 * 240 {
        a.update();
        if i % 30 != 0 {
            continue;
        }
        let lp = pos(&a, lead);
        samples += 1;
        if lp.z.abs() < 6.0 {
            on_road += 1;
        }
        // Each follower behind the one ahead of it, on the road with it.
        let moving = a
            .world
            .get::<engine_world::locomotion::LocomotionState>(lead)
            .is_some_and(|l| l.velocity.length() > 1.0);
        if moving && lp.z.abs() < 6.0 {
            let order: Vec<Entity> = std::iter::once(lead)
                .chain(wolves.iter().copied().filter(|&w| w != lead))
                .collect();
            for pair in order.windows(2) {
                let (ahead, me) = (pos(&a, pair[0]), pos(&a, pair[1]));
                let gap = flat(ahead, me);
                file_samples += 1;
                gaps.push(gap);
                if (1.5..12.0).contains(&gap) && me.z.abs() < 6.0 {
                    in_file += 1;
                }
            }
        }
    }
    let went = flat(start, pos(&a, lead));
    let road_share = on_road as f64 / samples as f64;
    let file_share = in_file as f64 / file_samples.max(1) as f64;
    gaps.sort_by(f64::total_cmp);
    let median = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    eprintln!(
        "went {went:.0} m in 4 min; on the road {:.0}% of the time; in file {:.0}% \
         (median gap {median:.1} m)",
        road_share * 100.0,
        file_share * 100.0
    );
    assert!(went > 250.0, "travelling, not milling about: {went:.0} m");
    assert!(road_share > 0.7, "on the road: {road_share:.2}");
    assert!(file_share > 0.6, "single file: {file_share:.2}");
    assert!(
        (2.5..8.0).contains(&median),
        "a few meters apart: {median:.1}"
    );
}

/// How many raised-leg marks the pack's male makes per km over `secs`, on a road or off,
/// and whether his mate squatted where he marked.
fn marks_per_km(k: u32, with_road: bool, secs: u32) -> (f64, f64, bool) {
    let mut a = app(1.0, -0.5, AUGUST);
    let z = k as f64 * 300.0;
    if with_road {
        road(&mut a, z, 1500.0);
    }
    let wolves = pack(&mut a, DVec3::new(k as f64 * 23.0, 0.0, z + 3.0), 3, 1);
    let (he, she) = (wolves[0], wolves[1]);
    let males = [wolves[0], wolves[2]];
    let mut last = pos(&a, he);
    let (mut km, mut squat) = (0.0, false);
    for _ in 0..60 * secs {
        a.update();
        let p = pos(&a, he);
        km += flat(p, last) / 1000.0;
        last = p;
        squat |= mind(&a, she).pack_mark() == Some(MarkAct::Squat);
    }
    // (Whichever male leads the marking: the pack's breeding male.)
    let marks = males
        .iter()
        .map(|&m| mind(&a, m).scent_marks())
        .sum::<u32>() as f64;
    (marks, km, squat)
}

#[test]
fn the_pair_mark_as_they_go_more_on_roads_than_in_the_bush() {
    let (mut road_marks, mut road_km, mut bush_marks, mut bush_km) = (0.0, 0.0, 0.0, 0.0);
    let mut squats = 0;
    for k in 0..3 {
        let (m, km, sq) = marks_per_km(k, true, 600);
        road_marks += m;
        road_km += km;
        squats += sq as u32;
        let (m, km, _) = marks_per_km(k, false, 600);
        bush_marks += m;
        bush_km += km;
    }
    let (on, off) = (road_marks / road_km, bush_marks / bush_km);
    eprintln!(
        "on roads {road_marks} marks in {road_km:.1} km ({on:.1}/km); in the bush \
         {bush_marks} in {bush_km:.1} km ({off:.1}/km); she squatted in {squats} of 3"
    );
    assert!((1.5..7.0).contains(&on), "about 3.4 a km on roads: {on:.1}");
    assert!(
        off < on * 0.8,
        "fewer in the bush: {off:.1} against {on:.1}"
    );
    assert!(squats >= 1, "the she-wolf squats where he marks");
}

/// Whether a pack howled together through an evening (18:00 to midnight, sped up), with how
/// long its leader's chorus ran and how many of the pack joined.
fn evening(k: u32, doy: f32, n: usize) -> (bool, f64, usize) {
    let mut a = app(18.0, -0.05, doy);
    let wolves = pack(
        &mut a,
        DVec3::new(k as f64 * 97.0, 0.0, k as f64 * -41.0),
        n,
        1,
    );
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let (mut chorus_s, mut joined) = (0.0, Vec::new());
    let steps = 60 * 450;
    for i in 0..steps {
        clock(&mut a, 18.0 + 5.9 * i as f32 / steps as f32, -0.1);
        a.update();
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        for c in cursor.read(msgs).filter(|c| c.call == "howl") {
            if !joined.contains(&c.entity) {
                joined.push(c.entity);
            }
        }
        if let Some(l) = leader(&a, &wolves)
            && mind(&a, l).in_chorus()
        {
            chorus_s += 1.0 / 60.0;
        }
    }
    (chorus_s > 0.0, chorus_s, joined.len())
}

#[test]
fn the_pack_howls_together_of_an_evening_most_in_late_summer() {
    let (mut summer, mut winter) = (0, 0);
    let mut lengths = Vec::new();
    for k in 0..8 {
        let (howled, secs, joined) = evening(k, AUGUST, 5);
        if howled {
            summer += 1;
            lengths.push((secs, joined));
        }
        winter += evening(k, FEBRUARY, 5).0 as u32;
    }
    eprintln!("evenings with a chorus: August {summer}/8, February {winter}/8; {lengths:.0?}");
    assert!(summer >= 5, "most August evenings: {summer}/8");
    assert!(
        winter < summer,
        "fewer in winter: {winter} against {summer}"
    );
    for (secs, joined) in lengths {
        assert!(
            (60.0..100.0).contains(&secs),
            "a five-wolf chorus runs over a minute: {secs:.0} s"
        );
        assert!(joined >= 4, "the pack joins in: {joined} of 5");
    }
}

#[test]
fn now_and_then_a_pack_answers_another_from_where_it_stands() {
    let (mut answered, mut heard) = (0, 0);
    for k in 0..24 {
        let mut a = app(2.0, -0.5, FEBRUARY);
        let off = DVec3::new(
            (k % 6) as f64 * 161.0,
            0.0,
            (k / 6) as f64 * -237.0 + k as f64,
        );
        let them = pack(&mut a, off, 4, 1);
        let us = pack(&mut a, off + DVec3::new(1400.0, 0.0, 300.0), 4, 2);
        a.update_n(60 * 5);
        let caller = leader(&a, &them).unwrap();
        a.world
            .get_mut::<AnimalMind>(caller)
            .unwrap()
            .howl_together();
        let mut called_at = None;
        let mut answer: Option<(f64, DVec3)> = None;
        let mut stood = 0.0f64;
        for i in 0..60 * 120 {
            a.update();
            let t = i as f64 / 60.0;
            if called_at.is_none() && mind(&a, caller).in_chorus() {
                called_at = Some(t);
            }
            let Some(ours) = leader(&a, &us) else {
                continue;
            };
            if mind(&a, ours).in_chorus() {
                let p = pos(&a, ours);
                match answer {
                    None => answer = Some((t, p)),
                    Some((_, at)) => stood = stood.max(flat(at, p)),
                }
            }
        }
        let called = called_at.expect("the other pack struck up");
        heard += 1;
        if let Some((t, _)) = answer {
            answered += 1;
            let after = t - called;
            eprintln!("pack {k}: answered {after:.0} s after; moved {stood:.1} m while howling");
            assert!(
                (28.0..50.0).contains(&after),
                "half a minute on: {after:.0} s"
            );
            assert!(stood < 3.0, "it howls from where it stands: {stood:.1} m");
        }
    }
    eprintln!("answered {answered} of {heard}");
    assert!(
        (3..=16).contains(&answered),
        "about a third: {answered} of {heard}"
    );
}

#[test]
fn one_cut_off_howls_alone_then_finds_them_and_greets_the_leader() {
    let mut a = app(1.0, -0.5, AUGUST);
    let wolves = pack(&mut a, DVec3::ZERO, 4, 1);
    a.update_n(60 * 5);
    // One of them, not the leader, a long way off.
    let lead = leader(&a, &wolves).unwrap();
    let stray = *wolves.iter().find(|&&w| w != lead).unwrap();
    let far = pos(&a, lead) + DVec3::new(380.0, 0.0, 120.0);
    a.world.get_mut::<Transform>(stray).unwrap().translation = far;
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let (mut alone, mut own_howls, mut answers) = (false, 0, 0);
    let (mut greeted, mut at_muzzle) = (false, f64::MAX);
    let mut back_at = None;
    for i in 0..60 * 720 {
        a.update();
        let lead = leader(&a, &wolves);
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        for c in cursor.read(msgs).filter(|c| c.call == "howl") {
            if c.entity == stray {
                own_howls += 1;
            } else if Some(c.entity) == lead {
                answers += 1;
            }
        }
        let m = mind(&a, stray);
        alone |= m.howling_alone();
        if let (Some(l), Some(g)) = (lead, m.greeting()) {
            assert_eq!(g, l, "it greets the leader");
            greeted = true;
            back_at.get_or_insert(i as f64 / 60.0);
            let lt = a.world.get::<Transform>(l).unwrap();
            let muzzle = lt.translation + (lt.rotation * Vec3::NEG_Z).as_dvec3() * 1.1;
            at_muzzle = at_muzzle.min(flat(muzzle, pos(&a, stray)));
        }
        if greeted && m.greeting().is_none() && i % 600 == 0 {
            break;
        }
    }
    eprintln!(
        "alone {alone}, howled {own_howls} times, the leader answered {answers}; back after \
         {back_at:.0?} s, came to {at_muzzle:.1} m of its muzzle"
    );
    assert!(alone, "cut off, it howls alone");
    assert!(own_howls >= 2, "now and then: {own_howls}");
    assert!(answers >= 1, "the leader howls back");
    assert!(greeted, "it finds them and greets the leader");
    assert!(at_muzzle < 1.2, "up at its muzzle: {at_muzzle:.1} m");
}

#[test]
fn the_pack_lies_up_together_by_day_and_is_away_at_dusk() {
    let mut a = app(12.0, 0.8, AUGUST);
    let wolves = pack(&mut a, DVec3::ZERO, 4, 1);
    a.update_n(60 * 120);
    let lying = wolves
        .iter()
        .filter(|&&w| mind(&a, w).state == AnimalState::Rest)
        .count();
    let spread = wolves
        .iter()
        .flat_map(|&x| wolves.iter().map(move |&y| (x, y)))
        .map(|(x, y)| flat(pos(&a, x), pos(&a, y)))
        .fold(0.0, f64::max);
    eprintln!("midday: {lying} of 4 lying up, {spread:.1} m apart at most");
    assert_eq!(lying, 4, "all lying up by day");
    assert!(spread < 20.0, "together: {spread:.1} m");
    clock(&mut a, 20.5, -0.08);
    let start = pos(&a, wolves[0]);
    let mut greets = 0;
    for _ in 0..60 * 180 {
        a.update();
        greets += wolves
            .iter()
            .filter(|&&w| mind(&a, w).greeting().is_some())
            .count();
    }
    let lead = leader(&a, &wolves).expect("a leader out at dusk");
    let went = flat(start, pos(&a, lead));
    eprintln!(
        "at dusk: leader {:?}, went {went:.0} m; greeting frames {greets}",
        { mind(&a, lead).pack_bout() }
    );
    assert!(went > 50.0, "away at dusk: {went:.0} m");
    assert!(greets > 0, "up from the day's rest, they greet the leader");
}
