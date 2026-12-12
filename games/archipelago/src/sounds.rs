//! What the town sounds like: every building is told to the audio module as an
//! `engine_world::Building` standing where it is, and the strategy camera hears from partway down
//! its view (`engine_audio::OverheadListener`). The audio module picks the trade from the name.

use std::collections::HashMap;

use engine::prelude::*;
use engine::world::{Building as Place, BuildingUse};
use engine_audio::{AudioListener, OverheadListener};

use crate::camera::StrategyCam;
use crate::defs::{Category, Kind};
use crate::globe::Frame;
use crate::grid;
use crate::sim::Building;

/// The sound entity standing for each building.
#[derive(Resource, Default)]
pub struct Sounding(HashMap<Entity, Entity>);

/// What a building is for, as the audio module reads it.
fn use_of(kind: Kind) -> BuildingUse {
    let def = kind.def();
    match kind {
        Kind::House => BuildingUse::Home,
        Kind::Market => BuildingUse::Shop,
        Kind::Chapel => BuildingUse::Shrine,
        Kind::Tavern | Kind::Theatre => BuildingUse::Tavern,
        // Quiet trades: no hammer for them.
        Kind::Chandler | Kind::TrapperLodge => BuildingUse::Other(def.name.to_ascii_lowercase()),
        _ if def.category == Category::Farms => BuildingUse::Farm,
        _ if def.works() => BuildingUse::Workshop,
        _ => BuildingUse::Other(def.name.to_ascii_lowercase()),
    }
}

/// The strategy camera hears from partway down its view, near what it looks at.
pub fn ears(
    mut commands: Commands,
    frame: Res<Frame>,
    mut cams: Query<(Entity, &StrategyCam, Option<&mut OverheadListener>)>,
) {
    for (e, cam, ears) in &mut cams {
        let focus = frame.at(cam.focus);
        match ears {
            Some(mut o) => o.focus = focus,
            None => {
                commands.entity(e).insert((
                    AudioListener { priority: 10 },
                    OverheadListener {
                        focus,
                        ..Default::default()
                    },
                ));
            }
        }
    }
}

/// One sound entity per building (roads have none), kept where the building stands.
pub fn places(
    mut commands: Commands,
    frame: Res<Frame>,
    mut sounding: ResMut<Sounding>,
    buildings: Query<(Entity, &Building)>,
    added: Query<(), Added<Building>>,
    mut spots: Query<&mut Transform, With<Place>>,
) {
    let stand = |b: &Building| {
        let mid = grid::footprint_center(b.kind, b.origin, b.rot);
        frame.stand(DVec3::new(mid.x, b.base_y + 4.0, mid.y), 0.0)
    };
    // Gone buildings.
    sounding.0.retain(|b, s| {
        let alive = buildings.contains(*b);
        if !alive {
            commands.entity(*s).despawn();
        }
        alive
    });
    let moved = frame.is_changed();
    for (e, b) in &buildings {
        if matches!(b.kind, Kind::Road | Kind::PavedRoad) {
            continue;
        }
        match sounding.0.get(&e) {
            Some(&s) => {
                if (moved || added.contains(e))
                    && let Ok(mut t) = spots.get_mut(s)
                {
                    *t = stand(b);
                }
            }
            None => {
                let def = b.kind.def();
                let s = commands
                    .spawn((
                        Name::new("Building sound"),
                        Place {
                            place: format!("brightsund.{}", b.id),
                            name: def.name.to_string(),
                            use_: use_of(b.kind),
                            household: String::new(),
                        },
                        stand(b),
                    ))
                    .id();
                sounding.0.insert(e, s);
            }
        }
    }
}
