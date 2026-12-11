//! Town files for the game (`assets/rpg/towns/<id>.scene.json`, agreed with the RPG thread):
//! the scene as the editor holds it, with every building split in two roots so the game can
//! stream the look and keep the plan.
//!
//! - `"<place> plan"`: always loaded (`StreamPlacement { spatial: false }`), with the
//!   building's `Transform`, `Building` and `Room`, and children that carry only a `Transform`
//!   (in the building's frame), a `Name` and a `UseSpot` or a `Portal`. NPCs keep their days
//!   while the player is far away, and their days need the beds, stalls and doors to exist.
//! - `"<place> look"`: streams with the cell it stands in. The pieces' meshes, colliders and
//!   lights, without the spots and portals.
//!
//! Opening such a file joins the two again into one building, so editing works as before.
//! Roads, streams and loose pieces are look roots as they are (with a stream radius).

use std::path::Path;

use engine::core::scene::{EntityDoc, SceneDoc};
use engine::prelude::*;
use serde_json::{Map, Value};

/// A town file's path: under a `towns` folder.
pub fn is_town_path(path: &str) -> bool {
    let p = path.replace('\\', "/");
    p.contains("/towns/") || p.starts_with("towns/")
}

const PLAN: &str = " plan";
const LOOK: &str = " look";

