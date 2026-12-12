//! What the ground underfoot is made of, for footsteps and friction: every collider the game
//! and the Valley build gets the surface its look says (planks sound as wood, cobbles, walls
//! and cellars as rock, plaster and tiles as concrete, grates as metal), unless it was given
//! one. Asked by the Audio thread (2026-12-09): untagged floors all played the stand-in step.
//!
//! The look is the collider's own drawn material (its preset), else its name ("floor",
//! "stair", "bridge" are wood, "cellar", "step", "wall" rock, "yard" earth). Colliders on
//! their own entity, apart from what is drawn, go by their name.

use engine::prelude::*;
use engine::render::{MaterialPreset, MaterialRef, MeshRenderer};
use engine::world::SurfaceId;
use engine::world::SurfaceMaterials;
use engine::world::physics::Collider;

/// The surface a drawn preset sounds and grips as (brick, cobbles, rock, marble and any
/// preset still to come: rock).
pub fn surface_of_preset(p: MaterialPreset) -> &'static str {
    match p {
        MaterialPreset::WoodPlanks | MaterialPreset::Bark => "wood",
        MaterialPreset::Concrete | MaterialPreset::Plaster => "concrete",
        MaterialPreset::RustySteel | MaterialPreset::PaintedMetal => "metal",
        MaterialPreset::Sand => "sand",
        MaterialPreset::ForestSoil => "dirt",
        MaterialPreset::Gravel => "gravel",
        MaterialPreset::Snow => "snow",
        MaterialPreset::Grass => "grass",
        _ => "rock",
    }
}

/// The surface a collider's name says, if it says one.
pub fn surface_of_name(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let steps_down = has(&["stair", "ladder", "trap", "door", "shelf", "barrel", "rack"]);
    if has(&["grate", "iron", "bars", "chain"]) {
        Some("metal")
    } else if n.contains("cellar") && !steps_down {
        // A cellar's floor and walls are stone whatever else the name says.
        Some("rock")
    } else if has(&[
        "plank", "board", "floor", "stair", "bridge", "porch", "deck", "jetty", "pier", "loft",
        "wood", "barrel", "crate", "table", "bench", "bed", "door", "beam", "ladder",
    ]) {
        Some("wood")
    } else if has(&[
        "cellar", "step", "stone", "wall", "hearth", "well", "chimney", "cobble", "rock", "flag",
    ]) {
        Some("rock")
    } else if has(&["yard", "path", "earth", "dirt", "sheep pen", "fold"]) {
        Some("dirt")
    } else if has(&["gravel"]) {
        Some("gravel")
    } else {
        None
    }
}

fn surface_id(mats: &SurfaceMaterials, name: &str) -> Option<SurfaceId> {
    match name {
        // Not every table has gravel: bare earth is the nearest.
        "gravel" => mats.id("gravel").or_else(|| mats.id("dirt")),
        _ => mats.id(name),
    }
}

/// New colliders, with what they look like and their name.
type NewColliders<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Collider,
        Option<&'static MeshRenderer>,
        Option<&'static Name>,
    ),
    Added<Collider>,
>;

/// Gives new untagged colliders the surface their look says (`Update`).
pub fn tag_surfaces(mats: Option<Res<SurfaceMaterials>>, mut q: NewColliders) {
    let Some(mats) = mats else {
        return;
    };
    for (mut c, look, name) in &mut q {
        if c.surface != SurfaceId::DEFAULT || c.sensor {
            continue;
        }
        let by_look = look.and_then(|m| match &m.material {
            MaterialRef::Inline(s) => s.preset.map(surface_of_preset),
            _ => None,
        });
        let want = by_look.or_else(|| name.and_then(|n| surface_of_name(n.as_str())));
        if let Some(id) = want.and_then(|w| surface_id(&mats, w)) {
            c.surface = id;
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, tag_surfaces);
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::render::{Shape, StandardMaterial};
    use engine::world::physics::RigidBody;

    #[test]
    fn floors_sound_as_what_they_look_like() {
        let mut app = App::new();
        app.init_resource::<SurfaceMaterials>();
        register(&mut app);
        let planks = app
            .world
            .spawn((
                Name::new("tavern lean-to roof"),
                MeshRenderer::new(
                    Shape::Cuboid { size: [1.0; 3] },
                    StandardMaterial::preset(MaterialPreset::WoodPlanks),
                ),
                RigidBody::fixed(),
                Collider::cuboid(Vec3::ONE),
            ))
            .id();
        let cellar = app
            .world
            .spawn((
                Name::new("tavern cellar floor slab"),
                Collider::cuboid(Vec3::ONE),
            ))
            .id();
        let stair = app
            .world
            .spawn((Name::new("mill stair"), Collider::cuboid(Vec3::ONE)))
            .id();
        let given = {
            let rock = app.world.resource::<SurfaceMaterials>().id("rock").unwrap();
            app.world
                .spawn((
                    Name::new("planked floor"),
                    Collider::cuboid(Vec3::ONE).with_surface(rock),
                ))
                .id()
        };
        let blank = app.world.spawn(Collider::cuboid(Vec3::ONE)).id();
        app.update();
        let w = &app.world;
        let surface = |e: Entity| {
            let id = w.get::<Collider>(e).unwrap().surface;
            w.resource::<SurfaceMaterials>().get(id).name.clone()
        };
        assert_eq!(surface(planks), "wood");
        assert_eq!(
            surface(cellar),
            "rock",
            "a cellar is stone under the boards' name"
        );
        assert_eq!(surface(stair), "wood");
        assert_eq!(surface(given), "rock", "a surface given is kept");
        assert_eq!(surface(blank), "default");
    }

    #[test]
    fn every_preset_has_a_surface_the_table_knows() {
        let mats = SurfaceMaterials::default();
        for p in [
            MaterialPreset::Brick,
            MaterialPreset::Cobblestone,
            MaterialPreset::Rock,
            MaterialPreset::Concrete,
            MaterialPreset::Plaster,
            MaterialPreset::WoodPlanks,
            MaterialPreset::Bark,
            MaterialPreset::RustySteel,
            MaterialPreset::PaintedMetal,
            MaterialPreset::Sand,
            MaterialPreset::ForestSoil,
            MaterialPreset::Gravel,
            MaterialPreset::Snow,
            MaterialPreset::Marble,
            MaterialPreset::Grass,
        ] {
            assert!(surface_id(&mats, surface_of_preset(p)).is_some(), "{p:?}");
        }
    }
}
