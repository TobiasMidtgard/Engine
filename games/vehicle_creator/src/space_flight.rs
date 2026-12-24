//! Space flight: a rocket or spaceship flown from the test ground leaves on the real-scale
//! Earth, with the real Moon (and the Sun and planets) on their orbits, so one flight can go
//! from the pad to orbit, out to the Moon and down onto it.
//!
//! The test ground itself becomes the launch site: when a space flight starts, the solar
//! system is spawned with the field set into Earth's terrain at [`SITE_LAT_DEG`],
//! [`SITE_LON_DEG`] (a flat pad as wide as the field, a little under its grass), the Moon gets
//! its own terrain, and the hangar's sun is handed to the space module (it then shines from
//! the real Sun). The flat country ring round the field, which stops 90 km out and does not
//! curve with a planet, is put away for the flight. Gravity, the air, the sky and the clock
//! come from the space module; the world re-anchors under the ship (floating origin) and
//! turns with Earth near it, and with the Moon there.
//!
//! When the flight ends the world goes back to its home frame (the space module puts back
//! what it left on Earth, the hangar and the field, where they were), and only then are the
//! bodies taken away and the test ground's own sun, air and gravity restored.

use std::sync::Arc;

use engine::prelude::*;
use engine::world::{Atmospheres, Gravity, Ground, GroundQuery, GroundSample, SimulationFocus};
use engine_space::{Parked, SpaceClock, SpaceFrame, SpaceState, StarLight};
use engine_terrain::{FlatPad, PlanetTerrain, TerrainCutout};
use engine_vehicles::craft::CraftKind;

use crate::ground;

/// Where the test ground lies on Earth: a coastal plain at the latitude of Cape Canaveral,
/// so a rocket launched due east flies into a plane the Moon's orbit crosses (the Moon is
/// never more than about 28.6° from the equator).
pub const SITE_LAT_DEG: f64 = 28.5;
pub const SITE_LON_DEG: f64 = -80.6;
/// How far under the field's grass Earth's terrain lies at the site, m: the field's own
/// ground (meshes and colliders) is what the craft stands and rolls on.
const PAD_SINK_M: f64 = 0.3;
/// The terrain's flat pad: out past the field's corners (it is 6 km square), then blending
/// into the coastal plain.
const PAD_RADIUS_M: f64 = 4_400.0;
const PAD_BLEND_M: f64 = 9_000.0;
/// Half the field's side, m (the field's ground answers inside it, the terrain beyond).
const FIELD_HALF_M: f64 = 3_000.0;
/// The clock a space flight starts at: day 10 042 after 2000-01-01 (late June 2027), with
/// the sun at about half past nine in the morning over the site.
const START_DAY: f64 = 10_042.0;
const START_LOCAL_HOURS: f64 = 9.5;
/// The flight starts this long before its launch window, s.
const LAUNCH_LEAD_S: f64 = 10.0;
/// The field's grass and wild plants go above this altitude and come back below the lower
/// one, m.
const FOLIAGE_OFF_M: f64 = 3_000.0;
const FOLIAGE_ON_M: f64 = 2_000.0;
/// Above this altitude the focus ship floats in no water, m.
const WATER_REACH_M: f64 = 20_000.0;

/// Does this kind of craft fly from the pad on the real Earth?
pub fn is_space_kind(kind: CraftKind) -> bool {
    matches!(kind, CraftKind::Rocket | CraftKind::Spaceship)
}

/// What the test ground had before a space flight, put back after it.
struct Saved {
    gravity: Gravity,
    atmosphere: Option<engine::render::Atmosphere>,
    air: Option<Atmospheres>,
    sun: Option<(Entity, Transform, DirectionalLight)>,
    clock: SpaceClock,
    aerial_table: Option<bool>,
}

/// Where a space flight stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Off,
    /// The solar system is out and the world follows the ship.
    On,
    /// The flight ended; the world is on its way back to its home frame (frames waited).
    Leaving(u32),
}