fn transform(doc: &EntityDoc) -> Transform {
    doc.components
        .get("Transform")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

fn to_value(v: &impl serde::Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// `a` then `b` (b in a's frame), as one transform.
pub fn mul(a: &Transform, b: &Transform) -> Transform {
    Transform {
        translation: a.translation + a.rotation.as_dquat() * (b.translation * a.scale.as_dvec3()),
        rotation: a.rotation * b.rotation,
        scale: a.scale * b.scale,
    }
}

/// `b` in `a`'s frame (`a⁻¹ · b`), for unscaled frames.
pub fn relative(a: &Transform, b: &Transform) -> Transform {
    let inv = a.rotation.inverse();
    Transform {
        translation: inv.as_dquat() * (b.translation - a.translation),
        rotation: inv * b.rotation,
        scale: b.scale,
    }
}

fn placement(spatial: bool, radius: f32) -> Value {
    to_value(&engine::world::StreamPlacement {
        spatial,
        grid: String::new(),
        radius,
    })
}

fn building_of(doc: &EntityDoc) -> Option<engine::world::Building> {
    serde_json::from_value(doc.components.get("Building")?.clone()).ok()
}

/// How a town was split, for the status line.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    pub buildings: usize,
    pub spots: usize,
    pub portals: usize,
    pub other: usize,
}

/// The town file for a scene: each building root split into its plan and its look.
pub fn split(scene: &SceneDoc) -> (SceneDoc, Split) {
    let mut out = SceneDoc::default();
    let mut n = Split::default();
    for root in &scene.entities {
        let Some(building) = building_of(root) else {
            let mut root = root.clone();
            if !root.components.contains_key("StreamPlacement") {
                let r = reach(&root);
                if r > 0.0 {
                    root.components
                        .insert("StreamPlacement".into(), placement(true, r));
                }
            }
            n.other += 1;
            out.entities.push(root);
            continue;
        };
        n.buildings += 1;
        let place = if building.place.is_empty() {
            root.name.clone().unwrap_or_default()
        } else {
            building.place.clone()
        };
        let mut plan = EntityDoc {
            name: Some(format!("{place}{PLAN}")),
            ..Default::default()
        };
        let mut look = EntityDoc {
            name: Some(format!("{place}{LOOK}")),
            ..Default::default()
        };
        for (k, v) in &root.components {
            match k.as_str() {
                "Transform" => {
                    plan.components.insert(k.clone(), v.clone());
                    look.components.insert(k.clone(), v.clone());
                }
                "Building" | "Room" => {
                    plan.components.insert(k.clone(), v.clone());
                }
                "StreamPlacement" => {}
                _ => {
                    look.components.insert(k.clone(), v.clone());
                }
            }
        }
        plan.components
            .insert("StreamPlacement".into(), placement(false, 0.0));
        for piece in &root.children {
            let pt = transform(piece);
            let mut piece = piece.clone();
            let piece_name = piece.name.clone().unwrap_or_default();
            if let Some(spot) = piece.components.remove("UseSpot") {
                let mut c = Map::new();
                c.insert("Transform".into(), to_value(&pt));
                c.insert("UseSpot".into(), spot);
                plan.children.push(EntityDoc {
                    name: Some(piece_name.clone()),
                    components: c,
                    children: Vec::new(),
                });
                n.spots += 1;
            }
            piece.children.retain_mut(|child| {
                let Some(portal) = child.components.remove("Portal") else {
                    return true;
                };
                let mut c = Map::new();
                c.insert("Transform".into(), to_value(&mul(&pt, &transform(child))));
                c.insert("Portal".into(), portal);
                plan.children.push(EntityDoc {
                    name: Some(format!(
                        "{piece_name}/{}",
                        child.name.clone().unwrap_or_default()
                    )),
                    components: c,
                    children: Vec::new(),
                });
                n.portals += 1;
                // Keep the child if the portal was not all it carried.
                child.components.keys().any(|k| k != "Transform") || !child.children.is_empty()
            });
            look.children.push(piece);
        }
        let r = reach(&look);
        look.components
            .insert("StreamPlacement".into(), placement(true, r));
        out.entities.push(plan);
        out.entities.push(look);
    }
    (out, n)
}

/// How far a root's children reach from its origin across the ground, meters (with a cell's
/// margin for what they are made of).
fn reach(root: &EntityDoc) -> f32 {
    // A loose kit piece (a tower, a raft, a wall run) reaches as far as it is big.
    if root.children.is_empty()
        && let Some(k) = root
            .components
            .get("KitPiece")
            .and_then(|v| serde_json::from_value::<engine_kit::KitPiece>(v.clone()).ok())
    {
        let s = k.size();
        return (s.x.max(s.z) * 0.75) + crate::kit::CELL as f32;
    }
    let mut r = 0.0f64;
    for c in &root.children {
        let t = transform(c).translation;
        r = r.max((t.x * t.x + t.z * t.z).sqrt());
    }
    if root.children.is_empty() {
        0.0
    } else {
        (r + crate::kit::CELL) as f32
    }
}

/// A town file read back into the editor's scene: each plan and look pair joined into one
/// building, its spots and portals put back on their pieces. Scenes without plan roots come
/// back as they are.
pub fn join(scene: &SceneDoc) -> SceneDoc {
    let is_plan = |d: &EntityDoc| {
        d.name.as_deref().is_some_and(|n| n.ends_with(PLAN))
            && d.components.contains_key("Building")
    };
    if !scene.entities.iter().any(is_plan) {
        return scene.clone();
    }
    let mut looks: Vec<Option<&EntityDoc>> = scene
        .entities
        .iter()
        .map(|d| {
            d.name
                .as_deref()
                .is_some_and(|n| n.ends_with(LOOK))
                .then_some(d)
        })
        .collect();
    let mut out = SceneDoc::default();
    for root in &scene.entities {
        if root.name.as_deref().is_some_and(|n| n.ends_with(LOOK)) {
            continue;
        }
        if !is_plan(root) {
            out.entities.push(root.clone());
            continue;
        }
        let name = root.name.clone().unwrap_or_default();
        let stem = &name[..name.len() - PLAN.len()];
        let look = looks
            .iter_mut()
            .find(|l| l.is_some_and(|l| l.name.as_deref() == Some(&format!("{stem}{LOOK}"))))
            .and_then(Option::take);
        let building = building_of(root).unwrap_or_default();
        let mut joined = EntityDoc {
            name: Some(if building.name.is_empty() {
                stem.to_string()
            } else {
                building.name.clone()
            }),
            ..Default::default()
        };
        for (k, v) in &root.components {
            if k != "StreamPlacement" {
                joined.components.insert(k.clone(), v.clone());
            }
        }
        if let Some(look) = look {
            for (k, v) in &look.components {
                if k != "StreamPlacement" && k != "Transform" {
                    joined.components.insert(k.clone(), v.clone());
                }
            }
            joined.children = look.children.clone();
        }
        for item in &root.children {
            put_back(&mut joined.children, item);
        }
        out.entities.push(joined);
    }
    // Looks whose plan is gone stay as they were.
    out.entities.extend(looks.into_iter().flatten().cloned());
    out
}

/// Put a plan child (a spot or a portal) back on its piece: the piece of that name nearest
/// to it (a spot sits on the piece's own place). Without one it becomes a child of its own.
fn put_back(pieces: &mut Vec<EntityDoc>, item: &EntityDoc) {
    let at = transform(item);
    let full = item.name.clone().unwrap_or_default();
    let (piece_name, child_name) = match full.split_once('/') {
        Some((p, c)) => (p.to_string(), Some(c.to_string())),
        None => (full.clone(), None),
    };
    let best = pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| p.name.as_deref() == Some(piece_name.as_str()))
        .map(|(i, p)| (i, (transform(p).translation - at.translation).length()))
        .filter(|(_, d)| *d < if child_name.is_some() { 3.0 } else { 0.05 })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);
    let Some(i) = best else {
        pieces.push(item.clone());
        return;
    };
    let piece = &mut pieces[i];
    match child_name {
        None => {
            if let Some(spot) = item.components.get("UseSpot") {
                piece.components.insert("UseSpot".into(), spot.clone());
            }
        }
        Some(child_name) => {
            let local = relative(&transform(piece), &at);
            let mut c = Map::new();
            c.insert("Transform".into(), to_value(&local));
            if let Some(portal) = item.components.get("Portal") {
                c.insert("Portal".into(), portal.clone());
            }
            piece.children.push(EntityDoc {
                name: Some(child_name),
                components: c,
                children: Vec::new(),
            });
        }
    }
}

