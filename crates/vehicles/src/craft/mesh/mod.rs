//! Drawn parts: every placed part's procedural mesh in shared, physically sized materials,
//! spawned as children of the craft's body. Control surfaces deflect, propellers and ship
//! screws spin and wheels ride their suspension through the vehicle module's visual
//! components ([`SurfaceVisual`], [`PropellerVisual`], [`WheelVisual`]).
//!
//! Meshes are cached in the world's mesh store by part kind, parameters and mirroring (and
//! a hull's waterline); colours live in the materials, so repainting a livery reuses every
//! mesh.

pub mod car_body;
pub mod car_buggy;
pub mod car_sculpt;
pub mod decal;
pub mod engines;
pub mod fuselage;
pub mod interior;
pub mod launcher;
pub mod links;
pub mod materials;
pub mod parts;
pub mod shapes;
pub mod station;

use std::collections::HashMap;

use engine_assets::Assets;
use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;
use engine_render::{Image, MaterialRef, Mesh, MeshRef, MeshRenderer, StandardMaterial};

use super::catalog::PartKind;
use super::resolve::Placed;
use super::{CraftDesign, CraftKind};
use crate::models::aircraft::toolkit;
use crate::rocket::deploy::{DeployStrut, DeploySwing, Deployable};
use crate::visuals::{PropellerPart, PropellerVisual, SurfaceVisual, WheelVisual};
use materials::Mat;
use parts::{Context, Drawn, Mover, Paint, Piece};

/// A drawn piece of a craft: which placed part (index into the resolved list) and design
/// part it shows. Pickers and highlights in the creator go through it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CraftVisual {
    pub placed: usize,
    pub source: u32,
}

/// Stand-in colours a part is drawn with; swapped for the livery's when spawned, so meshes
/// don't depend on paint.
const CANON: Paint = Paint {
    own: 0x000001,
    primary: 0x000002,
    secondary: 0x000003,
    accent: 0x000004,
    trim: 0x000005,
};

fn repaint(m: Mat, paint: &Paint) -> Mat {
    let swap = |c: u32| match c {
        0x000001 => paint.own,
        0x000002 => paint.primary,
        0x000003 => paint.secondary,
        0x000004 => paint.accent,
        0x000005 => paint.trim,
        other => other,
    };
    match m {
        Mat::Panels(c) => Mat::Panels(swap(c)),
        Mat::Gloss(c) => Mat::Gloss(swap(c)),
        Mat::Satin(c) => Mat::Satin(swap(c)),
        Mat::Fabric(c) => Mat::Fabric(swap(c)),
        other => other,
    }
}

/// One cached piece: its material (canonical colours) and mesh key.
#[derive(Clone)]
struct Cached {
    mat: Mat,
    mesh: String,
}

#[derive(Clone)]
enum CachedMover {
    Surface {
        pivot: Vec3,
        axis: Vec3,
        te: Vec3,
        pieces: Vec<Cached>,
    },
    Prop {
        hub: Vec3,
        axis: Vec3,
        pieces: Vec<Cached>,
        blur: Option<Cached>,
    },
    Wheel {
        center: Vec3,
        pieces: Vec<Cached>,
        /// The same wheel mirrored (left side).
        mirrored: Vec<Cached>,
        max_travel: f32,
    },
    Swing {
        what: Deployable,
        pivot: Vec3,
        axis: Vec3,
        angle: f32,
        pieces: Vec<Cached>,
    },
    Strut {
        what: Deployable,
        anchor: Vec3,
        pivot: Vec3,
        axis: Vec3,
        angle: f32,
        tip: Vec3,
        pieces: Vec<Cached>,
    },
    Link {
        a: Vec3,
        b: Vec3,
        ride: [f32; 2],
        stretch: bool,
        hub_y: f32,
        pieces: Vec<Cached>,
    },
}

#[derive(Clone, Default)]
struct CachedDrawn {
    fixed: Vec<Cached>,
    movers: Vec<CachedMover>,
}

