//! Cottages for other games: the village's half-timbered houses ([`crate::village`]) built
//! around a plan the game gives, in the village's materials.
//!
//! A game describes a house with a [`HouseSpec`] (its walls' outer size, floors, where the
//! hearth's flue goes, where no window may go, thatch or tiles) and puts a [`Cottage`] on an
//! entity at the house's ground middle, its door toward the entity's +Z. [`house`] tells the
//! game, before anything is spawned, where the shell's door and windows are
//! ([`HouseMeshes::openings`]) and where the chimney's flue ends, so the game can cut the same
//! holes in its own walls and rooms. [`CottagePlugin`] spawns each cottage's meshes (one entity
//! per material, at the cottage's transform) once the village materials exist: the Valley's library makes them ([`VillageKit`]), or the plugin itself when
//! the game runs without the Valley (`own_kit`).

use std::sync::Mutex;
use std::thread::JoinHandle;

use engine::prelude::*;

pub use crate::texgen::VillageMats;
pub use crate::village::{
    Face, FixedOpening, HouseMeshes, HouseSpec, Opening, Part, archetypes, door_middle, house,
};

/// The village's materials, once they exist.
#[derive(Resource, Clone)]
pub struct VillageKit(pub VillageMats);

/// Which of the village's material variants a cottage wears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CottageLook {
    /// Plaster tint (white, cream, ochre, pink, gray, ...), by index.
    pub plaster: usize,
    /// Timber stain, by index.
    pub timber: usize,
    /// Tile age, by index; slate instead of clay when `slate`.
    pub roof: usize,
    pub slate: bool,
}

impl CottageLook {
    /// The material for one of a house's parts.
    pub fn material(&self, kit: &VillageKit, part: Part) -> Handle<StandardMaterial> {
        let vm = &kit.0;
        let pick = |v: &Vec<Handle<StandardMaterial>>, i: usize| v[i % v.len()];
        match part {
            Part::Plaster => pick(&vm.plaster, self.plaster),
            Part::Timber => pick(&vm.timber, self.timber),
            Part::Paint => vm.paint,
            Part::Stone => vm.stone,
            Part::Brick => vm.brick,
            Part::Roof if self.slate => pick(&vm.roof_slate, self.roof),
            Part::Roof => pick(&vm.roof_clay, self.roof),
            Part::Glass => vm.glass,
            Part::Iron => vm.iron,
            Part::Plants => vm.plants,
            Part::Thatch => vm.thatch,
        }
    }
}

/// Gap between a game's walls and the shell's plaster, so the two never fight for a pixel.
pub const SHELL_GAP: f32 = 0.02;

/// A one-storey cottage around a game's room: `inner` its floor (x along the front, z deep),
/// inside walls `wall` thick and `eaves` high, the floor on the ground. The shell's plaster
/// stands [`SHELL_GAP`] outside the game's walls; a stone plinth to 0.45 m, then the oak frame
/// to the eaves; thatch at 50 degrees or clay tiles at 45. Paint colors and the rest come from
/// `seed`. Set `door_at`, `chimney_xz` and `no_window` to fit the room.
pub fn plan(seed: u64, inner: Vec2, wall: f32, eaves: f32, thatch: bool) -> HouseSpec {
    let mut s = archetypes()[0].clone();
    let paints = [
        Vec3::new(0.07, 0.17, 0.09),
        Vec3::new(0.13, 0.2, 0.27),
        Vec3::new(0.34, 0.06, 0.04),
        Vec3::new(0.42, 0.36, 0.24),
        Vec3::new(0.2, 0.22, 0.2),
    ];
    let pick = |k: u64| paints[((seed >> (k * 3)) % paints.len() as u64) as usize];
    let out = wall + SHELL_GAP;
    s.seed = seed;
    s.eaves_front = true;
    s.floors = 1;
    s.jetty = 0.0;
    s.width = inner.y + 2.0 * out;
    s.length = inner.x + 2.0 * out;
    s.plinth = 0.45;
    s.ground_h = Some(eaves - 0.45);
    s.ground_door = true;
    s.thatch = thatch;
    s.pitch_deg = if thatch { 50.0 } else { 45.0 };
    s.eaves = if thatch { 0.3 } else { 0.4 };
    s.verge = if thatch { 0.25 } else { 0.3 };
    s.dormers = 0;
    s.crosses = seed.is_multiple_of(3);
    s.flower_boxes = 0.4;
    s.window_paint = pick(0);
    s.shutter_paint = pick(1);
    s.door_paint = pick(2);
    s
}

