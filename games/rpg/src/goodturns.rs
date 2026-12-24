//! Good turns remembered: a hand lent about the Valley is a deed in the hero's reputation.
//!
//! The hero could take the other end of the carpenter's saw, peg out a neighbour's washing,
//! help raise a frame, sheet a woodpile before a storm and (round 72) limewash a house front,
//! and the folk thanked them, but the rules never heard of it: the story word `lent_a_hand`
//! went nowhere, so the West End's regard, its prices and the crier's thanks never moved. Now
//! each is a deed of help ([`WEIGHT`], half a full one: a small turn), known to the one helped
//! and a neighbour ([`KNOWN_BY`]), in the words of what was done ([`words`]); once a day for each
//! kind of help at each place, so a turn done over and over counts once.

use engine::prelude::*;
use engine::world::{GameClock, StoryEvent};
use serde_json::json;

use crate::flow::hero;

/// A small turn's weight as a deed (a full `help` is 4).
pub const WEIGHT: f64 = 2.0;
/// Who knows of it: the one helped and a neighbour.
pub const KNOWN_BY: u64 = 2;

/// The turns counted: (what, where, day).
#[derive(Resource, Debug, Clone, Default)]
pub struct GoodTurns {
    pub counted: Vec<(String, String, u64)>,
}

/// A good turn in the Valley's words.
pub fn words(item: &str, to: &str) -> String {
    let to = if to.is_empty() { "a neighbour" } else { to };
    match item {
        "sawing" => format!("Took the other end of {to}'s saw"),
        "washing" => format!("Gave {to} a hand with the washing"),
        "woodpile" => format!("Helped {to} sheet the woodpile before the storm"),
        "raising" => format!("Lent a hand at {to}'s raising"),
        "limewash" => format!("Helped {to} limewash the house front"),
        _ => format!("Lent {to} a hand"),
    }
}

/// Each `lent_a_hand` of the hero's, a deed (`Update`).
fn remember(mut commands: Commands, mut events: MessageReader<StoryEvent>) {
    for ev in events.read() {
        if ev.kind != "lent_a_hand" {
            continue;
        }
        let ev = ev.clone();
        commands.queue(move |world: &mut World| {
            if ev.actor.is_none() || ev.actor != hero(world) {
                return;
            }
            let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
            let key = (ev.item.clone(), ev.place.clone(), day);
            if world.resource::<GoodTurns>().counted.contains(&key) {
                return;
            }
            let to = ev
                .target
                .and_then(|t| world.get::<Name>(t))
                .map_or(String::new(), |n| n.as_str().to_string());
            let r = engine::core::registry::call_api(
                world,
                "rpg.deed",
                json!({"kind": "help", "weight": WEIGHT, "text": words(&ev.item, &to),
                       "to": to, "known_by": KNOWN_BY}),
            );
            match r {
                Ok(_) => world.resource_mut::<GoodTurns>().counted.push(key),
                Err(e) => tracing::debug!("goodturns: rpg.deed: {e}"),
            }
        });
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<GoodTurns>()
        .add_systems(Update, remember);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_turn_is_told_as_what_was_done() {
        assert_eq!(
            words("sawing", "Corin Wainer"),
            "Took the other end of Corin Wainer's saw"
        );
        assert_eq!(
            words("limewash", ""),
            "Helped a neighbour limewash the house front"
        );
        assert_eq!(words("whatever", "Hesse"), "Lent Hesse a hand");
    }
}