/// The space flight under way, if any.
/// What [`foliage_near_ground`] put away: the biome map (grass and wild plants) and whether
/// the near and far woods were on.
struct FoliageAway {
    biomes: Option<engine::world::BiomeMap>,
    near: bool,
    far: bool,
}

#[derive(Resource, Default)]
pub struct SpaceFlight {
    pub phase: Phase,
    /// The bodies spawned for the flight (the Sun, planets, moons and stars).
    bodies: Vec<Entity>,
    pub earth: Option<Entity>,
    pub moon: Option<Entity>,
    saved: Option<Saved>,
    /// The field's foliage while it is put away, the craft high up or away from Earth (see
    /// [`foliage_near_ground`]).
    foliage: Option<FoliageAway>,
}

impl SpaceFlight {
    pub fn on(&self) -> bool {
        self.phase == Phase::On
    }
}

/// The flat country ring round the field (see `country`): put away during space flight.
#[derive(Component)]
pub struct CountryRing;

/// Bring out the solar system with the test ground set into Earth at the site, before a
/// space flight's craft is spawned on the pad.
pub fn enter(world: &mut World) {
    if world.resource::<SpaceFlight>().phase != Phase::Off {
        // Still on the way home from the last one: finish that first.
        finish(world);
    }
    let saved = Saved {
        gravity: world.resource::<Gravity>().clone(),
        atmosphere: world.get_resource::<engine::render::Atmosphere>().cloned(),
        air: world.get_resource::<Atmospheres>().cloned(),
        sun: {
            let mut q = world
                .query_filtered::<(Entity, &Transform, &DirectionalLight), Without<StarLight>>();
            q.iter(world).next().map(|(e, t, l)| (e, *t, *l))
        },
        clock: *world.resource::<SpaceClock>(),
        aerial_table: world
            .get_resource::<engine::render::RenderSettings>()
            .map(|s| s.aerial_table),
    };
    // The site's pad: the field set a little under its grass, the sea 14 km east.
    let pad = site_pad();
    *world.resource_mut::<SpaceFrame>() = SpaceFrame {
        anchor: "Earth".into(),
        home_lat_deg: SITE_LAT_DEG,
        home_lon_deg: SITE_LON_DEG,
        home_height_m: pad.height_m + PAD_SINK_M,
        ..SpaceFrame::default()
    };
    world.remove_resource::<engine_space::HomeFrame>();
    {
        let mut clock = world.resource_mut::<SpaceClock>();
        clock.seconds = start_clock();
        clock.warp = 1.0;
        clock.paused = false;
    }
    let bodies = {
        let mut commands = world.commands();
        engine_space::demo::spawn_solar_system(&mut commands)
    };
    world.flush();
    // Start at a launch window: a rocket launched due east now flies in a plane that holds
    // where the Moon will be when it gets there (in daylight at the site).
    {
        let mut q = world.query::<&engine_space::CelestialBody>();
        let list: Vec<engine_space::CelestialBody> = q.iter(world).cloned().collect();
        if let Some(w) = crate::moon_pilot::daylight_window(&list, start_clock()) {
            world.resource_mut::<SpaceClock>().seconds = w - LAUNCH_LEAD_S;
        }
    }
    let earth = bodies.get("Earth").copied();
    let moon = bodies.get("Moon").copied();
    if let Some(e) = earth {
        let terrain = PlanetTerrain::earthlike(11)
            .with_radius(6_371_000.0)
            .with_pad(pad);
        let tf = terrain.home_transform(pad);
        world.entity_mut(e).insert((
            Name::new("Earth"),
            tf,
            terrain,
            engine_space::look::GroundDrawn,
        ));
    }
    if let Some(m) = moon {
        world.entity_mut(m).insert((
            Name::new("Moon"),
            PlanetTerrain::moon(7).with_radius(1_737_400.0),
        ));
    }
    // The harbour basin is cut out of Earth's terrain (its floor is under the field's level).
    let (c, h) = (ground::BASIN_CENTER, ground::BASIN_HALF);
    world.spawn((
        Name::new("basin cutout"),
        CutoutOfFlight,
        Transform::from_xyz(c.x as f64, -6.0, c.y as f64),
        TerrainCutout {
            half_extents: Vec3::new(h.x + 6.0, 8.0, h.y + 6.0),
        },
    ));
    // The hangar's sun shines from the real Sun.
    if let Some((sun, ..)) = &saved.sun {
        world.entity_mut(*sun).insert(StarLight::default());
    }
    // The country ring is flat and ends 90 km out: Earth's terrain takes over beyond the
    // field. Out of sight and far under the ground, with its collider.
    let mut q = world.query_filtered::<(&mut Transform, &mut MeshRenderer), With<CountryRing>>();
    for (mut t, mut r) in q.iter_mut(world) {
        t.translation.y = -20_000.0;
        r.visible = false;
    }
    let mut flight = world.resource_mut::<SpaceFlight>();
    flight.bodies = bodies.values().copied().collect();
    flight.earth = earth;
    flight.moon = moon;
    flight.saved = Some(saved);
    flight.phase = Phase::On;
}

