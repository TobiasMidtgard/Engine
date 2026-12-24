//! The local map and what feeds the compass: the farm drawn from what `stage` builds (the
//! farmhouse, the shed, the well, the paths, the vegetable rows, the fence with its gate),
//! the places round it by name (the sheepfold, the tavern, Halfbell, the Burnt Mill and the
//! West End's lane and houses),
//! the trees round it from the foliage module, the farmer where he is, and the player.
//! M opens the map sheet (`rpg_map`): parchment in a brass frame, the tracked quest beside it.
//! Its second page (Q/E, or the tabs beside it) is the continent ([`WorldMap`]), read from
//! engine_continent's `continent.outline` (or from the continent's files when the Valley isn't
//! loaded, as in `--yard`).
//!
//! The quests' world markers live in the RPG's own HUD (`rpg_hud`), so they fade with it and
//! behind its panels ([`MarkerSettings`]).

use engine::prelude::*;
use engine_ui::el::El;
use engine_ui::hud::MarkerSettings;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::localmap::{
    self, FeatureKind, LocalMap, LocalMapView, MapFeature, MapPlace, MapPlayer,
};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Justify, Pick};
use engine_ui::text::TITLE_FONT;
use engine_ui::widgets;
use engine_ui::worldmap::WorldMap;
use serde_json::{Value, json};

use crate::Phase;
use crate::stage::{self, Site};

/// The trees and the farmer are looked for again this often (s).
const REFRESH_S: f32 = 2.0;
/// Trees farther from the farm than this (m) are left off the map.
const TREES_WITHIN: f64 = 260.0;

#[derive(Resource, Debug, Default)]
pub struct MapState {
    /// The fixed part (the farm) as built; trees and people are added to it.
    built: Vec<MapFeature>,
    since: f32,
    /// The sheet shows the continent, not the farm.
    pub world: bool,
    /// The continent was looked for (found or not).
    looked: bool,
}

/// Registers the map screen and puts the quests' markers in the RPG's HUD (after the UI
/// plugin).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        "rpg_map",
        "The map: the farm and round it on parchment, or the continent ({\"world\": true}); the player, the quests' markers; wheel zooms, drag pans, Home recenters, Q/E turns the page.",
        "{}",
        build_screen,
    );
    app.insert_resource(MarkerSettings {
        host: "rpg_hud".into(),
        panels: vec![
            "rpg_compass".into(),
            "rpg_quest".into(),
            "rpg_who".into(),
            "rpg_when".into(),
            "rpg_prompt".into(),
        ],
        // The gilt blocks are smoke, not panels: a marker behind one would show through.
        covered: 0.0,
    })
    .init_resource::<MapState>()
    // The pause menu's Map and the journal's "Show on map" open this map, not the star map.
    .insert_resource(engine_ui::menus::MapScreen {
        screen: "rpg_map".into(),
        label: "Map".into(),
        icon: "map_scroll".into(),
    });
}

fn xz(site: &Site, local: [f64; 2]) -> [f64; 2] {
    [site.origin.x + local[0], site.origin.z + local[1]]
}

/// The farm as `stage` builds it, in the world (`Startup`, after `stage::build`).
pub fn fill(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let b = stage::BUILT_OVER;
    let area = |i: usize, kind: FeatureKind| {
        let (c, h, yaw) = b[i];
        MapFeature::area(kind, xz(&site, c), [h[0] as f32, h[1] as f32], yaw as f32)
    };
    let mut f = vec![
        MapFeature::area(
            FeatureKind::Meadow,
            xz(&site, [0.0, 0.0]),
            [400.0, 400.0],
            0.0,
        ),
        area(3, FeatureKind::Path),
        area(4, FeatureKind::Path),
        area(5, FeatureKind::Field),
    ];
    let (c, h, yaw) = b[0];
    f.push(MapFeature::building(
        xz(&site, c),
        [h[0] as f32, h[1] as f32],
        yaw as f32,
        "Farmhouse",
    ));
    let (c, h, yaw) = b[1];
    f.push(MapFeature::building(
        xz(&site, c),
        [h[0] as f32, h[1] as f32],
        yaw as f32,
        "Shed",
    ));
    let (c, _, _) = b[2];
    f.push(MapFeature::dot(FeatureKind::Well, xz(&site, c), 1.1));
    // The fence: 32 x 28 m with a gate in the middle of the front (+z).
    let fence: Vec<[f64; 2]> = [
        [-1.6, 14.0],
        [-16.0, 14.0],
        [-16.0, -14.0],
        [16.0, -14.0],
        [16.0, 14.0],
        [1.6, 14.0],
    ]
    .iter()
    .map(|p| xz(&site, *p))
    .collect();
    f.push(MapFeature::line(FeatureKind::Fence, fence, 0.2));
    // The track out of the gate.
    f.push(MapFeature::line(
        FeatureKind::Road,
        vec![
            xz(&site, [0.0, 14.0]),
            xz(&site, [0.0, 26.0]),
            xz(&site, [-3.0, 40.0]),
            xz(&site, [-9.0, 70.0]),
        ],
        2.6,
    ));
    places(&site, &mut f);
    world.resource_mut::<MapState>().built = f;
    let mut map = world.resource_mut::<LocalMap>();
    map.title = stage::PLACE.into();
    map.subtitle = if site.valley {
        "The Valley".into()
    } else {
        "Open country".into()
    };
}

