//! Towns built in the editor: `assets/rpg/towns/<id>.scene.json`, written by its "Save as town"
//! (games/editor `town_file.rs`). A file too big for one (over 1 MiB) comes in parts,
//! `<id>.1.scene.json`, `<id>.2.scene.json`…, read in order as one town. The `examples` folder
//! is the editor's samples and is not loaded.
//!
//! Each town streams as the scene `town:<id>` at startup, before people spawn: its buildings'
//! plan roots (rooms, doors, beds, stalls) stay loaded wherever the player is, so the people
//! whose records name those rooms stand in them and keep their days; the looks come and go
//! with their cells. The town's footpaths, cart tracks and cobbled streets join the walkers'
//! road graph ([`NavRoads`]), so the long trips follow them.

use std::path::{Path, PathBuf};

use engine::core::scene::{EntityDoc, SceneDoc};
use engine::prelude::*;
use engine::scene_stream::{ScenePartition, stream_scene};
use engine::world::interior::Room;
use engine_npc::roads::NavRoads;

/// The roots the editor draws as roads; walkers follow them. Streams are lines too, but not
/// for walking.
pub const ROAD_ROOTS: [&str; 3] = ["Footpath", "Cart track", "Cobbled street"];
/// A line's points: its root's children of this name, in order.
const POINT: &str = "Point";
const SUFFIX: &str = ".scene.json";

/// The town files in `dir`, by town id (sorted): `<id>.scene.json` alone, or its parts
/// `<id>.<n>.scene.json` in the order of `n`.
pub fn town_files(dir: &Path) -> Vec<(String, Vec<PathBuf>)> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut parts: std::collections::BTreeMap<String, Vec<(u32, PathBuf)>> = Default::default();
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(stem) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(SUFFIX))
        else {
            continue;
        };
        let (id, n) = match stem.rsplit_once('.') {
            Some((id, n)) if n.parse::<u32>().is_ok() => (id, n.parse().unwrap_or(0)),
            _ => (stem, 0),
        };
        if id.is_empty() {
            continue;
        }
        parts.entry(id.to_string()).or_default().push((n, path));
    }
    parts
        .into_iter()
        .map(|(id, mut p)| {
            p.sort();
            (id, p.into_iter().map(|(_, path)| path).collect())
        })
        .collect()
}

/// One town from its parts: their roots in order.
pub fn read_town(parts: &[PathBuf]) -> Result<SceneDoc, String> {
    let mut doc = SceneDoc::default();
    for path in parts {
        let part = SceneDoc::load(&path.to_string_lossy())?;
        doc.entities.extend(part.entities);
    }
    Ok(doc)
}

fn transform(doc: &EntityDoc) -> Transform {
    doc.components
        .get("Transform")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// The town's roads, each as its points on the ground (X/Z, world): a line's root stands on
/// its first point and its points are in the root's frame.
pub fn roads(doc: &SceneDoc) -> Vec<Vec<DVec2>> {
    doc.entities
        .iter()
        .filter(|r| r.name.as_deref().is_some_and(|n| ROAD_ROOTS.contains(&n)))
        .map(|r| {
            let t = transform(r);
            r.children
                .iter()
                .filter(|c| c.name.as_deref() == Some(POINT))
                .map(|c| {
                    let p = t.transform_point(transform(c).translation);
                    DVec2::new(p.x, p.z)
                })
                .collect::<Vec<_>>()
        })
        .filter(|points| points.len() >= 2)
        .collect()
}

/// What [`load_all`] did, for the log and the tests.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct Towns {
    /// Town ids streamed.
    pub loaded: Vec<String>,
    /// Roads added to the walkers' graph.
    pub roads: usize,
    /// Towns that could not be read or streamed: (id, why).
    pub failed: Vec<(String, String)>,
}

/// The towns folder under the asset root.
pub fn towns_dir(world: &World) -> PathBuf {
    let root = world
        .get_resource::<EngineConfig>()
        .map_or_else(|| "assets".to_string(), |c| c.asset_root.clone());
    Path::new(&root).join("rpg").join("towns")
}

