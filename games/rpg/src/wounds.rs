//! Bites bleed: an animal's bite (a wolf in the sheepfold, a guard dog, a boar's tusk) opens a
//! bleeding wound, kept in the body's
//! [`BodyInjuries`](engine::world::combat::BodyInjuries). The combat module bleeds it (health
//! as `Bleed` ticks) and lets it clot slowly; a bandage (`rpg.use_item`, `stops_bleeding`)
//! closes it at once. A wolf or a dog takes the forearm thrown up on its side; a harder bite
//! (a boar, a bear) the thigh.
//!
//! `rpg.wound` opens one for the story (the opening's "one of them got its teeth into my arm").
//!
//! Only people bleed this way (bodies whose health the RPG or the NPC module keeps); a bitten
//! sheep is the wildlife module's.

use engine::prelude::*;
use engine::world::combat::{BodyInjuries, BodyZone};
use engine::world::{DamageEvent, DamageKind};
use engine_npc::agent::NpcVitals;
use engine_npc::wildlife::Animal;
use engine_rpg::Vitals;

/// A bite this hard (health) bleeds fully; a weak one bleeds at least [`LEAST_BLEED`].
const FULL_BLEED_AT: f32 = 40.0;
const LEAST_BLEED: f32 = 0.2;
/// A bite this hard reaches the thigh; softer ones take the forearm thrown up against it.
const THIGH_AT: f32 = 30.0;

/// The part a biter at `from` takes, for a body at `at` facing `forward`: on the side it
/// stands, the forearm (thrown up against it), or the thigh for a `hard` bite.
pub fn bitten_zone(at: DVec3, forward: Vec3, from: DVec3, hard: bool) -> BodyZone {
    let to = (from - at).as_vec3();
    // Right of the facing (forward × up): a biter there takes the right leg.
    let right = forward.cross(Vec3::Y);
    let on_right = to.dot(right) >= 0.0;
    match (hard, on_right) {
        (true, true) => BodyZone::ThighR,
        (true, false) => BodyZone::ThighL,
        (false, true) => BodyZone::ForearmR,
        (false, false) => BodyZone::ForearmL,
    }
}

/// How much a bite of `amount` health bleeds (0..1).
pub fn bite_bleeding(amount: f32) -> f32 {
    (amount / FULL_BLEED_AT).clamp(LEAST_BLEED, 1.0)
}

type People<'a> = (
    &'a Transform,
    Option<&'a mut BodyInjuries>,
    Has<Vitals>,
    Has<NpcVitals>,
);

/// Animals' bites open bleeding wounds on the people they bite.
pub fn bites_bleed(
    mut commands: Commands,
    mut hits: MessageReader<DamageEvent>,
    animals: Query<&Transform, With<Animal>>,
    mut people: Query<People, Without<Animal>>,
) {
    for hit in hits.read() {
        if hit.amount <= 0.0 || !matches!(hit.kind, DamageKind::Slash | DamageKind::Pierce) {
            continue;
        }
        let Some(from) = hit.source.and_then(|s| animals.get(s).ok()) else {
            continue;
        };
        let Ok((t, injuries, rpg, npc)) = people.get_mut(hit.target) else {
            continue;
        };
        if !rpg && !npc {
            continue;
        }
        let zone = bitten_zone(
            t.translation,
            t.forward(),
            from.translation,
            hit.amount >= THIGH_AT,
        );
        let open = |inj: &mut BodyInjuries| {
            let z = inj.get_mut(zone);
            z.bleeding = (z.bleeding + bite_bleeding(hit.amount)).min(1.0);
            z.wound = (z.wound + hit.amount / 100.0).min(1.0);
        };
        match injuries {
            Some(mut inj) => open(&mut inj),
            None => {
                let mut inj = BodyInjuries::default();
                open(&mut inj);
                commands.entity(hit.target).insert(inj);
            }
        }
    }
}

/// A body part by its snake-case name (`forearm_l`, `thigh_r`, `head`).
pub fn zone_named(name: &str) -> Option<BodyZone> {
    let want = name.replace(['_', ' ', '-'], "").to_lowercase();
    BodyZone::ALL
        .into_iter()
        .find(|z| format!("{z:?}").to_lowercase() == want)
}

/// Opens a wound on `e`'s `zone`: at least this much bleeding and wound (0..1).
pub fn open_wound(world: &mut World, e: Entity, zone: BodyZone, bleeding: f32, wound: f32) {
    let mut inj = world.get::<BodyInjuries>(e).copied().unwrap_or_default();
    let z = inj.get_mut(zone);
    z.bleeding = z.bleeding.max(bleeding.clamp(0.0, 1.0));
    z.wound = z.wound.max(wound.clamp(0.0, 1.0));
    world.entity_mut(e).insert(inj);
}

