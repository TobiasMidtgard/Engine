//! Four-legged animals from 3D generators (Tripo, Hunyuan3D) on the engine's animal rigs.
//!
//! An [`AnimalModel`] dresses a wild animal (a `BodyRequest` of a wild kind with a model path
//! gets one) in a model file: the animal's own rig, gait, actions and springs keep running,
//! on a skeleton fitted to the model ([`crate::autorig::quadruped`]) with the model's mesh
//! bound to it. Rigged or not, the file's own bones are not used: generators don't say what
//! their animal bones are, and the engine's animals need theirs (shoulder blades, cannons,
//! four tail bones). The file loads on a background thread, once per path, kind and size;
//! until then (or if it can't be loaded) the animal keeps its generated body.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use engine_assets::{Assets, Handle};
use engine_core::prelude::*;
use engine_render::{Image, StandardMaterial};
use serde::{Deserialize, Serialize};

use crate::animator::{AnimationLibrary, AnimatorSettings};
use crate::autorig::{self, quadruped};
use crate::build::wild::{self, Wild};
use crate::clip::AnimationClip;
use crate::import::{ImportOptions, ImportedMaterial, ImportedModel, import_gltf};
use crate::muscle::{MorphWeights, MuscleRig};
use crate::skeleton::Skeleton;
use crate::skin::{SkinMaterial, SkinnedMesh, SkinnedMeshRenderer};

/// Gives a wild animal (see [`crate::body`]) a model file's body.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimalModel {
    /// File path of the model.
    pub path: String,
    /// The animal kind whose rig drives it (`deer`, `wolf`, `fox`...; see
    /// [`Wild::of_kind`]).
    pub kind: String,
    /// The rig's size ([`wild::scale_of`]): the model is sized to its withers.
    pub scale: f32,
}

impl AnimalModel {
    fn key(&self) -> String {
        format!("{}|{}|{:.3}", self.path, self.kind, self.scale)
    }
}

/// A model rigged as an animal, ready to register.
#[derive(Debug, Clone)]
pub struct AnimalCharacter {
    /// The animal's skeleton fitted to the model.
    pub skeleton: Skeleton,
    /// The animal's actions on that skeleton.
    pub clips: Vec<AnimationClip>,
    pub mesh: SkinnedMesh,
    pub materials: Vec<ImportedMaterial>,
    pub images: Vec<Image>,
    /// Where the model's landmarks were found.
    pub landmarks: quadruped::Landmarks,
}

/// Load a model file as `kind` at `scale` (blocking): turned to face −Z, sized to the rig's
/// withers, rigged with the kind's skeleton.
pub fn load_animal(path: &str, kind: Wild, scale: f32) -> Result<AnimalCharacter, String> {
    // The template: the kind's own body at this size.
    let template = wild::skeleton(kind, scale);
    let look = wild::Look::of(kind, kind.name(), scale, 0);
    let body = wild::mesh(kind, scale, look);
    let body_at: Vec<Vec3> = body.vertices.iter().map(|v| v.position).collect();
    let (model, landmarks) = fit_model(
        path,
        &template,
        (&body_at, &body.indices),
        &wild::skeleton_name(kind, scale),
    )?;
    let clips = wild::action_clips(kind, &model.skeleton, scale);
    Ok(AnimalCharacter {
        skeleton: model.skeleton,
        clips,
        mesh: model.mesh,
        materials: model.materials,
        images: model.images,
        landmarks,
    })
}

