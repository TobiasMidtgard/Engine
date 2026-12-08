//! The boar rut: in the winter a grown male, alone the rest of the year, seeks out a sounder,
//! keeps with it and courts its sows with a grunting song, and lies up with them by day; two
//! males with one sounder champ their jaws, strut shoulder to shoulder and fight, or one gives
//! way first, and the loser leaves.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::social::Stage;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

const DECEMBER: f32 = 345.0;
const JUNE: f32 = 172.0;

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
    w.temperature_c = 3.0;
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

/// Sows (and a yearling or two) round `at`.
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

/// A grown male, alone.
fn tusker(app: &mut App, at: DVec3, herd: u32, scale: f32) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                male: true,
                scale,
                range: 80.0,
                ..Animal::new(Species::Boar)
            },
            Herd(herd),
        ))
        .id()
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

fn nearest(app: &App, p: DVec3, of: &[Entity]) -> f64 {
    of.iter()
        .map(|&s| flat(pos(app, s), p))
        .fold(f64::MAX, f64::min)
}

/// A night with a sounder and a tusker 160 m off: how near he ended to a sow, how long he spent
/// at a sow's flank, how many sows he went to, and how often he grunted his courting song.
fn night(doy: f32) -> (App, Entity, Vec<Entity>, f64, f64, usize, usize) {
    let mut a = app(21.5, -0.3, doy);
    let sows = sounder(&mut a, DVec3::ZERO, 4, 3);
    let boar = tusker(&mut a, DVec3::new(160.0, 0.0, 40.0), 20, 1.1);
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let (mut flank, mut grunts) = (0.0, 0);
    let mut courted = Vec::new();
    for _ in 0..60 * 600 {
        a.update();
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        grunts += cursor
            .read(msgs)
            .filter(|c| c.entity == boar && c.call == "grunt" && c.urgency >= 0.4)
            .count();
        if let Some(s) = mind(&a, boar).herding() {
            if !courted.contains(&s) {
                courted.push(s);
            }
            if flat(pos(&a, boar), pos(&a, s)) < 1.6 {
                flank += 1.0 / 60.0;
            }
        }
    }
    let near = nearest(&a, pos(&a, boar), &sows);
    (a, boar, sows, near, flank, courted.len(), grunts)
}

#[test]
fn a_tusker_seeks_out_a_sounder_in_december_courts_its_sows_and_lies_up_with_them() {
    let (mut a, boar, sows, near, flank, courted, grunts) = night(DECEMBER);
    eprintln!(
        "in December: {near:.1} m from a sow after ten minutes, {flank:.0} s at a sow's flank, \
         {courted} sows courted, {grunts} grunts"
    );
    assert!(near < 4.0, "he joins the sounder: {near:.1} m");
    assert!(flank > 120.0, "nosing at a sow's flank: {flank:.0} s");
    assert!(courted >= 2, "going from sow to sow: {courted}");
    assert!(grunts >= 60, "with his grunting song: {grunts}");

    // By day he lies up with them.
    clock(&mut a, 9.0, 0.6);
    a.update_n(60 * 240);
    let lair = mind(&a, sows[0]).lair().expect("the sounder has a bed");
    let m = mind(&a, boar);
    let d = flat(pos(&a, boar), lair);
    eprintln!(
        "by day he is {d:.1} m from the sounder's bed, {:?}",
        m.state
    );
    assert_eq!(m.state, AnimalState::Rest, "lying up");
    assert!(d < 8.0, "with the sounder: {d:.1} m");

    let (_, _, _, near, _, _, grunts) = night(JUNE);
    eprintln!("in June: {near:.1} m from a sow, {grunts} grunts");
    assert!(near > 60.0, "alone out of the rut: {near:.1} m");
    assert_eq!(grunts, 0, "and no courting song");
}

/// Two tuskers come to one sounder: the stages of their contest, how long they strutted
/// shoulder to shoulder and fought, how often they champed (popping their jaws), and how far from the sounder each
/// was afterwards (the first one's, the second's).
fn contest(k: u32) -> (Vec<Stage>, f64, f64, usize, f64, f64) {
    let mut a = app(21.5, -0.3, DECEMBER);
    let sows = sounder(&mut a, DVec3::ZERO, 5, 3);
    let ang = k as f64 * 1.3 + 0.4;
    let near = k as f64 * 2.1;
    let one = tusker(
        &mut a,
        DVec3::new(near.cos() * 6.0, 0.0, near.sin() * 6.0),
        20,
        1.1,
    );
    let two = tusker(
        &mut a,
        DVec3::new(ang.cos() * 120.0, 0.0, ang.sin() * 120.0),
        21,
        1.1,
    );
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let mut stages: Vec<Stage> = Vec::new();
    let (mut strut, mut fought, mut champs) = (0.0, 0.0, 0);
    for _ in 0..60 * 600 {
        a.update();
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        champs += cursor.read(msgs).filter(|c| c.call == "jaw_pop").count();
        let stage = mind(&a, one)
            .contest()
            .or(mind(&a, two).contest())
            .map(|c| c.1);
        if let Some(s) = stage
            && stages.last() != Some(&s)
        {
            stages.push(s);
        }
        let d = flat(pos(&a, one), pos(&a, two));
        if stage == Some(Stage::Walk) && d < 2.2 {
            strut += 1.0 / 60.0;
        }
        if stage == Some(Stage::Clash) && d < 2.2 {
            fought += 1.0 / 60.0;
        }
        if stages.contains(&Stage::Over) && stage.is_none() {
            a.update_n(60 * 60);
            break;
        }
    }
    let center = sows.iter().map(|&s| pos(&a, s)).sum::<DVec3>() / sows.len() as f64;
    (
        stages,
        strut,
        fought,
        champs,
        flat(pos(&a, one), center),
        flat(pos(&a, two), center),
    )
}

#[test]
fn two_tuskers_at_one_sounder_champ_strut_and_fight_and_the_loser_leaves() {
    let (mut fights, mut early) = (0, 0);
    for k in 0..5 {
        let (stages, strut, fought, champs, one, two) = contest(k);
        eprintln!(
            "contest {k}: {stages:?}; strutting {strut:.0} s, fighting {fought:.0} s, \
             {champs} champs; after, {one:.0} m and {two:.0} m from the sounder"
        );
        assert!(
            stages.contains(&Stage::Roar),
            "they stand off champing first"
        );
        assert!(champs >= 4, "champing their jaws: {champs}");
        assert_eq!(stages.last(), Some(&Stage::Over), "and it is settled");
        if stages.contains(&Stage::Clash) {
            assert!(stages.contains(&Stage::Walk), "a strut before a fight");
            assert!(strut > 8.0, "shoulder to shoulder: {strut:.0} s");
            assert!(fought > 5.0, "they fought: {fought:.0} s");
            fights += 1;
        } else {
            early += 1;
        }
        let (won, lost) = (one.min(two), one.max(two));
        assert!(won < 25.0, "the winner stays with the sows: {won:.0} m");
        assert!(lost > 60.0, "the loser leaves: {lost:.0} m");
    }
    assert!(fights >= 1, "some come to a fight");
    assert!(early >= 1, "some end before one");
}
