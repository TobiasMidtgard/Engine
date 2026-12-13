//! The valley on a real planet: the terrain module's Earth, with the showcase landscape laid
//! into it as a hand-made overlay. Out to [`OVERLAY_RADIUS`] the ground is the landscape's own
//! (heights, and its colors as a tint over the terrain's ground textures); beyond the blend the
//! planet carries on with its own hills, ranges and coast, all the way round, so the tower,
//! the stratosphere and orbit look down on a whole world instead of a disc of valley.
//!
//! Earth is one body of the space module's solar system (the Sun, the planets and the Moon
//! on their real orbits), so the Moon and Mars are real terrain at their real places and
//! `space.travel` can go there.
//!
//! The terrain draws the ground, keeps physics colliders around the focus, takes footprints
//! and shows the weather (wet ground, puddles, snow). It also answers the world's `Ground`
//! query, so terrain edits (craters, trenches) reach footsteps, NPCs and foliage, while the
//! landscape ([`LandscapeGround`](crate::landscape::LandscapeGround)) names the surface: it
//! knows every surface the showcase lays out (the footstep trail's boards and ice, the
//! footprint lab's strips), which the terrain's paint layers don't all have.

use crate::landscape::{Cover, LANDSCAPE_SEED, Landscape, LandscapeGround, PLANET_RADIUS};
use crate::places::Place;
use engine::prelude::*;
use engine_continent::Continent;
use engine_space::CelestialBody;
use engine_space::look::{FarGround, GroundDrawn, GroundPoint};
use engine_space::nearby::WorldClass;
use engine_terrain::far_look::FAR_LOOK_WIDTH;
use engine_terrain::{
    FarLook, FarLookMap, FlatPad, OverlayLandmarks, OverlayPaint, OverlayTrack, OverlayWater,
    PlanetTerrain, WorldKind, WorldRecipe,
};
use std::sync::Arc;

/// The landscape replaces the planet's ground out to here from the plaza (m): the valley and
/// the ring of mountains around it.
pub const OVERLAY_RADIUS: f64 = 9_000.0;
/// Width of the blend from the landscape back into the planet (m).
pub const OVERLAY_BLEND: f64 = 6_000.0;
/// How far the landscape's colors tint the terrain's ground textures (0..1). High enough that
/// fields, woods, beaches and the snow line read as the landscape paints them; the textures
/// keep their detail.
const TINT: f32 = 0.75;

/// Use the planet terrain for the ground (the default; `--no-planet` draws the landscape's own
/// mesh instead).
#[derive(Resource, Debug, Clone, Copy)]
pub struct UsePlanet;

/// The valley's and the weather's north is +Z: the planet turns half round to match (the
/// space frame's `home_heading_deg` too, see `main`).
pub const HEADING_DEG: f64 = 180.0;

/// The planet's ground color seen from above, for the sky's light from below.
const GROUND_COLOR: [f32; 3] = [0.07, 0.13, 0.04];

