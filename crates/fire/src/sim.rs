//! Fire systems: fuel patches, ignition, the field step, burning objects, and everything fire
//! tells the rest of the world (heat, scorch, smoke, wind, damage, light, embers).

use engine_core::math::{DVec2, DVec3, IVec2, Rng, Vec2, Vec3};
use engine_core::prelude::*;
use engine_render::{Camera, PointLight};
use engine_world::physics::CharacterController;
use engine_world::{
    BurnState, Combustible, DamageEvent, DamageKind, FocusPoints, Gravity, Ground, HeatField,
    IgniteRequest, SimulationRange, SmokeEmission, SurfaceLayers, SurfaceMaterials, Water,
    WeatherState, WindField, WorldImpulse,
};

use crate::embers::{Ember, Embers};
use crate::field::{FireField, FuelAnswer, FuelSource, StepInput, TILE};
use crate::fuel::{CellFuel, FuelPatch, PlacedPatch};
use crate::objects::{
    Burning, Charring, ContainedFire, FlameShape, ObjectEnv, radiant_flux, step_object,
};
use crate::settings::FireSettings;

/// Takes fire damage (`DamageEvent`, kind `Fire`) when standing in flames. Characters with a
/// `CharacterController` take damage without it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FireVulnerable {
    /// Multiplier on `FireSettings::damage_per_second`.
    pub scale: f32,
}

impl Default for FireVulnerable {
    fn default() -> Self {
        Self { scale: 1.0 }
    }
}

/// Fuel patches in the world, highest priority first.
#[derive(Resource, Debug, Clone, Default)]
pub struct FirePatches {
    pub list: Vec<PlacedPatch>,
}

/// Something asked of the fire module through its API.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FireCommand {
    Ignite {
        at: DVec3,
        radius: f32,
        temperature_c: f32,
    },
    Extinguish {
        at: DVec3,
        radius: f32,
        water_kg_m2: f32,
    },
    /// Water thrown at a fire (a bucket is about 10 kg): it lands within `radius` of `at`
    /// and wets, cools and steams what burns there ([`crate::douse`]).
    Douse {
        at: DVec3,
        radius: f32,
        water_kg: f32,
    },
    /// Spill burning petrol (a Molotov): see [`FireField::splash`].
    Splash {
        at: DVec3,
        radius: f32,
        kg: f32,
        seed: u32,
        lit: bool,
    },
    Clear,
}

/// Queue of [`FireCommand`]s, run at the next fixed step.
#[derive(Resource, Debug, Clone, Default)]
pub struct FireCommands(pub Vec<FireCommand>);

/// Step timing and per-step scratch.
#[derive(Resource, Debug, Clone)]
pub struct FireClock {
    acc: f32,
    /// Length of the step that just ran (0 when none ran this fixed tick).
    pub stepped: f32,
    /// Fast-forwarding (demo warm-up): every run of the step is one full step.
    pub(crate) fast_forward: bool,
    damage_acc: f32,
    rng: Rng,
    /// While fast-forwarding, only objects within this distance of this point are stepped (a
    /// demo's jump leaves fires elsewhere where they are).
    pub(crate) scope: Option<(DVec3, f64)>,
    /// Where fire is awake this tick.
    pub(crate) awake: Awake,
}

/// Where fire is awake: within `radius` of these points (across the ground). Fires and embers
/// beyond it rest, as they were, until someone comes back.
#[derive(Debug, Clone)]
pub(crate) struct Awake {
    at: Vec<DVec3>,
    radius: f64,
}

impl FireClock {
    /// Whether the rectangle `min..max` (world X/Z) lies beyond where fire is awake: nobody is
    /// within the simulation range of it, so what burns there rests.
    pub(crate) fn rests(&self, min: DVec2, max: DVec2) -> bool {
        self.awake.radius.is_finite() && self.nobody_within(self.awake.radius, min, max)
    }

    /// Whether everyone fire is awake for is farther than `meters` (across the ground) from
    /// the rectangle `min..max` (world X/Z). False when it is awake for no one in particular.
    pub(crate) fn nobody_within(&self, meters: f64, min: DVec2, max: DVec2) -> bool {
        let at = &self.awake.at;
        !at.is_empty()
            && at.iter().all(|p| {
                let q = DVec2::new(p.x, p.z);
                (q - q.clamp(min, max)).length() > meters
            })
    }

    /// Start a demo's fresh fire from the same random sequence every time, so it burns the same
    /// way whatever ran before it.
    pub(crate) fn reset_for_demo(&mut self) {
        let fast_forward = self.fast_forward;
        *self = Self::default();
        self.fast_forward = fast_forward;
    }
}

impl Default for FireClock {
    fn default() -> Self {
        Self {
            acc: 0.0,
            stepped: 0.0,
            fast_forward: false,
            damage_acc: 0.0,
            rng: Rng::new(0xF1BE),
            scope: None,
            awake: Awake {
                at: Vec::new(),
                radius: f64::INFINITY,
            },
        }
    }
}

impl Awake {
    /// Whether fire at `p` is awake (always, with no focus and no camera).
    pub(crate) fn contains(&self, p: DVec3) -> bool {
        self.within(p, self.radius)
    }

    /// Whether `p` is far enough out to rest: beyond the awake range and a margin, so things
    /// at the edge don't flicker in and out.
    fn resting(&self, p: DVec3, hysteresis: f64) -> bool {
        !self.within(p, self.radius * (1.0 + hysteresis.max(0.0)))
    }

    fn within(&self, p: DVec3, radius: f64) -> bool {
        self.at.is_empty()
            || self
                .at
                .iter()
                .any(|f| DVec2::new(f.x - p.x, f.z - p.z).length() < radius)
    }
}

/// A light the fire wants this frame (world position, lumens, range).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireLightTarget {
    pub position: DVec3,
    pub lumens: f32,
    pub range: f32,
    pub seed: u32,
    /// Lights closer than this fold into one (a room's fire and the flames out of its window
    /// stay apart, on either side of the wall).
    pub merge_m: f32,
    /// How far across the flames it stands for spread, m: the light is at least half that in
    /// radius, so close by it lights as the flames do and not as a point (a grass front's
    /// light, a meter over the burnt ground, burnt a white spot into it and a bright ball into
    /// the fog). 0 keeps it as small as a fire of its heat (a hearth's, inside its firebox).
    pub size_m: f32,
}

/// Lights fires add to the scene (managed point-light entities).
#[derive(Resource, Debug, Clone, Default)]
pub struct FireLights {
    pub targets: Vec<FireLightTarget>,
    pub entities: Vec<Entity>,
    /// What each light entity shows now: it stays with one fire, and eases toward it.
    pub slots: Vec<LightSlot>,
}

/// One of the fire's point lights as drawn ([`sync_lights`]): it follows the same fire
/// from frame to frame and eases its brightness and place toward that fire's, so a light
/// never jumps to another fire or pops when the strongest fires change order.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LightSlot {
    pub position: DVec3,
    pub lumens: f32,
    pub range: f32,
    pub seed: u32,
    pub size_m: f32,
}

/// How fast a fire light's brightness follows its fire, s.
const LIGHT_EASE_S: f32 = 0.3;
/// How fast a fire light moves to where its fire's middle is now, s.
const LIGHT_MOVE_S: f32 = 0.5;

/// Marks a point light owned by the fire module.
#[derive(Component, Debug, Clone, Copy)]
pub struct FireLight {
    pub slot: usize,
}

/// Fuel for new cells: ground material, water, and fuel patches.
#[derive(Clone, Copy)]
pub struct WorldFuel<'a> {
    pub ground: &'a Ground,
    pub water: &'a Water,
    pub materials: &'a SurfaceMaterials,
    pub patches: &'a [PlacedPatch],
    pub ground_fuel: bool,
    /// Answer [`FuelSource::fuel_later`] on the async pool (in play; a manual clock or a
    /// test asks at once, so its steps stay the same on every run).
    pub later: bool,
}

impl FuelSource for WorldFuel<'_> {
    fn fuel_at(&mut self, p: DVec3) -> (CellFuel, f64) {
        self.fuel_of(p)
    }

    fn fuel_many(&mut self, points: &[DVec3], out: &mut Vec<(CellFuel, f64)>) {
        let start = out.len();
        out.resize(start + points.len(), (CellFuel::NONE, 0.0));
        let near = self.patches_near(points);
        let this = WorldFuel {
            patches: &near,
            ..*self
        };
        let this = &this;
        engine_core::tasks::par_chunks_mut(&mut out[start..], 64, |chunk, found| {
            for (k, f) in found.iter_mut().enumerate() {
                *f = this.fuel_of(points[chunk * 64 + k]);
            }
        });
    }

    fn fuel_later(&mut self, points: Vec<DVec3>) -> Option<FuelAnswer> {
        if !self.later {
            return None;
        }
        let pool = engine_core::tasks::AsyncComputeTaskPool::try_get()?;
        let (ground, water, materials) = (
            self.ground.clone(),
            self.water.clone(),
            self.materials.clone(),
        );
        let patches = self.patches_near(&points);
        let ground_fuel = self.ground_fuel;
        let answer = FuelAnswer::default();
        let slot = answer.clone();
        pool.spawn(async move {
            let mut fuel = WorldFuel {
                ground: &ground,
                water: &water,
                materials: &materials,
                patches: &patches,
                ground_fuel,
                later: false,
            };
            let mut found = Vec::with_capacity(points.len());
            fuel.fuel_many(&points, &mut found);
            let _ = slot.set(found);
        })
        .detach();
        Some(answer)
    }
}