/// Part drawings already meshed, by key, oldest use first in `order`. Every slider step
/// and every handle drag in the creator draws a new shape, so the cache keeps only the
/// [`CACHE_KEEP`] most recently used drawings and frees the meshes of the rest.
#[derive(Resource, Default)]
struct DrawCache(
    HashMap<String, CachedDrawn>,
    std::collections::VecDeque<String>,
);

/// Drawings kept (several crafts' worth of distinct parts).
const CACHE_KEEP: usize = 320;

impl CachedDrawn {
    /// Every mesh key the drawing uses.
    fn mesh_keys(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.fixed.iter().map(|c| c.mesh.as_str()).collect();
        for m in &self.movers {
            let (a, b): (&[Cached], Option<&Cached>) = match m {
                CachedMover::Surface { pieces, .. }
                | CachedMover::Swing { pieces, .. }
                | CachedMover::Strut { pieces, .. }
                | CachedMover::Link { pieces, .. } => (pieces, None),
                CachedMover::Prop { pieces, blur, .. } => (pieces, blur.as_ref()),
                CachedMover::Wheel {
                    pieces, mirrored, ..
                } => {
                    out.extend(mirrored.iter().map(|c| c.mesh.as_str()));
                    (pieces, None)
                }
            };
            out.extend(a.iter().map(|c| c.mesh.as_str()));
            out.extend(b.map(|c| c.mesh.as_str()));
        }
        out
    }
}

/// Note a use of `key`; once over [`CACHE_KEEP`], forget the least recently used drawings
/// and free their meshes.
fn touch_cache(world: &mut World, key: &str, fresh: Option<CachedDrawn>) {
    let mut gone = Vec::new();
    {
        let mut cache = world.get_resource_or_insert_with(DrawCache::default);
        let c = &mut *cache;
        if let Some(i) = c.1.iter().position(|k| k == key) {
            c.1.remove(i);
        }
        c.1.push_back(key.to_string());
        if let Some(d) = fresh {
            c.0.insert(key.to_string(), d);
        }
        while c.0.len() > CACHE_KEEP {
            let Some(old) = c.1.pop_front() else {
                break;
            };
            if let Some(d) = c.0.remove(&old) {
                gone.extend(d.mesh_keys().into_iter().map(String::from));
            }
        }
    }
    if !gone.is_empty()
        && let Some(mut store) = world.get_resource_mut::<Assets<Mesh>>()
    {
        let handles: Vec<_> = gone.iter().filter_map(|k| store.by_key(k)).collect();
        store.remove_many(handles);
    }
}

/// Merge pieces that share a material.
fn merge_by_mat(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        if let Some(o) = out.iter_mut().find(|o| o.mat == p.mat) {
            o.mesh.merge(&p.mesh);
        } else {
            out.push(p);
        }
    }
    out
}