/// Spawn the solar system with the valley laid into Earth, and the Moon's and Mars's surfaces.
/// `surfaces` names the valley's ground for footsteps (see the module docs).
pub fn spawn(
    commands: &mut Commands,
    land: Arc<Landscape>,
    surfaces: Arc<LandscapeGround>,
    continent: Option<Arc<Continent>>,
) {
    // The space module keeps Earth (the anchor) where `home_transform(pad)` puts it: the
    // pad's 40° N 0° E, 60 m above sea level, is `SpaceFrame::default()`.
    let bodies = engine_space::demo::spawn_solar_system(commands);
    // Far inland, with a range on the northern horizon beyond the valley's own mountains.
    let pad = FlatPad {
        mountains: 0.9,
        mountain_distance_m: 30_000.0,
        heading_deg: HEADING_DEG,
        ..FlatPad::default()
    };
    let height = land.clone();
    let earth = PlanetTerrain::earthlike(LANDSCAPE_SEED)
        .with_radius(PLANET_RADIUS)
        .with_pad(pad);
    let earth = match continent {
        // The valley set into the traced continent at its pin: the continent's ground out to
        // the map's farthest corner, the landscape's within the valley's mountains.
        Some(c) => {
            let (h, c2, c3, c4, c5) = (height.clone(), c.clone(), c.clone(), c.clone(), c.clone());
            let passes = Passes::new(&c);
            let cache = crate::paint_cache::PaintCache::new(land, paint);
            earth
                .with_overlay(c.reach_m(), CONTINENT_BLEND, move |x, z| {
                    continent_height(&h, &c2, &passes, x, z)
                })
                .with_overlay_paint(move |x, z| Some(continent_paint(&cache, &c, x, z)))
                .with_overlay_water(move |x, z| continent_water(&c3, x, z))
                // Its roads' wheel ruts and loose edges (the Valley's own paths have none).
                .with_overlay_tracks(move |x, z| {
                    if x.hypot(z) < CONTINENT_LINES.0 {
                        return None;
                    }
                    let (across, half) = c5.track(x, z, 3.0)?;
                    Some(OverlayTrack {
                        across_m: across as f32,
                        half_width_m: half as f32,
                    })
                })
                // Each region's rock formations by its roads (tors on the moors, hoodoos and
                // arches in the pilgrim hills, ice spires on the Whitecrowns), out past the
                // valley and its mountains.
                .with_overlay_landmarks(move |x, z| {
                    if x.hypot(z) < CONTINENT_OUTER {
                        return None;
                    }
                    c4.formations(x, z)
                        .map(|(weights, density)| OverlayLandmarks { weights, density })
                })
        }
        None => earth
            // World heights as the scenery sees them (with the curvature drop): the terrain
            // draws the ground exactly there.
            .with_overlay(OVERLAY_RADIUS, OVERLAY_BLEND, move |x, z| {
                height.height(x, z)
            })
            .with_overlay_paint({
                let cache = crate::paint_cache::PaintCache::new(land, paint);
                move |x, z| Some(cache.paint(x, z))
            }),
    }
    .with_ground_surface(surfaces);
    commands
        .entity(bodies["Earth"])
        // The terrain draws Earth's ground at every distance: the far view keeps the cloud
        // tops over it.
        .insert((
            Name::new("Earth"),
            earth.home_transform(pad),
            earth,
            GroundDrawn,
        ));

    // Ground and colliders on the Moon and Mars too: each answers the world's ground while
    // the focus is near it, so a pilot can walk, a ship land and a rock roll there.
    let moon = PlanetTerrain::moon(LANDSCAPE_SEED).with_radius(1_737_400.0);
    commands
        .entity(bodies["Moon"])
        .insert((Name::new("Moon"), moon));
    let mars = PlanetTerrain::mars(LANDSCAPE_SEED).with_radius(3_389_500.0);
    commands
        .entity(bodies["Mars"])
        .insert((Name::new("Mars"), mars));
    // Their terrains draw them out to 40 radii: from high up they wear the far view's map
    // (Mars' dark provinces, Valles Marineris and the Tharsis calderas), baked on a thread,
    // instead of the ground's plain colors, so the planet doesn't change face on the way in.
    for name in ["Moon", "Mars"] {
        let entity = bodies[name];
        commands.queue(move |world: &mut World| {
            let Some(body) = world.get::<CelestialBody>(entity).cloned() else {
                return;
            };
            let job = std::thread::Builder::new()
                .name(format!("far look {}", body.name))
                .spawn(move || far_look(&body, None))
                .ok();
            world.entity_mut(entity).insert(BakingGround(job));
        });
    }

    // The space module sets the sky from Earth's air; keep the valley's green ground under it.
    let earth = bodies["Earth"];
    commands.queue(move |world: &mut World| {
        if let Some(mut body) = world.get_mut::<CelestialBody>(earth)
            && let Some(air) = body.atmosphere.as_mut()
        {
            air.ground_color = GROUND_COLOR;
        }
    });
}