impl WorldFuel<'_> {
    /// Only the patches that reach `points` (a tile's square), so each point tests a few.
    fn patches_near(&self, points: &[DVec3]) -> Vec<PlacedPatch> {
        let (lo, hi) = points.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(DVec2::new(p.x, p.z)), hi.max(DVec2::new(p.x, p.z))),
        );
        self.patches
            .iter()
            .filter(|pp| {
                let c = DVec2::new(pp.center.x, pp.center.z);
                let r = pp.radius() as f64;
                c.x + r >= lo.x && c.x - r <= hi.x && c.y + r >= lo.y && c.y - r <= hi.y
            })
            .copied()
            .collect()
    }

    fn fuel_of(&self, p: DVec3) -> (CellFuel, f64) {
        let Some(g) = self.ground.sample(p) else {
            return (CellFuel::NONE, p.y);
        };
        let at = DVec3::new(p.x, g.height, p.z);
        if let Some(w) = self.water.sample(at)
            && w.surface_height > g.height + 0.02
        {
            return (CellFuel::NONE, g.height);
        }
        if let Some(patch) = self.patches.iter().find(|pp| pp.contains(at)) {
            return (patch.patch.fuel(), g.height);
        }
        if self.ground_fuel {
            (
                CellFuel::from_material(self.materials.get(g.surface)),
                g.height,
            )
        } else {
            (CellFuel::NONE, g.height)
        }
    }
}

type PatchQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, FuelPatch>,
        Ref<'static, Transform>,
        Option<&'static GlobalTransform>,
        Option<&'static ChildOf>,
    ),
>;

/// Keep [`FirePatches`] in sync and refuel cells under patches that changed.
///
/// A patch counts as changed only if its fuel or where it lies did: one a world shift moved
/// (its `Transform` and its [`PlacedPatch`] both followed the shift) is not refueled.
#[allow(clippy::too_many_arguments)]
pub fn index_patches(
    q: PatchQuery,
    mut removed: RemovedComponents<FuelPatch>,
    mut patches: ResMut<FirePatches>,
    mut field: ResMut<FireField>,
    settings: Res<FireSettings>,
    ground: Res<Ground>,
    water: Res<Water>,
    materials: Res<SurfaceMaterials>,
) {
    let removed: Vec<Entity> = removed.read().collect();
    let stirred = q
        .iter()
        .any(|(_, p, t, _, _)| p.is_changed() || t.is_changed());
    if !stirred && removed.is_empty() {
        return;
    }
    let old = std::mem::take(&mut patches.list);
    let mut list: Vec<PlacedPatch> = q
        .iter()
        .map(|(entity, patch, t, gt, parent)| {
            let (center, rotation) = match (parent, gt) {
                (Some(_), Some(gt)) => (gt.translation(), gt.rotation()),
                _ => (t.translation, t.rotation),
            };
            let x = rotation * Vec3::X;
            let axis = Vec2::new(x.x, x.z).normalize_or(Vec2::X);
            PlacedPatch {
                entity,
                center,
                axis_x: axis,
                patch: *patch,
            }
        })
        .collect();
    let changed: Vec<Entity> = list
        .iter()
        .filter(|p| !old.iter().any(|o| o.entity == p.entity && o.same_as(p)))
        .map(|p| p.entity)
        .collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.patch.priority));
    patches.list = list;
    if changed.is_empty() && removed.is_empty() {
        return;
    }

    // Refuel where changed or removed patches were or are.
    let touched: Vec<PlacedPatch> = old
        .iter()
        .chain(patches.list.iter())
        .filter(|p| changed.contains(&p.entity) || removed.contains(&p.entity))
        .copied()
        .collect();
    if touched.is_empty() || field.tiles.is_empty() {
        return;
    }
    let mut min = DVec2::splat(f64::INFINITY);
    let mut max = DVec2::splat(f64::NEG_INFINITY);
    for p in &touched {
        let r = p.radius() as f64;
        min = min.min(DVec2::new(p.center.x - r, p.center.z - r));
        max = max.max(DVec2::new(p.center.x + r, p.center.z + r));
    }
    let mut fuel = WorldFuel {
        ground: &ground,
        water: &water,
        materials: &materials,
        patches: &patches.list,
        ground_fuel: settings.ground_fuel,
        later: false,
    };
    let contains = |p: DVec3| touched.iter().any(|t| t.contains(p));
    field.refuel(min, max, &contains, &mut fuel);
}

/// Whether the fire field has every tile under the square `reach` meters round `p`; the
/// missing ones are asked off the frame ([`FireField::ask_tiles`]), so a demo's jump ahead
/// can wait for its ground instead of making it in the middle of a frame.
pub(crate) fn ask_ground(world: &mut World, p: DVec3, reach: f32) -> bool {
    world.resource_scope(|world, mut field: Mut<FireField>| {
        let (Some(ground), Some(water), Some(materials), Some(patches), Some(settings)) = (
            world.get_resource::<Ground>(),
            world.get_resource::<Water>(),
            world.get_resource::<SurfaceMaterials>(),
            world.get_resource::<FirePatches>(),
            world.get_resource::<FireSettings>(),
        ) else {
            return true;
        };
        let mut fuel = WorldFuel {
            ground,
            water,
            materials,
            patches: &patches.list,
            ground_fuel: settings.ground_fuel,
            later: true,
        };
        field.land_grown();
        field.ask_tiles(p, reach, &mut fuel)
    })
}

/// Handle `IgniteRequest`, hot `WorldImpulse`s and API commands.
#[allow(clippy::too_many_arguments)]
pub fn handle_ignition(
    mut ignites: MessageReader<IgniteRequest>,
    mut impulses: MessageReader<WorldImpulse>,
    mut commands_queue: ResMut<FireCommands>,
    mut field: ResMut<FireField>,
    mut objects: Query<(&GlobalTransform, &mut Combustible, Option<&FlameShape>)>,
    patches: Res<FirePatches>,
    settings: Res<FireSettings>,
    ground: Res<Ground>,
    water: Res<Water>,
    materials: Res<SurfaceMaterials>,
    mut heat: ResMut<HeatField>,
    time: Res<Time>,
    clock: Res<FireClock>,
    rooms: Res<crate::rooms::RoomFires>,
    mut thrown: ResMut<crate::douse::Thrown>,
) {
    let mut events: Vec<FireCommand> = std::mem::take(&mut commands_queue.0);
    for r in ignites.read() {
        events.push(FireCommand::Ignite {
            at: r.position,
            radius: r.radius,
            temperature_c: r.temperature_c,
        });
    }
    for i in impulses.read() {
        if i.heat_c > 0.0 {
            events.push(FireCommand::Ignite {
                at: i.center,
                radius: i.radius * 0.4,
                temperature_c: i.heat_c,
            });
            heat.grid.modify_disc(i.center, i.radius * 0.5, i.heat_c);
        }
    }
    if events.is_empty() || !settings.enabled {
        return;
    }
    // In play, the ground under the tiles the commands need is asked off the frame, and each
    // command runs once its tiles are there: a new tile is a ground and water query per cell,
    // 1024 of them (the meadow demo's line of fire took 420 ms in one step on the session VM;
    // made two tiles a step, up to 69 ms). With a manual clock (tests, tours), and in a
    // demo's jump ahead (which must burn the same way every time), they are made at once and
    // every command runs now.
    let manual =
        matches!(time.source(), engine_core::time::TimeSource::Manual { .. }) || clock.fast_forward;
    let mut fuel = WorldFuel {
        ground: &ground,
        water: &water,
        materials: &materials,
        patches: &patches.list,
        ground_fuel: settings.ground_fuel,
        later: !manual,
    };
    field.land_grown();
    let cell = field.cell_m;
    let ready: Vec<bool> = events
        .iter()
        .map(|e| match e {
            FireCommand::Ignite { at, radius, .. } => {
                field.ask_tiles(*at, radius.max(cell * 0.5), &mut fuel)
            }
            FireCommand::Splash { at, radius, .. } => {
                field.ask_tiles(*at, radius.max(cell) * 1.6 + cell, &mut fuel)
            }
            _ => true,
        })
        .collect();
    let mut events = events.into_iter().zip(ready);
    while let Some((e, ready)) = events.next() {
        if !ready {
            // This one and everything after it, in order, once the ground has answered.
            commands_queue.0.push(e);
            commands_queue.0.extend(events.map(|(e, _)| e));
            break;
        }
        match e {
            FireCommand::Ignite {
                at,
                radius,
                temperature_c,
            } => {
                // Indoors it lights what is there, not the ground under the floorboards.
                if rooms.room_at(at).is_some() {
                } else if temperature_c >= 250.0 {
                    field.ignite(at, radius, &mut fuel);
                } else {
                    field.add_heat(at, radius, temperature_c * 600.0, &mut fuel);
                }
                for (gt, mut c, shape) in &mut objects {
                    let shape = shape
                        .copied()
                        .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
                    let d = shape.center(gt.translation()).distance(at) as f32;
                    if d <= radius + shape.radius + shape.height * 0.5 {
                        c.temperature_c = c.temperature_c.max(temperature_c);
                    }
                }
            }
            // Water runs next, in `douse::quench`.
            FireCommand::Extinguish { .. } | FireCommand::Douse { .. } => thrown.0.push(e),
            FireCommand::Splash {
                at,
                radius,
                kg,
                seed,
                lit,
            } => {
                field.splash(at, radius, kg, seed, lit, &mut fuel);
                // The fireball as the bottle bursts heats what it splashes.
                if lit {
                    for (gt, mut c, shape) in &mut objects {
                        let shape = shape
                            .copied()
                            .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
                        let d = shape.center(gt.translation()).distance(at) as f32;
                        if d <= radius + shape.radius {
                            c.temperature_c = c.temperature_c.max(700.0);
                        }
                    }
                }
            }
            FireCommand::Clear => {
                let cell = field.cell_m;
                let max_tiles = field.max_tiles;
                let origin = field.origin;
                *field = FireField::new(cell);
                field.max_tiles = max_tiles;
                field.origin = origin;
            }
        }
    }
}