fn mirror_v(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

fn mirror_mesh(m: &Mesh) -> Mesh {
    toolkit::mirrored_x(m)
}

/// Draw (or fetch) a part's pieces, registering their meshes.
fn cached(world: &mut World, p: &Placed, ctx: Context) -> CachedDrawn {
    let wl = ctx.waterline.map_or(-1, |w| (w * 100.0).round() as i32);
    let marks = p.params.decals.as_ref().map_or(0, |ds| {
        ds.iter()
            .fold(0x9e37_79b9_u64, |h, d| h.rotate_left(13) ^ d.hash())
    });
    let key = format!(
        "{}/{}/{:016x}/{}/{}{}/{}-{}/{marks:x}",
        materials::PREFIX,
        p.kind.id(),
        p.params.hash(),
        if p.mirrored { "m" } else { "r" },
        wl,
        if ctx.bench { "/bench" } else { "" },
        ctx.decals.0,
        ctx.decals.1
    );
    if let Some(c) = world
        .get_resource::<DrawCache>()
        .and_then(|c| c.0.get(&key))
        .cloned()
    {
        touch_cache(world, &key, None);
        return c;
    }
    let drawn: Drawn = parts::draw(p.kind, &p.params, CANON, ctx);
    let mut meshes: Vec<(String, Mesh)> = Vec::new();
    let mut store = |name: String, mesh: Mesh| -> String {
        meshes.push((name.clone(), mesh));
        name
    };
    let flip = |m: Mesh| if p.mirrored { mirror_mesh(&m) } else { m };
    let mut out = CachedDrawn::default();
    let mut fixed = drawn.fixed;
    // Markings, stuck on the drawn (and mirrored) surface so lettering reads on both sides.
    if let Some(ds) = &p.params.decals {
        let target = flip(decal::paint_target(&fixed));
        let mut marks = Vec::new();
        for d in ds.iter() {
            for (c, m) in decal::stick(&target, d, p.mirrored) {
                marks.push(Piece {
                    mat: Mat::Gloss(c),
                    mesh: if p.mirrored { mirror_mesh(&m) } else { m },
                });
            }
        }
        fixed.extend(marks);
    }
    for (k, pc) in merge_by_mat(fixed).into_iter().enumerate() {
        out.fixed.push(Cached {
            mat: pc.mat,
            mesh: store(format!("{key}/f{k}"), flip(pc.mesh)),
        });
    }
    for (mi, m) in drawn.movers.into_iter().enumerate() {
        match m {
            Mover::Surface {
                pivot,
                axis,
                te,
                pieces,
            } => {
                let (pv, ax, te) = if p.mirrored {
                    (mirror_v(pivot), mirror_v(axis), mirror_v(te))
                } else {
                    (pivot, axis, te)
                };
                let pieces = merge_by_mat(pieces)
                    .into_iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(
                            format!("{key}/s{mi}/{k}"),
                            shapes::moved(flip(pc.mesh), -pv),
                        ),
                    })
                    .collect();
                out.movers.push(CachedMover::Surface {
                    pivot: pv,
                    axis: ax,
                    te,
                    pieces,
                });
            }
            Mover::Prop {
                hub,
                axis,
                pieces,
                blur,
            } => {
                let pieces = merge_by_mat(pieces)
                    .into_iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(format!("{key}/p{mi}/{k}"), pc.mesh),
                    })
                    .collect();
                let blur = blur.map(|b| Cached {
                    mat: b.mat,
                    mesh: store(format!("{key}/p{mi}/blur"), b.mesh),
                });
                let (hub, axis) = if p.mirrored {
                    (mirror_v(hub), mirror_v(axis))
                } else {
                    (hub, axis)
                };
                out.movers.push(CachedMover::Prop {
                    hub,
                    axis,
                    pieces,
                    blur,
                });
            }
            Mover::Wheel {
                center,
                pieces,
                max_travel,
            } => {
                let pieces = merge_by_mat(pieces);
                let right: Vec<Cached> = pieces
                    .iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(format!("{key}/w{mi}/r{k}"), pc.mesh.clone()),
                    })
                    .collect();
                let left: Vec<Cached> = pieces
                    .iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(format!("{key}/w{mi}/l{k}"), mirror_mesh(&pc.mesh)),
                    })
                    .collect();
                out.movers.push(CachedMover::Wheel {
                    center: if p.mirrored { mirror_v(center) } else { center },
                    pieces: right,
                    mirrored: left,
                    max_travel,
                });
            }
            Mover::Swing {
                what,
                pivot,
                axis,
                angle,
                pieces,
            } => {
                // Mirrored, a turn about the mirrored axis runs the other way.
                let (pv, ax, angle) = if p.mirrored {
                    (mirror_v(pivot), mirror_v(axis), -angle)
                } else {
                    (pivot, axis, angle)
                };
                let pieces = merge_by_mat(pieces)
                    .into_iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(
                            format!("{key}/d{mi}/{k}"),
                            shapes::moved(flip(pc.mesh), -pv),
                        ),
                    })
                    .collect();
                out.movers.push(CachedMover::Swing {
                    what,
                    pivot: pv,
                    axis: ax,
                    angle,
                    pieces,
                });
            }
            Mover::Strut {
                what,
                anchor,
                pivot,
                axis,
                angle,
                tip,
                pieces,
            } => {
                let pieces = merge_by_mat(pieces)
                    .into_iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(format!("{key}/t{mi}/{k}"), pc.mesh),
                    })
                    .collect();
                let m = |v: Vec3| if p.mirrored { mirror_v(v) } else { v };
                out.movers.push(CachedMover::Strut {
                    what,
                    anchor: m(anchor),
                    pivot: m(pivot),
                    axis: m(axis),
                    angle: if p.mirrored { -angle } else { angle },
                    tip: m(tip),
                    pieces,
                });
            }
            Mover::Link {
                a,
                b,
                ride,
                stretch,
                hub_y,
                pieces,
            } => {
                let pieces = merge_by_mat(pieces)
                    .into_iter()
                    .enumerate()
                    .map(|(k, pc)| Cached {
                        mat: pc.mat,
                        mesh: store(format!("{key}/k{mi}/{k}"), pc.mesh),
                    })
                    .collect();
                let m = |v: Vec3| if p.mirrored { mirror_v(v) } else { v };
                out.movers.push(CachedMover::Link {
                    a: m(a),
                    b: m(b),
                    ride,
                    stretch,
                    hub_y,
                    pieces,
                });
            }
        }
    }
    if let Some(mut store) = world.get_resource_mut::<Assets<Mesh>>() {
        for (k, m) in meshes {
            store.insert_keyed(&k, m);
        }
    }
    touch_cache(world, &key, Some(out.clone()));
    out
}

