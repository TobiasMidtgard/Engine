//! The rut and band life: a stag roars in the autumn, most at dusk; he goes out round a hind
//! that strays and turns her back; two stags roar at each other, walk side by side and lock
//! antlers, or one gives way first; horses groom in pairs, each with its own partner; a
//! stallion drives his band off from another band's stallion.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::social::Stage;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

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
    let mut w = app.world.resource_mut::<WeatherState>();
    w.time_of_day_h = hour;
    w.sun_direction = Vec3::new(0.6, sun_y, -0.4).normalize();
    w.day_of_year = doy;
    w.temperature_c = 10.0;
    w.wind = Vec3::ZERO;
    w.precipitation_mm_h = 0.0;
    w.cloud_cover = 0.3;
    app
}

const OCTOBER: f32 = 280.0;
const JUNE: f32 = 172.0;

fn spawn(app: &mut App, species: Species, male: bool, at: DVec3, herd: u32) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                male,
                range: 60.0,
                ..Animal::new(species)
            },
            Herd(herd),
        ))
        .id()
}

/// A stag and his hinds round `at`.
fn harem(app: &mut App, at: DVec3, hinds: usize, herd: u32) -> (Entity, Vec<Entity>) {
    let stag = spawn(app, Species::Deer, true, at, herd);
    let hinds = (0..hinds)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 3.0 + 1.5 * (k as f64).sqrt();
            spawn(
                app,
                Species::Deer,
                false,
                at + DVec3::new(a.cos() * r, 0.0, a.sin() * r),
                herd,
            )
        })
        .collect();
    (stag, hinds)
}

