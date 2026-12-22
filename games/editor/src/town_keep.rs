//! "Keep it" in the Build tool: a building made here, however it was made, becomes one of
//! one's own in the palette. It stands there under "What you made" with its picture, and a
//! click puts another one down, painted a little differently, every piece of it still a piece.
//!
//! Each is a small file of its pieces in `towns/yours/`, so they come along with the project
//! and can be handed to somebody else.

use std::path::{Path, PathBuf};

use engine::core::math::{DVec2, DVec3};
use engine::core::prelude::*;
use engine::world::{Building, BuildingUse};
use engine_kit::{KitPiece, Style};
use serde::{Deserialize, Serialize};

use crate::editor::{self, Editor};
use crate::kit::CELL;
use crate::town;
use crate::town_blueprints::Item;
use crate::town_icons::{self, Icons};
use crate::town_settle::{self, Lot};
use crate::undo::Command;

/// Where they are kept, under the project's assets.
const FOLDER: &str = "towns/yours";

/// A building somebody made and kept.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    pub name: String,
    /// What it is for: what is open when, and whom it can employ.
    #[serde(default, rename = "use")]
    pub use_: BuildingUse,
    /// Its ground, meters from its frame's origin along x and z.
    pub footprint: [f64; 2],
    pub pieces: Vec<(KitPiece, Transform)>,
}

/// What was made and kept, and which of it is picked.
#[derive(Debug, Default)]
pub struct Keep {
    pub pick: Option<usize>,
    /// Read from the folder the first time the palette shows them.
    list: Option<Vec<(PathBuf, Kept)>>,
    /// Where the next one would go, and how it sits on the ground there.
    pub hover: Option<Transform>,
    pub(crate) lot: Option<Lot>,
}

/// How a kept building with its frame at `root` sits on the ground there: see
/// [`town_settle::by_hand`].
pub(crate) fn lot(world: &mut World, root: &Transform, footprint: [f64; 2]) -> Option<Lot> {
    if town::raft_grid(world, root.translation + DVec3::Y * 0.05).is_some() {
        return None;
    }
    let look = (Style::Stone, None, false);
    town_settle::by_hand(world, "kept", [1; 3], look, root, footprint.into())
}

fn folder(world: &World) -> Option<PathBuf> {
    let root = world.get_resource::<engine::assets::AssetServer>()?.root();
    Some(root.join(FOLDER))
}

/// The kept buildings of a folder, by file name. (A file that cannot be read is left out, and
/// said so in the log.)
fn read(dir: &Path) -> Vec<(PathBuf, Kept)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| Some(e.ok()?.path())).collect())
        .unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            match serde_json::from_str::<Kept>(&text) {
                Ok(kept) => Some((path, kept)),
                Err(e) => {
                    engine::core::log::warn!("{}: {e}", path.display());
                    None
                }
            }
        })
        .collect()
}

/// A building's pieces from the corner of its own ground: its grid's cells begin at 0.
fn pieces_of(world: &mut World, building: Entity) -> (Vec<(KitPiece, Transform)>, [f64; 2]) {
    let mut pieces: Vec<(KitPiece, Transform)> = town::pieces(world, Some(building))
        .into_iter()
        .filter_map(|p| Some((world.get::<KitPiece>(p.entity)?.clone(), p.local)))
        // (What it needed on the slope it stands on, the next one may not.)
        .filter(|(p, _)| !matches!(p.piece.as_str(), "footing" | "door_steps"))
        .collect();
    // Its floors say where its cells are; without one, all that stands there.
    let floors: Vec<DVec3> = pieces
        .iter()
        .filter(|(p, _)| p.piece == "floor")
        .map(|(_, at)| at.translation)
        .collect();
    let (all, half) = if floors.is_empty() {
        (pieces.iter().map(|(_, at)| at.translation).collect(), 0.0)
    } else {
        (floors, CELL * 0.5)
    };
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for p in &all {
        lo = lo.min(DVec2::new(p.x, p.z) - half);
        hi = hi.max(DVec2::new(p.x, p.z) + half);
    }
    if all.is_empty() {
        return (pieces, [CELL; 2]);
    }
    let corner = (lo / CELL + 1e-3).floor() * CELL;
    for (_, at) in &mut pieces {
        at.translation -= DVec3::new(corner.x, 0.0, corner.y);
    }
    let wide = (hi - corner).max(DVec2::splat(CELL));
    (pieces, [wide.x, wide.y])
}