/// Planets of other stars get their ground when the camera comes within this many of their
/// radii, and lose it again past twice as far.
const GROUND_REACH_RADII: f64 = 40.0;
/// Their look from afar is baked for the ground from this much farther out, so it is ready
/// when the ground comes.
const FAR_LOOK_LEAD: f64 = 1.5;

/// What [`ground_near_planets`] reads of a planet.
type PlanetGround = (
    Entity,
    &'static CelestialBody,
    Has<PlanetTerrain>,
    Option<&'static FarGround>,
    Option<&'static mut BakingGround>,
);

/// A planet's far look being baked for its ground (on a thread of its own).
#[derive(Component)]
pub struct BakingGround(Option<std::thread::JoinHandle<FarLook>>);

/// Give the planets of the nearby stars ground as a ship closes in: each carries a recipe of
/// what its surface is (engine_space's `nearby` module), made into a terrain of that kind, so
/// a pilot can land and walk there. Far behind, the terrain goes again.
///
/// The far view and the ground show one planet: an Earth-like world's far view paints the
/// terrain's own continents ([`FarGround`]), the terrain wears the far view's colors and glow
/// from high up ([`FarLook`]), and the cloud tops stay over the ground ([`GroundDrawn`]), so
/// nothing changes where the ground takes over.
pub fn ground_near_planets(
    mut commands: Commands,
    focus: Query<&Transform, With<engine::world::SimulationFocus>>,
    space: Option<Res<engine_space::SpaceState>>,
    mut bodies: Query<PlanetGround>,
) {
    let Some(eye) = focus.iter().next().map(|t| t.translation) else {
        return;
    };
    // Where space put each body this frame. Until it has (the first frame), every body sits
    // at the origin, right on the camera, and each planet would get its ground at startup.
    let Some(space) = space.filter(|s| s.anchor.is_some()) else {
        return;
    };
    for (entity, body, has, ground, baking) in &mut bodies {
        let Some(surface) = body.surface else {
            // The solar system's Moon and Mars keep their terrains: they only take their far
            // looks once baked.
            if let Some(mut job) = baking
                && job.0.as_ref().is_none_or(|j| j.is_finished())
            {
                let mut e = commands.entity(entity);
                e.remove::<BakingGround>();
                if let Some(look) = job.0.take().and_then(|j| j.join().ok()) {
                    e.insert(look);
                }
            }
            continue;
        };
        let Some(position) = space
            .bodies
            .iter()
            .find(|b| b.entity == entity)
            .map(|b| b.world_position)
        else {
            continue;
        };
        let recipe = world_recipe(body, &surface);
        // The far view paints an Earth-like world from its terrain's ground from the start.
        if ground.is_none() && body.look == engine_space::BodyLook::Earthlike {
            commands
                .entity(entity)
                .insert(far_ground(&PlanetTerrain::world(&recipe)));
        }
        let radii = (position - eye).length() / body.radius_m;
        // Under a cloud deck the ground is hidden from above: it comes only below the deck.
        let reach = if body.look.solid() {
            GROUND_REACH_RADII
        } else {
            1.1
        };
        if !has && radii < reach * FAR_LOOK_LEAD {
            match baking {
                None => {
                    let (body, ground) = (body.clone(), ground.cloned());
                    let job = std::thread::Builder::new()
                        .name(format!("far look {}", body.name))
                        .spawn(move || far_look(&body, ground.as_ref()))
                        .ok();
                    commands.entity(entity).insert(BakingGround(job));
                }
                Some(mut job) if radii < reach => {
                    if job.0.as_ref().is_some_and(|j| !j.is_finished()) {
                        continue;
                    }
                    let mut e = commands.entity(entity);
                    e.remove::<BakingGround>()
                        .insert((PlanetTerrain::world(&recipe), GroundDrawn));
                    if let Some(look) = job.0.take().and_then(|j| j.join().ok()) {
                        e.insert(look);
                    }
                }
                Some(_) => {}
            }
        } else if (has && radii > reach * 2.0)
            || (!has && baking.is_some() && radii > reach * FAR_LOOK_LEAD * 1.2)
        {
            commands
                .entity(entity)
                .remove::<(PlanetTerrain, FarLook, GroundDrawn, BakingGround)>();
        }
    }
}

