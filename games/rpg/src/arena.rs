//! The arena's bouts (First Blood): a bout fighter (`Bout fighter 1`, `2`, `3`, brought in by
//! the quest) who is beaten down to a quarter of their health yields instead of fighting to
//! the death. They drop their aggression, kneel (`surrender`), stop fighting, and the story
//! hears that the bout is won (`$bout_N_won`). A fighter killed outright still counts: the
//! quest also takes `dead("Bout fighter N")`.

use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::{MindEffect, MindKind};
use engine_npc::agent::NpcVitals;
use serde_json::json;

/// The name the quest gives a bout's fighter, before its number.
pub const FIGHTER: &str = "Bout fighter ";
/// A fighter yields at this share of their health.
const YIELD_AT: f32 = 0.25;
/// How long a yielded fighter stays calm, s.
const CALM_S: f32 = 600.0;

/// A bout fighter who has yielded.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Yielded;

/// Which bout a fighter's name is for (`Bout fighter 2` is bout 2).
pub fn bout_of(name: &str) -> Option<u32> {
    name.strip_prefix(FIGHTER)?.trim().parse().ok()
}

/// Beaten bout fighters yield: calm, kneeling, out of the fight, and the bout won.
pub fn yield_bouts(
    mut commands: Commands,
    fighters: Query<(Entity, &Name, &NpcVitals), Without<Yielded>>,
    mut minds: MessageWriter<MindEffect>,
    mut triggers: MessageWriter<AnimationTrigger>,
) {
    for (e, name, v) in &fighters {
        let Some(n) = bout_of(name.as_str()) else {
            continue;
        };
        if v.downed || v.health > v.max_health * YIELD_AT {
            continue;
        }
        commands.entity(e).insert(Yielded);
        minds.write(MindEffect {
            target: e,
            kind: MindKind::Calm,
            secs: CALM_S,
            source: None,
        });
        triggers.write(AnimationTrigger {
            entity: e,
            name: "surrender".into(),
        });
        let who = name.as_str().to_string();
        commands.queue(move |world: &mut World| {
            let call =
                |w: &mut World, api: &str, args| engine::core::registry::call_api(w, api, args);
            let fact = format!("bout_{n}_won");
            if let Err(e) = call(world, "story.facts", json!({"set": {fact: true}})) {
                tracing::warn!("arena: {e}");
            }
            // Out of the fight: no orders, no squad target.
            let _ = call(world, "npc.order", json!({"ids": who, "order": "clear"}));
        });
    }
}

/// The arena's systems.
pub fn register(app: &mut App) {
    app.add_systems(Update, yield_bouts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fighters_name_says_its_bout() {
        assert_eq!(bout_of("Bout fighter 2"), Some(2));
        assert_eq!(bout_of("Bout fighter"), None);
        assert_eq!(bout_of("Bandit 1"), None);
    }
}