/// Keeps a building: writes it down and puts it in the palette. Its file, or why not.
pub fn keep(world: &mut World, editor: &mut Editor, building: Entity) -> Result<PathBuf, String> {
    let (pieces, footprint) = pieces_of(world, building);
    if pieces.is_empty() {
        return Err("There is nothing in that building to keep".into());
    }
    let name = crate::scene_ops::label(world, building);
    let kept = Kept {
        name: name.clone(),
        use_: world
            .get::<Building>(building)
            .map(|b| b.use_.clone())
            .unwrap_or_default(),
        footprint,
        pieces,
    };
    let dir = folder(world).ok_or("This project has no assets folder")?;
    let slug = crate::build_ui::slug(&name);
    let path = (1..)
        .map(|k| match k {
            1 => dir.join(format!("{slug}.json")),
            k => dir.join(format!("{slug}_{k}.json")),
        })
        .find(|p| !p.exists())
        .ok_or("No name is left for it")?;
    let text = serde_json::to_string(&kept).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, text))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let list = editor.build.keep.list.get_or_insert_with(|| read(&dir));
    if !list.iter().any(|(p, _)| *p == path) {
        list.push((path.clone(), kept));
    }
    Ok(path)
}

/// The button in a building's panel.
pub fn button(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor, building: Entity) {
    let clicked = ui
        .button("⭐ Keep it")
        .on_hover_text(
            "Put this building in the palette, under \"What you made\": a click there builds \
             another one like it",
        )
        .clicked();
    if !clicked {
        return;
    }
    let t = editor::now(world);
    match keep(world, editor, building) {
        Ok(path) => {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            editor.info(
                t,
                format!("Kept as {FOLDER}/{file} · it is in the palette now, under What you made"),
            );
        }
        Err(why) => editor.error(t, why),
    }
}

/// "What you made" in the palette; true when one of them was just picked.
pub fn row(ui: &mut egui::Ui, assets: &Path, keep: &mut Keep, icons: &mut Icons) -> bool {
    let list = keep.list.get_or_insert_with(|| read(&assets.join(FOLDER)));
    if list.is_empty() {
        return false;
    }
    ui.label(crate::theme::dim("What you made"));
    let wide = town_icons::width(ui);
    let mut picked = false;
    let mut gone = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for (k, (path, kept)) in list.iter().enumerate() {
            let on = keep.pick == Some(k);
            let picture = icons.get(&format!("kept:{}", path.display()), || kept.pieces.clone());
            let tile =
                town_icons::tile(ui, wide, picture, "⭐", &kept.name, on).on_hover_text(format!(
                    "{}, {} pieces. Click, then click the ground: another one like it. Right \
                     click: take it out of the palette",
                    kept.name,
                    kept.pieces.len()
                ));
            if tile.clicked() {
                keep.pick = (!on).then_some(k);
                keep.hover = None;
                picked = !on;
            }
            tile.context_menu(|ui| {
                if ui.button("Take it out of the palette").clicked() {
                    gone = Some(k);
                    ui.close();
                }
            });
        }
    });
    if let Some(k) = gone {
        // (Its file stays, under a name the palette does not read.)
        let (path, _) = list.remove(k);
        if let Err(e) = std::fs::rename(&path, path.with_extension("json.old")) {
            engine::core::log::warn!("{}: {e}", path.display());
        }
        keep.pick = None;
        keep.hover = None;
    }
    picked
}