fn renderer(world: &mut World, c: &Cached, paint: &Paint) -> MeshRenderer {
    let mat = materials::ensure(world, repaint(c.mat, paint));
    let mut r = MeshRenderer::new(MeshRef::Asset(c.mesh.clone()), MaterialRef::Asset(mat));
    r.cast_shadows = c.mat != Mat::Blur;
    r
}

/// Where each wheel and gear part sits in the [`crate::wheels::Wheels`] list that
/// `compile::wheels` builds (placed indices in that order).
pub fn wheel_order(placed: &[Placed]) -> Vec<usize> {
    super::compile::wheel_sources(placed)
}

/// Spawn the drawn parts of a craft under `body`.
pub fn spawn_visuals(
    commands: &mut Commands,
    body: Entity,
    design: &CraftDesign,
    placed: &[Placed],
) {
    let (design, placed) = (design.clone(), placed.to_vec());
    commands.queue(move |world: &mut World| spawn_now(world, body, &design, &placed));
}

/// Spawn the drawn parts of a craft under `body` straight away (the creator rebuilds with
/// it after every edit).
pub fn spawn_now(world: &mut World, body: Entity, design: &CraftDesign, placed: &[Placed]) {
    spawn_anchored(world, body, design, placed, &[]);
}

/// Where a placed part's drawn pieces hang instead of on the body: an entity and its pose in
/// the craft frame (a rocket part's entity, so the pieces fall away with its stage).
pub type Anchor = Option<(Entity, Vec3, Quat)>;

/// [`spawn_now`], with part `i`'s pieces parented under `anchors[i]` where it is set.
pub fn spawn_anchored(
    world: &mut World,
    body: Entity,
    design: &CraftDesign,
    placed: &[Placed],
    anchors: &[Anchor],
) {
    spawn_filtered(world, body, design, placed, anchors, &[]);
}

/// Draw only the parts of a craft marked in `which` (an editor's moved or held parts).
pub fn spawn_some(
    world: &mut World,
    body: Entity,
    design: &CraftDesign,
    placed: &[Placed],
    which: &[bool],
) {
    if which.iter().any(|w| *w) {
        spawn_filtered(world, body, design, placed, &[], which);
    }
}

