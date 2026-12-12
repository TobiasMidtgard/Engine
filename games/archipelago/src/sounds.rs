//! What the town sounds like: every building is told to the audio module as an
//! `engine_world::Building` standing where it is, and the strategy camera hears from partway down
//! its view (`engine_audio::OverheadListener`). The audio module picks the trade from the name.

use std::collections::HashMap;

use engine::prelude::*;
use engine::world::{Building as Place, BuildingUse};
use engine_audio::{AudioListener, OverheadListener, Traffic};

use crate::camera::StrategyCam;
use crate::defs::{Category, Kind};
use crate::fleet::Vessel;
use crate::globe::Frame;
use crate::grid;
use crate::logistics::Cart;
use crate::sim::Building;
use crate::vessels::Craft;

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

/// How each craft is heard.
fn traffic_of(craft: Craft) -> Traffic {
    let sail = |length_m| Traffic::Sail { length_m };
    let steam = |length_m, paddles| Traffic::Steam { length_m, paddles };
    match craft {
        Craft::Schooner => sail(30.0),
        Craft::Smack => sail(11.0),
        Craft::Barque => sail(44.0),
        Craft::Clipper => sail(62.0),
        Craft::Cutter => sail(20.0),
        Craft::Brig => sail(34.0),
        Craft::Frigate => sail(52.0),
        Craft::Steamer => steam(56.0, false),
        Craft::Gunboat => steam(30.0, false),
        Craft::Liner => steam(80.0, false),
        Craft::Dreadnought => steam(150.0, false),
        Craft::PaddleSteamer => steam(42.0, true),
        Craft::Leviathan => steam(180.0, true),
        Craft::Biplane => Traffic::Prop {
            engines: 1,
            span_m: 9.0,
        },
        Craft::Seaplane => Traffic::Prop {
            engines: 1,
            span_m: 13.0,
        },
        Craft::FlyingBoat => Traffic::Prop {
            engines: 4,
            span_m: 32.0,
        },
        Craft::Airship => Traffic::Airship { length_m: 96.0 },
        Craft::SkyCarrier => Traffic::Airship { length_m: 220.0 },
    }
}

/// Carts, ships and aircraft are heard as they go.
pub fn traffic(
    mut commands: Commands,
    carts: Query<Entity, Added<Cart>>,
    vessels: Query<(Entity, &Vessel), Added<Vessel>>,
) {
    for e in &carts {
        commands.entity(e).insert(Traffic::Cart);
    }
    for (e, v) in &vessels {
        commands.entity(e).insert(traffic_of(v.craft));
    }
}