/// The cutout of the basin from Earth's terrain, removed with the flight.
#[derive(Component)]
struct CutoutOfFlight;

/// The flight's craft: the space module keeps the world round it.
pub fn focus(world: &mut World, body: Entity) {
    world.entity_mut(body).insert(SimulationFocus::default());
}

/// End a space flight: the world goes home first (see [`leave_system`]).
pub fn leave(world: &mut World) {
    if world.resource::<SpaceFlight>().phase != Phase::On {
        return;
    }
    let at_home = world.resource::<SpaceState>().at_home;
    if !at_home {
        engine_space::travel_home(world, 0.0);
    }
    {
        let mut clock = world.resource_mut::<SpaceClock>();
        clock.warp = 1.0;
    }
    world.resource_mut::<SpaceFlight>().phase = Phase::Leaving(0);
}

/// Waits for the world to be back in its home frame after a space flight, then takes the
/// bodies away and gives the test ground its own sun, air and gravity back.
pub fn leave_system(world: &mut World) {
    let Phase::Leaving(n) = world.resource::<SpaceFlight>().phase else {
        return;
    };
    let home = world.resource::<SpaceState>().at_home
        && world
            .resource::<Parked>()
            .bodies
            .get("Earth")
            .is_none_or(|l| l.is_empty());
    // A few frames for the trip home's shift to land; give up waiting after two seconds'
    // worth (nothing was left anywhere else).
    if (home && n >= 2) || n > 120 {
        finish(world);
    } else {
        world.resource_mut::<SpaceFlight>().phase = Phase::Leaving(n + 1);
    }
}