/// A cottage's meshes to spawn at this entity's transform (its ground middle, door toward
/// +Z) once the village materials exist; the component is removed then.
#[derive(Component)]
pub struct Cottage {
    pub parts: Vec<(Part, Mesh)>,
    pub look: CottageLook,
}

/// A game's planted ground (see [`crate::garden::vegetable_rows`]): `earth` drawn in the
/// village's dug soil and `plants` in its plants material (without shadows), at the entity's
/// transform once the village materials exist.
#[derive(Component)]
pub struct Planting {
    pub earth: Mesh,
    pub plants: Mesh,
}

/// Build houses side by side on worker threads (a game's startup builds its cottages so, to
/// read their openings before it lays out its rooms).
pub fn build_all(specs: &[HouseSpec]) -> Vec<HouseMeshes> {
    std::thread::scope(|sc| {
        let jobs: Vec<_> = specs
            .iter()
            .map(|s| sc.spawn(move || house(s, false)))
            .collect();
        jobs.into_iter()
            .map(|j| j.join().expect("cottage thread"))
            .collect()
    })
}

/// The village textures building on a worker (`own_kit`).
#[derive(Resource)]
struct KitJob(Mutex<Option<JoinHandle<crate::texgen::VillageTextures>>>);

/// Spawns [`Cottage`]s. With `own_kit` it makes the village materials itself (for a game
/// running without the Valley, whose library otherwise makes them).
pub struct CottagePlugin {
    pub own_kit: bool,
}

impl Plugin for CottagePlugin {
    fn build(&self, app: &mut App) {
        if self.own_kit {
            app.insert_resource(KitJob(Mutex::new(Some(std::thread::spawn(
                crate::texgen::village_textures,
            )))));
            app.add_systems(Update, finish_kit);
        }
        app.add_systems(Update, spawn_cottages);
    }
}

fn finish_kit(
    mut commands: Commands,
    job: Option<Res<KitJob>>,
    kit: Option<Res<VillageKit>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(job) = job else { return };
    let mut slot = job.0.lock().unwrap_or_else(|e| e.into_inner());
    if kit.is_some() {
        // The Valley's library made them first.
        slot.take();
        commands.remove_resource::<KitJob>();
        return;
    }
    if !slot.as_ref().is_some_and(|h| h.is_finished()) {
        return;
    }
    let textures = slot.take().unwrap().join().expect("village texture thread");
    commands.insert_resource(VillageKit(crate::texgen::village_materials(
        textures,
        &mut materials,
        &mut images,
    )));
    commands.remove_resource::<KitJob>();
}