/// Spawn the marking `d` alone under `body`, on every one of `copies` (one part's), as it
/// will look once it is stuck on. `skin` is the part's own ([`decal::skin_of`]).
pub fn spawn_mark(
    world: &mut World,
    body: Entity,
    design: &CraftDesign,
    copies: &[&Placed],
    skin: &Mesh,
    d: &super::Decal,
) {
    if !world.contains_resource::<Assets<Mesh>>() || world.get_entity(body).is_err() {
        return;
    }
    let liv = &design.livery;
    for mirrored in [false, true] {
        let on: Vec<&&Placed> = copies.iter().filter(|p| p.mirrored == mirrored).collect();
        let Some(first) = on.first() else { continue };
        let paint = Paint {
            own: first.color.unwrap_or_else(|| liv.slot(first.paint)),
            primary: liv.primary,
            secondary: liv.secondary,
            accent: liv.accent,
            trim: liv.trim,
        };
        let layers = if mirrored {
            decal::stick(&mirror_mesh(skin), d, true)
        } else {
            decal::stick(skin, d, false)
        };
        for (k, (color, mesh)) in layers.into_iter().enumerate() {
            let key = format!("vc/mark/{mirrored}/{k}");
            let handle = world
                .resource_mut::<Assets<Mesh>>()
                .insert_keyed(&key, mesh);
            let mat = materials::ensure(world, repaint(Mat::Gloss(color), &paint));
            for p in &on {
                let r = MeshRenderer::new(MeshRef::Handle(handle), MaterialRef::Asset(mat.clone()));
                let tf = Transform {
                    translation: p.position.as_dvec3(),
                    rotation: p.rotation,
                    scale: Vec3::ONE,
                };
                world.spawn((tf, r, ChildOf(body)));
            }
        }
    }
}

/// Remove the drawn pieces of the parts marked in `which`.
pub fn despawn_some(world: &mut World, body: Entity, which: &[bool]) {
    let mut q = world.query::<(Entity, &CraftVisual, &ChildOf)>();
    let doomed: Vec<Entity> = q
        .iter(world)
        .filter(|(_, v, c)| c.parent() == body && which.get(v.placed).copied().unwrap_or(true))
        .map(|(e, _, _)| e)
        .collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
}