trait HeatGridExt {
    fn modify_disc(&mut self, center: DVec3, radius: f32, heat_c: f32);
}

impl HeatGridExt for engine_world::Grid2<f32> {
    fn modify_disc(&mut self, center: DVec3, radius: f32, heat_c: f32) {
        let r = radius.max(self.cell);
        let lo = self.cell_at(center - DVec3::splat(r as f64));
        let hi = self.cell_at(center + DVec3::splat(r as f64));
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = IVec2::new(x, y);
                let cc = self.cell_center(c);
                let d = DVec2::new(cc.x - center.x, cc.y - center.z).length() as f32;
                if d > r {
                    continue;
                }
                if let Some(v) = self.get_mut(c) {
                    *v = v.max(heat_c * (1.0 - d / r));
                }
            }
        }
    }
}

/// Where fire is awake ([`FireClock`]): near the foci (or the cameras) only, within the
/// shared simulation range, or the fire's own radius if that is smaller. Its own small system,
/// so [`step_field`] reads no transforms and can run beside the physics step.
pub fn wake_fire(
    settings: Res<FireSettings>,
    mut clock: ResMut<FireClock>,
    focus: Res<FocusPoints>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    range: Option<Res<SimulationRange>>,
) {
    let awake = &mut clock.awake;
    awake.at.clear();
    awake.at.extend(focus.points.iter().copied());
    if awake.at.is_empty() {
        let cams = cameras
            .iter()
            .filter(|(c, _)| c.active)
            .map(|(_, t)| t.translation());
        awake.at.extend(cams);
    }
    let range_m = range.map_or(f64::INFINITY, |r| r.active_m);
    awake.radius = range_m.min(settings.sim_radius_m as f64);
}

/// Advance the fire field at `FireSettings::sim_hz` of world time, where [`wake_fire`] last
/// found it awake. It needs nothing from this physics step (only last step's world: wind,
/// weather, ground, wetness), so it runs in `SimSet::DuringPhysics`, beside physics.
#[allow(clippy::too_many_arguments)]
pub fn step_field(
    time: Res<Time>,
    settings: Res<FireSettings>,
    mut clock: ResMut<FireClock>,
    mut field: ResMut<FireField>,
    weather: Res<WeatherState>,
    wind: Res<WindField>,
    surface: Res<SurfaceLayers>,
    patches: Res<FirePatches>,
    ground: Res<Ground>,
    water: Res<Water>,
    materials: Res<SurfaceMaterials>,
) {
    clock.stepped = 0.0;
    if !settings.enabled {
        return;
    }
    let step = 1.0 / settings.sim_hz.clamp(1.0, 240.0);
    if clock.fast_forward {
        clock.acc = step;
    } else {
        clock.acc += time.delta_secs();
    }
    if clock.acc < step {
        return;
    }
    // One step of the accumulated time (bounded so a long hitch doesn't explode the step).
    let dt = clock.acc.min(step * 4.0);
    clock.acc = 0.0;
    clock.stepped = dt;
    field.max_tiles = settings.max_tiles as usize;
    field.new_tiles_per_step = settings.new_tiles_per_step.max(1) as usize;

    let awake = &clock.awake;
    let near = move |p: DVec3| awake.contains(p);
    let wind_fn = |p: DVec3| wind.sample(p);
    let wet_fn = |p: DVec3| {
        let s = surface.sample(p);
        (s.wetness + s.puddle_m * 20.0 + s.snow_m * 10.0).min(1.0)
    };
    let input = StepInput {
        dt,
        ambient_c: weather.temperature_c,
        rain_mm_h: if weather.is_raining() {
            weather.precipitation_mm_h
        } else {
            0.0
        },
        humidity: weather.humidity,
        wind: &wind_fn,
        wetness: &wet_fn,
        params: settings.spread(),
        near: Some(&near),
    };
    let mut fuel = WorldFuel {
        ground: &ground,
        water: &water,
        materials: &materials,
        patches: &patches.list,
        ground_fuel: settings.ground_fuel,
        // In play, the ground of tiles the fire walks into is asked off the frame.
        later: !matches!(time.source(), engine_core::time::TimeSource::Manual { .. }),
    };
    field.step(&input, &mut fuel);
    if field.steps.is_multiple_of(200) {
        field.prune();
    }
}

type ObjectQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static GlobalTransform,
        &'static mut Combustible,
        Option<&'static mut Burning>,
        Option<&'static FlameShape>,
        Option<&'static ContainedFire>,
        Option<&'static crate::objects::BurnTime>,
    ),
>;

/// Give each new [`Combustible`] fire's bookkeeping. On its own, unordered, so its
/// `Commands` apply at the end of the schedule instead of adding a sync point inside the fire
/// chain (`step_objects` then needs no `Commands`).
pub fn add_burning(
    mut commands: Commands,
    q: Query<Entity, (With<Combustible>, Without<Burning>)>,
) {
    for e in &q {
        commands.entity(e).insert(Burning::default());
    }
}

