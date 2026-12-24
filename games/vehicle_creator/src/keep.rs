//! What stays between sittings: the craft on the apron, written down by itself, and the pieces
//! kept on the shelf (a booster with its decoupler and fins, say) to use again on any craft.

use std::path::{Path, PathBuf};

use engine::prelude::*;
use engine_vehicles::craft::{CraftDesign, CraftKind, Part};

use crate::editor::{DESIGN_DIR, Editor};

/// The craft on the apron is written once it has been left alone this long, seconds.
const REST_S: f32 = 1.5;

fn last() -> PathBuf {
    Path::new(DESIGN_DIR).join("auto").join("last.json")
}

/// Write the craft down shortly after every change.
pub fn autosave(
    ed: Res<Editor>,
    time: Res<Time>,
    mut state: Local<(Option<CraftDesign>, u64, f32)>,
) {
    let (written, version, rest) = &mut *state;
    if written.is_none() || *version != ed.version {
        if written.is_none() {
            *written = Some(ed.design.clone());
        }
        *version = ed.version;
        *rest = 0.0;
        return;
    }
    if *rest > REST_S {
        return;
    }
    *rest += time.delta_secs();
    if *rest > REST_S && written.as_ref() != Some(&ed.design) {
        if let Err(e) = write(&last(), &ed.design) {
            tracing::warn!("the craft was not written down: {e}");
        }
        *written = Some(ed.design.clone());
    }
}

/// The craft of the last sitting.
pub fn previous() -> Option<CraftDesign> {
    read(&last())
}

/// Written beside its place first: a crash halfway never leaves half a craft.
fn write(path: &Path, d: &CraftDesign) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let half = path.with_extension("part");
    std::fs::write(&half, d.to_json())?;
    std::fs::rename(&half, path)
}

fn read(path: &Path) -> Option<CraftDesign> {
    CraftDesign::from_json(&std::fs::read_to_string(path).ok()?).ok()
}

/// A kept piece: its parts, the first without a parent.
#[derive(Debug, Clone)]
pub struct Piece {
    /// The file's name without its ending.
    pub id: String,
    pub design: CraftDesign,
}

#[derive(Resource, Debug)]
pub struct Pieces {
    dir: PathBuf,
    pub all: Vec<Piece>,
}

impl Pieces {
    /// The pieces on file.
    pub fn read(dir: PathBuf) -> Self {
        let mut all: Vec<Piece> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let p = f.path();
                (p.extension()? == "json").then_some(())?;
                Some(Piece {
                    id: p.file_stem()?.to_str()?.to_string(),
                    design: read(&p)?,
                })
            })
            .collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        Self { dir, all }
    }

    pub fn at_home() -> Self {
        Self::read(Path::new(DESIGN_DIR).join("pieces"))
    }

    /// Keep `parts` (one top with what hangs on it). Returns the new piece's id.
    pub fn keep(
        &mut self,
        parts: &[Part],
        kind: CraftKind,
        like: &CraftDesign,
    ) -> Result<String, String> {
        let Some(top) = parts.first() else {
            return Err("Select a part first.".into());
        };
        if parts.iter().filter(|p| p.parent.is_none()).count() > 1 {
            return Err("Select one part: it is kept with everything on it.".into());
        }
        let name = match parts.len() {
            1 => top.part.def().name.to_string(),
            n => format!("{} + {}", top.part.def().name, n - 1),
        };
        let id = (1..)
            .map(|n| format!("{}_{n}", top.part.def().id))
            .find(|id| !self.all.iter().any(|p| p.id == *id))
            .unwrap_or_default();
        let mut design = CraftDesign::new(&name, kind);
        design.livery = like.livery;
        design.parts = parts.to_vec();
        write(&self.dir.join(format!("{id}.json")), &design)
            .map_err(|e| format!("Not kept: {e}"))?;
        self.all.push(Piece {
            id: id.clone(),
            design,
        });
        Ok(id)
    }

    /// Take a piece off the shelf for good.
    pub fn forget(&mut self, id: &str) -> Option<String> {
        let i = self.all.iter().position(|p| p.id == id)?;
        let p = self.all.remove(i);
        if let Err(e) = std::fs::remove_file(self.dir.join(format!("{id}.json"))) {
            tracing::warn!("piece {id}: {e}");
        }
        Some(p.design.name)
    }

    pub fn get(&self, id: &str) -> Option<&Piece> {
        self.all.iter().find(|p| p.id == id)
    }
}

/// The name a piece's picture goes by ([`crate::thumbs::craft_key`]).
pub fn picture_name(id: &str) -> String {
    format!("piece.{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_vehicles::craft::catalog::PartKind;

    #[test]
    fn a_kept_piece_comes_back_whole_and_can_be_forgotten() {
        let dir = std::env::temp_dir().join(format!("vc_pieces_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut ed = Editor::new("heavy_launcher");
        let id = ed
            .design
            .parts
            .iter()
            .find(|p| p.part == PartKind::RadialDecoupler)
            .unwrap()
            .id;
        ed.select(id, false);
        let parts = ed.gather();
        assert!(parts.len() > 2);
        let mut shelf = Pieces::read(dir.clone());
        assert!(shelf.all.is_empty());
        let a = shelf.keep(&parts, ed.design.kind, &ed.design).unwrap();
        let b = shelf.keep(&parts[..1], ed.design.kind, &ed.design).unwrap();
        assert_ne!(a, b);
        let again = Pieces::read(dir.clone());
        assert_eq!(again.all.len(), 2);
        assert_eq!(again.get(&a).unwrap().design.parts, parts);
        assert!(shelf.forget(&a).is_some());
        assert_eq!(Pieces::read(dir.clone()).all.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