/// [`spawn_anchored`] for the parts marked in `which` (empty: all of them).
fn spawn_filtered(
    world: &mut World,
    body: Entity,
    design: &CraftDesign,
    placed: &[Placed],
    anchors: &[Anchor],
    which: &[bool],
) {
    // A craft-frame pose, made local to part i's anchor (or left on the body).
    let hang = |i: usize, tf: Transform| -> (Entity, Transform) {
        match anchors.get(i).copied().flatten() {
            Some((e, at, rot)) => {
                let inv = rot.inverse();
                (
                    e,
                    Transform {
                        translation: (inv * (tf.translation.as_vec3() - at)).as_dvec3(),
                        rotation: inv * tf.rotation,
                        scale: tf.scale,
                    },
                )
            }
            None => (body, tf),
        }
    };
    let draws = world.contains_resource::<Assets<Mesh>>()
        && world.contains_resource::<Assets<Image>>()
        && world.contains_resource::<Assets<StandardMaterial>>();
    if !draws || world.get_entity(body).is_err() {
        return;
    }
    let waterline = if placed.iter().any(|p| p.kind == PartKind::Hull) {
        super::stats::stats(design).number("draft")
    } else {
        None
    };
    // Which aero surface and engine each panel and propulsor is, in the order compile lists
    // them.
    let vertical = design.kind.vertical();
    let aircraft = if vertical {
        None
    } else {
        super::compile::aircraft(design.kind, placed)
    };
    let mut surface_of = vec![None; placed.len()];
    let mut engine_of = vec![None; placed.len()];
    let (mut si, mut ei) = (0usize, 0usize);
    for (i, p) in placed.iter().enumerate() {
        if matches!(p.kind, PartKind::Wing | PartKind::Fin | PartKind::Rudder)
            && super::stats::panel_aero(p).is_some()
        {
            surface_of[i] = Some(si);
            si += 1;
        }
        if !vertical
            && matches!(
                p.kind,
                PartKind::Jet | PartKind::Propeller | PartKind::Screw | PartKind::RocketEngine
            )
        {
            engine_of[i] = Some(ei);
            ei += 1;
        }
    }
    let mut wheel_of = vec![None; placed.len()];
    for (w, &i) in wheel_order(placed).iter().enumerate() {
        wheel_of[i] = Some(w);
    }
    let liv = design.livery;
    // An engine part by itself is shown on a stand, opened up.
    let bench = placed.len() == 1
        && matches!(
            placed[0].kind,
            PartKind::Motor | PartKind::Propeller | PartKind::Jet | PartKind::Screw
        );
    for (i, p) in placed.iter().enumerate() {
        if !which.is_empty() && !which.get(i).copied().unwrap_or(false) {
            continue;
        }
        let ctx = Context {
            waterline: if p.kind == PartKind::Hull {
                waterline
            } else {
                None
            },
            bench,
            decals: if p.kind == PartKind::CarBody {
                (liv.stripes, liv.number)
            } else {
                (0, 0)
            },
        };
        let drawn = cached(world, p, ctx);
        let paint = Paint {
            own: p.color.unwrap_or_else(|| liv.slot(p.paint)),
            primary: liv.primary,
            secondary: liv.secondary,
            accent: liv.accent,
            trim: liv.trim,
        };
        let tag = CraftVisual {
            placed: i,
            source: p.source,
        };
        let part_tf = Transform {
            translation: p.position.as_dvec3(),
            rotation: p.rotation,
            scale: Vec3::ONE,
        };
        for c in &drawn.fixed {
            let r = renderer(world, c, &paint);
            let (parent, tf) = hang(i, part_tf);
            world.spawn((tf, r, ChildOf(parent), tag));
        }
        for m in &drawn.movers {
            match m {
                CachedMover::Surface {
                    pivot,
                    axis,
                    te,
                    pieces,
                } => {
                    let at = p.position + p.rotation * *pivot;
                    // Hinge sign: + deflection moves the trailing edge toward the surface's
                    // −up (the aero surface's frame).
                    let te_craft = p.rotation * *te;
                    let up = surface_of[i]
                        .and_then(|s| aircraft.as_ref()?.surfaces.get(s))
                        .map(|s| s.rotation * Vec3::Y);
                    let mut ax = p.rotation * *axis;
                    if let Some(up) = up
                        && ax.dot(te_craft.cross(up)) < 0.0
                    {
                        ax = -ax;
                    }
                    let hinge = p.rotation.inverse() * ax;
                    let tf = Transform {
                        translation: at.as_dvec3(),
                        rotation: p.rotation,
                        scale: Vec3::ONE,
                    };
                    let (parent, tf) = hang(i, tf);
                    for c in pieces {
                        let r = renderer(world, c, &paint);
                        let mut e = world.spawn((tf, r, ChildOf(parent), tag));
                        if let Some(s) = surface_of[i] {
                            e.insert(SurfaceVisual {
                                index: s,
                                hinge,
                                base: tf.rotation,
                            });
                        }
                    }
                }
                CachedMover::Prop {
                    hub,
                    axis,
                    pieces,
                    blur,
                } => {
                    let at = p.position + p.rotation * *hub;
                    let dir = (p.rotation * *axis).normalize_or(Vec3::NEG_Z);
                    let base = Quat::from_rotation_arc(Vec3::Z, dir);
                    let tf = Transform {
                        translation: at.as_dvec3(),
                        rotation: base,
                        scale: Vec3::ONE,
                    };
                    let (parent, tf) = hang(i, tf);
                    let mut pivot = world.spawn((tf, ChildOf(parent), tag));
                    if let Some(e) = engine_of[i] {
                        pivot.insert(PropellerVisual {
                            index: e,
                            base: tf.rotation,
                        });
                    }
                    let pivot = pivot.id();
                    for c in pieces {
                        let r = renderer(world, c, &paint);
                        let mut e = world.spawn((Transform::default(), r, ChildOf(pivot), tag));
                        if let (Some(ix), true) = (engine_of[i], blur.is_some()) {
                            e.insert(PropellerPart {
                                index: ix,
                                blur: false,
                            });
                        }
                    }
                    if let Some(b) = blur {
                        let mut r = renderer(world, b, &paint);
                        // Hidden until the engine spins up (or always, without an engine).
                        let scale = if engine_of[i].is_some() {
                            Vec3::splat(1e-3)
                        } else {
                            r.visible = false;
                            Vec3::ONE
                        };
                        let mut e =
                            world.spawn((Transform::from_scale(scale), r, ChildOf(pivot), tag));
                        if let Some(ix) = engine_of[i] {
                            e.insert(PropellerPart {
                                index: ix,
                                blur: true,
                            });
                        }
                    }
                }
                CachedMover::Wheel {
                    center,
                    pieces,
                    mirrored,
                    max_travel,
                } => {
                    let at = p.position + p.rotation * *center;
                    let set = if at.x < 0.0 { mirrored } else { pieces };
                    let tf = Transform::from_translation(at.as_dvec3());
                    let (parent, tf) = hang(i, tf);
                    let hub = world.spawn((tf, ChildOf(parent), tag)).id();
                    if let Some(w) = wheel_of[i] {
                        world.entity_mut(hub).insert(WheelVisual {
                            index: w,
                            retracts: false,
                            max_travel: *max_travel,
                        });
                    }
                    for c in set {
                        let r = renderer(world, c, &paint);
                        let piece = world
                            .spawn((Transform::default(), r, ChildOf(hub), tag))
                            .id();
                        // Brake discs glow with their temperature.
                        if c.mat == Mat::Rotor
                            && let Some(w) = wheel_of[i]
                            && let Some(mut images) = world.get_resource_mut::<Assets<Image>>()
                        {
                            let base = Mat::Rotor.material(&mut images);
                            world.entity_mut(piece).insert(crate::crash::DiscGlow {
                                car: body,
                                index: w,
                                base,
                                level: 0,
                            });
                        }
                    }
                }
                CachedMover::Swing {
                    what,
                    pivot,
                    axis,
                    angle,
                    pieces,
                } => {
                    let tf = Transform {
                        translation: (p.position + p.rotation * *pivot).as_dvec3(),
                        rotation: p.rotation,
                        scale: Vec3::ONE,
                    };
                    let (parent, tf) = hang(i, tf);
                    let swing = DeploySwing {
                        what: *what,
                        axis: *axis,
                        angle: *angle,
                        base: tf.rotation,
                    };
                    for c in pieces {
                        let r = renderer(world, c, &paint);
                        world.spawn((tf, r, ChildOf(parent), tag, swing));
                    }
                }
                CachedMover::Strut {
                    what,
                    anchor,
                    pivot,
                    axis,
                    angle,
                    tip,
                    pieces,
                } => {
                    let (parent, part) = hang(i, part_tf);
                    let origin = part.translation.as_vec3();
                    let along = *tip - *anchor;
                    let length = along.length().max(1e-3);
                    let tf = Transform {
                        translation: (origin + part.rotation * *anchor).as_dvec3(),
                        rotation: part.rotation * Quat::from_rotation_arc(Vec3::Y, along / length),
                        scale: Vec3::new(1.0, length, 1.0),
                    };
                    let strut = DeployStrut {
                        what: *what,
                        origin,
                        base: part.rotation,
                        anchor: *anchor,
                        pivot: *pivot,
                        axis: *axis,
                        angle: *angle,
                        tip: *tip,
                    };
                    for c in pieces {
                        let r = renderer(world, c, &paint);
                        world.spawn((tf, r, ChildOf(parent), tag, strut));
                    }
                }
                CachedMover::Link {
                    a,
                    b,
                    ride,
                    stretch,
                    hub_y,
                    pieces,
                } => {
                    let (parent, part) = hang(i, part_tf);
                    let origin = part.translation.as_vec3();
                    let link = links::SuspensionLink {
                        a: origin + part.rotation * *a,
                        b: origin + part.rotation * *b,
                        ride: *ride,
                        stretch: *stretch,
                        hub_y: origin.y + *hub_y,
                        wheel: None,
                    };
                    let tf = link.pose(0.0);
                    for c in pieces {
                        let r = renderer(world, c, &paint);
                        world.spawn((tf, r, ChildOf(parent), tag, link));
                    }
                }
            }
        }
    }
    let _ = CraftKind::Rocket;
}

