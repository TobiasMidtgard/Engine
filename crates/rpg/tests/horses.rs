//! Horses in a running world: buying one at Halfbell's stable (not without the money, not
//! twice, not a farm's lent cob), what the player then sees of the horses, and the road at a
//! horse's pace while riding.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::horses::{self, Steeds};
use engine_rpg::*;
use engine_world::{Interactor, WorldPlugin};
use serde_json::json;

fn app() -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((
        WorldPlugin,
        RpgPlugin {
            records: Some(RpgRecords::base()),
        },
    ));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

#[test]
fn buying_a_horse_at_halfbell_and_riding_the_road() {
    let mut app = app();
    app.update();
    let p = app
        .world
        .spawn((
            Interactor,
            Progress::default(),
            Belongings {
                chits: 1000,
                ..Default::default()
            },
        ))
        .id();
    let poor = horses::buy(&mut app.world, p, "hazel").unwrap_err();
    assert!(poor.contains("15 ascents"), "{poor}");
    app.world.get_mut::<Belongings>(p).unwrap().chits = 2000;
    let r = call_api(&mut app.world, "rpg.buy_horse", json!({"id": "hazel"})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(app.world.get::<Belongings>(p).unwrap().chits, 500);
    assert!(app.world.get::<Steeds>(p).unwrap().has("hazel"));
    assert!(
        horses::buy(&mut app.world, p, "hazel")
            .unwrap_err()
            .contains("yours")
    );
    assert!(
        horses::buy(&mut app.world, p, "bracken").is_err(),
        "a lent cob isn't sold"
    );
    let h = call_api(&mut app.world, "rpg.horses", json!({})).unwrap();
    let hazel = h["horses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == "hazel")
        .unwrap();
    assert_eq!(hazel["yours"], true);
    assert_eq!(hazel["price_words"], "15 ascents");
    // The road at a horse's pace while riding.
    assert_eq!(horses::pace_kmh(&app.world, p), travel::WALK_KMH);
    app.world.get_mut::<Steeds>(p).unwrap().riding = Some("hazel".into());
    assert_eq!(horses::pace_kmh(&app.world, p), horses::RIDE_KMH);
    // A gift: lent, for nothing.
    call_api(
        &mut app.world,
        "rpg.give_horse",
        json!({"id": "bracken", "lent": true}),
    )
    .unwrap();
    let s = app.world.get::<Steeds>(p).unwrap();
    assert!(s.get("bracken").is_some_and(|b| b.lent));
}

/// Saddlebags: what the horse near carries adds to the carry limit, and goes when it does.
#[test]
fn saddlebags_add_to_what_you_can_carry() {
    let mut app = app();
    let p = app
        .world
        .spawn((
            Interactor,
            Progress::default(),
            Attributes::default(),
            Belongings::default(),
        ))
        .id();
    app.update();
    let base = app.world.get::<CharacterStats>(p).unwrap().carry_limit_kg;
    app.world
        .entity_mut(p)
        .insert(horses::CarryExtra { kg: 50.0 });
    app.update();
    let more = app.world.get::<CharacterStats>(p).unwrap().carry_limit_kg;
    assert!((more - base - 50.0).abs() < 1e-3, "{base} {more}");
    app.world.entity_mut(p).remove::<horses::CarryExtra>();
    app.update();
    let back = app.world.get::<CharacterStats>(p).unwrap().carry_limit_kg;
    assert!((back - base).abs() < 1e-3);
}
