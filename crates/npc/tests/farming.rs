//! The farming year: the hands at work in a field sow it land by land in spring, and at
//! harvest go in as a band of reapers with a binder behind, leaving stooks (`engine_npc::farming`).

mod town;

use engine_core::prelude::*;
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::farming::{Farming, Part, REAP_SLOT_M};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, WeatherState};
use town::{app, flat, pos, seconds, spot, told, yard};

const FIELD: &str = "the north field";
/// The field: 20 m along x, 8 m across z, centred here.
const MID: DVec3 = DVec3::new(30.0, 0.0, 0.0);

/// The field at `hour` on `day` with `n` hands at work in it (their spots along its south
/// edge), and a cottage yard they live in.
fn field(day: u64, hour: f64, n: usize) -> (App, Vec<Entity>) {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(day, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(MID + DVec3::new(0.0, 0.0, 30.0)),
        SimulationFocus::default(),
    ));
    yard(
        &mut app,
        FIELD,
        MID + DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(10.0, 1.5, 4.0),
    );
    yard(
        &mut app,
        "home",
        DVec3::new(10.0, 1.5, 0.0),
        Vec3::new(4.0, 1.5, 4.0),
    );
    for k in 0..n {
        spot(
            &mut app,
            MID + DVec3::new(-6.0 + 4.0 * k as f64, 0.0, 3.0),
            SpotKind::Field,
            "",
            FIELD,
        );
    }
    let hands = (0..n)
        .map(|k| {
            let mut r = Resident::new(
                format!("npc.hand{k}"),
                Schedule {
                    blocks: vec![
                        Block::new(0.0, 24.0, Activity::Work)
                            .in_room(FIELD)
                            .at([SpotKind::Field]),
                    ],
                    week: 7,
                },
            );
            r.groups.push("trade.farmer".into());
            app.world
                .spawn((
                    Transform::from_translation(DVec3::new(10.0, 0.0, -2.0 + k as f64)),
                    r,
                    AnimationParams::default(),
                ))
                .id()
        })
        .collect();
    (app, hands)
}

fn param(app: &App, e: Entity, n: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .unwrap()
        .values
        .get(n)
        .copied()
        .unwrap_or(0.0)
}

/// Day of the game whose day of the year is `doy` (the year starts at the equinox, 80).
fn day_for(doy: u64) -> u64 {
    doy - 80
}

#[test]
fn at_harvest_the_hands_reap_abreast_with_a_binder_behind_and_leave_stooks() {
    let (mut app, hands) = field(day_for(220), 9.0, 4);
    let (mut abreast, mut behind, mut reaping, mut binding) = (0, 0, 0, 0);
    let mut fronts = Vec::new();
    for k in 0..(4 * 900) {
        seconds(&mut app, 0.25);
        let f = app.world.resource::<Farming>();
        let Some(w) = f.field(FIELD) else {
            continue;
        };
        if w.done {
            break;
        }
        if k % 40 == 0
            && let Some(b) = &w.band
        {
            fronts.push(b.front);
        }
        // The reapers in a line across the field, the binder behind them.
        let reapers: Vec<DVec3> = w
            .hands
            .iter()
            .filter(|h| matches!(h.part, Part::Reaper(_)) && h.engaged)
            .map(|h| pos(&app, h.who))
            .collect();
        let binder = w
            .hands
            .iter()
            .find(|h| matches!(h.part, Part::Binder(_)) && h.engaged)
            .map(|h| (h.who, pos(&app, h.who)));
        if reapers.len() == 3 {
            let xs: Vec<f64> = reapers.iter().map(|p| p.x).collect();
            let zs: Vec<f64> = reapers.iter().map(|p| p.z).collect();
            let spread_x = xs.iter().cloned().fold(f64::MIN, f64::max)
                - xs.iter().cloned().fold(f64::MAX, f64::min);
            let mut zs_sorted = zs.clone();
            zs_sorted.sort_by(f64::total_cmp);
            let gaps_ok = zs_sorted
                .windows(2)
                .all(|g| (g[1] - g[0] - REAP_SLOT_M).abs() < 0.6);
            if spread_x < 1.0 && gaps_ok {
                abreast += 1;
            }
            if let Some((_, bp)) = binder
                && let Some(b) = &w.band
            {
                let line_x = xs.iter().sum::<f64>() / 3.0;
                if (line_x - bp.x) * b.dir > 1.2 {
                    behind += 1;
                }
            }
        }
        for h in &w.hands {
            if param(&app, h.who, "reap") > 0.5 {
                reaping += 1;
            }
            if param(&app, h.who, "bind") > 0.5 {
                binding += 1;
            }
            let st = app.world.get::<ResidentState>(h.who).unwrap();
            assert_eq!(st.activity, Activity::Work);
        }
    }
    let f = app.world.resource::<Farming>();
    let w = f.field(FIELD).unwrap();
    assert!(abreast > 200, "the reapers in a line across: {abreast}");
    assert!(behind > 200, "the binder behind them: {behind}");
    assert!(reaping > 500 && binding > 100, "{reaping} {binding}");
    assert!(
        fronts.windows(2).all(|p| p[1] >= p[0] || p[1] < 0.5),
        "the cut only goes on (or starts the next swath): {fronts:?}"
    );
    assert!(w.done, "all cut: {:.2}", w.progress());
    assert!(
        (4..=12).contains(&w.stooks.len()),
        "stooks set up: {}",
        w.stooks.len()
    );
    // The stooks stand in the field, behind where the band was.
    for (s, _) in &w.stooks {
        assert!(
            (s.x - MID.x).abs() < 10.0 && (s.z - MID.z).abs() < 4.0,
            "{s}"
        );
    }
    assert_eq!(told(&app, "harvest_home").len(), 1);
    assert_eq!(told(&app, "stook").len(), w.stooks.len());
    assert_eq!(told(&app, "field_work").len(), 1);
    // Done: back to their spots, the poses put away.
    seconds(&mut app, 30.0);
    for &h in &hands {
        assert!(!app.world.resource::<Farming>().busy(h));
        assert_eq!(param(&app, h, "reap"), 0.0);
        assert_eq!(param(&app, h, "bind"), 0.0);
    }
}

