//! What the parts of a house look like: a **look** is one model file with every part of one
//! kind of town in it (`oak.glb`: `wall_a`, `wall_b`, `window_a`, ... `chimney_a`), all in one
//! picture, so that a house made of a hundred of them is one mesh with one material.
//!
//! A look's file has the parts as nodes named after [`super::PARTS`] with a letter for the
//! variant, each at the size given there, and two materials: the first as things are by day,
//! its panes dark, the second with the light on behind them. A look whose file is not there
//! (the models are not in the repository) is stood in for by the kit's own pieces.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use engine_assets::{AssetServer, Assets, Handle};
use engine_render::{GltfScene, Mesh, StandardMaterial};

use super::plan;
use crate::KitPiece;

/// Where the files of parts are, under the asset root: one `<look>.glb` a town.
pub const FOLDER: &str = "fetched/city/house";

/// Which part serves where a look lacks one.
pub const STAND_IN: [(&str, &str); 7] = [
    ("window_low", "window"),
    ("window_attic", "window"),
    ("window", "window_low"),
    ("shop", "window_low"),
    ("boards", "wall"),
    ("foot", "band"),
    ("ridge", "band"),
];

/// The parts with a piece of wall in them: the letter of their variant is the kind of wall
/// it is (`window_b` is a window in the wall that `wall_b` is), a number after it another
/// one of that kind.
const WALLS: [&str; 6] = [
    "wall",
    "window",
    "window_low",
    "window_attic",
    "door",
    "shop",
];

/// What a house's colours are multiplied by, one of these to a house: as its parts were made,
/// tarred, bleached by the sun, and damp. The same house twice in a street is two houses.
pub const TONES: [[f32; 3]; 4] = [
    [1.0, 1.0, 1.0],
    [0.74, 0.71, 0.7],
    [1.16, 1.06, 0.92],
    [0.84, 0.92, 0.94],
];

/// The key of the material `key` in the tone `k`.
pub fn toned(key: &str, k: usize) -> String {
    if k == 0 {
        key.to_string()
    } else {
        format!("{key}@tone{k}")
    }
}

/// A look that is there: its parts, by name, and its two materials.
#[derive(Debug, Default)]
pub struct Look {
    /// Every part's variants, with the kind of wall each is a piece of.
    pub parts: HashMap<String, Vec<(u32, Arc<Mesh>)>>,
    /// The materials' asset keys: by day, and with the lights on.
    pub day: String,
    pub lit: String,
}

impl Look {
    /// The part `name`, then those that serve for it. One that is narrower than it serves only
    /// where the look has no `name` at all: a shop's front in another kind of wall beats a
    /// window that leaves half the front open.
    fn names<'a>(&self, name: &'a str) -> impl Iterator<Item = &'a str> + Clone + use<'a> {
        let has = self.parts.contains_key(name);
        let fits = move |b: &&str| !has || width(b) == width(name);
        let others = STAND_IN.iter().filter(move |(a, _)| *a == name);
        std::iter::once(name).chain(others.map(|(_, b)| *b).filter(fits))
    }

    /// How much wider than it was made whatever serves as `name` has to be, to fill its place.
    pub fn stretch(&self, name: &str) -> f32 {
        let serves = self.names(name).find(|n| self.parts.contains_key(*n));
        serves.map_or(1.0, |n| width(name) / width(n))
    }

    /// The mesh of a part, one of its variants; `None` if the look has nothing like it. Where
    /// it has a wall in it, that is of the kind `skin` if there is any such.
    pub fn part(&self, name: &str, skin: u32, variant: u32) -> Option<&Arc<Mesh>> {
        let mut names = self.names(name);
        if WALLS.contains(&name) {
            let kinds = self.parts.get("wall").and_then(|w| w.last());
            let skin = skin % kinds.map_or(1, |(last, _)| last + 1);
            let alike = names.clone().find_map(|n| {
                let mut of = self.parts.get(n)?.iter().filter(|(s, _)| *s == skin);
                let n = of.clone().count().max(1);
                of.nth(variant as usize % n)
            });
            if let Some((_, mesh)) = alike {
                return Some(mesh);
            }
        }
        let all = names.find_map(|n| self.parts.get(n))?;
        Some(&all.get(variant as usize % all.len().max(1))?.1)
    }

    /// Every part that can stand where `name` does, as the kind of wall it is a piece of and
    /// the number it has among those: what to ask [`Self::part`] for.
    pub fn choices(&self, name: &str) -> Vec<(u32, u32)> {
        let names: Vec<&str> = self.names(name).collect();
        let kinds = self.parts.get("wall").and_then(|w| w.last());
        let kinds = kinds.map_or(1, |(last, _)| last + 1);
        let of = |kind: u32| {
            let count = |n: &&str| {
                let all = self.parts.get(*n).into_iter().flatten();
                all.filter(|(k, _)| *k == kind).count() as u32
            };
            names.iter().map(count).find(|n| *n > 0).unwrap_or(0)
        };
        (0..kinds)
            .flat_map(|kind| (0..of(kind)).map(move |v| (kind, v)))
            .collect()
    }
}

