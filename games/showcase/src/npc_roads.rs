//! The map's roads (`engine_continent`, Bell Road and the trade roads) as the road graph NPCs
//! plan long trips on (`engine_npc::roads::NavRoads`). The map is in the home frame (the
//! frame the game starts in); the roads go in the current frame, so the shifts since home are
//! counted here and applied once when the map's bake lands (stretches over open water, where a
//! road has no width, are left out: ferries aren't walked). From then on the road graph
//! follows each `WorldShift` itself (engine_npc).

use engine::prelude::*;
use engine::world::{WorldShift, WorldShiftSet};
use engine_continent::ContinentMap;
use engine_npc::roads::NavRoads;

/// The shifts since home, combined, and whether the roads are in.
#[derive(Default)]
struct SinceHome {
    shift: Option<WorldShift>,
    filled: bool,
}

fn fill_nav_roads(
    mut shifts: MessageReader<WorldShift>,
    map: Option<Res<ContinentMap>>,
    mut roads: ResMut<NavRoads>,
    mut home: Local<SinceHome>,
) {
    for s in shifts.read() {
        home.shift = Some(match home.shift {
            Some(acc) => acc.then(s),
            None => *s,
        });
    }
    if home.filled {
        return;
    }
    let Some(map) = map else {
        return;
    };
    let here = |p: &DVec2| match &home.shift {
        Some(s) => {
            let q = s.point(DVec3::new(p.x, 0.0, p.y));
            DVec2::new(q.x, q.z)
        }
        None => *p,
    };
    for r in &map.0.roads {
        // A road has no width where it crosses open water (a ferry): walkers can't follow it
        // there, so each stretch on land goes in on its own.
        let on_land = |k: usize| r.widths.get(k).is_none_or(|&w| w > 0.0);
        let mut stretch: Vec<DVec2> = Vec::new();
        for (k, p) in r.points.iter().enumerate() {
            if on_land(k) {
                stretch.push(here(p));
            } else {
                let land = std::mem::take(&mut stretch);
                if land.len() > 1 {
                    roads.add_road(&land);
                }
            }
        }
        if stretch.len() > 1 {
            roads.add_road(&stretch);
        }
    }
    home.filled = true;
    engine::core::log::info!(
        roads = map.0.roads.len(),
        points = roads.points.len(),
        "NPC road graph from the map"
    );
}

/// After this frame's shift has moved the road graph (so roads added now are already in the
/// new frame).
///
/// Animals along the roads too (`engine_npc::habitat`): placed round the player by what the
/// land is, the season and the hour.
pub fn add(app: &mut App) {
    app.insert_resource(engine_npc::habitat::AmbientLife::default());
    app.add_systems(PostUpdate, fill_nav_roads.after(WorldShiftSet::Apply));
}
