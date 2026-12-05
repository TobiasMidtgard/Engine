//! Fighters who yield instead of fighting to the death.
//!
//! - The arena's bouts (First Blood): a bout fighter (`Bout fighter 1`, `2`, `3`, brought in by
//!   the quest) beaten down to a quarter of their health yields, and the story hears that the
//!   bout is won (`$bout_N_won`). A fighter killed outright still counts: the quest also takes
//!   `dead("Bout fighter N")`.
//! - Old Sorrel at the Burnt Mill yields the same way, or when the flooded cellar drives her up
//!   to the grinding floor ([`YieldNow`], from the mill); the story hears the event `surrender`
//!   by "Old Sorrel".
//!
//! Yielding: their aggression drops (calm), they kneel with their hands up and lay their weapon
//! down (the animation module's `surrender` param and its `weapon_drop` event), and their orders
//! and squad target are cleared.

use engine::prelude::*;
use engine::world::animation::{AnimationEvent, AnimationParams};
use engine::world::{MindEffect, MindKind};
use engine_anim::attach::BoneAttachment;
use engine_npc::agent::NpcVitals;
use serde_json::json;

/// The name the quest gives a bout's fighter, before its number.
pub const FIGHTER: &str = "Bout fighter ";
/// The Burnt Mill gang's leader, who would rather talk than die.
pub const SORREL: &str = "Old Sorrel";
/// A fighter yields at this share of their health.
const YIELD_AT: f32 = 0.25;
/// How long a yielded fighter stays calm, s.
const CALM_S: f32 = 600.0;

/// A fighter who has yielded.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Yielded;

/// Yield now, whatever their health (Sorrel driven up out of the flooded cellar).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct YieldNow;

/// Which bout a fighter's name is for (`Bout fighter 2` is bout 2).
pub fn bout_of(name: &str) -> Option<u32> {
    name.strip_prefix(FIGHTER)?.trim().parse().ok()
}

/// Whether someone of this name yields rather than fights to the death.
fn yields(name: &str) -> bool {
    bout_of(name).is_some() || name == SORREL
}

type Fighters<'a> = (
    Entity,
    &'a Name,
    &'a NpcVitals,
    Option<&'a mut AnimationParams>,
    Has<YieldNow>,
);

/// Beaten fighters who yield do: calm, kneeling, out of the fight, and the story told.
pub fn yield_fighters(
    mut commands: Commands,
    mut fighters: Query<Fighters, Without<Yielded>>,
    mut minds: MessageWriter<MindEffect>,
) {
    for (e, name, v, params, now) in &mut fighters {
        if !yields(name.as_str()) || v.downed || (!now && v.health > v.max_health * YIELD_AT) {
            continue;
        }
        commands.entity(e).insert(Yielded).remove::<YieldNow>();
        minds.write(MindEffect {
            target: e,
            kind: MindKind::Calm,
            secs: CALM_S,
            source: None,
        });
        // Kneel with the hands up (and stay down until the param goes back to 0).
        match params {
            Some(mut p) => p.set("surrender", 1.0),
            None => {
                let mut p = AnimationParams::default();
                p.set("surrender", 1.0);
                commands.entity(e).insert(p);
            }
        }
        let who = name.as_str().to_string();
        commands.queue(move |world: &mut World| {
            let call =
                |w: &mut World, api: &str, args| engine::core::registry::call_api(w, api, args);
            let told = match bout_of(&who) {
                Some(n) => call(
                    world,
                    "story.facts",
                    json!({"set": {format!("bout_{n}_won"): true}}),
                ),
                None => call(
                    world,
                    "story.event",
                    json!({"kind": "surrender", "actor": who}),
                ),
            };
            if let Err(e) = told {
                tracing::warn!("{who} yields: {e}");
            }
            // Out of the fight: no orders, no squad target.
            let _ = call(world, "npc.order", json!({"ids": who, "order": "clear"}));
        });
    }
}

/// A yielded fighter's weapon, laid down on the ground (`weapon_drop`), is let go of where the
/// hand put it.
pub fn lay_down_weapons(
    mut commands: Commands,
    mut heard: MessageReader<AnimationEvent>,
    yielded: Query<(), With<Yielded>>,
    held: Query<(Entity, &BoneAttachment)>,
) {
    for ev in heard.read() {
        if ev.name != "weapon_drop" || yielded.get(ev.entity).is_err() {
            continue;
        }
        let hand = ev.bone.as_deref().unwrap_or("hand_r");
        for (prop, a) in &held {
            if a.target == Some(ev.entity) && a.bone == hand {
                commands.entity(prop).remove::<BoneAttachment>();
            }
        }
    }
}

/// The yielding systems.
pub fn register(app: &mut App) {
    app.add_systems(Update, (yield_fighters, lay_down_weapons).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    #[test]
    fn a_fighters_name_says_its_bout() {
        assert_eq!(bout_of("Bout fighter 2"), Some(2));
        assert_eq!(bout_of("Bout fighter"), None);
        assert_eq!(bout_of("Bandit 1"), None);
        assert!(yields(SORREL) && !yields("Bandit 1"));
    }

    #[test]
    fn a_beaten_fighter_kneels_and_lays_the_sword_down() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        register(&mut app);
        let vitals = |health: f32| NpcVitals {
            health,
            max_health: 100.0,
            ..Default::default()
        };
        let fighter = app
            .world
            .spawn((Name::new("Bout fighter 1"), vitals(60.0)))
            .id();
        let bandit = app.world.spawn((Name::new("Bandit 1"), vitals(10.0))).id();
        let sorrel = app.world.spawn((Name::new(SORREL), vitals(90.0))).id();
        let sword = app
            .world
            .spawn(BoneAttachment {
                target: Some(fighter),
                bone: "hand_r".into(),
                ..Default::default()
            })
            .id();
        app.update();
        assert!(
            app.world.get::<Yielded>(fighter).is_none(),
            "still fighting"
        );
        app.world.get_mut::<NpcVitals>(fighter).unwrap().health = 20.0;
        app.world.entity_mut(sorrel).insert(YieldNow);
        app.update();
        for e in [fighter, sorrel] {
            assert!(app.world.get::<Yielded>(e).is_some());
            assert_eq!(
                app.world
                    .get::<AnimationParams>(e)
                    .unwrap()
                    .get("surrender"),
                1.0,
                "kneels"
            );
        }
        assert!(
            app.world.get::<Yielded>(bandit).is_none(),
            "bandits fight on"
        );
        assert!(app.world.get::<BoneAttachment>(sword).is_some());
        app.world.write_message(AnimationEvent {
            entity: fighter,
            name: "weapon_drop".into(),
            bone: Some("hand_r".into()),
        });
        app.update();
        assert!(
            app.world.get::<BoneAttachment>(sword).is_none(),
            "laid down"
        );
    }
}