/// The far view's sampler of a terrain's ground: its heights, moisture and frost.
pub fn far_ground(terrain: &PlanetTerrain) -> FarGround {
    let shape = Arc::new(terrain.shape.clone());
    let frost = terrain.palette.snow_below_c;
    FarGround::new(move |d, texel_m| {
        let s = shape.sample(d.as_dvec3(), (2.0 * texel_m as f64).max(1_000.0));
        GroundPoint {
            height_m: s.height as f32,
            moisture: s.moisture,
            above_frost_c: s.temperature_c - frost,
            temperature_c: s.temperature_c,
        }
    })
}

/// A planet's look from afar, for its terrain to wear from high up.
pub fn far_look(body: &CelestialBody, ground: Option<&FarGround>) -> FarLook {
    let maps = engine_space::look::bake_surface_on(body, ground, FAR_LOOK_WIDTH);
    let rgba = maps
        .albedo
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .zip(maps.aux.data.as_chunks::<4>().0)
        .flat_map(|(a, x)| [a[0], a[1], a[2], x[3]])
        .collect();
    FarLook {
        map: Arc::new(FarLookMap::new(maps.albedo.width, maps.albedo.height, rgba)),
        // Barren worlds' provinces, dunes and lineae are the far view's alone: they tint the
        // ground all the way down. A living world's ground draws its own biomes.
        near_tint: if body.look == engine_space::BodyLook::Earthlike {
            0.2
        } else {
            0.8
        },
    }
}

/// The terrain recipe of a planet of another star.
fn world_recipe(body: &CelestialBody, s: &engine_space::nearby::SurfaceRecipe) -> WorldRecipe {
    WorldRecipe {
        kind: match s.class {
            WorldClass::Airless => WorldKind::Airless,
            WorldClass::Lava => WorldKind::Lava,
            WorldClass::Desert => WorldKind::Desert,
            WorldClass::Terra => WorldKind::Terra,
            WorldClass::Ocean => WorldKind::Ocean,
            WorldClass::ColdDesert => WorldKind::ColdDesert,
            WorldClass::Ice => WorldKind::Ice,
            WorldClass::Hazy => WorldKind::Hazy,
        },
        seed: s.seed,
        radius_m: body.radius_m,
        sea_fraction: s.sea_fraction,
        crater_density: s.crater_density,
        pressure_bar: s.pressure_bar,
        temperature_k: s.temperature_k,
        star_kelvin: s.star_kelvin,
        color: body.color,
        lava_glow_nits: engine_space::look::melt_nits(body),
        locked: body.tidally_locked,
    }
}

/// Where the Moon is now. It moves along its orbit and, while the world turns with Earth,
/// round the sky once a day, so views of it are aimed when visited.
pub fn moon_now(world: &mut World) -> Option<DVec3> {
    let mut q = world.query::<(&CelestialBody, &Transform)>();
    let at = q
        .iter(world)
        .find(|(b, _)| b.name == "Moon")
        .map(|(_, t)| t.translation)?;
    // In the valley's home coordinates, wherever the world is anchored.
    Some(
        world
            .get_resource::<engine_space::SpaceState>()
            .map_or(at, |s| s.to_home(at)),
    )
}

/// `place` as it is to be seen now: views of the Moon aimed at where it is.
pub fn aim(world: &mut World, place: &Place) -> Place {
    if place.key == "moon"
        && let Some(moon) = moon_now(world)
    {
        let day = world.resource::<engine_weather::Sky>().day_of_year;
        return at_moon(place, moon, day);
    }
    place.clone()
}

/// `place` aimed at the Moon at `moon` (see [`moon_now`]), from the same distance on its
/// sunlit side at the place's hour.
pub fn at_moon(place: &Place, moon: DVec3, day_of_year: f32) -> Place {
    let distance = (place.position - place.target).length();
    let sun = engine_weather::Climate::default()
        .sun_direction(place.hour, day_of_year)
        .as_dvec3();
    let side = (sun * 0.7 - moon.normalize() * 0.7).normalize();
    Place {
        position: moon + side * distance,
        target: moon,
        ..place.clone()
    }
}