/// The corners of a box (middle, half size, yaw as `Quat::from_rotation_y`), closed.
fn ring(center: [f64; 2], half: [f64; 2], yaw: f64) -> Vec<[f64; 2]> {
    // The box's own x axis in the world is (cos, -sin), its z axis (sin, cos).
    let (sn, cs) = yaw.sin_cos();
    let at = |x: f64, z: f64| [center[0] + x * cs + z * sn, center[1] - x * sn + z * cs];
    let (hx, hz) = (half[0], half[1]);
    vec![
        at(-hx, -hz),
        at(hx, -hz),
        at(hx, hz),
        at(-hx, hz),
        at(-hx, -hz),
    ]
}

/// The Valley's other places round the farm, by name: the sheepfold, the tavern, Halfbell and
/// the Burnt Mill (`stage::BUILT_NAMES` 6 on), and the West End's lane, houses, smithy,
/// shrine, well and gardens (`village::built_over`).
fn places(site: &Site, f: &mut Vec<MapFeature>) {
    let named = stage::BUILT_OVER
        .iter()
        .zip(stage::BUILT_NAMES)
        .skip(6)
        .map(|(&(c, h, yaw), (_, name, kind))| (c, h, yaw, name.to_string(), kind));
    let village = crate::village::built_over()
        .into_iter()
        .map(|o| (o.center, o.half, o.yaw, o.name, o.kind));
    for (c, h, yaw, name, kind) in named.chain(village) {
        let at = xz(site, c);
        let half = [h[0] as f32, h[1] as f32];
        match kind {
            "building" => f.push(MapFeature::building(at, half, yaw as f32, &name)),
            // A yard or a walled compound: trodden ground inside a dry-stone wall, named on
            // the ground; the compound's own roofs come from its rooms ([`compound_roofs`]).
            "yard" | "compound" => {
                let mut ground = MapFeature::area(FeatureKind::Path, at, half, yaw as f32);
                ground.label = name;
                f.push(ground);
                let wall = ring(c, [h[0] + 0.3, h[1] + 0.3], yaw)
                    .into_iter()
                    .map(|p| xz(site, p))
                    .collect();
                f.push(MapFeature::line(FeatureKind::Wall, wall, 0.6));
            }
            "path" => {
                let mut lane = MapFeature::area(FeatureKind::Path, at, half, yaw as f32);
                lane.label = name;
                f.push(lane);
            }
            "well" => f.push(MapFeature::dot(FeatureKind::Well, at, 1.1)),
            "field" => f.push(MapFeature::area(FeatureKind::Field, at, half, yaw as f32)),
            _ => {}
        }
    }
}

/// The roofs inside the walled compounds (Halfbell, the Burnt Mill), from their rooms: each
/// roofed room's floor plan, the rooms above or below another left out.
fn compound_roofs(world: &mut World, site: &Site) -> Vec<MapFeature> {
    let compounds: Vec<([f64; 2], [f64; 2], f64)> = stage::BUILT_OVER
        .iter()
        .zip(stage::BUILT_NAMES)
        .filter(|(_, (_, _, kind))| *kind == "compound")
        .map(|(&(c, h, yaw), _)| (xz(site, c), h, yaw))
        .collect();
    let inside = |p: [f64; 2], (c, h, yaw): &([f64; 2], [f64; 2], f64)| {
        let (sn, cs) = yaw.sin_cos();
        let (dx, dz) = (p[0] - c[0], p[1] - c[1]);
        let (x, z) = (dx * cs - dz * sn, dx * sn + dz * cs);
        x.abs() <= h[0] + 0.5 && z.abs() <= h[1] + 0.5
    };
    let mut boxes: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    let mut q = world.query::<(&engine::world::interior::Room, &Transform)>();
    for (room, t) in q.iter(world) {
        if !room.indoor {
            continue;
        }
        let x = t.rotation * Vec3::X;
        let yaw = f64::from((-x.z).atan2(x.x));
        for b in &room.boxes {
            let c = t.translation + (t.rotation * b.center).as_dvec3();
            let at = [c.x, c.z];
            // A cellar or an upper floor shares its roof with the floor it is under or on
            // (left out below).
            if !compounds.iter().any(|k| inside(at, k)) {
                continue;
            }
            // The walls stand round the room.
            let half = [
                f64::from(b.half_extents.x) + 0.3,
                f64::from(b.half_extents.z) + 0.3,
            ];
            boxes.push((at, half, yaw));
        }
    }
    // Largest first, and a box that lies within one kept is the same roof (an upper floor).
    boxes.sort_by(|a, b| (b.1[0] * b.1[1]).total_cmp(&(a.1[0] * a.1[1])));
    let mut kept: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    for b in boxes {
        let corners = ring(b.0, b.1, b.2);
        let covered = kept.iter().any(|k| {
            let grown = (k.0, [k.1[0] + 0.2, k.1[1] + 0.2], k.2);
            corners[..4].iter().all(|p| inside(*p, &grown))
        });
        if !covered {
            kept.push(b);
        }
    }
    kept.into_iter()
        .map(|(c, h, yaw)| MapFeature::building(c, [h[0] as f32, h[1] as f32], yaw as f32, ""))
        .collect()
}