/// Heat, ignite and burn [`Combustible`] objects; let burning objects heat the ground.
#[allow(clippy::too_many_arguments)]
pub fn step_objects(
    clock: Res<FireClock>,
    settings: Res<FireSettings>,
    weather: Res<WeatherState>,
    mut field: ResMut<FireField>,
    mut q: ObjectQuery,
    patches: Res<FirePatches>,
    ground: Res<Ground>,
    water: Res<Water>,
    materials: Res<SurfaceMaterials>,
    rooms: Res<crate::rooms::RoomFires>,
) {
    let dt = clock.stepped;
    if dt <= 0.0 {
        return;
    }
    // Flames out of a building's doors and windows: they lick up its front and light what
    // hangs over them (eaves, signs, a cart left against the wall).
    let vent_flames: Vec<(DVec3, f32, f32)> = rooms
        .flames
        .iter()
        .map(|f| {
            let reach = f.height_m.max(0.5);
            (
                f.top + (f.out * 0.4 + Vec3::Y * reach * 0.5).as_dvec3(),
                f.hrr_w,
                reach,
            )
        })
        .collect();
    // Burning objects radiate to everything around them and heat what their flames touch.
    // Each with the room it burns in: walls stand between rooms, so a fire heats only what
    // shares its room (the rest it reaches through the room model's hot gas and openings).
    let sources: Vec<(Entity, DVec3, FlameShape, f32, Option<usize>)> = q
        .iter()
        .filter_map(|(e, gt, c, b, shape, ..)| {
            let b = b?;
            (b.hrr_w > 0.0 && clock.awake.contains(gt.translation())).then(|| {
                let shape = shape
                    .copied()
                    .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
                let room = rooms.room_at(shape.base(gt.translation()) + DVec3::Y * 0.05);
                (e, gt.translation(), shape, b.hrr_w, room)
            })
        })
        .collect();
    let rain = if weather.is_raining() {
        weather.precipitation_mm_h
    } else {
        0.0
    };
    let mut deposits: Vec<(DVec3, f32, f32)> = Vec::new();
    let scope = clock.scope.filter(|_| clock.fast_forward);
    for (entity, gt, mut c, b, shape, contained, burn_time) in &mut q {
        if let Some((origin, radius)) = scope
            && gt.translation().distance(origin) > radius
        {
            continue;
        }
        // Far from everyone it rests, burning or not, until someone comes back.
        if !clock.awake.contains(gt.translation()) {
            continue;
        }
        // `add_burning` gives it one at the end of the step it appears in.
        let Some(mut b) = b else {
            continue;
        };
        let shape = shape
            .copied()
            .unwrap_or_else(|| FlameShape::from_fuel(b.fuel0_kg.max(c.fuel_kg)));
        let pos = gt.translation();
        let center = shape.center(pos);
        let base = shape.base(pos);
        let mut flux = 0.0;
        let room_here = rooms.room_at(base + DVec3::Y * 0.05);
        if c.state != BurnState::Burning {
            // From the ground fire: strongest when the object stands in it.
            let ground_y = field
                .cell_at(base)
                .and_then(|_| ground.height(base))
                .unwrap_or(base.y);
            // Ground flames are a meter or two tall: their heat falls off fast above that, so
            // a grass fire chars a trunk but needs the trunk's own flames to reach a crown.
            let h = (base.y - ground_y).max(0.0) as f32;
            // A floor indoors is not the ground: no grass fire runs under the tables.
            if room_here.is_none() {
                let q_ground = field.heat_release_around(base, shape.radius + 0.75);
                flux += q_ground * settings.transfer / (1.0 + (h / 2.0).powi(4));
            }
            for (e, p, s, hrr, room) in &sources {
                if *e == entity || *room != room_here {
                    continue;
                }
                let d = s.center(*p).distance(center) as f32;
                flux += radiant_flux(*hrr, (d - shape.radius * 0.5).max(0.5));
                flux += s.flame_contact(*p, *hrr, &shape, pos);
            }
            for &(at, hrr, reach) in vent_flames.iter().filter(|_| room_here.is_none()) {
                let d = (at.distance(center) as f32 - shape.radius * 0.5).max(0.4);
                flux += radiant_flux(hrr, d);
                // In the flame: as a flame touching it (about 40 kW/m² at its edge).
                if d < reach * 0.6 {
                    flux += 40_000.0 * (1.0 - d / (reach * 0.6));
                }
            }
        }
        // Indoors: no rain, and the room's own fire (its hot gas round the object, the glow
        // of its smoke from above), at the room's pace.
        let mut ambient_c = weather.temperature_at_altitude(pos.y);
        let mut rain_here = rain;
        let mut dt_here = dt;
        if let Some(i) = room_here {
            let room = &rooms.rooms[i];
            rain_here = 0.0;
            dt_here = dt * room.pace;
            // Its top: about as far over its middle as its base is under it.
            let top = pos.y + (pos.y - base.y).max(0.15);
            if let Some((gas_c, room_flux)) = rooms.env_at(base + DVec3::Y * 0.05, top) {
                ambient_c = ambient_c.max(gas_c);
                if c.state != BurnState::Burning {
                    flux += room_flux;
                }
            }
        }
        let env = ObjectEnv {
            dt: dt_here,
            ambient_c,
            rain_mm_h: rain_here,
            flux_w_m2: flux,
            burn_secs: burn_time.map(|t| t.0),
        };
        let c = &mut *c;
        if let Some(contained) = contained {
            contained.tend(c, &b);
        }
        step_object(c, &mut b, &shape, &env);
        if b.hrr_w > 0.0 && contained.is_none() && room_here.is_none() {
            let r = shape.radius + 0.75;
            let w_m2 = b.hrr_w * 0.12 / (std::f32::consts::PI * r * r);
            deposits.push((base, r, w_m2));
        }
    }
    if !deposits.is_empty() {
        let mut fuel = WorldFuel {
            ground: &ground,
            water: &water,
            materials: &materials,
            patches: &patches.list,
            ground_fuel: settings.ground_fuel,
            later: false,
        };
        for (p, r, w) in deposits {
            field.add_external(p, r, w, &mut fuel);
        }
    }
}

