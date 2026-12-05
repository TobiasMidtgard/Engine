//! Houses on fire in saves. The fire module keeps its room fires only while the game runs, so
//! the game writes down which rooms were alight when it saved ([`HouseFires`], in the save)
//! and sets them alight again after a load: a save in the burning tavern loads with the
//! tavern burning.
//!
//! Rooms that had burnt out are kept too (`left` near 0) and are not lit again.

use engine::prelude::*;
use engine_fire::rooms::RoomFires;
use serde::{Deserialize, Serialize};

/// Below this share of its timber left, a room has burnt out.
const BURNT_OUT: f32 = 0.05;

/// One room alight when the game was saved.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedFire {
    /// The room's name (a place id: `tavern.common`).
    pub room: String,
    /// Share of its walls' and ceiling's timber left, 0..1 (1: only what stood in it burnt).
    pub left: f32,
    pub flashed_over: bool,
}

/// The rooms alight at the last save (saved with the game).
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HouseFires {
    pub rooms: Vec<SavedFire>,
}

impl HouseFires {
    /// Rooms still burning (not burnt out).
    pub fn burning(&self) -> impl Iterator<Item = &SavedFire> {
        self.rooms.iter().filter(|f| f.left > BURNT_OUT)
    }
}

/// Writes down the rooms alight now (before a save).
pub fn remember(world: &mut World) {
    let Some(fires) = world.get_resource::<RoomFires>() else {
        return;
    };
    let rooms = fires
        .rooms
        .iter()
        .filter(|r| r.alight)
        .map(|r| SavedFire {
            room: r.name.clone(),
            left: if r.lining0_kg > 0.0 && r.lining_left_kg.is_finite() {
                (r.lining_left_kg / r.lining0_kg).clamp(0.0, 1.0)
            } else {
                1.0
            },
            flashed_over: r.flashed_over,
        })
        .collect();
    world.insert_resource(HouseFires { rooms });
}

/// Sets the rooms that were burning at the save alight again (after a load). Returns how many.
pub fn rekindle(world: &mut World) -> usize {
    let saved = world
        .get_resource::<HouseFires>()
        .cloned()
        .unwrap_or_default();
    let has_fire = world
        .get_resource::<engine::core::registry::ApiRegistry>()
        .is_some_and(|r| r.get("fire.ignite_room").is_some());
    if !has_fire {
        return 0;
    }
    let mut lit = 0;
    for f in saved.burning() {
        let already = world
            .get_resource::<RoomFires>()
            .and_then(|r| r.room(&f.room))
            .is_some_and(|r| r.alight);
        if already {
            continue;
        }
        match engine::core::registry::call_api(
            world,
            "fire.ignite_room",
            serde_json::json!({"room": f.room}),
        ) {
            Ok(_) => lit += 1,
            Err(e) => tracing::warn!("load: {} was burning: {e}", f.room),
        }
    }
    lit
}

/// Saved with the game.
pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.save_resource::<HouseFires>()
        .init_resource::<HouseFires>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::world::{Room, RoomBox};
    use engine_fire::rooms::FireRoom;

    #[test]
    fn a_room_burning_at_the_save_burns_again_and_a_burnt_one_does_not() {
        let mut app = App::new();
        app.world
            .resource_mut::<Time>()
            .set_source(engine::core::time::TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(engine_fire::FirePlugin);
        register(&mut app);
        for (name, x) in [("inn.taproom", 0.0), ("inn.loft", 20.0)] {
            app.world.spawn((
                Transform::from_xyz(x, 1.4, 0.0),
                Room {
                    name: name.into(),
                    boxes: vec![RoomBox {
                        center: Vec3::ZERO,
                        half_extents: Vec3::new(3.0, 1.4, 2.5),
                    }],
                    indoor: true,
                    ..Default::default()
                },
                FireRoom {
                    pace: 4.0,
                    ..Default::default()
                },
            ));
        }
        app.update_n(3);
        // Nothing alight: nothing written down.
        remember(&mut app.world);
        assert!(app.world.resource::<HouseFires>().rooms.is_empty());
        app.world.insert_resource(HouseFires {
            rooms: vec![
                SavedFire {
                    room: "inn.taproom".into(),
                    left: 0.8,
                    flashed_over: false,
                },
                SavedFire {
                    room: "inn.loft".into(),
                    left: 0.01,
                    flashed_over: true,
                },
            ],
        });
        assert_eq!(
            rekindle(&mut app.world),
            1,
            "the taproom; the loft burnt out"
        );
        let alight = |app: &App, name: &str| {
            app.world
                .resource::<RoomFires>()
                .room(name)
                .is_some_and(|r| r.alight)
        };
        for _ in 0..300 {
            if alight(&app, "inn.taproom") {
                break;
            }
            app.update();
        }
        assert!(alight(&app, "inn.taproom"));
        assert!(!alight(&app, "inn.loft"));
        remember(&mut app.world);
        let now = app.world.resource::<HouseFires>();
        assert_eq!(now.rooms.len(), 1);
        assert_eq!(now.rooms[0].room, "inn.taproom");
        assert_eq!(rekindle(&mut app.world), 0, "burning already");
    }
}