/// The most a town file may hold, bytes (the repository takes no file over 1 MiB).
pub const PART_BYTES: usize = 1_000_000;

/// A town's base path and id: `<dir>/<id>.scene.json`, also from one of its parts
/// (`<dir>/<id>.<n>.scene.json`).
fn town_base(path: &str) -> (std::path::PathBuf, String) {
    let p = std::path::Path::new(path);
    let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
    let file = p.file_name().and_then(|f| f.to_str()).unwrap_or_default();
    let stem = file.strip_suffix(".scene.json").unwrap_or(file);
    let id = match stem.rsplit_once('.') {
        Some((id, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => id,
        _ => stem,
    };
    (dir, id.to_string())
}

/// The files a town is in now: `<id>.scene.json` and/or its parts, parts in order.
pub fn town_files(path: &str) -> Vec<std::path::PathBuf> {
    let (dir, id) = town_base(path);
    let mut out = Vec::new();
    let whole = dir.join(format!("{id}.scene.json"));
    if whole.is_file() {
        out.push(whole);
    }
    let mut parts: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let n = name
                        .strip_prefix(&format!("{id}."))?
                        .strip_suffix(".scene.json")?
                        .parse::<u32>()
                        .ok()?;
                    Some((n, e.path()))
                })
                .collect()
        })
        .unwrap_or_default();
    parts.sort();
    out.extend(parts.into_iter().map(|(_, p)| p));
    out
}

/// Roots packed into parts of at most `limit` bytes of compact JSON each, in order; a root is
/// never cut (a building's plan stays whole). One part when it all fits.
pub fn pack(scene: &SceneDoc, limit: usize) -> Vec<SceneDoc> {
    let mut parts = vec![SceneDoc::default()];
    let mut size = 0usize;
    // `{"entities":[` … `]}` and a comma between roots.
    const FRAME: usize = 16;
    for root in &scene.entities {
        let n = serde_json::to_string(root).map_or(0, |s| s.len()) + 1;
        let last = parts.last_mut().expect("one part");
        if !last.entities.is_empty() && size + n + FRAME > limit {
            parts.push(SceneDoc::default());
            size = 0;
        }
        size += n;
        parts
            .last_mut()
            .expect("one part")
            .entities
            .push(root.clone());
    }
    parts
}