/// Everything fire tells the world after a step: heat, scorch, smoke, updrafts, embers, lights.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn emit_outputs(
    mut clock: ResMut<FireClock>,
    settings: Res<FireSettings>,
    field: Res<FireField>,
    mut heat: ResMut<HeatField>,
    mut wind: ResMut<WindField>,
    mut smoke: MessageWriter<SmokeEmission>,
    mut embers: ResMut<Embers>,
    mut lights: ResMut<FireLights>,
    objects: Query<(
        &GlobalTransform,
        &Combustible,
        &Burning,
        Option<&FlameShape>,
        Option<&ContainedFire>,
        Option<&crate::hearth::Flue>,
    )>,
    diagnostics: Res<Metrics>,
    rooms: Res<crate::rooms::RoomFires>,
) {
    let dt = clock.stepped;
    if dt <= 0.0 {
        return;
    }
    let cell = field.cell_m;
    let area = cell * cell;

    // Heat fades where nothing keeps it up.
    let k = (-dt / 2.0).exp();
    for v in &mut heat.grid.data {
        if *v > 0.01 {
            *v *= k;
        } else {
            *v = 0.0;
        }
    }

    let mut light_candidates: Vec<FireLightTarget> = Vec::new();
    let mut gusts: Vec<(DVec3, f32)> = Vec::new();
    let mut new_embers: Vec<Ember> = Vec::new();
    let ember_budget = settings.max_embers.saturating_sub(embers.list.len() as u32) as usize;
    let clock = &mut *clock;
    let rng = &mut clock.rng;
    let mut emissions = 0u32;

    for tile in &field.tiles {
        if !tile.active && tile.burning == 0 {
            continue;
        }
        let origin = field.tile_origin(tile.key);
        let half = TILE as f64 * cell as f64 * 0.5;
        if !clock
            .awake
            .contains(DVec3::new(origin.x + half, 0.0, origin.y + half))
        {
            continue;
        }
        // 4×4-cell blocks: smoke, light and updraft per block.
        const B: i32 = 4;
        let mut tile_hrr = 0.0f64;
        let mut tile_centroid = DVec3::ZERO;
        let mut tile_sq = 0.0f64;
        for by in 0..TILE / B {
            for bx in 0..TILE / B {
                let mut hrr = 0.0f32;
                let mut consumed = 0.0f32;
                let mut glow = 0.0f32;
                let mut darkness = 0.0f32;
                let mut share = 0.0f32;
                let mut moisture = 0.0f32;
                let mut flame = 0.0f32;
                let mut weight_pos = DVec3::ZERO;
                let mut weight_sum = 0.0f64;
                let mut n = 0.0f32;
                for y in by * B..(by + 1) * B {
                    for x in bx * B..(bx + 1) * B {
                        let c = tile.cell(IVec2::new(x, y));
                        let p = DVec3::new(
                            origin.x + (x as f64 + 0.5) * cell as f64,
                            tile.base_y + c.ground_y as f64,
                            origin.y + (y as f64 + 0.5) * cell as f64,
                        );
                        // Heat to the shared field (scorch: `stamp_scorch`).
                        if c.temp > 1.0 {
                            heat.grid.modify_disc(p, cell * 0.5, c.temp);
                        }
                        if c.hrr <= 0.0 && c.glow <= 0.0 {
                            continue;
                        }
                        let b = c.kind.behavior();
                        hrr += c.hrr * area;
                        // (Weighed by how smoky the fuel burns: the smoke it gives.)
                        consumed += c.hrr * area
                            / (crate::field::HEAT_OF_COMBUSTION
                                * crate::field::COMBUSTION_EFFICIENCY)
                            * dt
                            * b.smoke_share;
                        glow += c.glow;
                        darkness += b.smoke_darkness;
                        share += b.smoke_share;
                        moisture += c.effective_moisture();
                        flame = flame.max(c.flame_length());
                        weight_pos += p * c.hrr.max(1.0) as f64;
                        weight_sum += c.hrr.max(1.0) as f64;
                        n += 1.0;
                        // Embers from flaming cells.
                        if settings.embers && c.is_burning() && new_embers.len() < ember_budget {
                            let expected = b.embers * settings.ember_rate * c.burn * area * dt;
                            if rng.f32() < expected {
                                new_embers.push(Ember {
                                    position: p + DVec3::Y * (c.flame_length() as f64 * 0.6),
                                    velocity: Vec3::new(
                                        rng.range(-0.5, 0.5),
                                        1.0,
                                        rng.range(-0.5, 0.5),
                                    ),
                                    heat: 1.0,
                                    age: 0.0,
                                    lift: rng.range(0.3, 2.5) * (0.5 + c.burn),
                                    size: rng.range(0.004, 0.02),
                                    life: rng.range(2.0, 7.0),
                                    ignites: true,
                                });
                            }
                        }
                    }
                }
                if n == 0.0 {
                    continue;
                }
                let pos = weight_pos / weight_sum;
                tile_hrr += hrr as f64;
                tile_centroid += pos * hrr as f64;
                tile_sq += pos.length_squared() * hrr as f64;
                // Smoke: flaming smoke rises hot; coals and wet fuel give whiter, cooler smoke.
                // Coals only wisp, grass coals least (by how smoky the fuel burns): they glow for
                // a minute after the flames, and more smoke than this, cool and low, lay over the
                // burnt ground behind a grass front as a bank the camera stood in.
                let moisture = moisture / n;
                let smolder = (glow / n) * 0.00006 * (share / n) * B as f32 * B as f32 * area * dt;
                let mass = consumed * settings.smoke_yield + smolder;
                if mass > 0.0 {
                    let steam = (moisture / 0.6).clamp(0.0, 1.0);
                    let darkness = (darkness / n) * (1.0 - 0.6 * steam);
                    let hot = (hrr / (B * B) as f32 / area / 300_000.0).clamp(0.0, 1.0);
                    smoke.write(SmokeEmission {
                        position: pos + DVec3::Y * (flame.max(0.3) as f64 * 0.8),
                        velocity: Vec3::Y * (1.0 + 4.0 * hot),
                        radius: B as f32 * cell * 0.6,
                        mass_kg: mass,
                        temperature_c: 120.0 + 450.0 * hot,
                        darkness,
                    });
                    emissions += 1;
                }
            }
        }
        if tile_hrr > 0.0 {
            let c = tile_centroid / tile_hrr;
            // How far the burning ground spreads round its middle (the chunks' RMS distance).
            let spread = (tile_sq / tile_hrr - c.length_squared()).max(0.0).sqrt() as f32;
            light_candidates.push(FireLightTarget {
                position: c + DVec3::Y * 1.2,
                lumens: (tile_hrr as f32 / 1000.0) * settings.light_lm_per_kw,
                range: 0.0,
                seed: (tile.key.x as u32).wrapping_mul(73856093)
                    ^ (tile.key.y as u32).wrapping_mul(19349663),
                merge_m: 10.0,
                size_m: (spread * 2.0).max(B as f32 * cell),
            });
            gusts.push((c, tile_hrr as f32));
        }
    }

    // Burning objects: smoke from the top of the flames, embers, light, updraft.
    for (gt, c, b, shape, contained, flue) in &objects {
        if b.hrr_w <= 0.0 && b.glow <= 0.0 || !clock.awake.contains(gt.translation()) {
            continue;
        }
        let shape = shape
            .copied()
            .unwrap_or_else(|| FlameShape::from_fuel(b.fuel0_kg));
        let center = shape.center(gt.translation());
        let top = shape.base(gt.translation()) + DVec3::Y * shape.height as f64;
        // Its heat to the shared field, as the ground fire's: what people feel and flee
        // (a hearth or a campfire, kept, does not alarm anyone).
        if contained.is_none() && b.intensity > 0.05 {
            heat.grid.modify_disc(
                shape.base(gt.translation()),
                shape.radius + 1.0,
                600.0 * b.intensity.min(1.0),
            );
        }
        // Small fires burn less completely (cool edges, logs smoldering where they leave the
        // flames), so a campfire or torch makes up to half as much again smoke per kg as a
        // bonfire. (More, and a campfire's smoke filled the air around it as a thick veil.)
        let small = 1.5 - 0.5 * ((b.fuel0_kg - 0.5) / 4.5).clamp(0.0, 1.0);
        let mass = b.consumed_kg * settings.smoke_yield * (1.0 + c.moisture) * small
            + b.glow * 0.0002 * shape.radius * dt;
        if mass > 0.0
            && let Some(flue) = flue
        {
            // Up the chimney: out of its top at the flue's draft, cooled on the way up, the
            // pale plume of a fire burning slow in a grate: its smoke and the tar and steam
            // that condense as it meets the evening air (`Flue::plume` of the wood burnt).
            smoke.write(SmokeEmission {
                position: gt.transform_point(flue.outlet.as_dvec3()),
                // (Mostly its heat lifts it: a jet pushed into a voxel or two of the smoke's
                // grid splashes out sideways and down round itself.)
                velocity: Vec3::Y * flue.draft_m_s * 0.25,
                radius: flue.radius_m,
                mass_kg: mass.max(b.consumed_kg * flue.plume),
                temperature_c: 60.0 + 120.0 * b.intensity.clamp(0.0, 1.0),
                darkness: 0.3,
            });
            emissions += 1;
        } else if mass > 0.0 {
            let hot = (b.intensity).clamp(0.0, 1.0);
            let room = rooms.room_at(center).map(|i| &rooms.rooms[i]);
            // Indoors its smoke joins the room's hot layer: as hot as the room's gas is (a
            // flashed-over room's, over 1000 °C, burns as it rolls: smoke.wgsl draws flames
            // in it).
            let layer_c = room.map_or(0.0, |r| r.layer_c(r.ambient_c) - r.ambient_c);
            smoke.write(SmokeEmission {
                position: if b.intensity > 0.0 { top } else { center },
                velocity: Vec3::Y * (1.0 + 4.0 * hot),
                radius: shape.radius.max(0.3),
                mass_kg: mass,
                temperature_c: (150.0 + 450.0 * hot).max(layer_c),
                // Indoors the fire is short of air and its smoke is black with soot (as out
                // of a burning room's windows).
                darkness: if room.is_some() && contained.is_none() {
                    0.85
                } else {
                    0.65 * (1.0 - 0.35 * (c.moisture / 0.6).clamp(0.0, 1.0))
                },
            });
            emissions += 1;
        }
        let indoors_here = rooms.room_at(center);
        if b.intensity > 0.0 {
            // A fire in a fireplace lights the room from the mouth of its firebox (its front,
            // −Z in its own frame): a point light inside the box burns its walls white and
            // outshines the flames, where the flames' own light falls off over their size.
            let lit_from = if flue.is_some() {
                gt.transform_point(DVec3::new(0.0, shape.height as f64 * 0.6, -0.45))
            } else {
                center
            };
            // (And its glowing walls and hearthstone throw into the room the light a fire in
            // the open sends back and sideways: about two and a half times as much.)
            let thrown = if flue.is_some() { 2.5 } else { 1.0 };
            light_candidates.push(FireLightTarget {
                position: lit_from,
                lumens: b.hrr_w / 1000.0 * settings.light_lm_per_kw * thrown,
                range: 0.0,
                seed: gt.translation().x.to_bits() as u32,
                merge_m: if indoors_here.is_some() { 2.5 } else { 10.0 },
                size_m: if flue.is_some() {
                    0.0
                } else {
                    shape.radius * 2.0
                },
            });
            gusts.push((center, b.hrr_w));
            if settings.embers && new_embers.len() < ember_budget {
                let expected = b.hrr_w / 1.0e6 * 6.0 * settings.ember_rate * dt;
                let mut n = expected.floor() as u32;
                if rng.f32() < expected.fract() {
                    n += 1;
                }
                for _ in 0..n.min(8) {
                    let o = rng.in_unit_disk() * shape.radius;
                    new_embers.push(Ember {
                        position: top
                            + DVec3::new(
                                o.x as f64,
                                -(rng.f32() * shape.height * 0.5) as f64,
                                o.y as f64,
                            ),
                        velocity: Vec3::new(rng.range(-1.0, 1.0), 2.0, rng.range(-1.0, 1.0)),
                        heat: 1.0,
                        age: 0.0,
                        lift: rng.range(1.0, 4.0),
                        size: rng.range(0.005, 0.03),
                        life: rng.range(3.0, 10.0),
                        // Indoors sparks fall on the floor: walls and the ceiling stop them.
                        ignites: contained.is_none() && indoors_here.is_none(),
                    });
                }
            }
        }
    }
    embers.list.extend(new_embers);

    // Buildings on fire: the glow of each burning room under its ceiling, flames and smoke
    // out of its doors and windows.
    for (k, r) in rooms.rooms.iter().enumerate() {
        if r.hrr_w > 20_000.0 || r.lining_burning > 0.02 {
            let c = (r.min + r.max) * 0.5;
            light_candidates.push(FireLightTarget {
                position: DVec3::new(c.x, r.ceiling_y - (r.height() as f64 * 0.35), c.z),
                lumens: r.hrr_w / 1000.0 * settings.light_lm_per_kw * 0.6,
                range: 0.0,
                seed: 0x9e37_79b9u32.wrapping_mul(k as u32 + 1),
                merge_m: 2.5,
                size_m: ((r.max.x - r.min.x).min(r.max.z - r.min.z) as f32 * 0.5).min(r.height()),
            });
        }
    }
    // A room's heat over its floor (the field is flat: every storey's over the same
    // ground), so whoever is in or beside a burning house feels it: its gas at head height
    // or, once it has flashed over, flames.
    for r in &rooms.rooms {
        let gas = r.gas_c_at(r.floor_y + 1.6) - r.ambient_c;
        let hot = if r.flashed_over && r.hrr_w > 0.0 {
            gas.max(600.0)
        } else {
            gas
        };
        if hot < 5.0 {
            continue;
        }
        let lo = heat.grid.cell_at(r.min);
        let hi = heat.grid.cell_at(r.max);
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = IVec2::new(x, y);
                let at = heat.grid.cell_center3(c, r.floor_y + 0.5);
                if !r.holds(at) {
                    continue;
                }
                if let Some(v) = heat.grid.get_mut(c) {
                    *v = v.max(hot);
                }
            }
        }
    }
    for (k, f) in rooms.flames.iter().enumerate() {
        heat.grid.modify_disc(
            f.top + (f.out * 0.5).as_dvec3(),
            f.height_m.max(0.5) + 1.0,
            500.0,
        );
        // Out in the flame, clear of the wall: a light hard against it would burn the
        // facade white. Most of a window flame's heat goes up with its gas, not out as light.
        let at = f.top + (f.out * 1.2 + Vec3::Y * f.height_m * 0.4).as_dvec3();
        light_candidates.push(FireLightTarget {
            position: at,
            lumens: f.hrr_w / 1000.0 * settings.light_lm_per_kw * 0.35,
            range: 0.0,
            seed: 0x85eb_ca6bu32.wrapping_mul(k as u32 + 7),
            merge_m: 2.5,
            size_m: (f.along.length() * 2.0).max(f.height_m * 0.5),
        });
        gusts.push((at, f.hrr_w));
    }
    for (v, flows) in rooms.vents.iter().zip(&rooms.flows) {
        for (dir, flow) in flows.iter().enumerate() {
            // Only what leaves the building: what pours into the next room stays in the
            // model (its layer) until it finds a way out.
            let (from, to, out) = if dir == 0 {
                (v.a, v.b, v.normal)
            } else {
                (v.b, v.a, -v.normal)
            };
            if from.is_none() || to.is_some() || flow.kg_s <= 0.0 {
                continue;
            }
            let (top, width) = match v.shape {
                crate::rooms::VentShape::Wall { soffit, width, .. } => (soffit, width),
                crate::rooms::VentShape::Floor { area } => (v.center.y, area.sqrt()),
            };
            let speed = (flow.kg_s / (1.2 * width.max(0.3) * 0.5)).clamp(0.5, 6.0);
            let out = Vec3::new(out.x, out.y.max(0.0), out.z).normalize_or_zero();
            // (Its soot: the smoke's mass as the rest of the fire counts it.)
            let mass = flow.soot_kg_s * dt;
            if mass <= 0.0 {
                continue;
            }
            // Out of a window in flames, the smoke leaves from the flame's tip: the flame
            // burns in front of it, not behind a curtain of its own smoke.
            let edge = DVec3::new(v.center.x, top, v.center.z);
            let lift = rooms
                .flames
                .iter()
                .find(|f| f.top.distance(edge) < 0.5)
                .map_or(-0.25, |f| f.height_m as f64 * 0.9);
            smoke.write(SmokeEmission {
                position: edge + DVec3::Y * lift + (out * 0.4).as_dvec3(),
                velocity: out * speed + Vec3::Y * 1.0,
                radius: (width * 0.5).clamp(0.3, 1.5),
                mass_kg: mass,
                temperature_c: flow.temperature_c,
                darkness: 0.85,
            });
            emissions += 1;
        }
    }

    // Fire plumes pull air up: a little every step, as much as a kick every quarter second
    // used to give, so the wind near a fire (which smoke and grass feel) rises and holds
    // steadily instead of jolting four times a second.
    gusts.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (p, hrr) in gusts.into_iter().take(12) {
        let share = (dt / 0.25).min(1.0);
        let strength = (hrr / 1.0e6).sqrt().clamp(0.0, 4.0) * 1.5 * share;
        if strength > 0.05 * share {
            wind.add_gust(p + DVec3::Y * 4.0, 6.0, strength, Some(Vec3::Y));
        }
    }

    // Lights: the strongest fires, spaced apart.
    light_candidates.sort_by(|a, b| b.lumens.total_cmp(&a.lumens));
    let mut chosen: Vec<FireLightTarget> = Vec::new();
    for c in light_candidates {
        if c.lumens < 50.0 {
            break;
        }
        if let Some(near) = chosen
            .iter_mut()
            .find(|o| o.position.distance(c.position) < o.merge_m.min(c.merge_m) as f64)
        {
            near.lumens += c.lumens;
            continue;
        }
        if chosen.len() < settings.max_lights as usize {
            chosen.push(c);
        }
    }
    for c in &mut chosen {
        c.lumens = c.lumens.min(1.5e6);
        c.range = (c.lumens.sqrt() * 0.12).clamp(8.0, 120.0);
    }
    lights.targets = chosen;

    diagnostics.set("fire.burning_m2", field.stats.burning_m2 as f64);
    diagnostics.set("fire.hrr_mw", field.stats.hrr_mw as f64);
    diagnostics.set("fire.tiles", field.stats.tiles as f64);
    diagnostics.set("fire.embers", embers.list.len() as f64);
    diagnostics.set("fire.smoke_emissions", emissions as f64);
}