/// Remove every drawn piece of a craft (before drawing it again).
pub fn despawn_visuals(world: &mut World, body: Entity) {
    let mut q = world.query::<(Entity, &CraftVisual, &ChildOf)>();
    let doomed: Vec<Entity> = q
        .iter(world)
        .filter(|(_, _, c)| c.parent() == body)
        .map(|(e, _, _)| e)
        .collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::presets;

    #[test]
    fn every_preset_part_is_drawn() {
        for (name, design) in presets::all() {
            let mut world = World::new();
            world.init_resource::<Assets<Mesh>>();
            world.init_resource::<Assets<Image>>();
            world.init_resource::<Assets<StandardMaterial>>();
            let body = world.spawn(Transform::default()).id();
            let placed = crate::craft::resolve(&design);
            spawn_now(&mut world, body, &design, &placed);
            let mut q = world.query::<(&CraftVisual, Option<&MeshRenderer>)>();
            let mut drawn = vec![0usize; placed.len()];
            for (v, r) in q.iter(&world) {
                if r.is_some() {
                    drawn[v.placed] += 1;
                }
            }
            for (i, p) in placed.iter().enumerate() {
                assert!(drawn[i] > 0, "{name}: {:?} #{i} not drawn", p.kind);
            }
            println!(
                "{name}: {} parts, {} pieces",
                placed.len(),
                drawn.iter().sum::<usize>()
            );
        }
    }

    /// Pieces hung on a part's anchor end up exactly where they would on the body.
    #[test]
    fn anchored_pieces_keep_their_pose() {
        let design = presets::by_name("missile").unwrap();
        let placed = crate::craft::resolve(&design);
        let poses = |anchored: bool| {
            let mut world = World::new();
            world.init_resource::<Assets<Mesh>>();
            world.init_resource::<Assets<Image>>();
            world.init_resource::<Assets<StandardMaterial>>();
            let body = world.spawn(Transform::default()).id();
            let anchors: Vec<Anchor> = placed
                .iter()
                .map(|p| {
                    let at = p.position + Vec3::new(0.3, 1.0, -0.2);
                    let rot = p.rotation * Quat::from_rotation_z(0.4);
                    let tf = Transform {
                        translation: at.as_dvec3(),
                        rotation: rot,
                        scale: Vec3::ONE,
                    };
                    Some((world.spawn((tf, ChildOf(body))).id(), at, rot))
                })
                .collect();
            spawn_anchored(
                &mut world,
                body,
                &design,
                &placed,
                if anchored { &anchors } else { &[] },
            );
            let mut q =
                world.query::<(&CraftVisual, &Transform, &ChildOf, Option<&MeshRenderer>)>();
            let mut out: Vec<(usize, Vec3, Quat)> = Vec::new();
            for (v, tf, parent, r) in q.iter(&world) {
                if r.is_none() {
                    continue;
                }
                let (mut at, mut rot) = (tf.translation.as_vec3(), tf.rotation);
                let mut e = parent.parent();
                while let Some(ptf) = world.get::<Transform>(e) {
                    at = ptf.rotation * at + ptf.translation.as_vec3();
                    rot = ptf.rotation * rot;
                    match world.get::<ChildOf>(e) {
                        Some(c) => e = c.parent(),
                        None => break,
                    }
                }
                out.push((v.placed, at, rot));
            }
            out.sort_by(|a, b| {
                (a.0, a.1.x, a.1.y, a.1.z)
                    .partial_cmp(&(b.0, b.1.x, b.1.y, b.1.z))
                    .unwrap()
            });
            out
        };
        let (plain, hung) = (poses(false), poses(true));
        assert_eq!(plain.len(), hung.len());
        for (a, b) in plain.iter().zip(&hung) {
            assert_eq!(a.0, b.0);
            assert!(
                (a.1 - b.1).length() < 1e-3,
                "part {}: {} vs {}",
                a.0,
                a.1,
                b.1
            );
            assert!(a.2.dot(b.2).abs() > 0.9999, "part {} turned", a.0);
        }
    }
}
