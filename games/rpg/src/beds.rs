//! Beds the player sleeps in. E on a [`Bed`] rests eight hours (the clock jumps and vitals come
//! back) and leaves you rested for half a day (skills learn a tenth faster, the quests'
//! `$rested`). An inn's bed asks its price first (`rpg.rent_room`); a bed of your own or one
//! nobody keeps is free. Villagers sleep on the same beds through their `UseSpot`s.

use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use serde_json::json;

/// A bed the player can sleep in: `rent` chits a night, 0 for nothing.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct Bed {
    pub rent: u32,
    /// The inn's place id (the story's places), where a night paid for here says you lodge: the
    /// story's `lodging` fact, that the night watch's "who goes there?" can be answered with.
    pub inn: &'static str,
}

/// Hours a night's sleep takes.
const NIGHT_HOURS: f64 = 8.0;

/// What the use key says on a bed.
fn verb(bed: &Bed) -> String {
    if bed.rent > 0 {
        format!("Rent a bed ({} chits)", bed.rent)
    } else {
        "Sleep".into()
    }
}

/// New beds get their prompt.
pub fn prompt_beds(mut commands: Commands, beds: Query<(Entity, &Bed), Without<Interactable>>) {
    for (e, bed) in &beds {
        commands
            .entity(e)
            .insert(Interactable::new(verb(bed)).reach(2.0));
    }
}

/// The use key on a bed: the player sleeps (paying first at an inn).
pub fn use_beds(mut commands: Commands, mut used: MessageReader<Interact>, beds: Query<&Bed>) {
    for u in used.read() {
        let Ok(bed) = beds.get(u.target).copied() else {
            continue;
        };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if crate::flow::hero(world) != Some(actor) {
                return;
            }
            // The sleep screen: how long, and what it gives (it sleeps through `sleep`).
            crate::hud::wait::open_sleep(world, bed);
        });
    }
}

/// The player sleeps in `bed`: pays its rent, then the night passes.
pub fn sleep(world: &mut World, bed: Bed) {
    let call =
        |world: &mut World, api: &str, args| engine::core::registry::call_api(world, api, args);
    let out = if bed.rent > 0 {
        call(world, "rpg.rent_room", json!({"price": bed.rent}))
    } else {
        call(
            world,
            "rpg.rest",
            json!({"hours": NIGHT_HOURS, "bed": true}),
        )
    };
    let (title, kind) = match &out {
        Ok(v) if v["ok"] == false => (
            format!(
                "You can't pay for the bed: {}",
                v["why"].as_str().unwrap_or("no money")
            ),
            "warn",
        ),
        Ok(_) => {
            if bed.rent > 0 && !bed.inn.is_empty() {
                let _ = call(world, "story.facts", json!({"set": {"lodging": bed.inn}}));
            }
            // The game saves when you sleep (wiki play/difficulty.md, "Saving").
            crate::saves::autosave_soon(world);
            ("You sleep the night through".to_string(), "good")
        }
        Err(e) => (format!("You can't sleep here: {e}"), "bad"),
    };
    let _ = call(world, "ui.notify", json!({"title": title, "kind": kind}));
}

/// The bed systems.
pub fn register(app: &mut App) {
    app.add_systems(Update, (prompt_beds, use_beds).chain());
}