/// How far round the player the map draws roads, roofs and trees, m.
const AROUND_PLAYER: f64 = 180.0;

/// The road network's stretches near `at` (the villages' lanes and the roads between).
fn roads_near(world: &World, at: DVec3) -> Vec<MapFeature> {
    let Some(roads) = world.get_resource::<engine_npc::roads::NavRoads>() else {
        return Vec::new();
    };
    let p0 = DVec2::new(at.x, at.z);
    let reach = AROUND_PLAYER + 60.0;
    roads
        .edges
        .iter()
        .filter_map(|&(a, b)| {
            let (a, b) = (
                *roads.points.get(a as usize)?,
                *roads.points.get(b as usize)?,
            );
            let near = a.distance(p0) < reach || b.distance(p0) < reach;
            near.then(|| MapFeature::line(FeatureKind::Path, vec![[a.x, a.y], [b.x, b.y]], 3.6))
        })
        .collect()
}

/// The roofs of the houses near `at` that have rooms inside (one roof over a house's floors
/// and cellar), leaving out any the farm's plan already drew.
fn roofs_near(world: &mut World, at: DVec3, drawn: &[MapFeature]) -> Vec<MapFeature> {
    let mut boxes: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    let mut q = world.query::<(&engine::world::interior::Room, &Transform)>();
    for (room, t) in q.iter(world) {
        if !room.indoor {
            continue;
        }
        let x = t.rotation * Vec3::X;
        let yaw = f64::from((-x.z).atan2(x.x));
        for b in &room.boxes {
            let c = t.translation + (t.rotation * b.center).as_dvec3();
            if DVec2::new(c.x - at.x, c.z - at.z).length() > AROUND_PLAYER {
                continue;
            }
            let half = [
                f64::from(b.half_extents.x) + 0.3,
                f64::from(b.half_extents.z) + 0.3,
            ];
            boxes.push(([c.x, c.z], half, yaw));
        }
    }
    let inside = |p: [f64; 2], (c, h, yaw): &([f64; 2], [f64; 2], f64)| {
        let (sn, cs) = yaw.sin_cos();
        let (dx, dz) = (p[0] - c[0], p[1] - c[1]);
        let (x, z) = (dx * cs - dz * sn, dx * sn + dz * cs);
        x.abs() <= h[0] + 0.5 && z.abs() <= h[1] + 0.5
    };
    let already: Vec<([f64; 2], [f64; 2], f64)> = drawn
        .iter()
        .filter(|f| f.kind == FeatureKind::Building)
        .filter_map(|f| match &f.shape {
            localmap::Shape::Box { center, half, yaw } => Some((
                *center,
                [f64::from(half[0]), f64::from(half[1])],
                f64::from(*yaw),
            )),
            _ => None,
        })
        .collect();
    boxes.sort_by(|a, b| (b.1[0] * b.1[1]).total_cmp(&(a.1[0] * a.1[1])));
    let mut kept: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    for b in boxes {
        if already.iter().any(|k| inside(b.0, k)) {
            continue;
        }
        let corners = ring(b.0, b.1, b.2);
        let covered = kept.iter().any(|k| {
            let grown = (k.0, [k.1[0] + 0.2, k.1[1] + 0.2], k.2);
            corners[..4].iter().all(|p| inside(*p, &grown))
        });
        if !covered {
            kept.push(b);
        }
    }
    kept.into_iter()
        .map(|(c, h, yaw)| MapFeature::building(c, [h[0] as f32, h[1] as f32], yaw as f32, ""))
        .collect()
}

/// The free-standing walls near `at` (a yard's wall round Halfbell, a town's wall, a garden
/// wall): any solid box named as a wall that stands tall and thin, drawn as a wall line on the
/// maps. A house's own walls are left out (its roof is drawn from its rooms).
fn walls_near(world: &mut World, at: DVec3) -> Vec<MapFeature> {
    use engine::world::physics::{Collider, ColliderShape};
    let mut out = Vec::new();
    let mut q = world.query::<(&Name, &GlobalTransform, &Collider)>();
    for (name, t, col) in q.iter(world) {
        let n = name.as_str();
        if !n.contains("wall") || n.contains("house") || col.sensor {
            continue;
        }
        let ColliderShape::Cuboid { half_extents: h } = col.shape else {
            continue;
        };
        let c = t.translation();
        if DVec2::new(c.x - at.x, c.z - at.z).length() > AROUND_PLAYER {
            continue;
        }
        let (long, thick, along) = if h.x >= h.z {
            (h.x, h.z, Vec3::X)
        } else {
            (h.z, h.x, Vec3::Z)
        };
        // Tall and thin: a wall, not a plinth, a step or a slab.
        if h.y < 0.6 || thick > 0.7 || long < 0.5 {
            continue;
        }
        let d = (t.rotation() * along * long).as_dvec3();
        out.push(MapFeature::line(
            FeatureKind::Wall,
            vec![[c.x - d.x, c.z - d.z], [c.x + d.x, c.z + d.z]],
            (thick * 2.0).max(0.5),
        ));
    }
    out
}