/// Write a town (already [`split`]) as compact JSON: `<id>.scene.json` when it fits in
/// [`PART_BYTES`], else parts `<id>.1.scene.json`, `<id>.2.scene.json`… The game streams each
/// file under its own name. Files of an earlier save that are no longer used are removed.
/// Returns the files written and the size of the largest, bytes.
pub fn write_town(scene: &SceneDoc, path: &str) -> Result<(Vec<String>, usize), String> {
    let (dir, id) = town_base(path);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let old = town_files(path);
    let parts = pack(scene, PART_BYTES);
    let mut written = Vec::new();
    let mut largest = 0;
    for (i, part) in parts.iter().enumerate() {
        let name = if parts.len() == 1 {
            format!("{id}.scene.json")
        } else {
            format!("{id}.{}.scene.json", i + 1)
        };
        let file = dir.join(name);
        let text = serde_json::to_string(part).map_err(|e| e.to_string())?;
        largest = largest.max(text.len());
        std::fs::write(&file, text).map_err(|e| format!("writing {}: {e}", file.display()))?;
        written.push(file);
    }
    for f in old {
        if !written.contains(&f) {
            let _ = std::fs::remove_file(&f);
        }
    }
    Ok((
        written
            .iter()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect(),
        largest,
    ))
}

/// Read a town back from its file or its parts, in order.
pub fn read_town(path: &str) -> Result<SceneDoc, String> {
    let files = town_files(path);
    if files.is_empty() {
        return SceneDoc::load(path);
    }
    let mut out = SceneDoc::default();
    for f in files {
        let part = SceneDoc::load(&f.to_string_lossy())?;
        out.entities.extend(part.entities);
    }
    Ok(out)
}