/// The terrain layer for a landscape cover (the terrain's paint names).
fn layer(cover: Cover) -> &'static str {
    match cover {
        Cover::Grass => "grass",
        Cover::Forest => "leaves",
        Cover::Dirt => "dirt",
        Cover::Cobble | Cover::Rock => "rock",
        Cover::Sand => "sand",
        Cover::Snow | Cover::Ice => "snow",
        Cover::LakeBed | Cover::Mud | Cover::Puddle => "mud",
        Cover::Gravel => "gravel",
        Cover::Wood | Cover::Metal | Cover::Concrete => "concrete",
    }
}

/// The valley's landscape gives way to the continent between these distances from the plaza
/// (m): past its ring of mountains, before the continent's hill country.
pub const CONTINENT_INNER: f64 = 6_500.0;
pub const CONTINENT_OUTER: f64 = 11_000.0;
/// The continent's roads and rivers reach in to here, where the valley's own take over (m).
const CONTINENT_LINES: (f64, f64) = (2_500.0, 3_500.0);
/// Width of the blend from the continent's edge back into the planet's own ground (m).
pub const CONTINENT_BLEND: f64 = 25_000.0;

fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// World height at (x, z) with the valley set into the continent: the landscape near the
/// plaza, the continent beyond [`CONTINENT_OUTER`], and the continent's roads (the Bell Road
/// out of the valley), rivers and places cut into both from [`CONTINENT_LINES`] out.
pub fn continent_height(land: &Landscape, c: &Continent, passes: &Passes, x: f64, z: f64) -> f64 {
    let r = (x * x + z * z).sqrt();
    let curve = (x * x + z * z) / (2.0 * PLANET_RADIUS);
    let home = c.spec.home_height_m;
    let w = smooth(CONTINENT_INNER, CONTINENT_OUTER, r);
    // Meters above sea level.
    let mut sea = if w < 1.0 {
        land.height(x, z) + curve + home
    } else {
        0.0
    };
    // The roads and rivers leaving the valley go through passes in its mountains.
    let open = smooth(CONTINENT_LINES.0, CONTINENT_LINES.1, r)
        * (1.0 - smooth(CONTINENT_OUTER, CONTINENT_OUTER + PASS_REACH_M, r));
    if open > 0.0 && w < 1.0 {
        sea += (passes.lower(DVec2::new(x, z), sea) - sea) * open * (1.0 - w);
    }
    if w > 0.0 {
        sea += (c.ground(x, z) - sea) * w;
    }
    let lines = smooth(CONTINENT_LINES.0, CONTINENT_LINES.1, r);
    if lines > 0.0 {
        sea += (c.lines(x, z, sea) - sea) * lines;
    }
    sea - home - curve
}

/// How far a pass through the valley's mountains reaches from its road or river, m: its sides
/// rise from the floor, then blend back into the mountains over the outer half.
const PASS_REACH_M: f64 = 3_000.0;
/// Its floor beside the road or the river's banks, m.
const PASS_FLOOR_M: f64 = 80.0;
/// How steeply its sides rise from the floor (rise over run): a broad valley, not a cutting.
const PASS_SIDE: f64 = 0.3;
/// How far its sides wander in and out along it, m, so they don't run ruler-straight.
const PASS_WANDER_M: f64 = 350.0;

/// The continent's roads and rivers where they cross the valley's mountains: the ground they
/// need, so the landscape's ridges open into passes and gorges for them instead of walls.
pub struct Passes {
    /// Each run of a line near the valley: points about 100 m apart and their levels (a
    /// road's surface, a river's banks), m above sea.
    runs: Vec<(Vec<DVec2>, Vec<f64>)>,
    grid: engine_continent::lines::SegmentGrid,
}

