//! What the town sounds like: every building is told to the audio module as an
//! `engine_world::Building` standing where it is, and the strategy camera hears from partway down
//! its view (`engine_audio::OverheadListener`). The audio module picks the trade from the name.

use std::collections::{HashMap, HashSet};

use engine::prelude::*;
use engine::world::{Building as Place, BuildingUse};
use engine_audio::{AudioListener, Happen, Happening, OverheadListener, Traffic};

use crate::camera::StrategyCam;
use crate::defs::{CELL_M, Category, Kind};
use crate::fleet::{Doing, Vessel};
use crate::globe::Frame;
use crate::grid::{self, Grid};
use crate::logistics::Cart;
use crate::shipyard::Yard;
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

/// More changes than this in one frame are a load or a stamp, not something done: silent.
const BULK: usize = 8;

/// What was seen last frame, to tell what happened since.
#[derive(Default)]
pub struct Seen {
    ready: bool,
    buildings: HashMap<Entity, (DVec3, f32)>,
    roads: HashSet<IVec2>,
    paved: HashSet<IVec2>,
    vessels: HashMap<Entity, bool>,
    /// Each yard's launches so far and the craft on its slip.
    yards: HashMap<Entity, (u32, Option<Craft>)>,
}

fn is_steam(craft: Craft) -> bool {
    matches!(
        craft,
        Craft::Steamer
            | Craft::Gunboat
            | Craft::Liner
            | Craft::Dreadnought
            | Craft::PaddleSteamer
            | Craft::Leviathan
    )
}

/// Building, paving, pulling down, ships mooring, casting off and launched are told to the
/// audio module as they happen (what was there at the start, or comes in a load, is not).
pub fn moments(
    frame: Res<Frame>,
    grid: Res<Grid>,
    buildings: Query<(Entity, &Building)>,
    yards: Query<(Entity, &Building, &Yard)>,
    vessels: Query<(Entity, &Vessel, &GlobalTransform)>,
    mut out: MessageWriter<Happening>,
    mut seen: Local<Seen>,
) {
    let ready = seen.ready;
    let mut said = Vec::new();
    let mut say = |at, what| said.push(Happening { at, what });
    let point = |c: DVec2, y: f64| frame.at(DVec3::new(c.x, y, c.y));
    // Buildings put up and pulled down.
    let mut new = Vec::new();
    for (e, b) in &buildings {
        if seen.buildings.contains_key(&e) || matches!(b.kind, Kind::Road | Kind::PavedRoad) {
            continue;
        }
        let at = point(
            grid::footprint_center(b.kind, b.origin, b.rot),
            b.base_y + 2.0,
        );
        let (w, d) = b.kind.footprint(b.rot);
        let size = (w.max(d) as f64 * CELL_M) as f32;
        seen.buildings.insert(e, (at, size));
        new.push((at, size));
    }
    let mut gone = Vec::new();
    seen.buildings.retain(|e, (at, size)| {
        let alive = buildings.contains(*e);
        if !alive {
            gone.push((*at, *size));
        }
        alive
    });
    if ready && new.len() <= BULK {
        for (at, size_m) in new {
            say(at, Happen::Built { size_m });
        }
    }
    if ready && gone.len() <= BULK {
        for (at, size_m) in gone {
            say(at, Happen::Demolished { size_m });
        }
    }
    // Roads laid or paved: one sound in the middle of what was laid this frame.
    if grid.is_changed() || !ready {
        let laid: Vec<IVec2> = grid
            .roads
            .difference(&seen.roads)
            .chain(grid.paved.difference(&seen.paved))
            .copied()
            .collect();
        if ready && (1..=40).contains(&laid.len()) {
            let mid = laid
                .iter()
                .map(|c| grid::cell_center(*c))
                .fold(DVec2::ZERO, |a, c| a + c)
                / laid.len() as f64;
            let y = crate::island::height(mid.x, mid.y).max(0.0) + 0.5;
            say(point(mid, y), Happen::Paved);
        }
        seen.roads.clone_from(&grid.roads);
        seen.paved.clone_from(&grid.paved);
    }
    // Ships launched from a yard (not aircraft from a mast).
    for (e, b, y) in &yards {
        let before = seen.yards.insert(e, (y.launched, y.queue.first().copied()));
        if let Some((n, Some(craft))) = before
            && ready
            && y.launched > n
            && !craft.flies()
        {
            let c = grid::footprint_center(b.kind, b.origin, b.rot);
            let (_, d) = b.kind.def().size;
            let f = grid::front_dir(b.rot).as_dvec2();
            let at = point(c + f * (d as f64 * CELL_M * 0.5), 0.5);
            say(
                at,
                Happen::Launched {
                    length_m: craft.half_length() * 2.0,
                },
            );
        }
    }
    seen.yards.retain(|e, _| yards.contains(*e));
    // Ships mooring and casting off.
    for (e, v, gt) in &vessels {
        let moored = matches!(v.doing, Doing::Moored(_));
        let was = seen.vessels.insert(e, moored);
        if !ready || v.craft.flies() {
            continue;
        }
        let length_m = v.craft.half_length() * 2.0;
        let steam = is_steam(v.craft);
        let what = match was {
            Some(false) if moored => Happen::Moored { steam, length_m },
            Some(true) if !moored => Happen::CastOff { steam, length_m },
            _ => continue,
        };
        say(gt.translation(), what);
    }
    seen.vessels.retain(|e, _| vessels.contains(*e));
    seen.ready = true;
    out.write_batch(said);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(app: &App) -> Vec<Happen> {
        app.world
            .resource::<Messages<Happening>>()
            .iter_current_update_messages()
            .map(|h| h.what)
            .collect()
    }

    fn house(app: &mut App, x: i32) -> Entity {
        app.world
            .spawn(Building {
                kind: Kind::House,
                origin: IVec2::new(x, 0),
                rot: 0,
                island: 0,
                base_y: 2.0,
                seed: x as u64,
                id: x as u32,
            })
            .id()
    }

    #[test]
    fn what_is_built_pulled_down_or_paved_is_told_but_not_a_load() {
        let mut app = App::new();
        app.insert_resource(Frame::default())
            .init_resource::<Grid>()
            .add_message::<Happening>()
            .add_systems(Update, moments);
        house(&mut app, 0);
        app.update();
        assert!(said(&app).is_empty(), "what stood at the start is silent");
        let h = house(&mut app, 10);
        app.update();
        assert!(matches!(said(&app)[..], [Happen::Built { size_m }] if size_m > 3.0));
        app.world.despawn(h);
        app.update();
        assert!(matches!(said(&app)[..], [Happen::Demolished { .. }]));
        for k in 0..20 {
            house(&mut app, 100 + 10 * k);
        }
        app.update();
        assert!(said(&app).is_empty(), "a load is silent");
        app.world
            .resource_mut::<Grid>()
            .roads
            .insert(IVec2::new(5, 5));
        app.update();
        assert_eq!(said(&app), vec![Happen::Paved]);
        app.update();
        assert!(said(&app).is_empty());
    }
}