/// What [`stamp_scorch`] last wrote: each tile's version and whether it had scorch, and the
/// field and surface frames it was written in.
#[derive(Default)]
pub struct ScorchStamps {
    tiles: std::collections::HashMap<IVec2, (u64, bool)>,
    frame: Option<(DVec2, DVec2)>,
}

/// Keep the shared surface's scorch ([`SurfaceLayers`], which the ground, walls and props
/// darken by) a copy of the field's, wherever and whenever it changes: a tile that changed is
/// written again whole, its unburnt cells too, so a meadow the fire demo reset loses its ash;
/// a tile that went away is cleared; and when the surface window follows the player, every
/// scorched tile is written into it again, so burnt ground is still burnt on the way back.
/// (Writing only burning tiles near someone, as before, left stale ash after a reset and lost
/// the ash for good once the window had moved past it.)
pub fn stamp_scorch(
    field: Res<FireField>,
    mut surface: ResMut<SurfaceLayers>,
    mut stamps: Local<ScorchStamps>,
) {
    let grid = &mut surface.grid;
    let frame = (field.origin, grid.origin);
    let size = field.tile_size();
    let mut redo: Vec<(DVec2, DVec2)> = Vec::new();
    match stamps.frame {
        // The field moved (a world shift): start again from a clean surface.
        Some((field_origin, _)) if field_origin != frame.0 => {
            for c in &mut grid.data {
                c.scorch = 0.0;
            }
            stamps.tiles.clear();
        }
        // The window followed the player: what it brought in is blank.
        Some((_, grid_origin)) if grid_origin != frame.1 => {
            for (version, scorched) in stamps.tiles.values_mut() {
                if *scorched {
                    *version = 0;
                }
            }
        }
        _ => {}
    }
    stamps.frame = Some(frame);
    // Tiles gone from the field since: clear where they were.
    stamps.tiles.retain(|key, (_, scorched)| {
        let keep = field.tile(*key).is_some();
        if !keep && *scorched {
            let o = field.tile_origin(*key);
            redo.push((o, o + DVec2::splat(size)));
        }
        keep
    });
    for tile in &field.tiles {
        let entry = stamps.tiles.entry(tile.key).or_insert((0, false));
        if entry.0 == tile.version {
            continue;
        }
        let scorched = tile.cells.iter().any(|c| c.scorch > 0.0);
        // A tile that never had scorch has nothing to write or clear.
        if scorched || entry.1 {
            let o = field.tile_origin(tile.key);
            redo.push((o, o + DVec2::splat(size)));
        }
        *entry = (tile.version, scorched);
    }
    for (min, max) in redo {
        stamp_area(&field, grid, min, max);
    }
}

