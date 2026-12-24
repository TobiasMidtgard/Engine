//! Houses made of parts: a wall, a window's wall, a door's wall, a corner post, a length of
//! gutter, a roof window. Each is a model of its own ([`look`]); a house is a plan of where
//! they go ([`plan`]), merged into one mesh ([`merge`]) so that it costs what one model costs.
//!
//! `KitPiece { piece: "house", look: "oak", size: [width, eaves, depth], seed, flags }` is one
//! house. Another seed is another house of the same family, another look the same house in
//! another town. The origin is the middle of its floor, its front looks along +Z. A bay that
//! somebody chose himself is one of its [`Swap`]s: a door for a window, a shop, a balcony.

pub mod aloft;
pub mod gallery;
pub mod hang;
pub mod look;
pub mod merge;
pub mod plain;
pub mod plan;
pub mod step;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use engine_assets::{Assets, Handle};
use engine_core::math::Vec3;
use engine_core::transform::{GlobalTransform, Transform};
use engine_render::{MaterialRef, Mesh, MeshRef, MeshRenderer, PointLight};
use engine_world::{FocusPoints, WeatherState};

use crate::build::{Builder, Solid};
use crate::evening::{self, Habits, KitGlow};
use crate::{KitPart, KitPiece, KitSettings};

pub use aloft::{takes, toppings};
pub use gallery::{Gallery, Space, galleries};
pub use hang::hangings;
pub use look::{Look, Looks, Ready};
pub(crate) use merge::waves;
pub use plan::{
    BALCONY, Bay, CORNER, FLAT, Fill, HIPPED, PARTY_LEFT, PARTY_RIGHT, Plan, SHOP, Spot, Swap,
    Traits, plan, traits,
};
pub use step::doorsteps;

/// The size of a house that has none: a narrow one of three floors.
pub const SIZE: [f32; 3] = [6.0, 9.0, 9.0];

/// A house that has been built: its meshes and what one bumps into.
#[derive(Debug, Clone)]
pub struct BuiltHouse {
    pub body: Handle<Mesh>,
    /// What has a lamp behind it, by lamp; `None` where a house has no such window.
    pub lamps: [Option<Handle<Mesh>>; 2],
    pub solids: Vec<Solid>,
    /// The mouths of its chimneys.
    pub flues: Vec<Vec3>,
    pub triangles: usize,
    /// How far its front stands from its middle, meters.
    pub front: f32,
}

/// Merges the house `piece` out of the parts of `look`.
pub fn build(piece: &KitPiece, look: &Look, meshes: &mut Assets<Mesh>) -> BuiltHouse {
    let plan = plan(piece, &traits(&piece.look));
    let merged = merge::merge(&plan, look);
    let triangles = |m: &Mesh| m.indices.len() / 3;
    let all = triangles(&merged.body) + merged.lamps.iter().map(triangles).sum::<usize>();
    let key = format!("kit/house/{:016x}", piece.key());
    let lamp = |i: usize, m: &mut Assets<Mesh>, mesh: Mesh| {
        (!mesh.indices.is_empty()).then(|| m.get_or_insert_keyed(&format!("{key}/{i}"), || mesh))
    };
    let [first, second] = merged.lamps;
    BuiltHouse {
        body: meshes.get_or_insert_keyed(&key, || merged.body),
        lamps: [lamp(0, meshes, first), lamp(1, meshes, second)],
        flues: plan.flues.iter().map(|p| merge::bend(*p, &plan)).collect(),
        solids: plan.solids,
        triangles: all,
        front: plan.half[1],
    }
}