fn finish(world: &mut World) {
    let (bodies, saved) = {
        let mut f = world.resource_mut::<SpaceFlight>();
        f.phase = Phase::Off;
        f.earth = None;
        f.moon = None;
        (std::mem::take(&mut f.bodies), f.saved.take())
    };
    for e in bodies {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    let mut q = world.query_filtered::<Entity, With<CutoutOfFlight>>();
    let cut: Vec<Entity> = q.iter(world).collect();
    for e in cut {
        world.despawn(e);
    }
    let mut q = world.query_filtered::<(&mut Transform, &mut MeshRenderer), With<CountryRing>>();
    for (mut t, mut r) in q.iter_mut(world) {
        t.translation = DVec3::ZERO;
        t.rotation = Quat::IDENTITY;
        r.visible = true;
    }
    world.resource_mut::<Parked>().bodies.clear();
    world.remove_resource::<engine_space::HomeFrame>();
    *world.resource_mut::<SpaceFrame>() = SpaceFrame::default();
    if let Some(s) = saved {
        *world.resource_mut::<Gravity>() = s.gravity;
        if let Some(a) = s.atmosphere {
            world.insert_resource(a);
        }
        if let Some(a) = s.air {
            world.insert_resource(a);
        }
        if let Some((e, t, l)) = s.sun
            && let Ok(mut em) = world.get_entity_mut(e)
        {
            em.remove::<StarLight>();
            em.insert((t, l));
        }
        *world.resource_mut::<SpaceClock>() = s.clock;
        if let (Some(v), Some(mut rs)) = (
            s.aerial_table,
            world.get_resource_mut::<engine::render::RenderSettings>(),
        ) {
            rs.aerial_table = v;
        }
    }
    // The field's own ground and woods: the terrain module puts back what it found when its
    // terrains go, but only once it sees them gone; set them now so nothing in between
    // samples the last of Earth.
    crate::country::reinstall_ground(world);
    foliage_back(world);
    let mut settings = world.resource_mut::<engine_physics::PhysicsSettings>();
    settings.buoyancy = true;
}

/// The site's pad on Earth's terrain.
pub fn site_pad() -> FlatPad {
    FlatPad {
        lat_deg: SITE_LAT_DEG,
        lon_deg: SITE_LON_DEG,
        radius_m: PAD_RADIUS_M,
        blend_m: PAD_BLEND_M,
        height_m: 8.0,
        mountains: 0.0,
        sea_azimuth_deg: 95.0,
        sea_distance_m: 14_000.0,
        ..FlatPad::default()
    }
}

/// Space clock seconds for the start of a flight (see [`START_DAY`]).
pub fn start_clock() -> f64 {
    // Clock zero is 2000-01-01 12:00 UT, noon at 0° E; the site's solar time runs
    // longitude / 15 hours ahead of that.
    let ut_h = START_LOCAL_HOURS - SITE_LON_DEG / 15.0;
    START_DAY * 86_400.0 + (ut_h - 12.0) * 3_600.0
}

/// The world's ground during a space flight: the field's own (level at y = 0) inside it, in
/// the home frame; Earth's terrain elsewhere, but only on the planet's upper side as the
/// world sees it (a planet's terrain answers the radial surface point, which on the far side
/// of the globe lies above anything there, and physics holds a body under its ground as
/// lost); nothing at all where no terrain answers.
struct FlightGround {
    terrain: Option<Arc<dyn GroundQuery>>,
    /// The field: a square at the world origin, while the world is in its home frame.
    field: bool,
}

impl GroundQuery for FlightGround {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        if self.field && p.x.abs() < FIELD_HALF_M && p.z.abs() < FIELD_HALF_M && p.y > -500.0 {
            return Some(GroundSample {
                height: 0.0,
                normal: Vec3::Y,
                surface: Default::default(),
            });
        }
        self.terrain
            .as_ref()?
            .sample(p)
            .filter(|s| s.normal.y >= 0.5 && p.y - s.height < 2_000_000.0)
    }

    fn height(&self, p: DVec3) -> Option<f64> {
        self.sample(p).map(|s| s.height)
    }
}

/// Is `g` the flat default ground (the plane at y = 0 everywhere)?
fn is_flat_default(g: &dyn GroundQuery) -> bool {
    [
        DVec3::new(1e15, -1e15, 3e14),
        DVec3::new(-2e14, 5e14, -1e15),
    ]
    .into_iter()
    .all(|p| {
        g.sample(p)
            .is_some_and(|s| s.height == 0.0 && s.normal == Vec3::Y)
    })
}

/// What [`keep_ground`] installed last: its ground's address, whether the field answered,
/// and the planet ground it wraps.
#[derive(Default)]
pub struct KeptGround {
    ours: usize,
    field: bool,
    terrain: Option<Arc<dyn GroundQuery>>,
}

/// Keeps the world's ground right during a space flight as the terrain module installs its
/// planets' ground (see [`FlightGround`]).
pub fn keep_ground(
    flight: Res<SpaceFlight>,
    space: Res<SpaceState>,
    mut ground: ResMut<Ground>,
    mut kept: Local<KeptGround>,
) {
    if !flight.on() {
        *kept = KeptGround::default();
        return;
    }
    let at = Arc::as_ptr(&ground.bypass_change_detection().0) as *const () as usize;
    let field = space.at_home;
    if at == kept.ours && field == kept.field {
        return;
    }
    if at != kept.ours {
        // The terrain module put a new ground in (or the flat default, far from planets).
        let inner = ground.0.clone();
        kept.terrain = (!is_flat_default(inner.as_ref())).then_some(inner);
    }
    ground.0 = Arc::new(FlightGround {
        terrain: kept.terrain.clone(),
        field,
    });
    kept.ours = Arc::as_ptr(&ground.0) as *const () as usize;
    kept.field = field;
}