fn width(part: &str) -> f32 {
    plan::find(part).map_or(1.0, |p| p.size[0])
}

enum State {
    /// No such file here.
    Missing,
    Loading(Handle<GltfScene>),
    Ready(Arc<Look>),
}

/// The looks houses have asked for.
#[derive(Resource)]
pub struct Looks {
    /// The folder of their files under the asset root.
    pub folder: String,
    all: HashMap<String, State>,
}

impl Default for Looks {
    fn default() -> Self {
        Looks {
            folder: FOLDER.into(),
            all: HashMap::new(),
        }
    }
}

/// Whether a house can be built yet, and out of what.
pub enum Ready<'a> {
    /// Its look is on its way.
    Wait,
    Look(&'a Arc<Look>),
    /// Of the kit's own pieces.
    Kit,
}

impl Looks {
    /// A look put together by whoever has it.
    pub fn insert(&mut self, name: &str, look: Look) {
        self.all.insert(name.into(), State::Ready(Arc::new(look)));
    }

    pub fn of(&self, piece: &KitPiece) -> Ready<'_> {
        if piece.piece != "house" || piece.look.is_empty() {
            return Ready::Kit;
        }
        match self.all.get(&piece.look) {
            None | Some(State::Loading(_)) => Ready::Wait,
            Some(State::Ready(l)) => Ready::Look(l),
            Some(State::Missing) => Ready::Kit,
        }
    }
}

/// Fetches the looks houses ask for, once each.
pub fn fetch(
    mut looks: ResMut<Looks>,
    asking: Query<&KitPiece, Changed<KitPiece>>,
    server: Option<Res<AssetServer>>,
    scenes: Option<ResMut<Assets<GltfScene>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let looks = &mut *looks;
    let (Some(server), Some(mut scenes), Some(meshes)) = (server, scenes, meshes) else {
        for piece in asking.iter().filter(|p| p.piece == "house") {
            looks
                .all
                .entry(piece.look.clone())
                .or_insert(State::Missing);
        }
        return;
    };
    let path = |look: &str| format!("{}/{look}.glb", looks.folder);
    for piece in asking.iter().filter(|p| p.piece == "house") {
        if piece.look.is_empty() || looks.all.contains_key(&piece.look) {
            continue;
        }
        let file = path(&piece.look);
        let state = if server.root().join(&file).is_file() {
            State::Loading(server.load(&mut scenes, &file))
        } else {
            tracing::info!("kit: no {file} here, houses of that look are built of kit pieces");
            State::Missing
        };
        looks.all.insert(piece.look.clone(), state);
    }
    for (name, state) in &mut looks.all {
        let State::Loading(handle) = state else {
            continue;
        };
        let file = format!("{}/{name}.glb", looks.folder);
        if let Some(e) = server.status(&file).error() {
            tracing::warn!("kit: {file}: {e}");
            *state = State::Missing;
        } else if let Some(scene) = scenes.get(*handle) {
            let look = read(scene, &file, &meshes);
            tracing::info!("kit: look {name} has {} kinds of parts", look.parts.len());
            if let Some(materials) = &mut materials {
                tone(&look, materials);
            }
            *state = State::Ready(Arc::new(look));
        }
    }
}

/// The look's materials in every tone.
fn tone(look: &Look, materials: &mut Assets<StandardMaterial>) {
    for key in [&look.day, &look.lit] {
        let Some(made) = materials
            .by_key(key)
            .and_then(|h| materials.get(h))
            .cloned()
        else {
            tracing::warn!("kit: no material {key}");
            continue;
        };
        for (k, by) in TONES.iter().enumerate().skip(1) {
            let mut made = made;
            for (c, by) in made.base_color.iter_mut().zip(by) {
                *c *= by;
            }
            materials.get_or_insert_keyed(&toned(key, k), || made);
        }
    }
}

/// The parts of a look's file.
pub(super) fn read(scene: &GltfScene, file: &str, meshes: &Assets<Mesh>) -> Look {
    let mut named: Vec<(&str, Arc<Mesh>)> = Vec::new();
    for node in &scene.nodes {
        // (`lit` only carries the second material.)
        let (Some(name), Some(prim)) = (node.name.as_deref(), node.primitives.first()) else {
            continue;
        };
        if name == "lit" {
            continue;
        }
        match meshes.loaded_by_key(&prim.mesh).and_then(|h| meshes.get(h)) {
            Some(mesh) => named.push((name, Arc::new(mesh.clone()))),
            None => tracing::warn!("kit: {file} has no mesh for {name}"),
        }
    }
    named.sort_by_key(|(name, _)| *name);
    let mut look = Look {
        day: format!("{file}#Material0"),
        lit: format!("{file}#Material1"),
        ..Look::default()
    };
    for (name, mesh) in named {
        let (part, letter) = name.rsplit_once('_').unwrap_or((name, "a"));
        let kind = letter.bytes().next().map_or(0, |b| b.saturating_sub(b'a'));
        if plan::find(part).is_some() {
            let all = look.parts.entry(part.into()).or_default();
            all.push((u32::from(kind), mesh));
        } else {
            tracing::warn!("kit: {file} has a part {name} that no house uses");
        }
    }
    look
}
