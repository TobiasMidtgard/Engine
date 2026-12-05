//! The map's roads (`engine_continent`, Bell Road and the trade roads) as the road graph NPCs
//! plan long trips on (`engine_npc::roads::NavRoads`). The map is in the home frame (the
//! frame the game starts in); the roads go in the current frame, so the shifts since home are
//! counted here and applied once when the map's bake lands. From then on the road graph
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
        let points: Vec<DVec2> = r.points.iter().map(here).collect();
        roads.add_road(&points);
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
pub fn add(app: &mut App) {
    app.add_systems(PostUpdate, fill_nav_roads.after(WorldShiftSet::Apply));
}