/// The wound systems, and `rpg.wound`.
pub fn register(app: &mut App) {
    app.add_systems(Update, bites_bleed);
    app.register_api(
        "rpg.wound",
        "Opens a bleeding wound for the story: {who: name (the hero when left out), zone: \
         forearm_l, bleeding: 0..1 (0.5), wound: 0..1 (0.2)}. It bleeds and clots like a bite; a \
         bandage closes it. Takes the larger of what is there and what is asked.",
        r#"{"zone": "forearm_l", "bleeding": 0.5}"#,
        |world, args: serde_json::Value| {
            let e = match args.get("who").and_then(serde_json::Value::as_str) {
                Some(who) => crate::flow::find_person(world, who)
                    .ok_or_else(|| format!("there is no {who} to wound"))?,
                None => crate::flow::hero(world).ok_or("no hero")?,
            };
            let name = args
                .get("zone")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("forearm_l");
            let zone = zone_named(name).ok_or_else(|| format!("no body part '{name}'"))?;
            let num =
                |k: &str, d: f64| args.get(k).and_then(serde_json::Value::as_f64).unwrap_or(d);
            open_wound(
                world,
                e,
                zone,
                num("bleeding", 0.5) as f32,
                num("wound", 0.2) as f32,
            );
            Ok(serde_json::json!({"ok": true, "zone": format!("{zone:?}")}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_npc::wildlife::Species;

    #[test]
    fn a_biter_takes_the_arm_on_its_side() {
        let at = DVec3::ZERO;
        // Facing -Z, right is +X.
        let f = Vec3::NEG_Z;
        assert_eq!(bitten_zone(at, f, DVec3::X, false), BodyZone::ForearmR);
        assert_eq!(bitten_zone(at, f, -DVec3::X, false), BodyZone::ForearmL);
        assert_eq!(bitten_zone(at, f, -DVec3::X, true), BodyZone::ThighL);
        assert!(bite_bleeding(20.0) > 0.4 && bite_bleeding(1.0) == LEAST_BLEED);
        assert_eq!(bite_bleeding(80.0), 1.0);
        assert_eq!(zone_named("forearm_l"), Some(BodyZone::ForearmL));
        assert_eq!(zone_named("Thigh R"), Some(BodyZone::ThighR));
        assert_eq!(zone_named("tail"), None);
    }

    #[test]
    fn a_wolf_bite_bleeds_and_a_sheep_kick_does_not() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        register(&mut app);
        let hand = app
            .world
            .spawn((
                Name::new("Valley hand"),
                Transform::from_xyz(0.0, 0.95, 0.0),
                Vitals::default(),
            ))
            .id();
        let wolf = app
            .world
            .spawn((
                Animal {
                    species: Species::Wolf,
                    ..Default::default()
                },
                Transform::from_xyz(-1.0, 0.0, 0.0),
            ))
            .id();
        let ewe = app
            .world
            .spawn((
                Animal {
                    species: Species::Sheep,
                    ..Default::default()
                },
                Transform::from_xyz(1.0, 0.0, 0.0),
            ))
            .id();
        let bite = |target, source, kind| DamageEvent {
            target,
            amount: 20.0,
            kind,
            point: DVec3::new(0.0, 0.6, 0.0),
            impulse: Vec3::ZERO,
            source: Some(source),
        };
        app.world.write_message(bite(hand, ewe, DamageKind::Blunt));
        app.world.write_message(bite(ewe, wolf, DamageKind::Slash));
        app.update();
        assert!(
            app.world.get::<BodyInjuries>(hand).is_none(),
            "a kick is no bite"
        );
        assert!(
            app.world.get::<BodyInjuries>(ewe).is_none(),
            "sheep are wildlife's"
        );
        app.world.write_message(bite(hand, wolf, DamageKind::Slash));
        app.update();
        let inj = app.world.get::<BodyInjuries>(hand).unwrap();
        // The wolf stands at -X, left of a body facing -Z.
        assert!(inj.get(BodyZone::ForearmL).bleeding > 0.4);
        assert_eq!(inj.get(BodyZone::ForearmR).bleeding, 0.0);
        // The story's wound takes the larger: no less than the bite already bled.
        open_wound(&mut app.world, hand, BodyZone::ForearmL, 0.3, 0.1);
        let inj = app.world.get::<BodyInjuries>(hand).unwrap();
        assert!(inj.get(BodyZone::ForearmL).bleeding > 0.4);
    }
}