/// The player's place and heading, the trees and the farmer now and then, and M for the map
/// (`Update`).
pub fn update(world: &mut World) {
    let heading = localmap::camera_heading(world).map(|(h, _)| h);
    let hero = crate::flow::hero(world)
        .and_then(|h| world.get::<GlobalTransform>(h))
        .map(|t| t.translation());
    let player = hero.map(|at| MapPlayer {
        at,
        heading_deg: heading.unwrap_or(0.0),
    });
    if world.resource::<LocalMap>().player != player {
        world.resource_mut::<LocalMap>().player = player;
    }

    let dt = world.resource::<Time>().real_delta_secs();
    let due = {
        let mut st = world.resource_mut::<MapState>();
        st.since -= dt;
        st.since <= 0.0
    };
    if due {
        world.resource_mut::<MapState>().since = REFRESH_S;
        refresh(world);
    }

    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    let m = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::M));
    if m {
        if let Some(e) = screens::find_screen(world, "rpg_map") {
            screens::close_screen(world, e, false);
        } else if !crate::flow::menu_open(world) {
            open(world);
        }
    }
}

/// Opens the map sheet with what is there now.
pub fn open(world: &mut World) {
    refresh(world);
    if let Err(e) = screens::show(world, "rpg_map", &json!({})) {
        tracing::warn!("map: {e}");
    }
}

/// Opens the map on the continent's page.
pub fn open_world(world: &mut World) {
    refresh(world);
    if let Err(e) = screens::show(world, "rpg_map", &json!({"world": true})) {
        tracing::warn!("map: {e}");
    }
}

/// The continent for the world map: the loaded Valley's (`continent.outline`), else read from
/// its files. Looked for once.
fn load_world(world: &mut World) {
    if world.resource::<MapState>().looked {
        return;
    }
    world.resource_mut::<MapState>().looked = true;
    // The loaded continent, or (in --yard, where the Valley isn't) the one on disk.
    let continent = engine_continent::ContinentPlugin::wait(world).map_or_else(
        || {
            engine_continent::Continent::load(std::path::Path::new(&format!(
                "assets/{}",
                engine_continent::DEFAULT_DIR
            )))
            .map(std::sync::Arc::new)
        },
        Ok,
    );
    let outline = continent
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|c| serde_json::to_value(c.outline(60.0)).map_err(|e| e.to_string()));
    match outline.and_then(|v| WorldMap::from_outline(WORLD_TITLE, &v)) {
        Ok(mut m) => {
            if let Ok(c) = &continent {
                m.terrain = terrain(c, m.bounds);
            }
            WorldMap::set(world, m);
        }
        Err(e) => tracing::warn!("world map: no continent ({e})"),
    }
}

/// Cells along the world map's terrain grid's longer side.
const TERRAIN_CELLS: u32 = 256;