/// A four-legged model file on the rig `template`, whose own body is `body` (positions and
/// triangles): turned to face −Z, as tall at the withers as that body, standing on the
/// ground, and rigged ([`quadruped::rig`]) with a skeleton named `{prefix}.{file stem}`.
/// Returns the rigged model and where its landmarks were found.
pub fn fit_model(
    path: &str,
    template: &Skeleton,
    body: (&[Vec3], &[u32]),
    prefix: &str,
) -> Result<(ImportedModel, quadruped::Landmarks), String> {
    let file = Path::new(path);
    let bytes = std::fs::read(file).map_err(|e| format!("{path}: {e}"))?;
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("animal")
        .replace(['@', '|', ' '], "_");
    let import = |yaw_deg: f32, height: Option<f32>| {
        import_gltf(
            bytes.as_slice(),
            file.parent(),
            &ImportOptions {
                name: stem.clone(),
                yaw_deg,
                height,
                ..Default::default()
            },
        )
        .map_err(|e| format!("{path}: {e}"))
    };
    let glb_yaw = ImportOptions::default().yaw_deg;
    let model = import(glb_yaw, None)?;
    let positions =
        |m: &ImportedModel| -> Vec<Vec3> { m.mesh.vertices.iter().map(|v| v.position).collect() };
    let turn = quadruped::facing(&positions(&model));
    let t = quadruped::landmarks(body.0, body.1)?;
    // As tall at the withers as the template.
    let mut model = import(glb_yaw + turn, None)?;
    autorig::stand_on_ground(&mut model);
    let p = positions(&model);
    let m = quadruped::landmarks(&p, &model.mesh.indices).map_err(|e| format!("{path}: {e}"))?;
    let tall = p.iter().map(|v| v.y).fold(f32::MIN, f32::max);
    let k = (t.withers.y - t.ground) / (m.withers.y - m.ground).max(1e-4);
    if (k - 1.0).abs() > 0.005 {
        model = import(glb_yaw + turn, Some(tall * k))?;
        autorig::stand_on_ground(&mut model);
    }
    turn_normals_out(&mut model.mesh);
    let name = format!("{prefix}.{stem}");
    let landmarks =
        quadruped::rig(&mut model, template, body, &name).map_err(|e| format!("{path}: {e}"))?;
    Ok((model, landmarks))
}

/// Vertex normals that point into the body (against their triangles' winding, as some
/// remeshing tools write them) turned out: they light the model from inside and let hair
/// laid on the skin sink into it.
pub(crate) fn turn_normals_out(mesh: &mut SkinnedMesh) {
    let mut faces = vec![Vec3::ZERO; mesh.vertices.len()];
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
        let (pa, pb, pc) = (
            mesh.vertices[a].position,
            mesh.vertices[b].position,
            mesh.vertices[c].position,
        );
        let n = (pb - pa).cross(pc - pa);
        for k in [a, b, c] {
            faces[k] += n;
        }
    }
    for (v, f) in mesh.vertices.iter_mut().zip(faces) {
        if v.normal.dot(f) < 0.0 {
            v.normal = -v.normal;
        }
    }
}

/// A loaded animal model, shared by every animal wearing it.
#[derive(Debug, Clone)]
pub struct LoadedAnimal {
    /// Name of its fitted skeleton in the `AnimationLibrary`.
    pub skeleton: String,
    pub mesh: Handle<SkinnedMesh>,
    pub surfaces: Vec<StandardMaterial>,
}

enum Load {
    Pending(Mutex<Receiver<Result<AnimalCharacter, String>>>),
    Ready(Arc<LoadedAnimal>),
    Failed(String),
}

/// Every [`AnimalModel`] requested so far.
#[derive(Resource, Default)]
pub struct AnimalModels {
    loads: HashMap<String, Load>,
}

impl AnimalModels {
    /// A loaded model, once it is ready.
    pub fn loaded(&self, model: &AnimalModel) -> Option<Arc<LoadedAnimal>> {
        match self.loads.get(&model.key()) {
            Some(Load::Ready(l)) => Some(l.clone()),
            _ => None,
        }
    }

    /// Why a model couldn't be loaded.
    pub fn error(&self, model: &AnimalModel) -> Option<&str> {
        match self.loads.get(&model.key()) {
            Some(Load::Failed(e)) => Some(e),
            _ => None,
        }
    }
}

/// Which [`AnimalModel`] an entity's current body came from.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct AppliedAnimalModel(pub String);

fn register(world: &mut World, c: AnimalCharacter) -> LoadedAnimal {
    let handles: Vec<Handle<Image>> = {
        let mut images = world.get_resource_or_init::<Assets<Image>>();
        c.images.into_iter().map(|i| images.add(i)).collect()
    };
    let surfaces = c
        .materials
        .iter()
        .map(|m| m.to_standard(&handles))
        .collect();
    let mesh = world
        .get_resource_or_init::<Assets<SkinnedMesh>>()
        .add(c.mesh);
    let mut lib = world.get_resource_or_init::<AnimationLibrary>();
    let skeleton = lib.add_skeleton(c.skeleton);
    for clip in c.clips {
        lib.add_clip(clip);
    }
    LoadedAnimal {
        skeleton: skeleton.name.clone(),
        mesh,
        surfaces,
    }
}