/// Puts the meshes of `house` under `e`.
pub(crate) fn dress(
    commands: &mut Commands,
    e: Entity,
    piece: &KitPiece,
    look: &Arc<Look>,
    house: &BuiltHouse,
    at: Option<&Transform>,
    ghost: bool,
) {
    // (By where it stands: a house keeps its colours when the scene is opened again.)
    let tone = at.map_or(0, |t| evening::place(t.translation) as usize >> 5) % look::TONES.len();
    let material = || {
        if ghost {
            MaterialRef::Inline(crate::ghost_material())
        } else {
            MaterialRef::Asset(look::toned(&look.day, tone))
        }
    };
    let mut part = |mesh: Handle<Mesh>| {
        let mut r = MeshRenderer::new(MeshRef::Handle(mesh), material());
        r.cast_shadows = !ghost;
        commands
            .spawn((KitPart, Transform::IDENTITY, r, ChildOf(e)))
            .id()
    };
    part(house.body);
    let lamps = house.lamps.map(|m| m.map(&mut part));
    if ghost {
        return;
    }
    // (Vantress's own chimneys smoke with the city, as in `evening::chimney`.)
    if piece.style != crate::Style::Lacquer {
        for mouth in house.flues.iter().take(1) {
            evening::flue(commands, e, *mouth);
        }
    }
    for (slot, lamp) in lamps.into_iter().enumerate() {
        if let Some(lamp) = lamp {
            commands.entity(lamp).insert(HouseLamp {
                look: look.clone(),
                house: piece.seed % 25,
                tone,
                slot: slot as u32,
                front: house.front,
                habits: None,
                lit: false,
                glows: false,
            });
        }
    }
}

/// The windows of a house that light up together: whoever lives behind them lights a lamp at
/// dusk and goes to bed at night, as behind the kit's other windows ([`evening`]).
#[derive(Component, Debug, Clone)]
pub struct HouseLamp {
    look: Arc<Look>,
    house: u32,
    tone: usize,
    slot: u32,
    front: f32,
    habits: Option<Habits>,
    lit: bool,
    glows: bool,
}

/// How near the light a house throws on the street is shown, meters.
const GLOW_REACH: f64 = 60.0;

pub(crate) fn lamps(
    mut commands: Commands,
    settings: Res<KitSettings>,
    weather: Option<Res<WeatherState>>,
    focus: Option<Res<FocusPoints>>,
    mut windows: Query<(
        Entity,
        &mut HouseLamp,
        &mut MeshRenderer,
        &GlobalTransform,
        Option<&Children>,
    )>,
    lights: Query<(), With<KitGlow>>,
) {
    let Some(weather) = weather else {
        return;
    };
    // (Small panes under deep eaves: a lamp is lit in there well before it is in the street.)
    let dark = (evening::dark(&weather) + 0.2).min(1.0);
    let hour = weather.time_of_day_h;
    for (e, mut lamp, mut renderer, at, children) in &mut windows {
        if lamp.is_added() {
            continue;
        }
        let habits = match lamp.habits {
            Some(known) => known,
            None => {
                // (Somebody is at home in every house: the first lamp is always lit.)
                let seed = evening::place(at.translation()).wrapping_add(lamp.slot * 7919);
                let found = (0..9u32)
                    .find_map(|k| Habits::of(seed.wrapping_add(k), lamp.house, 0))
                    .unwrap_or_else(Habits::plain);
                lamp.habits = Some(found);
                found
            }
        };
        let lit = settings.evening && habits.lit(hour, dark);
        if lamp.lit != lit {
            lamp.lit = lit;
            let key = if lit { &lamp.look.lit } else { &lamp.look.day };
            renderer.material = MaterialRef::Asset(look::toned(key, lamp.tone));
        }
        let reach = GLOW_REACH * if lamp.glows { 1.15 } else { 1.0 };
        let near = |f: &FocusPoints| f.distance(at.translation()) < reach;
        let glows = lit && lamp.slot == 0 && focus.as_deref().is_none_or(near);
        if glows == lamp.glows {
            continue;
        }
        lamp.glows = glows;
        if glows {
            commands.spawn((
                KitGlow,
                Transform::from_xyz(0.0, 1.9, (lamp.front + 0.5) as f64),
                PointLight {
                    color: [1.0, 0.64, 0.32],
                    intensity_lm: 650.0,
                    range: 8.0,
                    radius: 0.35,
                },
                ChildOf(e),
            ));
        } else {
            for c in children.into_iter().flatten() {
                if lights.contains(*c) {
                    commands.entity(*c).despawn();
                }
            }
        }
    }
}

/// A house out of the kit's own materials, for where its look's models are not: the same plan,
/// plainer parts.
pub fn stand_in(p: &KitPiece, b: &mut Builder) {
    let plan = plan(p, &traits(&p.look));
    for (mat, mesh) in plain::merge(&plan, p) {
        b.add(mat, &mesh, Vec3::ZERO, engine_core::math::Quat::IDENTITY);
    }
    b.solids.extend(plan.solids.iter().cloned());
}