/// The grass, wild plants and woods stream round the camera by its place over the ground's
/// map, whatever its height: climbing at kilometres a second over Earth they would grow new
/// patches every frame (each asking the planet's terrain for its height) and on the Moon
/// they would grow Earth's meadows. So they are put away high up and away from Earth, and
/// brought back on the way down to the field.
pub fn foliage_near_ground(world: &mut World) {
    if !world.resource::<SpaceFlight>().on() {
        return;
    }
    let space = world.resource::<SpaceState>();
    let at_earth = space.anchor.map(|i| space.bodies[i].name.as_str()) == Some("Earth");
    let mut q = world.query_filtered::<&engine_vehicles::rocket::Rocket, With<SimulationFocus>>();
    let alt = q
        .iter(world)
        .map(|r| r.telemetry.altitude_m)
        .fold(0.0_f64, f64::max);
    let away = world.resource::<SpaceFlight>().foliage.is_some();
    if !away && (!at_earth || alt > FOLIAGE_OFF_M) {
        let biomes = world.remove_resource::<engine::world::BiomeMap>();
        let off = |on: &mut bool| std::mem::replace(on, false);
        let near = world
            .get_resource_mut::<engine_foliage::NearWoods>()
            .is_some_and(|mut w| off(&mut w.enabled));
        let far = world
            .get_resource_mut::<engine_foliage::FarWoods>()
            .is_some_and(|mut w| off(&mut w.enabled));
        world.resource_mut::<SpaceFlight>().foliage = Some(FoliageAway { biomes, near, far });
    } else if away && at_earth && alt < FOLIAGE_ON_M {
        foliage_back(world);
    }
}

/// Puts back what [`foliage_near_ground`] put away.
fn foliage_back(world: &mut World) {
    let Some(f) = world.resource_mut::<SpaceFlight>().foliage.take() else {
        return;
    };
    if let Some(b) = f.biomes {
        world.insert_resource(b);
    }
    if f.near
        && let Some(mut w) = world.get_resource_mut::<engine_foliage::NearWoods>()
    {
        w.enabled = true;
    }
    if f.far
        && let Some(mut w) = world.get_resource_mut::<engine_foliage::FarWoods>()
    {
        w.enabled = true;
    }
}

/// Water floats things only near the ground: a planet's lakes answer for the radial line
/// under a point, which far up and off to the side of the world's axes can come out above a
/// ship (see rocket_range).
pub fn water_near_ground(
    flight: Res<SpaceFlight>,
    rockets: Query<&engine_vehicles::rocket::Rocket, With<SimulationFocus>>,
    mut settings: ResMut<engine_physics::PhysicsSettings>,
) {
    if !flight.on() {
        return;
    }
    let near = rockets
        .iter()
        .all(|r| r.telemetry.altitude_m < WATER_REACH_M);
    if settings.buoyancy != near {
        settings.buoyancy = near;
    }
}

/// From high up the whole planet lies inside the renderer's aerial perspective table and its
/// far slices draw rings across the ground; march the haze per pixel up there instead (as the
/// rocket range does).
pub fn haze_table(
    flight: Res<SpaceFlight>,
    space: Res<SpaceState>,
    cams: Query<&Transform, With<Camera>>,
    settings: Option<ResMut<engine::render::RenderSettings>>,
) {
    let (true, Some(mut settings)) = (flight.on(), settings) else {
        return;
    };
    let Some(cam) = cams.iter().next() else {
        return;
    };
    let Some(b) = space.anchor.map(|i| &space.bodies[i]) else {
        return;
    };
    let height = (cam.translation - b.world_position).length() - b.radius_m;
    let low = height < 5_000.0;
    if settings.aerial_table != low {
        settings.aerial_table = low;
    }
}