#[test]
fn in_spring_the_hands_sow_the_field_land_by_land_end_to_end() {
    let (mut app, hands) = field(day_for(90), 9.0, 2);
    let mut walked = vec![0.0f64; hands.len()];
    let mut last: Vec<DVec3> = hands.iter().map(|&h| pos(&app, h)).collect();
    let mut sowing = 0;
    for _ in 0..(4 * 400) {
        seconds(&mut app, 0.25);
        let f = app.world.resource::<Farming>();
        if f.field(FIELD).is_some_and(|w| w.done) {
            break;
        }
        for (k, &h) in hands.iter().enumerate() {
            let p = pos(&app, h);
            if f.hand(h).is_some_and(|(_, x)| x.engaged) {
                walked[k] += flat(p, last[k]);
                if param(&app, h, "sow") > 0.5 {
                    sowing += 1;
                }
                // In the field.
                assert!(
                    (p.x - MID.x).abs() < 10.0 && (p.z - MID.z).abs() < 4.0,
                    "{p}"
                );
            }
            last[k] = p;
        }
    }
    let f = app.world.resource::<Farming>();
    let w = f.field(FIELD).unwrap();
    assert!(w.done, "sown: {:.2}", w.progress());
    assert_eq!(w.lands.len(), 2, "two lands 3 m wide in 6 m");
    for (k, d) in walked.iter().enumerate() {
        assert!(*d > 15.0, "hand {k} walked its land: {d:.1} m");
    }
    assert!(
        sowing > 200,
        "both cast seed the length of their lands: {sowing}"
    );
    assert_eq!(told(&app, "sown").len(), 1);
    // Sown: back to their old work in the field.
    seconds(&mut app, 25.0);
    for &h in &hands {
        let st = app.world.get::<ResidentState>(h).unwrap();
        assert_eq!(st.activity, Activity::Work);
        assert!(!app.world.resource::<Farming>().busy(h));
        assert_eq!(param(&app, h, "sow"), 0.0);
    }
}

#[test]
fn no_field_work_out_of_season_in_the_rain_or_when_quiet() {
    // Midwinter: the old work at the spots.
    let (mut app, hands) = field(day_for(365 + 10), 9.0, 2);
    seconds(&mut app, 20.0);
    assert!(app.world.resource::<Farming>().fields.is_empty());
    for &h in &hands {
        let st = app.world.get::<ResidentState>(h).unwrap();
        assert_eq!(st.activity, Activity::Work);
        assert!(!app.world.resource::<Farming>().busy(h));
    }
    // Harvest in the rain.
    let (mut app, hands) = field(day_for(220), 9.0, 2);
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 5.0;
    seconds(&mut app, 20.0);
    for &h in &hands {
        assert!(!app.world.resource::<Farming>().busy(h));
    }
    // Kept quiet.
    let (mut app, hands) = field(day_for(90), 9.0, 2);
    app.world.resource_mut::<Farming>().quiet = true;
    seconds(&mut app, 20.0);
    for &h in &hands {
        assert!(!app.world.resource::<Farming>().busy(h));
    }
}