/// Write the field's scorch into the surface cells over `min`..`max` (X/Z): each surface cell
/// takes the most scorched fire cell inside it, none for no tile.
fn stamp_area(
    field: &FireField,
    grid: &mut engine_world::Grid2<engine_world::SurfaceCell>,
    min: DVec2,
    max: DVec2,
) {
    let step = grid.cell as f64;
    let n = (step / field.cell_m as f64).round().max(1.0) as i32;
    let a = grid.cell_at(DVec3::new(min.x, 0.0, min.y));
    let b = grid.cell_at(DVec3::new(max.x - 1e-6, 0.0, max.y - 1e-6));
    let (w, h) = (grid.width as i32, grid.height as i32);
    if b.x < 0 || b.y < 0 || a.x >= w || a.y >= h {
        return;
    }
    for y in a.y.max(0)..=b.y.min(h - 1) {
        for x in a.x.max(0)..=b.x.min(w - 1) {
            let c = IVec2::new(x, y);
            let low = grid.origin + c.as_dvec2() * step;
            let mut scorch = 0.0f32;
            for j in 0..n {
                for i in 0..n {
                    let p = low + (DVec2::new(i as f64, j as f64) + 0.5) * (step / n as f64);
                    if let Some(f) = field.cell_at(DVec3::new(p.x, 0.0, p.y)) {
                        scorch = scorch.max(f.scorch);
                    }
                }
            }
            if let Some(s) = grid.get_mut(c) {
                s.scorch = scorch;
            }
        }
    }
}

/// Fly embers every fixed step and let hot landings try to start spot fires.
#[allow(clippy::too_many_arguments)]
pub fn step_embers(
    time: Res<Time>,
    settings: Res<FireSettings>,
    mut embers: ResMut<Embers>,
    mut clock: ResMut<FireClock>,
    wind: Res<WindField>,
    gravity: Res<Gravity>,
    ground: Res<Ground>,
    mut field: ResMut<FireField>,
    range: Option<Res<SimulationRange>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || embers.list.is_empty() && embers.landings.is_empty() {
        return;
    }
    // Embers that drifted out to where fire rests go out.
    let hysteresis = range.map_or(0.25, |r| r.hysteresis);
    embers
        .list
        .retain(|e| !clock.awake.resting(e.position, hysteresis));
    let g = gravity.at(embers.list.first().map(|e| e.position).unwrap_or_default());
    embers.step(dt, g, |p| wind.sample(p), |p| ground.height(p));
    let landings = std::mem::take(&mut embers.landings);
    for (p, heat) in landings {
        let Some(c) = field.cell_at(p).copied() else {
            continue;
        };
        if c.is_intact() && clock.rng.f32() < settings.spotting * heat * c.moisture_damping() {
            let mut none = |q: DVec3| (CellFuel::NONE, q.y);
            let r = field.cell_m * 0.6;
            field.ignite(p, r, &mut none);
        }
    }
}

/// Damage things standing in flames.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn apply_damage(
    mut clock: ResMut<FireClock>,
    settings: Res<FireSettings>,
    field: Res<FireField>,
    victims: Query<
        (Entity, &GlobalTransform, Option<&FireVulnerable>),
        Or<(With<FireVulnerable>, With<CharacterController>)>,
    >,
    objects: Query<(
        &GlobalTransform,
        &Burning,
        &Combustible,
        Option<&FlameShape>,
    )>,
    mut damage: MessageWriter<DamageEvent>,
    rooms: Res<crate::rooms::RoomFires>,
    flashes: Res<crate::rooms::DustFlashes>,
) {
    clock.damage_acc += clock.stepped;
    if clock.damage_acc < 0.25 {
        return;
    }
    let dt = clock.damage_acc;
    clock.damage_acc = 0.0;
    let flames: Vec<(DVec3, FlameShape, f32)> = objects
        .iter()
        .filter(|(_, b, ..)| b.intensity > 0.05)
        .map(|(gt, b, c, s)| {
            (
                gt.translation(),
                s.copied()
                    .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg)),
                b.intensity,
            )
        })
        .collect();
    for (entity, gt, vulnerable) in &victims {
        let p = gt.translation();
        let mut exposure = 0.0f32;
        if let Some(c) = field.cell_at(p)
            && c.is_burning()
        {
            exposure = c.burn;
        }
        for (pos, shape, intensity) in &flames {
            let base = shape.base(*pos);
            let d = DVec2::new(p.x - base.x, p.z - base.z).length() as f32;
            let h = (p.y - base.y) as f32;
            if d < shape.radius + 0.3 && h > -1.0 && h < shape.height {
                exposure = exposure.max(*intensity);
            }
        }
        // In a burning room: its hot smoke at head height (a person breathes and burns in
        // gas over about 120 °C; at 600 °C it is lethal in seconds).
        let head = p + DVec3::Y * 1.6;
        if let Some(i) = rooms.room_at(head) {
            let gas = rooms.rooms[i].gas_c_at(head.y.min(rooms.rooms[i].ceiling_y - 0.05));
            exposure = exposure.max(((gas - 120.0) / 480.0).clamp(0.0, 1.0));
        }
        // Caught in a flash of dust (a flour sack bursting in the flames): the fireball
        // engulfs whoever stands in it, worse than standing in a fire, for as long as it
        // lasts (Old Sorrel fighting behind her sacks).
        let mut source = None;
        for f in &flashes.0 {
            let d = (p + DVec3::Y * 0.9).distance(f.center) as f32;
            let inside = 1.0 - d / (f.radius * 1.15);
            if inside > 0.0 {
                let hit = 1.5 + 1.5 * inside.min(1.0);
                if hit > exposure {
                    exposure = hit;
                    source = f.source;
                }
            }
        }
        if exposure <= 0.0 {
            continue;
        }
        let scale = vulnerable.map(|v| v.scale).unwrap_or(1.0);
        damage.write(DamageEvent {
            target: entity,
            amount: settings.damage_per_second * exposure * scale * dt,
            kind: DamageKind::Fire,
            point: p,
            impulse: Vec3::ZERO,
            source,
        });
    }
}

/// Spawn, move and flicker the fire's point lights (every frame, for smooth flicker).
///
/// Each light keeps to one fire (the nearest it had), eases in, out and along with it, and
/// wavers as a flame's light does: at the rate its flames puff, about 1.5/√D a second for a
/// fire D across (Cetegen and Ahmed: some 2 Hz for a hearth, under 1 Hz for a burning
/// house), by some ±12 %. It stays where its fire is (see below).
pub fn sync_lights(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<FireSettings>,
    mut lights: ResMut<FireLights>,
    mut q: Query<(&FireLight, &mut Transform, &mut PointLight)>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let lights = &mut *lights;
    // Keep each light with its fire: strongest fires first, each to the nearest light that
    // was showing a fire close by; new fires take a dark light (or a new one) and fade in.
    let mut taken = vec![false; lights.slots.len()];
    let mut assigned: Vec<Option<usize>> = vec![None; lights.targets.len()];
    for (i, t) in lights.targets.iter().enumerate() {
        let reach = (t.merge_m as f64).max(2.0);
        assigned[i] = lights
            .slots
            .iter()
            .enumerate()
            .filter(|(k, sl)| !taken[*k] && sl.lumens > 0.0)
            .map(|(k, sl)| (k, sl.position.distance(t.position)))
            .filter(|(_, d)| *d < reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k);
        if let Some(k) = assigned[i] {
            taken[k] = true;
        }
    }
    let cap = (settings.max_lights as usize * 2).max(1);
    for (i, t) in lights.targets.iter().enumerate() {
        if assigned[i].is_some() {
            continue;
        }
        let free = (0..lights.slots.len()).find(|&k| !taken[k] && lights.slots[k].lumens <= 0.0);
        let k = match free {
            Some(k) => k,
            None if lights.slots.len() < cap => {
                lights.slots.push(LightSlot::default());
                taken.push(false);
                lights.slots.len() - 1
            }
            None => continue,
        };
        lights.slots[k] = LightSlot {
            position: t.position,
            lumens: 0.0,
            range: t.range,
            seed: t.seed,
            size_m: t.size_m,
        };
        taken[k] = true;
        assigned[i] = Some(k);
    }
    let ease = 1.0 - (-dt / LIGHT_EASE_S).exp();
    let follow = 1.0 - (-dt / LIGHT_MOVE_S).exp() as f64;
    let mut showing = vec![false; lights.slots.len()];
    for (t, k) in lights.targets.iter().zip(&assigned) {
        let Some(k) = *k else { continue };
        let sl = &mut lights.slots[k];
        showing[k] = true;
        sl.lumens += (t.lumens - sl.lumens) * ease;
        sl.position += (t.position - sl.position) * follow;
        sl.size_m += (t.size_m - sl.size_m) * ease;
        sl.range = sl.range.max(t.range) + (t.range - sl.range.max(t.range)) * ease;
    }
    for (sl, on) in lights.slots.iter_mut().zip(&showing) {
        if !on {
            sl.lumens *= 1.0 - ease;
            if sl.lumens < 1.0 {
                sl.lumens = 0.0;
            }
        }
    }
    while lights.entities.len() < lights.slots.len() {
        let slot = lights.entities.len();
        let e = commands
            .spawn((
                Name::new(format!("Fire light {slot}")),
                FireLight { slot },
                Transform::default(),
                PointLight {
                    color: [1.0, 0.55, 0.22],
                    intensity_lm: 0.0,
                    range: 10.0,
                    radius: 0.5,
                },
            ))
            .id();
        lights.entities.push(e);
    }
    let t = time.elapsed_secs_f64();
    let lm_per_kw = settings.light_lm_per_kw.max(1e-3);
    for (light, mut transform, mut point) in &mut q {
        match lights.slots.get(light.slot) {
            Some(sl) if sl.lumens > 0.0 => {
                // The fire's size from its heat (a flame about as tall as wide: Q* near 1).
                let kw = sl.lumens / lm_per_kw;
                let across = (kw / 1100.0).powf(0.4).clamp(0.2, 20.0);
                let hz = (1.5 / across.sqrt()).clamp(0.5, 3.0) as f64;
                let s = (sl.seed % 10_000) as f64 * 0.37;
                let n = engine_core::math::noise::perlin2(t * hz + s, s * 3.0, 7) * 0.7
                    + engine_core::math::noise::perlin2(t * hz * 2.7 + s, s, 11) * 0.3;
                let flicker = 0.82 * (1.0 + 0.25 * n).clamp(0.7, 1.3);
                // It stays put: the flames' wander is in their own drawing, and a point light
                // that moves even a centimetre redraws its shadows with dark blotches for a
                // frame or two.
                transform.translation = sl.position;
                point.intensity_lm = sl.lumens * flicker;
                point.range = sl.range;
                // As big as the flames that give it (a light wider than a firebox's mouth
                // would reach into its jambs and lintel).
                point.radius = (across * 0.5).max(sl.size_m * 0.5).clamp(0.08, 4.0);
            }
            _ => point.intensity_lm = 0.0,
        }
    }
}