/// The continent's heights, woods and mountains on a grid over `bounds`, for the world map's
/// relief and marks.
fn terrain(c: &engine_continent::Continent, bounds: [[f64; 2]; 2]) -> engine_ui::worldmap::Terrain {
    let started = std::time::Instant::now();
    let [lo, hi] = bounds;
    let (sx, sz) = ((hi[0] - lo[0]).max(1.0), (hi[1] - lo[1]).max(1.0));
    let (cols, rows) = if sx >= sz {
        (
            TERRAIN_CELLS,
            ((TERRAIN_CELLS as f64 * sz / sx).round() as u32).max(2),
        )
    } else {
        (
            ((TERRAIN_CELLS as f64 * sx / sz).round() as u32).max(2),
            TERRAIN_CELLS,
        )
    };
    let n = (cols * rows) as usize;
    let mut t = engine_ui::worldmap::Terrain {
        cols,
        rows,
        height_m: Vec::with_capacity(n),
        forest: Vec::with_capacity(n),
        mountain: Vec::with_capacity(n),
    };
    for j in 0..rows {
        for i in 0..cols {
            let x = lo[0] + (i as f64 + 0.5) / cols as f64 * sx;
            let z = lo[1] + (j as f64 + 0.5) / rows as f64 * sz;
            let s = c.sample(x, z);
            let sea = s.water == engine_continent::Water::Sea;
            t.height_m
                .push(if sea { 0.0 } else { s.height_m.max(0.0) as f32 });
            t.forest.push(if sea { 0.0 } else { s.forest });
            t.mountain.push(if sea { 0.0 } else { s.mountain });
        }
    }
    tracing::info!(
        "world map: terrain {cols}x{rows} in {:.0} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    t
}

/// The world map's title (a stand-in until the continent has its name).
const WORLD_TITLE: &str = "The Continent";

/// Q/E (or the bumpers, or the tabs) turn the map's page (`Update`).
pub fn pages(world: &mut World, mut seen: Local<bevy_ecs::message::MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    if screens::find_screen(world, "rpg_map").is_none() {
        return;
    }
    let mut to = None;
    let mut travel = None;
    for ev in events {
        match ev {
            UiEvent::Tab { screen, .. } if screen == "rpg_map" => {
                to = Some(!world.resource::<MapState>().world);
            }
            UiEvent::Action { action, .. } if action == "rpg.map.farm" => to = Some(false),
            UiEvent::Action { action, .. } if action == "rpg.map.world" => to = Some(true),
            UiEvent::Action { action, .. } if action.starts_with("rpg.map.travel:") => {
                travel = Some(action["rpg.map.travel:".len()..].to_string());
            }
            _ => {}
        }
    }
    if let Some(id) = travel {
        if let Some(e) = screens::find_screen(world, "rpg_map") {
            screens::close_screen(world, e, false);
        }
        if let Err(why) = crate::travel::set_out(world, &id, None) {
            engine_ui::toast::notify(
                world,
                engine_ui::toast::ToastKind::Warn,
                "",
                "Can't travel",
                &why,
                4.0,
            );
        }
        return;
    }
    if let Some(w) = to
        && w != world.resource::<MapState>().world
    {
        world.resource_mut::<MapState>().world = w;
        if w {
            load_world(world);
        }
        if let Some(root) = screens::find_screen(world, "rpg_map") {
            let el = El::new().class("screen").child(content(world));
            let _ = engine_ui::el::replace_children(world, root, &[el]);
        }
    }
}

/// The farm, the trees near it and the farmer where he stands.
fn refresh(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut features = world.resource::<MapState>().built.clone();
    features.extend(compound_roofs(world, &site));
    // Wherever the player is, the map draws what is round them too: the roads, the roofs of
    // the houses that have rooms, and the trees (the farm's own plan is drawn in full).
    let player = crate::flow::hero(world)
        .and_then(|h| world.get::<GlobalTransform>(h))
        .map(|t| t.translation());
    if let Some(at) = player {
        features.extend(roads_near(world, at));
        features.extend(roofs_near(world, at, &features));
        features.extend(walls_near(world, at));
    }
    let near = |p: DVec3| {
        let d = p - site.origin;
        let by_player = player.is_some_and(|a| {
            let e = p - a;
            (e.x * e.x + e.z * e.z).sqrt() < AROUND_PLAYER
        });
        (d.x * d.x + d.z * d.z).sqrt() < TREES_WITHIN || by_player
    };
    let mut q = world.query::<(&engine_foliage::Plant, &GlobalTransform)>();
    for (plant, t) in q.iter(world) {
        let p = t.translation();
        if plant.size > 0.25 && near(p) {
            features.push(MapFeature::dot(
                FeatureKind::Tree,
                [p.x, p.z],
                1.2 + 2.6 * plant.size,
            ));
        }
    }
    let mut q = world.query::<(&engine_foliage::SceneryTree, &GlobalTransform)>();
    for (tree, t) in q.iter(world) {
        let p = t.translation();
        if near(p) {
            features.push(MapFeature::dot(
                FeatureKind::Tree,
                [p.x, p.z],
                1.2 + 2.6 * tree.size,
            ));
        }
    }
    let farmer = {
        let mut q = world.query::<(&Name, &GlobalTransform)>();
        q.iter(world)
            .find(|(n, _)| n.as_str() == crate::farmer::FARMER)
            .map(|(_, t)| t.translation())
    };
    let mut posts = waystation_places(world);
    if let Some(at) = player {
        posts.extend(trades_near(world, at));
    }
    let mut map = world.resource_mut::<LocalMap>();
    map.features = features;
    map.places.retain(|p| {
        p.name != crate::farmer::FARMER
            && !TRADE_BADGES.contains(&p.icon.as_str())
            && !posts.iter().any(|q| q.name == p.name)
    });
    map.places.extend(posts);
    if let Some(p) = farmer {
        map.places.push(MapPlace {
            name: crate::farmer::FARMER.into(),
            icon: "marker_npc".into(),
            at: [p.x, p.z],
            discovered: true,
            rumoured: false,
        });
    }
}

/// How near a trader, trainer or notice board must be to go on the maps, m.
const TRADES_WITHIN: f64 = 140.0;

/// The traders (by their trade: the smith's anvil, the inn's tankard, coins for the rest),
/// trainers and notice boards round the player, each with its gilt picture for the
/// minimap's badges and its name for the map sheet. A fence keeps their trade quiet; two of
/// a kind within a few metres show as one.
fn trades_near(world: &mut World, at: DVec3) -> Vec<MapPlace> {
    let near = |p: DVec3| {
        let d = p - at;
        (d.x * d.x + d.z * d.z).sqrt() < TRADES_WITHIN
    };
    let mut found: Vec<(String, &'static str, DVec3)> = Vec::new();
    let mut q = world.query::<(
        &Name,
        &GlobalTransform,
        Option<&engine_rpg::Merchant>,
        Option<&engine_rpg::Trainer>,
    )>();
    for (name, t, merchant, trainer) in q.iter(world) {
        let p = t.translation();
        if !near(p) {
            continue;
        }
        let icon = match (merchant, trainer) {
            (Some(m), _) if !m.fence => match m.kind.as_str() {
                "smith" | "blacksmith" | "armourer" | "farrier" => "gilt_poi_smith",
                "innkeeper" | "barkeep" | "tavern" => "gilt_poi_inn",
                "trainer" => "gilt_poi_train",
                _ => "gilt_poi_trade",
            },
            (_, Some(_)) => "gilt_poi_train",
            _ => continue,
        };
        found.push((name.as_str().to_string(), icon, p));
    }
    let mut q = world.query::<(&crate::notices::NoticeBoard, &GlobalTransform)>();
    for (_, t) in q.iter(world) {
        let p = t.translation();
        if near(p) {
            found.push(("Notice board".into(), "gilt_poi_notice", p));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out: Vec<MapPlace> = Vec::new();
    for (name, icon, p) in found {
        let close = out
            .iter()
            .any(|o| o.icon == icon && (o.at[0] - p.x).powi(2) + (o.at[1] - p.z).powi(2) < 64.0);
        if !close && !out.iter().any(|o| o.name == name) {
            out.push(MapPlace {
                name,
                icon: icon.into(),
                at: [p.x, p.z],
                discovered: true,
                rumoured: false,
            });
        }
    }
    out
}

/// A mark for each signpost the player has found, with its record's icon (the local map and
/// the minimap both draw them).
fn waystation_places(world: &mut World) -> Vec<MapPlace> {
    let Some(h) = crate::flow::hero(world) else {
        return Vec::new();
    };
    let known = world
        .get::<engine_rpg::Travels>(h)
        .cloned()
        .unwrap_or_default();
    let icons: std::collections::HashMap<String, String> = crate::travel::defs()
        .into_iter()
        .map(|d| (d.id, d.icon))
        .collect();
    let mut q = world.query::<(&engine_rpg::Waystation, &GlobalTransform)>();
    let mut out: Vec<MapPlace> = Vec::new();
    for (w, t) in q.iter(world) {
        if out.iter().any(|p| p.name == upper_first(&w.name)) {
            continue;
        }
        let p = t.translation();
        let icon = icons
            .get(&w.id)
            .filter(|i| !i.is_empty())
            .cloned()
            .unwrap_or_else(|| "marker_outpost".into());
        out.push(MapPlace {
            name: upper_first(&w.name),
            icon,
            at: [p.x, p.z],
            discovered: known.knows(&w.id),
            rumoured: false,
        });
    }
    out
}

/// "the tavern" as a heading: "The tavern".
fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The roads from the signpost the player stands by: a row for each other waystation found,
/// with its time and risk and a Travel button (nothing when no signpost is near).
fn roads(world: &mut World) -> Option<El> {
    let h = crate::flow::hero(world)?;
    let from = engine_rpg::travel::here(world, h)?;
    let v = engine::core::registry::call_api(world, "rpg.waystations", json!({})).ok()?;
    let why_not = v.get("why_not").and_then(Value::as_str).map(str::to_string);
    let mut col = El::new()
        .class("col")
        .with_style(|s| s.gap(4.0))
        .child(caps(&format!("ROADS FROM {}", from.name.to_uppercase())));
    let mut any = false;
    for w in v
        .get("waystations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let text = |k: &str| w.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let known = w.get("known").and_then(Value::as_bool).unwrap_or(false);
        let here = w.get("here").and_then(Value::as_bool).unwrap_or(false);
        if !known || here {
            continue;
        }
        any = true;
        let id = text("id");
        col = col.child(
            El::new()
                .class("row list_item")
                .on_click(format!("rpg.map.travel:{id}"))
                .focusable(true)
                .disabled(why_not.is_some())
                .with_style(|s| s.gap(10.0).padding([8.0, 10.0]).align_items(Align::Center))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(1.0).grow(1.0))
                        .child(
                            El::text(upper_first(&text("name")))
                                .text_style(|t| t.bold().nowrap())
                                .with_style(|s| s.font_size(16.0).color(Colors::ink()))
                                .pick_ignore(),
                        )
                        .child(
                            El::text(format!("{} · {}", text("hours_words"), text("risk_words")))
                                .with_style(|s| s.font_size(13.0).color(Colors::ink_dim()))
                                .pick_ignore(),
                        ),
                )
                .child(
                    El::text("Travel")
                        .class("m_label")
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| s.font_size(13.0))
                        .pick_ignore(),
                ),
        );
    }
    if !any {
        col = col.child(
            El::text("No other signpost found yet.")
                .with_style(|s| s.font_size(15.0).color(Colors::ink_dim()))
                .pick_ignore(),
        );
    }
    if let Some(why) = why_not {
        col = col.child(
            El::text(why)
                .with_style(|s| s.font_size(14.0).color(Colors::ink_dim()).max_width(290.0))
                .pick_ignore(),
        );
    }
    Some(col)
}

fn display(text: impl Into<String>, size: f32, color: engine_ui::color::Color) -> El {
    El::text(text)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

fn legend_row(kind: &str, swatch: El) -> El {
    El::new()
        .class("row")
        .with_style(|s| s.gap(8.0).align_items(Align::Center).height(28.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.width(28.0)
                        .align_items(Align::Center)
                        .justify(Justify::Center)
                })
                .child(swatch)
                .pick_ignore(),
        )
        .child(
            El::text(kind)
                .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                .pick_ignore(),
        )
}

/// One of the map's own marks (walled town, inn, peak, woods) drawn as a legend swatch.
fn mark(kind: &str) -> El {
    El::new()
        .with_style(|s| s.size(28.0, 28.0))
        .paint(format!("map_mark_{kind}"))
        .pick_ignore()
}

fn swatch(color: u32, round: bool, border: u32) -> El {
    El::new()
        .with_style(move |s| {
            let s = s
                .size(22.0, 16.0)
                .background(engine_ui::color::Color::hex(color))
                .border(1.5, engine_ui::color::Color::hex(border));
            if round {
                s.size(16.0, 16.0)
                    .radius(engine_ui::style::Corners::all(8.0))
                    .margin([0.0, 3.0, 0.0, 3.0])
            } else {
                s
            }
        })
        .pick_ignore()
}

fn tab(label: &str, action: &str, on: bool) -> El {
    El::new()
        .class("tab")
        .selected(on)
        .on_click(action)
        .focusable(true)
        .with_style(|s| s.padding([8.0, 18.0]))
        .child(
            El::text(label)
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| s.font_size(16.0))
                .pick_ignore(),
        )
}