impl Passes {
    pub fn new(c: &Continent) -> Self {
        let near = CONTINENT_OUTER + 2.0 * PASS_REACH_M;
        let mut runs = Vec::new();
        let lines = c
            .roads
            .iter()
            .map(|l| (l, 0.0))
            .chain(c.rivers.iter().map(|l| (l, 1.5)));
        for (line, lift) in lines {
            let mut run: (Vec<DVec2>, Vec<f64>) = (Vec::new(), Vec::new());
            for k in (0..line.points.len()).step_by(4) {
                let p = line.points[k];
                if p.length() < near && line.widths[k] > 0.0 {
                    run.0.push(p);
                    run.1.push(line.profile[k] + lift);
                } else if !run.0.is_empty() {
                    runs.push(std::mem::take(&mut run));
                }
            }
            if run.0.len() > 1 {
                runs.push(run);
            }
        }
        runs.retain(|r| r.0.len() > 1);
        let index: Vec<(&[DVec2], f64)> = runs
            .iter()
            .map(|r| (r.0.as_slice(), PASS_REACH_M))
            .collect();
        let grid = engine_continent::lines::SegmentGrid::new(&index, 250.0);
        Self { runs, grid }
    }

    /// Ground height `sea` (m above sea) at `p` with the passes cut into it: each pass's
    /// floor and sides where they lie lower, blended back to `sea` toward its reach.
    pub fn lower(&self, p: DVec2, sea: f64) -> f64 {
        let near = self.grid.near(p);
        if near.is_empty() {
            return sea;
        }
        let wander = PASS_WANDER_M
            * engine::core::math::noise::quick::fbm2(
                p.x / 1_400.0,
                p.y / 1_400.0,
                LANDSCAPE_SEED + 91,
                4,
                2.0,
                0.5,
            ) as f64;
        let mut best = sea;
        for &(li, si) in near {
            let (pts, level) = &self.runs[li as usize];
            let (i, j) = (si as usize, si as usize + 1);
            let (q, t) = engine_continent::lines::closest_on_segment(p, pts[i], pts[j]);
            let d = q.distance(p);
            if d >= PASS_REACH_M {
                continue;
            }
            let base = level[i] + (level[j] - level[i]) * t;
            // The floor stays flat by the road or river; the wander moves only the sides.
            let run = (d + wander * smooth(0.0, PASS_FLOOR_M * 2.0, d) - PASS_FLOOR_M).max(0.0);
            let floor = base + run * PASS_SIDE;
            if floor >= sea {
                continue;
            }
            let keep = 1.0 - smooth(0.45 * PASS_REACH_M, PASS_REACH_M, d + wander);
            best = best.min(sea + (floor - sea) * keep);
        }
        best
    }
}

/// The continent's rivers and mill races as the terrain's water, where its lines reach (the
/// valley keeps its own water within).
pub fn continent_water(c: &Continent, x: f64, z: f64) -> Option<OverlayWater> {
    let r = (x * x + z * z).sqrt();
    let lines = smooth(CONTINENT_LINES.0, CONTINENT_LINES.1, r);
    if lines <= 0.0 {
        return None;
    }
    let w = c.water(x, z)?;
    let curve = (x * x + z * z) / (2.0 * PLANET_RADIUS);
    Some(OverlayWater {
        level: w.level_m - c.spec.home_height_m - curve,
        reach: w.reach * lines as f32,
        flow: w.flow,
    })
}

/// The ground's paint with the valley set into the continent: the landscape's within the
/// blend's middle, the continent's beyond, and the continent's roads wherever they run.
pub fn continent_paint(
    cache: &crate::paint_cache::PaintCache,
    c: &Continent,
    x: f64,
    z: f64,
) -> OverlayPaint {
    let r = (x * x + z * z).sqrt();
    let mid = (CONTINENT_INNER + CONTINENT_OUTER) * 0.5;
    if r < mid {
        if r > CONTINENT_LINES.0 && c.fields(x, z).road > 0.0 {
            return c
                .paint(x, z)
                .map_or_else(|| cache.paint(x, z), overlay_paint);
        }
        return cache.paint(x, z);
    }
    c.paint(x, z)
        .map_or(OverlayPaint::layer("", 0.0), overlay_paint)
}