impl Keep {
    /// Picks the one kept last.
    pub fn pick_last(&mut self) {
        self.pick = self.list.as_ref().and_then(|l| l.len().checked_sub(1));
    }

    /// The picked one.
    pub fn picked(&self) -> Option<&Kept> {
        self.list.as_ref()?.get(self.pick?).map(|(_, kept)| kept)
    }

    /// What the scene view shows see-through under the cursor.
    #[allow(clippy::type_complexity)]
    pub(crate) fn ghost(&self) -> Option<(Transform, Vec<(KitPiece, Transform)>, String)> {
        let (kept, at) = (self.picked()?, self.hover?);
        let mut pieces = kept.pieces.clone();
        let (at, deep) = match &self.lot {
            Some(lot) => {
                pieces.extend(town_settle::under(lot));
                (lot.at, lot.footing)
            }
            None => (at, 0.0),
        };
        let key = format!("kept:{}:{}:{deep:.2}", self.pick?, kept.name);
        Some((at, pieces, key))
    }
}

/// Builds the picked one with its frame at `root`, as one undo step.
pub fn stamp(world: &mut World, editor: &mut Editor, root: Transform) -> Option<Entity> {
    let kept = editor.build.keep.picked()?.clone();
    // ("House 3" kept makes another "House", which gets the next number free.)
    let base = kept
        .name
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end();
    let base = if base.is_empty() { "House" } else { base };
    let lot = lot(world, &root, kept.footprint);
    let at = lot.as_ref().map_or(root, |l| l.at);
    let mut commands = Vec::new();
    let (b, cmd) = town::new_building_named(world, &editor.build, at, base, kept.use_.clone());
    commands.push(cmd);
    let plan = crate::town_blueprints::Plan {
        items: kept
            .pieces
            .iter()
            .map(|(piece, at)| Item {
                piece: piece.clone(),
                at: *at,
            })
            .collect(),
        ..Default::default()
    };
    let colours = town::building_seed(world, Some(b));
    for it in plan.seeded(colours).items {
        commands.push(town::spawn_kit(world, &it.piece, it.at, Some(b)).1);
    }
    for (piece, at) in lot.iter().flat_map(town_settle::under) {
        commands.push(town::spawn_kit(world, &piece, at, Some(b)).1);
    }
    commands.extend(town::sync(world, b));
    editor.build.building = Some(b);
    // (The next one is felt for anew: this one stands there now.)
    editor.build.keep.hover = None;
    let t = editor::now(world);
    let label = format!("Build another {}", kept.name);
    editor
        .history
        .record(world, Command::Group(label, commands), t);
    editor.info(t, format!("Built another {}", kept.name));
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_kept_reads_back_the_same() {
        let dir = std::env::temp_dir().join(format!("kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut wall = KitPiece::new("window", Style::Stone).level(1);
        wall.paint = engine_kit::paint::SCHEMES[2].paint;
        let kept = Kept {
            name: "Ferry house".into(),
            use_: BuildingUse::Tavern,
            footprint: [8.0, 12.0],
            pieces: vec![(wall, Transform::from_xyz(2.0, 3.0, 12.0))],
        };
        let text = serde_json::to_string(&kept).unwrap();
        std::fs::write(dir.join("ferry_house.json"), &text).unwrap();
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        std::fs::write(dir.join("old.json.old"), &text).unwrap();
        let list = read(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(list.len(), 1);
        let back = &list[0].1;
        assert_eq!(
            (back.name.as_str(), &back.use_),
            ("Ferry house", &kept.use_)
        );
        assert_eq!(back.footprint, kept.footprint);
        assert_eq!(back.pieces[0].0.key(), kept.pieces[0].0.key());
        assert_eq!(back.pieces[0].0.paint, kept.pieces[0].0.paint);
        assert_eq!(back.pieces[0].1, kept.pieces[0].1);
    }
}