fn icon_row(icon: &str, kind: &str) -> El {
    El::new()
        .class("row")
        .with_style(|s| s.gap(8.0).align_items(Align::Center).height(30.0))
        .child(
            El::icon(icon)
                .with_style(|s| s.size(22.0, 22.0).margin([0.0, 3.0, 0.0, 3.0]))
                .pick_ignore(),
        )
        .child(
            El::text(kind)
                .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                .pick_ignore(),
        )
}

/// A legend row for a place on the minimap and the sheet: its picture in the same round
/// badge, a dark disc in a gold ring.
fn badge_row(icon: &str, kind: &str) -> El {
    El::new()
        .class("row")
        .with_style(|s| s.gap(8.0).align_items(Align::Center).height(30.0))
        .child(
            El::new()
                .with_style(|s| {
                    s.size(26.0, 26.0)
                        .center()
                        .radius(engine_ui::style::Corners::all(13.0))
                        .background(engine_ui::style::Fill::Radial {
                            inner: engine_ui::color::Color::hex(0x2a2116),
                            outer: engine_ui::color::Color::hex(0x0b0906),
                        })
                        .border(1.3, engine_ui::gilt::gold())
                })
                .pick_ignore()
                .child(
                    El::icon(icon)
                        .with_style(|s| s.size(16.0, 16.0))
                        .pick_ignore(),
                ),
        )
        .child(
            El::text(kind)
                .with_style(|s| s.font_size(15.0).color(Colors::ink()))
                .pick_ignore(),
        )
}