/// Streams every town in the towns folder and adds its roads (`Startup`, before
/// `people::spawn_all`). A town that doesn't read or stream is logged and left out; the game
/// goes on without it.
pub fn load_all(world: &mut World) {
    let dir = towns_dir(world);
    let mut towns = Towns::default();
    for (id, parts) in town_files(&dir) {
        let doc = match read_town(&parts) {
            Ok(doc) => doc,
            Err(e) => {
                engine::core::log::warn!("towns: {id}: {e}");
                towns.failed.push((id, e));
                continue;
            }
        };
        if let Err(e) = stream_scene(
            world,
            &format!("town:{id}"),
            &doc,
            &ScenePartition::default(),
        ) {
            engine::core::log::warn!("towns: {id}: {e}");
            towns.failed.push((id, e));
            continue;
        }
        let lines = roads(&doc);
        if !lines.is_empty() {
            if !world.contains_resource::<NavRoads>() {
                world.init_resource::<NavRoads>();
            }
            let mut graph = world.resource_mut::<NavRoads>();
            for line in &lines {
                graph.add_road(line);
            }
        }
        towns.roads += lines.len();
        engine::core::log::info!("towns: {id}: {} roads", lines.len());
        towns.loaded.push(id);
    }
    // The plan roots' rooms are where people stand at once (`people::room_floor`), before
    // the first frame works out where things are.
    let mut q = world
        .query_filtered::<(&Transform, &mut GlobalTransform), (With<Room>, Without<ChildOf>)>();
    for (t, mut g) in q.iter_mut(world) {
        let now = GlobalTransform::from(*t);
        if *g != now {
            *g = now;
        }
    }
    world.insert_resource(towns);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn piece(name: &str, at: [f64; 3], components: Value, children: Vec<EntityDoc>) -> EntityDoc {
        let mut c = components.as_object().cloned().unwrap_or_default();
        c.insert(
            "Transform".into(),
            serde_json::to_value(Transform::from_xyz(at[0], at[1], at[2])).unwrap(),
        );
        EntityDoc {
            name: Some(name.into()),
            components: c,
            children,
        }
    }

    /// A town the way the editor saves it: a building as plan and look, a cobbled street,
    /// a stream, in two parts.
    fn town() -> (SceneDoc, SceneDoc) {
        let room = json!({"Room": {"name": "brook.weaver", "boxes": [
            {"center": [0.0, 1.5, 0.0], "half_extents": [3.0, 1.5, 2.5]}]}});
        let plan = piece(
            "Weaver's house plan",
            [120.0, 4.0, -40.0],
            json!({
                "Building": {"name": "Weaver's house", "place": "Weaver's house"},
                "Room": room["Room"],
                "StreamPlacement": {"spatial": false, "grid": "", "radius": 0.0},
            }),
            vec![],
        );
        let look = piece(
            "Weaver's house look",
            [120.0, 4.0, -40.0],
            json!({"StreamPlacement": {"spatial": true, "grid": "", "radius": 8.0}}),
            vec![piece("Wall", [3.0, 1.5, 0.0], json!({}), vec![])],
        );
        let point = |x, z| piece(POINT, [x, 0.0, z], json!({}), vec![]);
        let street = piece(
            "Cobbled street",
            [100.0, 4.0, -30.0],
            json!({}),
            vec![point(0.0, 0.0), point(30.0, 0.0), point(30.0, -25.0)],
        );
        let stream = piece(
            "Stream",
            [90.0, 3.0, -60.0],
            json!({}),
            vec![point(0.0, 0.0), point(10.0, 10.0)],
        );
        (
            SceneDoc {
                entities: vec![plan, look],
            },
            SceneDoc {
                entities: vec![street, stream],
            },
        )
    }

    /// Towns saved in the towns folder (one file, or parts over 1 MiB) stream at startup: the
    /// plan's room is in at once, wherever it stands, for the people who live there, and the
    /// street (not the stream) joins the walkers' roads. Samples are not loaded.
    #[test]
    fn editor_towns_stream_at_startup_with_their_rooms_and_roads() {
        let root = std::env::temp_dir().join(format!("rpg_towns_{}", std::process::id()));
        let dir = root.join("rpg").join("towns");
        std::fs::create_dir_all(dir.join("examples")).unwrap();
        let (a, b) = town();
        a.save(&dir.join("brook.1.scene.json").to_string_lossy())
            .unwrap();
        b.save(&dir.join("brook.2.scene.json").to_string_lossy())
            .unwrap();
        a.save(
            &dir.join("examples")
                .join("sample.scene.json")
                .to_string_lossy(),
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "not a town").unwrap();
        assert_eq!(
            town_files(&dir)
                .iter()
                .map(|(id, p)| (id.as_str(), p.len()))
                .collect::<Vec<_>>(),
            [("brook", 2)]
        );

        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world.resource_mut::<EngineConfig>().asset_root = root.to_string_lossy().into();
        app.add_plugins((engine::world::WorldPlugin, engine_npc::NpcPlugin));
        load_all(&mut app.world);
        let towns = app.world.resource::<Towns>().clone();
        assert_eq!(towns.loaded, ["brook"], "{towns:?}");
        assert_eq!(towns.roads, 1, "the street, not the stream");

        let floor = crate::people::room_floor(&mut app.world, "brook.weaver").expect("the room");
        assert!(
            floor.distance(DVec3::new(120.0, 4.0, -40.0)) < 1e-6,
            "{floor}"
        );
        let graph = app.world.resource::<NavRoads>();
        for p in [[100.0, -30.0], [130.0, -30.0], [130.0, -55.0]] {
            let p = DVec2::from(p);
            assert!(
                graph.points.iter().any(|q| q.distance(p) < 0.5),
                "{p} on the road: {:?}",
                graph.points
            );
        }
        assert!(graph.edges.len() >= 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The game's own towns folder reads (nothing there yet is fine) and every town in it
    /// streams without a missing component.
    #[test]
    fn the_games_towns_all_load() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world.resource_mut::<EngineConfig>().asset_root =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into();
        app.add_plugins((engine::world::WorldPlugin, engine_npc::NpcPlugin));
        load_all(&mut app.world);
        let towns = app.world.resource::<Towns>();
        assert!(towns.failed.is_empty(), "{:?}", towns.failed);
    }
}