fn mind(app: &App, e: Entity) -> &AnimalMind {
    app.world.get::<AnimalMind>(e).unwrap()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn facing(app: &App, e: Entity) -> Vec3 {
    let f = app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z;
    Vec3::new(f.x, 0.0, f.z).normalize_or_zero()
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn center(app: &App, of: &[Entity]) -> DVec3 {
    of.iter().map(|&e| pos(app, e)).sum::<DVec3>() / of.len() as f64
}

#[test]
fn a_stag_roars_in_the_rut_most_at_dusk_and_not_in_summer() {
    let roars = |hour: f32, sun_y: f32, doy: f32| {
        let mut a = app(hour, sun_y, doy);
        let (stag, _) = harem(&mut a, DVec3::ZERO, 5, 1);
        let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
        let mut n = 0;
        for _ in 0..60 * 600 {
            a.update();
            let msgs = a.world.resource::<Messages<AnimalCall>>();
            n += cursor
                .read(msgs)
                .filter(|c| c.entity == stag && c.call == "roar")
                .count();
        }
        n
    };
    let dusk = roars(18.5, 0.05, OCTOBER);
    let noon = roars(13.0, 0.8, OCTOBER);
    let summer = roars(18.5, 0.05, JUNE);
    eprintln!(
        "in ten minutes the stag roared {dusk} times at dusk in October, {noon} at noon, {summer} at dusk in June"
    );
    assert!(dusk >= 8, "he roars in the rut: {dusk}");
    assert!(dusk > noon * 2, "most at dusk: {dusk} against {noon}");
    assert_eq!(summer, 0, "not in summer");
}

#[test]
fn a_stag_goes_round_a_hind_that_strays_and_turns_her_back() {
    let mut a = app(10.0, 0.6, OCTOBER);
    let (stag, hinds) = harem(&mut a, DVec3::ZERO, 5, 1);
    a.update_n(60 * 20);
    let stray = hinds[2];
    let rest: Vec<Entity> = hinds.iter().copied().filter(|&h| h != stray).collect();
    let c = center(&a, &rest);
    a.world.get_mut::<Transform>(stray).unwrap().translation = c + DVec3::new(30.0, 0.0, 0.0);
    let (mut went, mut back, mut closest) = (false, None, f64::MAX);
    for k in 0..60 * 90 {
        a.update();
        let d = flat(pos(&a, stag), pos(&a, stray));
        closest = closest.min(d);
        went |= mind(&a, stag).herding() == Some(stray);
        if back.is_none() && flat(pos(&a, stray), center(&a, &rest)) < 12.0 {
            back = Some(k as f64 / 60.0);
        }
    }
    eprintln!(
        "the stag went out to her (to {closest:.1} m); she was back with the others after {back:?} s"
    );
    assert!(went, "he goes out round her");
    assert!(closest < 6.0, "right up to her: {closest:.1} m");
    assert!(back.is_some_and(|t| t < 60.0), "and turns her back");
}

/// One contest, the challenger coming from `from`: the stages it went through, how long the
/// pair walked side by side and stood locked, and how far apart they were half a minute after.
fn contest(from: DVec3) -> (Vec<Stage>, f64, f64, f64) {
    let mut a = app(17.0, 0.3, OCTOBER);
    let (holder, _) = harem(&mut a, DVec3::ZERO, 5, 1);
    let rival = spawn(&mut a, Species::Deer, true, from, 2);
    let mut stages: Vec<Stage> = Vec::new();
    let (mut abreast, mut locked) = (0.0, 0.0);
    for _ in 0..60 * 360 {
        a.update();
        let stage = mind(&a, rival).contest().map(|c| c.1);
        if let Some(s) = stage
            && stages.last() != Some(&s)
        {
            stages.push(s);
        }
        let d = flat(pos(&a, holder), pos(&a, rival));
        let (fh, fr) = (facing(&a, holder), facing(&a, rival));
        if stage == Some(Stage::Walk) && (1.5..4.0).contains(&d) && fh.dot(fr) > 0.5 {
            abreast += 1.0 / 60.0;
        }
        if stage == Some(Stage::Clash) && d < 3.0 && fh.dot(fr) < -0.6 {
            locked += 1.0 / 60.0;
        }
        if stages.contains(&Stage::Over) && stage.is_none() {
            a.update_n(60 * 30);
            break;
        }
    }
    let apart = flat(pos(&a, holder), pos(&a, rival));
    (stages, abreast, locked, apart)
}

#[test]
fn two_stags_roar_walk_side_by_side_and_lock_antlers_or_one_gives_way() {
    let mut fights = 0;
    let mut early = 0;
    for k in 0..6 {
        let ang = k as f64 * 1.1 + 0.3;
        let r = 85.0 + 7.0 * k as f64;
        let (stages, abreast, locked, apart) =
            contest(DVec3::new(ang.cos() * r, 0.0, ang.sin() * r));
        eprintln!(
            "contest {k}: {stages:?}; side by side {abreast:.0} s, locked {locked:.0} s, {apart:.0} m apart after"
        );
        assert_eq!(
            stages.first(),
            Some(&Stage::Approach),
            "the challenger comes up"
        );
        assert!(
            stages.contains(&Stage::Roar),
            "they roar at each other first"
        );
        assert_eq!(stages.last(), Some(&Stage::Over), "and it is settled");
        if stages.contains(&Stage::Clash) {
            assert!(stages.contains(&Stage::Walk), "a walk before a fight");
            assert!(abreast > 10.0, "they walked side by side: {abreast:.0} s");
            assert!(locked > 5.0, "they locked antlers: {locked:.0} s");
            fights += 1;
        } else {
            early += 1;
        }
        assert!(apart > 30.0, "the loser is driven off: {apart:.0} m");
    }
    assert!(fights >= 1, "some contests come to a fight");
    assert!(early >= 1, "some end before one");
}

#[test]
fn horses_groom_in_pairs_each_with_its_own_partner() {
    let mut a = app(10.0, 0.6, JUNE);
    let band: Vec<Entity> = (0..6)
        .map(|k| {
            let ang = k as f64 * 2.4;
            let r = 3.0 * (k as f64 + 1.0).sqrt();
            spawn(
                &mut a,
                Species::Horse,
                false,
                DVec3::new(ang.cos() * r, 0.0, ang.sin() * r),
                5,
            )
        })
        .collect();
    let mut partners: std::collections::HashMap<Entity, std::collections::HashSet<Entity>> =
        Default::default();
    let (mut bouts, mut lengths) = (0, Vec::new());
    let mut started: std::collections::HashMap<Entity, f64> = Default::default();
    let (mut together, mut in_place, mut threes) = (0.0, 0.0, 0);
    for k in 0..60 * 60 * 30 {
        a.update();
        if k % 15 != 0 {
            continue;
        }
        let t = k as f64 / 60.0;
        for &h in &band {
            let with = mind(&a, h).grooming();
            match (with, started.get(&h).copied()) {
                (Some(w), None) => {
                    started.insert(h, t);
                    partners.entry(h).or_default().insert(w);
                }
                (None, Some(from)) => {
                    started.remove(&h);
                    bouts += 1;
                    lengths.push(t - from);
                }
                _ => {}
            }
            if let Some(w) = with {
                let d = flat(pos(&a, h), pos(&a, w));
                let settled = mind(&a, h).state == AnimalState::Graze
                    && mind(&a, w).state == AnimalState::Graze;
                if mind(&a, w).grooming() == Some(h) && d < 2.0 && settled {
                    together += 0.25;
                    if facing(&a, h).dot(facing(&a, w)) > 0.5 {
                        in_place += 0.25;
                    }
                }
                let on_w = band
                    .iter()
                    .filter(|&&o| o != h && mind(&a, o).grooming() == Some(w))
                    .count();
                if on_w > 1 {
                    threes += 1;
                }
            }
        }
    }
    let mean = lengths.iter().sum::<f64>() / lengths.len().max(1) as f64;
    let one = partners.values().filter(|p| p.len() == 1).count();
    eprintln!(
        "{bouts} grooming turns in half an hour (a mean {mean:.0} s); {one} of {} horses groomed with \
         just one partner; side by side {together:.0} s, the same way {in_place:.0} s",
        partners.len()
    );
    assert!(bouts >= 6, "they groom: {bouts}");
    assert!(
        (30.0..160.0).contains(&mean),
        "a minute or two at a time: {mean:.0} s"
    );
    assert_eq!(one, partners.len(), "each with its own partner");
    assert_eq!(threes, 0, "only ever two at once");
    assert!(
        in_place > together * 0.7,
        "shoulder to shoulder, the same way"
    );
    assert!(together > 120.0, "close together: {together:.0} s");
}

#[test]
fn a_stallion_drives_his_band_off_from_another_bands_stallion() {
    let run = |stallions: bool| {
        let mut a = app(10.0, 0.6, JUNE);
        let mut bands = Vec::new();
        for (herd, at, n) in [(6, DVec3::ZERO, 5), (7, DVec3::new(40.0, 0.0, 0.0), 3)] {
            let lead = spawn(&mut a, Species::Horse, stallions, at, herd);
            let mares: Vec<Entity> = (0..n)
                .map(|k| {
                    let ang = k as f64 * 2.4;
                    let r = 2.5 * (k as f64 + 1.0).sqrt();
                    spawn(
                        &mut a,
                        Species::Horse,
                        false,
                        at + DVec3::new(ang.cos() * r, 0.0, ang.sin() * r),
                        herd,
                    )
                })
                .collect();
            bands.push((lead, mares));
        }
        let (stallion, mares) = bands[0].clone();
        let other = bands[1].1.clone();
        let (mut drove, mut behind, mut widest) = (0.0, 0.0, 0.0f64);
        for k in 0..60 * 120 {
            a.update();
            if k % 15 != 0 {
                continue;
            }
            let (c, o) = (center(&a, &mares), center(&a, &other));
            widest = widest.max(flat(c, o));
            if let Some(r) = mind(&a, stallion).driving() {
                drove += 0.25;
                let to_r = DVec2::new(r.x - c.x, r.z - c.z).normalize_or_zero();
                let s = pos(&a, stallion);
                if DVec2::new(s.x - c.x, s.z - c.z).dot(to_r) > 0.0 {
                    behind += 0.25;
                }
            }
        }
        (drove, behind, widest)
    };
    let (drove, behind, widest) = run(true);
    let (_, _, mares_only) = run(false);
    eprintln!(
        "the stallion drove his band {drove:.0} s ({behind:.0} s from the other's side); the bands \
         drew {widest:.0} m apart, against {mares_only:.0} m with no stallions"
    );
    assert!(drove > 10.0, "he drives them off");
    assert!(behind > drove * 0.6, "from between them and the other");
    assert!(widest > mares_only + 8.0, "and they draw apart");
}