fn wear(world: &mut World, entity: Entity, key: String, loaded: &LoadedAnimal) {
    let Ok(mut e) = world.get_entity_mut(entity) else {
        return;
    };
    if let Some(mut s) = e.get_mut::<AnimatorSettings>() {
        s.skeleton = loaded.skeleton.clone();
    }
    let renderer = e.get::<SkinnedMeshRenderer>().cloned().unwrap_or_default();
    // A fresh muscle rig: the new mesh has no muscle morphs to find.
    let muscles = e
        .get::<MuscleRig>()
        .map(|m| m.muscles.clone())
        .unwrap_or_default();
    e.insert((
        MuscleRig::new(muscles),
        SkinnedMeshRenderer {
            mesh: Some(loaded.mesh),
            // The model's own textures; no generated fur.
            material: SkinMaterial::default(),
            surfaces: loaded.surfaces.clone(),
            ..renderer
        },
        MorphWeights::new(Vec::new().into()),
        AppliedAnimalModel(key),
    ));
}

fn update_models(world: &mut World, block: bool) {
    let mut wanted: Vec<(Entity, AnimalModel)> = Vec::new();
    let mut q = world.query::<(Entity, &AnimalModel, Option<&AppliedAnimalModel>)>();
    for (e, model, applied) in q.iter(world) {
        if !model.path.is_empty() && applied.is_none_or(|a| a.0 != model.key()) {
            wanted.push((e, model.clone()));
        }
    }
    if wanted.is_empty() {
        return;
    }
    let mut finished: Vec<(String, Result<AnimalCharacter, String>)> = Vec::new();
    {
        let mut models = world.get_resource_or_init::<AnimalModels>();
        for (_, m) in &wanted {
            models.loads.entry(m.key()).or_insert_with(|| {
                let Some(kind) = Wild::of_kind(&m.kind) else {
                    return Load::Failed(format!("{} is not an animal kind", m.kind));
                };
                let (tx, rx) = channel();
                let (path, scale) = (m.path.clone(), m.scale);
                let spawned = std::thread::Builder::new()
                    .name("animal model".into())
                    .spawn(move || {
                        let _ = tx.send(load_animal(&path, kind, scale));
                    });
                match spawned {
                    Ok(_) => Load::Pending(Mutex::new(rx)),
                    Err(e) => Load::Failed(format!("could not start loading: {e}")),
                }
            });
        }
        for (key, load) in models.loads.iter_mut() {
            if let Load::Pending(rx) = load {
                let Ok(rx) = rx.get_mut() else {
                    *load = Load::Failed("loader poisoned".into());
                    continue;
                };
                let result = if block {
                    rx.recv().map_err(|e| e.to_string())
                } else {
                    match rx.try_recv() {
                        Ok(r) => Ok(r),
                        Err(TryRecvError::Empty) => continue,
                        Err(e) => Err(e.to_string()),
                    }
                };
                match result {
                    Ok(r) => finished.push((key.clone(), r)),
                    Err(e) => *load = Load::Failed(format!("loader stopped: {e}")),
                }
            }
        }
    }
    for (key, result) in finished {
        let load = match result {
            Ok(c) => {
                tracing::info!("animal model {key} loaded");
                Load::Ready(Arc::new(register(world, c)))
            }
            Err(e) => {
                tracing::warn!("animal model {key}: {e}");
                Load::Failed(e)
            }
        };
        world.resource_mut::<AnimalModels>().loads.insert(key, load);
    }
    for (entity, model) in wanted {
        let loaded = world.resource::<AnimalModels>().loaded(&model);
        if let Some(loaded) = loaded {
            wear(world, entity, model.key(), &loaded);
        }
    }
}

pub(crate) fn load_animal_models(
    mut commands: Commands,
    q: Query<(&AnimalModel, Option<&AppliedAnimalModel>)>,
) {
    if q.iter()
        .any(|(m, applied)| !m.path.is_empty() && applied.is_none_or(|a| a.0 != m.key()))
    {
        commands.queue(|world: &mut World| update_models(world, false));
    }
}

/// Wait until every requested [`AnimalModel`] is loaded and worn (tests, offline renders).
pub fn finish_loading(world: &mut World) {
    update_models(world, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::SkinVertex;

    #[test]
    fn normals_pointing_into_the_body_are_turned_out() {
        let at = |p: Vec3, n: Vec3| SkinVertex {
            position: p,
            normal: n,
            ..Default::default()
        };
        // One counter-clockwise triangle facing +Z: one normal points in, one out.
        let mut mesh = SkinnedMesh {
            vertices: vec![
                at(Vec3::ZERO, -Vec3::Z),
                at(Vec3::X, Vec3::Z),
                at(Vec3::Y, -Vec3::Z),
            ],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        turn_normals_out(&mut mesh);
        assert!(mesh.vertices.iter().all(|v| v.normal == Vec3::Z));
    }
}