/// The badges [`trades_near`] puts on the map, taken off and set again each refresh (other
/// gilt badges, such as the places heard of in rumours, stay).
const TRADE_BADGES: [&str; 5] = [
    "gilt_poi_trade",
    "gilt_poi_smith",
    "gilt_poi_inn",
    "gilt_poi_train",
    "gilt_poi_notice",
];

/// The places' kinds on the map now, in the legend's order, with their words.
fn place_kinds(world: &World) -> Vec<(&'static str, &'static str)> {
    let have: Vec<String> = world
        .get_resource::<LocalMap>()
        .map(|m| m.places.iter().map(|p| p.icon.clone()).collect())
        .unwrap_or_default();
    [
        ("gilt_poi_trade", "Trader"),
        ("gilt_poi_smith", "Smith"),
        ("gilt_poi_inn", "Inn"),
        ("gilt_poi_train", "Trainer"),
        ("gilt_poi_notice", "Notice board"),
        ("gilt_poi_barrow", "Barrow"),
        ("gilt_poi_den", "Den"),
        ("gilt_poi_cut", "Cave"),
        ("gilt_poi_ruin", "Ruin"),
    ]
    .into_iter()
    .filter(|(i, _)| have.iter().any(|h| h == i))
    .collect()
}

fn caps(t: &str) -> El {
    El::text(t)
        .text_style(|t| t.semibold().nowrap())
        .with_style(|s| {
            s.font_size(13.0)
                .color(Colors::ink_dim())
                .margin([0.0, 0.0, 6.0, 0.0])
        })
        .pick_ignore()
}

/// The sheet's heading by where you stand, as the minimap names it under its ring: "The
/// West End" over the farm's country, "The caravanserai yard, Halfbell" as Halfbell over
/// the caravanserai yard; the farm's own name when nowhere else is named.
fn sheet_heading(world: &World, title: &str, subtitle: &str) -> (String, String) {
    let place = world
        .get_resource::<engine_ui::UiData>()
        .and_then(|d| d.get_str("rpg.place").map(str::to_string))
        .unwrap_or_default();
    match place.rsplit_once(", ") {
        _ if place.trim().is_empty() => (title.to_string(), subtitle.to_string()),
        Some((spot, town)) => (upper_first(town), upper_first(spot)),
        None => (place, subtitle.to_string()),
    }
}