fn spawn_cottages(
    mut commands: Commands,
    kit: Option<Res<VillageKit>>,
    mut cottages: Query<(Entity, &mut Cottage, &Transform)>,
    mut plantings: Query<(Entity, &mut Planting, &Transform), Without<Cottage>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(kit) = kit else { return };
    for (e, mut p, tf) in &mut plantings {
        let earth = std::mem::take(&mut p.earth);
        let plants = std::mem::take(&mut p.plants);
        commands.spawn((*tf, MeshRenderer::new(meshes.add(earth), kit.0.soil)));
        commands.spawn((
            *tf,
            MeshRenderer::new(meshes.add(plants), kit.0.plants).without_shadows(),
        ));
        commands.entity(e).remove::<Planting>();
    }
    for (e, mut c, tf) in &mut cottages {
        let look = c.look;
        for (part, mesh) in std::mem::take(&mut c.parts) {
            let mut renderer = MeshRenderer::new(meshes.add(mesh), look.material(&kit, part));
            if part == Part::Plants {
                renderer = renderer.without_shadows();
            }
            commands.spawn((*tf, renderer));
        }
        commands.entity(e).remove::<Cottage>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thatched cottage around a 6.4 x 4.6 m room with 0.45 m walls, its hearth in the
    /// back right corner.
    fn cottage() -> HouseSpec {
        let mut s = plan(77, Vec2::new(6.4, 4.6), 0.45, 2.6, true);
        s.door_at = Some(3.2 - 1.25);
        s.door_leaf = false;
        s.glass = false;
        s.chimney_xz = Some(Vec2::new(2.0, -2.4));
        s.no_window = vec![(Vec2::new(2.0, -2.5), 1.0)];
        s
    }

    #[test]
    fn a_thatched_cottage_has_its_door_on_the_front_and_a_flue_above_the_ridge() {
        let spec = cottage();
        let h = house(&spec, false);
        let thatch = h
            .parts
            .iter()
            .find(|(p, _)| *p == Part::Thatch)
            .expect("a thatch mesh");
        assert!(thatch.1.indices.len() > 3000, "{}", thatch.1.indices.len());
        assert!(
            !h.parts
                .iter()
                .any(|(p, _)| *p == Part::Roof || *p == Part::Glass)
        );
        for v in &thatch.1.vertices {
            let n = Vec3::from(v.normal);
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3);
            assert!(Vec3::from(v.position).is_finite());
        }
        let doors: Vec<&Opening> = h.openings.iter().filter(|o| o.door).collect();
        assert_eq!(doors.len(), 1);
        let d = doors[0];
        assert!(d.normal.z > 0.99, "door faces {}", d.normal);
        assert!(
            (d.center.z - spec.width * 0.5).abs() < 0.3,
            "door at {}",
            d.center
        );
        assert!(
            (d.center.x - door_middle(&spec)).abs() < 0.05,
            "door at {}",
            d.center
        );
        assert!((d.center.x - 1.95).abs() < 0.7, "door at {}", d.center);
        assert!(
            d.center.y - d.half.y < 0.35,
            "the door starts at the ground"
        );
        assert!(h.openings.iter().any(|o| !o.door), "windows");
        // No window near the hearth.
        for o in h.openings.iter().filter(|o| !o.door) {
            let at = Vec2::new(o.center.x, o.center.z);
            assert!(at.distance(Vec2::new(2.0, -2.5)) > 1.0, "window at {at}");
        }
        let ridge = thatch
            .1
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert!(
            h.chimney_top.y > ridge + 0.4,
            "flue {} ridge {ridge}",
            h.chimney_top
        );
        assert!((h.chimney_top.x - 2.0).abs() < 0.01 && (h.chimney_top.z + 2.4).abs() < 0.01);
        // The far version is small.
        let far = house(&spec, true);
        let tris: usize = far.parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
        assert!(tris < 4000, "{tris} far triangles");
    }

    /// A game's own openings: a raised door and windows on two storeys over a tall stone
    /// undercroft with a vent and a cellar door. The shell has exactly those, where they were
    /// asked for, on the walls they were asked for.
    #[test]
    fn a_house_round_a_games_rooms_has_its_openings_where_the_game_put_them() {
        let mut s = plan(5, Vec2::new(12.0, 7.0), 0.25, 0.0, false);
        s.plinth = 2.3;
        s.floors = 2;
        s.ground_h = Some(3.0);
        s.upper_h = Some(2.6);
        s.ground_door = false;
        let o = |face, a: f32, b: f32, y0: f32, y1: f32, door| FixedOpening {
            face,
            along: (a, b),
            y: (y0, y1),
            door,
            bare: false,
        };
        s.fixed = vec![
            o(Face::Front, 2.9, 4.1, 2.5, 4.6, true),
            o(Face::Front, -1.0, 0.0, 3.4, 4.5, false),
            o(Face::Front, -4.5, -3.6, 6.4, 7.3, false),
            o(Face::Front, -3.3, -2.5, 1.7, 2.1, false),
            o(Face::Back, 4.6, 5.6, 0.0, 1.9, true),
            o(Face::Left, 1.5, 2.5, 3.4, 4.5, false),
        ];
        let h = house(&s, false);
        assert_eq!(h.openings.len(), s.fixed.len() - 2, "{:?}", h.openings);
        for f in s.fixed.iter().filter(|f| f.y.0 > s.plinth) {
            let n = f.face.normal();
            let mid = (f.along.0 + f.along.1) * 0.5;
            let found = h.openings.iter().find(|op| {
                let along = if n.x == 0.0 { op.center.x } else { op.center.z };
                op.door == f.door
                    && op.normal.dot(n) > 0.99
                    && (along - mid).abs() < 0.01
                    && (op.center.y - (f.y.0 + f.y.1) * 0.5).abs() < 0.01
                    && (op.half.x - (f.along.1 - f.along.0) * 0.5).abs() < 0.01
            });
            assert!(found.is_some(), "{f:?} not in {:?}", h.openings);
        }
        // Upstairs reaches the ceiling the game asked for.
        let top = h
            .parts
            .iter()
            .filter(|(p, _)| *p == Part::Plaster)
            .flat_map(|(_, m)| m.vertices.iter().map(|v| v.position[1]))
            .fold(f32::MIN, f32::max);
        assert!(top > 2.3 + 3.0 + 0.2 + 2.6 - 0.05, "plaster up to {top}");
    }
}