/// Darken and shrink [`Charring`] props as they burn.
#[allow(clippy::type_complexity)]
pub fn apply_charring(
    mut commands: Commands,
    fresh: Query<
        (
            Entity,
            &engine_render::MeshRenderer,
            &Transform,
            Has<crate::rooms::RoomLining>,
        ),
        (With<Charring>, Without<CharBase>),
    >,
    mut q: Query<
        (
            &Burning,
            &Charring,
            &CharBase,
            &mut engine_render::MeshRenderer,
            &mut Transform,
            Has<crate::rooms::RoomLining>,
            Has<crate::props::Foliage>,
        ),
        Changed<Burning>,
    >,
    mut images: Option<ResMut<engine_assets::Assets<engine_render::Image>>>,
) {
    for (e, r, t, lining) in &fresh {
        if lining {
            // Start making the charred boards now, long before any wall chars.
            let _ = images.as_deref_mut().and_then(crate::props::char_boards);
        }
        if let engine_render::MaterialRef::Inline(m) = &r.material {
            commands.entity(e).insert(CharBase {
                material: *m,
                scale: t.scale,
            });
        }
    }
    for (b, charring, base, mut renderer, mut t, lining, foliage) in &mut q {
        // Quantized so a burning forest shares a handful of materials.
        let level = (charring.surface(b) * 8.0).round() / 8.0;
        let glow = (b.glow.max(b.intensity) * 4.0).round() / 4.0;
        // A room's boards, once well charred: black alligator char whose cracks and board
        // joints glow, not a wall glowing evenly all over.
        // Anything else solid, once well charred, turns to black alligator char glowing in
        // its cracks (a glowing log is black with orange seams). Leaves don't: they shrivel
        // and burn away ([`crate::props::burn_foliage`]).
        let boards = if lining && level >= 0.5 {
            images.as_deref_mut().and_then(crate::props::char_boards)
        } else if !lining && !foliage && level >= 0.5 {
            images.as_deref_mut().and_then(crate::props::char_cracks)
        } else {
            None
        };
        if !lining && !foliage && level > 0.0 {
            // Start making the char now, before anything is charred enough to need it.
            let _ = images.as_deref_mut().and_then(crate::props::char_cracks);
        }
        let mut m = base.material;
        if let Some(set) = boards {
            m = crate::props::textured(&set);
            m.mapping = engine_render::TextureMapping::TriplanarWorld;
            m.texture_scale = if lining { 2.0 } else { 1.0 };
            if glow > 0.0 {
                m.emissive = [1.0, 0.3, 0.06];
                // (Seams on a log or a bale are finer and fewer than a burnt-through wall's.)
                m.emissive_strength = if lining { 110.0 } else { 45.0 } * glow;
            } else {
                m.emissive_strength = 0.0;
            }
        } else {
            for i in 0..3 {
                m.base_color[i] += (charring.char_color[i] - m.base_color[i]) * level;
            }
            m.perceptual_roughness = m.perceptual_roughness.max(0.85 * level);
            // Before the char texture: an even, faint glow only (a whole surface glowing at
            // coal brightness read as a lamp at night: white-hot trees and bales).
            if glow > 0.0 && level > 0.2 && !foliage {
                m.emissive = [1.0, 0.28, 0.05];
                m.emissive_strength = 12.0 * glow * level;
            } else {
                m.emissive_strength = 0.0;
            }
        }
        let next = engine_render::MaterialRef::Inline(m);
        if renderer.material != next {
            renderer.material = next;
        }
        let s = 1.0 - charring.shrink * b.char;
        let scale = base.scale * s.max(0.05);
        if t.scale != scale {
            t.scale = scale;
        }
    }
}

/// Original look of a [`Charring`] prop.
#[derive(Component, Debug, Clone, Copy)]
pub struct CharBase {
    pub material: engine_render::StandardMaterial,
    pub scale: Vec3,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_override_ground_fuel() {
        let ground = Ground::default();
        let water = Water::default();
        let materials = SurfaceMaterials::default();
        let patch = PlacedPatch {
            entity: Entity::PLACEHOLDER,
            center: DVec3::new(10.0, 0.0, 0.0),
            axis_x: Vec2::X,
            patch: FuelPatch::firebreak(crate::fuel::PatchShape::Disc { radius: 2.0 }),
        };
        let patches = [patch];
        let mut fuel = WorldFuel {
            ground: &ground,
            water: &water,
            materials: &materials,
            patches: &patches,
            ground_fuel: true,
            later: false,
        };
        // The default ground is grass everywhere…
        assert!(fuel.fuel_at(DVec3::new(0.0, 5.0, 0.0)).0.burns());
        // …except in the firebreak.
        assert!(!fuel.fuel_at(DVec3::new(10.5, 5.0, 0.0)).0.burns());
    }

    /// Playtest: burnt ground lost its ash once the player walked away, and a reset meadow
    /// kept the old fire's ash.
    #[test]
    fn the_ground_keeps_the_fields_scorch_wherever_the_player_goes() {
        let mut world = World::new();
        let mut field = FireField::new(0.5);
        let mut fuel = |_: DVec3| (CellFuel::NONE, 0.0);
        let i = field.ensure_tile(IVec2::ZERO, 0.0, &mut fuel).unwrap();
        // A burnt patch 2 m across, at 4..6 m.
        for y in 8..12 {
            for x in 8..12 {
                field.tiles[i].cell_mut(IVec2::new(x, y)).scorch = 1.0;
            }
        }
        field.tiles[i].version += 1;
        world.insert_resource(field);
        world.insert_resource(SurfaceLayers::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(stamp_scorch);
        let ash = |world: &World, x: f64| {
            world
                .resource::<SurfaceLayers>()
                .sample(DVec3::new(x, 0.0, 5.0))
                .scorch
        };

        schedule.run(&mut world);
        assert!(ash(&world, 5.0) > 0.9, "the burnt patch is ash");
        assert_eq!(ash(&world, 8.0), 0.0, "and the grass beside it isn't");

        // The player walks 1 km off and back: the window drops the patch, then brings it back.
        world
            .resource_mut::<SurfaceLayers>()
            .grid
            .recenter(DVec2::new(1000.0, 0.0));
        schedule.run(&mut world);
        world
            .resource_mut::<SurfaceLayers>()
            .grid
            .recenter(DVec2::ZERO);
        schedule.run(&mut world);
        assert!(ash(&world, 5.0) > 0.9, "still ash on the way back");

        // The demo resets the meadow: the ash goes.
        {
            let mut field = world.resource_mut::<FireField>();
            for c in &mut field.tiles[0].cells {
                c.scorch = 0.0;
            }
            field.tiles[0].version += 1;
        }
        schedule.run(&mut world);
        assert_eq!(ash(&world, 5.0), 0.0, "a reset meadow has no ash");
    }
}