fn content(world: &mut World) -> El {
    let on_world = world.resource::<MapState>().world;
    let (title, subtitle) = if on_world {
        let m = world.resource::<WorldMap>();
        let here = world.resource::<LocalMap>().title.clone();
        (m.title.clone(), format!("You are at {here}"))
    } else {
        let m = world.resource::<LocalMap>();
        sheet_heading(world, &m.title, &m.subtitle)
    };
    let sheet = if on_world {
        El::new()
            .id("rpg_map_sheet")
            .with_style(|s| {
                s.size(1240.0, 820.0)
                    .radius(engine_ui::style::Corners::all(6.0))
            })
            .paint("world_map")
            .attach(
                "LocalMapView",
                &LocalMapView {
                    span_m: 60_000.0,
                    span_range: [1_500.0, 260_000.0],
                    ..Default::default()
                },
            )
    } else {
        El::new()
            .id("rpg_map_sheet")
            .with_style(|s| {
                s.size(1240.0, 820.0)
                    .radius(engine_ui::style::Corners::all(6.0))
            })
            .paint("local_map")
            .attach(
                "LocalMapView",
                &LocalMapView {
                    span_m: 66.0,
                    span_range: [30.0, 600.0],
                    ..Default::default()
                },
            )
    };
    let framed = meridian::plate()
        .class("col")
        .with_style(|s| s.padding(14.0).gap(0.0))
        .child(sheet);

    let quest = El::new()
        .class("col")
        .with_style(|s| s.gap(6.0))
        .child(caps("TRACKED QUEST"))
        .child(
            El::text("{quest.title}")
                .text_style(|t| t.bold())
                .with_style(|s| {
                    s.font_size(21.0)
                        .font_family(TITLE_FONT)
                        .color(Colors::ink())
                        .max_width(300.0)
                })
                .pick_ignore(),
        )
        .child(
            El::text("{quest.step}")
                .with_style(|s| s.font_size(16.0).color(Colors::ink_dim()).max_width(300.0))
                .pick_ignore(),
        );
    let legend = if on_world {
        El::new()
            .class("col")
            .with_style(|s| s.gap(2.0))
            .child(caps("LEGEND"))
            .child(legend_row("City", mark("town")))
            .child(legend_row("Inn and waystation", mark("inn")))
            .child(legend_row("Mountains", mark("peak")))
            .child(legend_row("Woods", mark("wood")))
            .child(legend_row(
                "Road",
                swatch(0x8a3a22, false, 0x8a3a22).with_style(|s| s.height(4.0)),
            ))
            .child(legend_row(
                "River",
                swatch(0x8fb4bb, false, 0x4f7480).with_style(|s| s.height(5.0)),
            ))
            .child(legend_row(
                "Sea and lakes",
                swatch(0x9fb8b2, false, 0x5d7f80),
            ))
            .child(icon_row("marker_danger", "Danger"))
            .child(icon_row("marker_quest", "Quest target"))
            .child(icon_row("map_arrow", "You"))
    } else {
        let l = El::new()
            .class("col")
            .with_style(|s| s.gap(2.0))
            .child(caps("LEGEND"))
            .child(legend_row("Building", swatch(0xa8754a, false, 0x3b2814)))
            .child(legend_row(
                "Path and track",
                swatch(0xc8a978, false, 0xa08452),
            ))
            .child(legend_row("Field", swatch(0xb4a46a, false, 0x5e5228)))
            .child(legend_row(
                "Fence",
                swatch(0x3b2814, false, 0x3b2814).with_style(|s| s.height(3.0)),
            ))
            .child(legend_row("Tree", swatch(0x6c8446, true, 0x34462a)))
            .child(legend_row("Well", swatch(0x928b7c, true, 0x3b2814)));
        let mut l = l;
        for (icon, words) in place_kinds(world) {
            l = l.child(badge_row(icon, words));
        }
        l.child(icon_row("marker_quest", "Quest target"))
            .child(icon_row("map_arrow", "You"))
    };
    let mut side = meridian::folio()
        .class("col")
        .with_style(|s| s.width(340.0).padding([22.0, 24.0]).gap(18.0))
        .child(quest)
        .child(meridian::divider(290.0));
    if let Some(r) = roads(world) {
        side = side.child(r).child(meridian::divider(290.0));
    }
    let side = side.child(legend);

    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(16.0)
                        .align_items(Align::End)
                        .width(1608.0)
                        .margin([0.0, 0.0, 12.0, 0.0])
                })
                .child(display(title, 34.0, Colors::text()))
                .child(display(subtitle, 20.0, Colors::accent_light()))
                .child(El::new().with_style(|s| s.grow(1.0)))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(6.0))
                        .child(tab("The farm", "rpg.map.farm", !on_world))
                        .child(tab("The continent", "rpg.map.world", on_world)),
                ),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(20.0).align_items(Align::Start))
                .child(framed)
                .child(side),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("M", "", "Close"))
                .child(widgets::key_hint2(["Q", "E"], ["", ""], "Turn the page"))
                .child(widgets::key_hint("Wheel", "", "Zoom"))
                .child(widgets::key_hint("Drag", "", "Move"))
                .child(widgets::key_hint("Home", "", "Back to you"))
                .child(widgets::key_hint("J", "", "Journal")),
        )
}

fn build_screen(world: &mut World, args: &Value) -> Result<Entity, String> {
    let on_world = args
        .get("world")
        .and_then(Value::as_bool)
        .unwrap_or(world.resource::<MapState>().world);
    world.resource_mut::<MapState>().world = on_world;
    if on_world {
        load_world(world);
    }
    let content = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: "rpg_map".into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(content),
    )?;
    sp.root.ok_or_else(|| "the map is empty".into())
}