/// Where "Save as town" writes: the game's towns folder, or its `examples` folder (which the
/// game does not load) for a town that is only a sample.
pub fn town_path(world: &World, town: &str, example: bool) -> String {
    let slug = crate::build_ui::slug(town);
    let slug = if slug.is_empty() { "town".into() } else { slug };
    let mut p = crate::continent_ui::asset_root(world)
        .join("rpg")
        .join("towns");
    if example {
        p = p.join("examples");
    }
    p.join(format!("{slug}.scene.json"))
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::world::{Building, Portal, Room, UseSpot};

    fn piece(
        name: &str,
        at: DVec3,
        yaw: f32,
        extra: &[(&str, Value)],
        kids: Vec<EntityDoc>,
    ) -> EntityDoc {
        let mut c = Map::new();
        c.insert(
            "Transform".into(),
            to_value(&Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw))),
        );
        for (k, v) in extra {
            c.insert(k.to_string(), v.clone());
        }
        EntityDoc {
            name: Some(name.into()),
            components: c,
            children: kids,
        }
    }

    #[test]
    fn buildings_split_into_plan_and_look_and_join_back() {
        let doorway = piece(
            "Doorway",
            DVec3::new(0.0, 1.1, 0.0),
            0.0,
            &[("Portal", to_value(&Portal::default()))],
            vec![],
        );
        let mesh = piece(
            "Boards",
            DVec3::ZERO,
            0.0,
            &[("MeshRenderer", Value::Null)],
            vec![],
        );
        let root = piece(
            "Bakery",
            DVec3::new(10.0, 0.0, 4.0),
            0.5,
            &[
                (
                    "Building",
                    to_value(&Building {
                        place: "brook.bakery".into(),
                        name: "Bakery".into(),
                        ..Default::default()
                    }),
                ),
                ("Room", to_value(&Room::default())),
            ],
            vec![
                piece(
                    "Bed",
                    DVec3::new(1.0, 0.0, 2.0),
                    1.0,
                    &[("UseSpot", to_value(&UseSpot::default()))],
                    vec![mesh.clone()],
                ),
                piece(
                    "Door wall",
                    DVec3::new(2.0, 0.0, 0.0),
                    std::f32::consts::FRAC_PI_2,
                    &[],
                    vec![mesh, doorway],
                ),
                piece("Lamp post", DVec3::new(-30.0, 0.0, 0.0), 0.0, &[], vec![]),
            ],
        );
        let road = piece(
            "Cobbled street",
            DVec3::ZERO,
            0.0,
            &[],
            vec![piece("Point", DVec3::new(20.0, 0.0, 0.0), 0.0, &[], vec![])],
        );
        let scene = SceneDoc {
            entities: vec![root.clone(), road],
        };
        let (file, n) = split(&scene);
        assert_eq!(
            n,
            Split {
                buildings: 1,
                spots: 1,
                portals: 1,
                other: 1
            }
        );
        let names: Vec<_> = file
            .entities
            .iter()
            .map(|e| e.name.clone().unwrap())
            .collect();
        assert_eq!(
            names,
            ["brook.bakery plan", "brook.bakery look", "Cobbled street"]
        );
        let plan = &file.entities[0];
        let sp: engine::world::StreamPlacement =
            serde_json::from_value(plan.components["StreamPlacement"].clone()).unwrap();
        assert!(!sp.spatial, "the plan stays loaded");
        assert!(plan.components.contains_key("Room") && plan.components.contains_key("Building"));
        assert_eq!(plan.children.len(), 2);
        assert_eq!(plan.children[1].name.as_deref(), Some("Door wall/Doorway"));
        let look = &file.entities[1];
        assert!(!look.components.contains_key("Room"));
        assert!(
            look.children
                .iter()
                .all(|p| !p.components.contains_key("UseSpot"))
        );
        assert_eq!(
            look.children[1].children.len(),
            1,
            "the doorway left with its portal"
        );
        let lsp: engine::world::StreamPlacement =
            serde_json::from_value(look.components["StreamPlacement"].clone()).unwrap();
        assert!(lsp.spatial && lsp.radius >= 30.0, "{lsp:?}");
        assert!(file.entities[2].components.contains_key("StreamPlacement"));

        let back = join(&file);
        assert_eq!(back.entities.len(), 2);
        let b = &back.entities[0];
        assert_eq!(b.name.as_deref(), Some("Bakery"));
        assert!(b.components.contains_key("Room") && !b.components.contains_key("StreamPlacement"));
        assert!(b.children[0].components.contains_key("UseSpot"));
        let door = &b.children[1];
        assert_eq!(door.children.len(), 2);
        let dw = &door.children[1];
        assert_eq!(dw.name.as_deref(), Some("Doorway"));
        let t = transform(dw);
        assert!(
            (t.translation - DVec3::new(0.0, 1.1, 0.0)).length() < 1e-5,
            "{t:?}"
        );
        assert!(dw.components.contains_key("Portal"));
        assert_eq!(back.entities[1].name.as_deref(), Some("Cobbled street"));
    }

    #[test]
    fn big_towns_go_in_parts_that_read_back_in_order() {
        let root = |i: usize| EntityDoc {
            name: Some(format!("root {i}")),
            components: Map::from_iter([("Pad".to_string(), Value::String("x".repeat(300)))]),
            children: Vec::new(),
        };
        let scene = SceneDoc {
            entities: (0..10).map(root).collect(),
        };
        let parts = pack(&scene, 1000);
        assert!(parts.len() >= 4, "{}", parts.len());
        for p in &parts {
            assert!(serde_json::to_string(p).unwrap().len() <= 1000);
        }
        assert_eq!(pack(&scene, 1 << 20).len(), 1);

        let dir = std::env::temp_dir().join(format!("town_parts_{}", std::process::id()));
        let path = dir.join("brook.scene.json").to_string_lossy().to_string();
        let big = SceneDoc {
            entities: (0..4000).map(root).collect(),
        };
        let (files, largest) = write_town(&big, &path).unwrap();
        assert!(
            files.len() >= 2 && largest <= PART_BYTES,
            "{files:?} {largest}"
        );
        assert!(files[0].ends_with("brook.1.scene.json"));
        let back = read_town(&files[1]).unwrap();
        assert_eq!(back.entities.len(), 4000);
        assert_eq!(back.entities[3999].name.as_deref(), Some("root 3999"));
        // Smaller again: one file, the parts gone.
        let (files, _) = write_town(&scene, &path).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(town_files(&path).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn town_paths_are_under_towns() {
        assert!(is_town_path("assets/rpg/towns/millbrook.scene.json"));
        assert!(is_town_path(
            "C:\\x\\assets\\rpg\\towns\\examples\\a.scene.json"
        ));
        assert!(!is_town_path("scenes/untitled.scene.json"));
    }
}