fn overlay_paint(p: engine_continent::Paint) -> OverlayPaint {
    OverlayPaint::layer(p.layer, p.weight).tinted(p.tint, p.tint_amount)
}

/// The landscape's ground at (x, z) as terrain paint: its cover's layer, tinted toward the
/// color the landscape gives it.
pub fn paint(land: &Landscape, x: f64, z: f64) -> OverlayPaint {
    let h = land.height(x, z);
    // Forward differences over the metre `land.normal(x, z, 0.5)` spans: two more heights
    // instead of four, as this runs for every vertex of every terrain patch near the valley.
    let n = Vec3::new(
        (h - land.height(x + 1.0, z)) as f32,
        1.0,
        (h - land.height(x, z + 1.0)) as f32,
    )
    .normalize();
    let (cover, color) = land.cover_and_color(x, z, h, n);
    OverlayPaint::layer(layer(cover), 1.0).tinted(color.to_array(), TINT)
}

/// The game's ground at the valley (the planet, its overlay and the landscape's surfaces),
/// for tests: (the world's ground, the landscape's own).
#[cfg(test)]
pub fn ground_for_tests() -> (Arc<dyn engine::world::GroundQuery>, Arc<LandscapeGround>) {
    let land = crate::landscape::shared().clone();
    let mut table = engine::world::SurfaceMaterials::default();
    let surfaces = Arc::new(LandscapeGround::new(land.clone(), &mut table));
    let pad = FlatPad {
        mountains: 0.9,
        mountain_distance_m: 30_000.0,
        heading_deg: HEADING_DEG,
        ..FlatPad::default()
    };
    let height = land.clone();
    let earth = PlanetTerrain::earthlike(LANDSCAPE_SEED)
        .with_radius(PLANET_RADIUS)
        .with_pad(pad)
        .with_overlay(OVERLAY_RADIUS, OVERLAY_BLEND, move |x, z| {
            height.height(x, z)
        })
        .with_overlay_paint({
            let cache = crate::paint_cache::PaintCache::new(land.clone(), paint);
            move |x, z| Some(cache.paint(x, z))
        })
        .with_ground_surface(surfaces.clone());
    let mut app = App::new();
    app.add_plugins(engine::world::WorldPlugin)
        .add_plugins(engine_terrain::TerrainPlugin);
    app.world.spawn((earth.home_transform(pad), earth));
    app.world.spawn((
        Transform::from_xyz(-300.0, 12.0, 190.0),
        engine::world::SimulationFocus::default(),
    ));
    app.update_n(2);
    let ground = app.world.resource::<engine::world::Ground>().clone();
    (ground.0, surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a ground sample's time goes at the fortress, on the planet as the game builds it
    /// (`cargo test -p showcase --release ground_sample_cost -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn ground_sample_cost() {
        use engine::world::GroundQuery;
        let (ground, surfaces) = ground_for_tests();
        let land = crate::landscape::shared().clone();
        let points: Vec<DVec3> = (0..2000)
            .map(|i| {
                let a = i as f64 * 0.731;
                DVec3::new(
                    -300.0 + 40.0 * a.cos() * (i % 37) as f64 / 37.0,
                    12.0,
                    190.0 + 40.0 * a.sin() * (i % 41) as f64 / 41.0,
                )
            })
            .collect();
        let time = |name: &str, f: &dyn Fn(DVec3) -> f64| {
            let mut sum = 0.0;
            for p in &points[..50] {
                sum += f(*p);
            }
            let t = std::time::Instant::now();
            for p in &points {
                sum += f(*p);
            }
            let us = t.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
            println!("{name:40} {us:8.2} µs ({sum:.0})");
        };
        time("Ground::sample (planet, the game's)", &|p| {
            ground.sample(p).unwrap().height
        });
        time("Ground::height (planet)", &|p| ground.height(p).unwrap());
        let tiled = crate::ground_cache::TiledGround::baked_for_tests(
            ground.clone(),
            DVec3::new(-300.0, 12.0, 190.0),
            64.0,
        );
        time("TiledGround::sample (baked)", &|p| {
            tiled.sample(p).unwrap().height
        });
        time("TiledGround::height (baked)", &|p| tiled.height(p).unwrap());
        time("LandscapeGround::sample", &|p| {
            surfaces.sample(p).unwrap().height
        });
        time("Landscape::height", &|p| land.height(p.x, p.z));
        time("Landscape::normal (4 taps)", &|p| {
            land.normal(p.x, p.z, 0.5).y as f64
        });
        time("Landscape::cover", &|p| {
            let h = land.height(p.x, p.z);
            let n = land.normal(p.x, p.z, 0.5);
            land.cover(p.x, p.z, h, n) as usize as f64
        });
    }

    #[test]
    fn every_cover_has_a_terrain_layer() {
        for cover in crate::landscape::COVERS {
            let paint = OverlayPaint::layer(layer(cover), 1.0);
            assert!(paint.weight > 0.0, "{cover:?}");
        }
    }

    #[test]
    fn paint_tints_toward_the_landscape_color() {
        let land = crate::landscape::shared();
        let p = paint(land, 120.0, -340.0);
        assert!((p.tint_amount - TINT).abs() < 1e-6);
        assert!(p.tint.iter().all(|c| (0.0..=1.0).contains(c)));
    }

    /// `cargo test --release -p showcase paint_cost -- --ignored --nocapture`: what the
    /// terrain's patch builds pay per vertex for the overlay's height and paint.
    #[test]
    #[ignore]
    fn paint_cost() {
        let land = crate::landscape::shared();
        let mut rng = Rng::new(7);
        for (name, r0, r1) in [("valley", 0.0, 1500.0), ("hills", 1500.0, 15_000.0)] {
            let points: Vec<(f64, f64)> = (0..20_000)
                .map(|_| {
                    let a = rng.range(0.0, std::f32::consts::TAU) as f64;
                    let r = r0 + (r1 - r0) * (rng.f32() as f64).sqrt();
                    (r * a.cos(), r * a.sin())
                })
                .collect();
            let t = std::time::Instant::now();
            let heights: f64 = points.iter().map(|&(x, z)| land.height(x, z)).sum();
            let height_us = t.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
            let time = |what: &str, f: &dyn Fn(f64, f64) -> f64| {
                let t = std::time::Instant::now();
                let sum: f64 = points.iter().map(|&(x, z)| f(x, z)).sum();
                let us = t.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
                println!("  {what} {us:.2} us ({sum:.1})");
            };
            time("natural", &|x, z| land.natural(x, z));
            time("woodland", &|x, z| land.woodland(x, z));
            let up = Vec3::Y;
            time("cover", &|x, z| land.cover(x, z, 10.0, up) as u8 as f64);
            time("color", &|x, z| land.color(x, z, 10.0, up).x as f64);
            let t = std::time::Instant::now();
            let tints: f32 = points.iter().map(|&(x, z)| paint(land, x, z).tint[1]).sum();
            let paint_us = t.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
            // As a far patch asks: a 2 km square, a tap every 16 m.
            let cache = crate::paint_cache::PaintCache::new(land.clone(), paint);
            let (cx, cz) = points[0];
            let patch: Vec<(f64, f64)> = (0..125 * 125)
                .map(|k| (cx + (k % 125) as f64 * 16.0, cz + (k / 125) as f64 * 16.0))
                .collect();
            for (what, footprint) in [("exact", 0.0), ("baked cold", 16.0), ("baked warm", 16.0)] {
                let t = std::time::Instant::now();
                let sum: f32 = patch
                    .iter()
                    .map(|&(x, z)| cache.paint_for(x, z, footprint).tint[1])
                    .sum();
                let us = t.elapsed().as_secs_f64() * 1e6 / patch.len() as f64;
                println!("  patch taps, {what}: {us:.2} us ({sum:.2})");
            }
            println!(
                "{name}: height {height_us:.2} us, paint {paint_us:.2} us (sums {heights:.3}, {tints:.4})"
            );
        }
    }
}
