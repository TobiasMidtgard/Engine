#![doc = include_str!("../README.md")]

pub mod demo;
pub mod douse;
pub mod embers;
pub mod field;
pub mod flipbook;
pub mod fuel;
pub mod grass;
pub mod ground;
pub mod hearth;
pub mod lamps;
pub mod objects;
pub mod props;
pub mod render;
pub mod rooms;
pub mod ruin;
pub mod save;
pub mod settings;
mod shift;
pub mod sim;
pub mod spectrum;
pub mod textures;
pub mod volume;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_render::RenderAppExt;
use engine_world::{SaveAppExt, WorldPlugin, WorldShiftSet};
use serde_json::{Value, json};

pub use demo::FireDemo;
pub use embers::{Ember, Embers};
pub use field::{Cell, CellState, FireField, SpreadParams};
pub use fuel::{FuelKind, FuelPatch, PatchShape};
pub use grass::{GrassBurn, GrassMeadow};
pub use ground::{GroundKind, GroundPaint, PaintedGround};
pub use hearth::{Bellows, Firewood, Flue, forge, hearth};
pub use objects::{BurnTime, Burning, Charring, ContainedFire, FlameLine, FlameLines, FlameShape};
pub use settings::FireSettings;
pub use sim::{FireCommand, FireCommands, FireLight, FireVulnerable};

/// Fire: ground fires that spread through fuel with the wind, burning objects, embers and spot
/// fires, heat, scorch, smoke, light and damage. See the crate docs.
pub struct FirePlugin;

impl Plugin for FirePlugin {
    fn build(&self, app: &mut App) {
        if !app.has_plugin::<WorldPlugin>() {
            app.add_plugins(WorldPlugin);
        }
        let settings = app
            .world
            .get_resource::<FireSettings>()
            .cloned()
            .unwrap_or_default();
        let mut field = FireField::new(settings.cell_m);
        field.max_tiles = settings.max_tiles as usize;
        let fire = render::FireFeature::default();
        let haze = fire.haze_feature();
        let flames = fire.flames_feature();
        app.insert_resource(settings)
            .insert_resource(field)
            .init_resource::<Embers>()
            .init_resource::<volume::WorldMoves>()
            .init_resource::<sim::FirePatches>()
            .init_resource::<sim::FireCommands>()
            .init_resource::<sim::FireClock>()
            .init_resource::<sim::FireLights>()
            .register_resource::<FireSettings>(
                "Fire tuning: sim_hz, spread (transfer, reach_m, wind_reach, wind_boost, \
                 upwind_damping, cooling), embers and spotting, damage_per_second, lights, \
                 smoke_yield, ground_fuel (ground materials burn), sim_radius_m.",
            )
            .register_component::<FuelPatch>(
                "Fuel on the ground in an area: shape (Disc{radius} | Rect{half_extents}), kind \
                 (None/Grass/Litter/Brush/Wood), load_kg_m2, moisture (kg/kg; >0.25 grass won't \
                 burn), ignition_c, regrow_secs, priority. Kind None makes a firebreak.",
            )
            .register_component::<FlameShape>(
                "Where a burning Combustible's flames are: cylinder radius/height (m) with its \
                 base at the entity plus offset.",
            )
            .register_component::<FlameLines>(
                "Where on a burning thing its flames stand: a list of lines (from, to in the \
                 entity's frame, radius in m; for a split log also up, the way its bark \
                 faces, and wedge, the radians of round it keeps), such as a fire's logs. \
                 Flames stand on them, rooted where they are, and low over the embers under \
                 them.",
            )
            .register_component::<Charring>(
                "Simple props char as they burn: material darkens to char_color, glows while \
                 smoldering, and `shrink` of the size burns away.",
            )
            .register_component::<Burning>(
                "Fire's state on a Combustible: intensity, glow, heat release (W), char.",
            )
            .register_component::<ContainedFire>(
                "A campfire, brazier, fireplace or torch: never lights the ground and its sparks \
                 can't start fires. `perpetual` keeps it fed and relights it.",
            )
            .register_component::<hearth::Flue>(
                "A kept fire's chimney: its smoke leaves at `outlet` (m, in the fire's own \
                 frame: the chimney's top) rising at draft_m_s, radius_m wide, pale and slow, \
                 instead of where it burns; plume: kg of smoke, tar and steam that show per kg \
                 of wood burnt (0.9 a fireplace, 0.3 a forge).",
            )
            .register_component::<lamps::Lamp>(
                "A torch, lantern or candle (kind Torch/Lantern/Candle): its flame at `flame` (m, \
                 own frame) lights the place, leans into the air it moves through and burns \
                 fuel_secs. A torch flares when carried or swung, smokes, and lights what it \
                 lies on or is held to; a lantern that falls hard breaks and spills oil_kg \
                 burning; a candle goes out in a wind, at a run or when it falls. Set `lit`.",
            )
            .register_component::<hearth::Firewood>(
                "Logs on a bed of charcoal laid in a kept fire: a firebox width_m wide, its \
                 front toward -Z; seed picks how they lie (its FlameLines stand on them).",
            )
            .register_component::<hearth::Bellows>(
                "A forge's bellows: every period_s a breath makes its flames stand `boost` \
                 times taller and its coals glow, then settle.",
            )
            .register_component::<FireDemo>(
                "The burning-meadow demo: warmup_secs (how far along the first fire is), \
                 cycle_secs (time between fires), bounds (fires are kept inside), line (where \
                 fires start).",
            )
            .register_component::<GrassMeadow>(
                "A meadow of grass blades over a rectangle (half_extents, m) that burn with the \
                 fire field: density (blades/m²), height [min, max] (m), width (m), seed_heads \
                 (share), sway, seed. Grows only where the fuel is grass.",
            )
            .register_component::<PaintedGround>(
                "Flat painted ground over a rectangle (half_extents, m): base layer (Litter, \
                 Dirt, Gravel, Mud, Ash) and paints [{kind, center [x, z], shape, blend_m, \
                 ragged_m, strength}] blended with soft, ragged, height-aware edges.",
            )
            .add_message::<engine_world::StoryEvent>()
            .init_resource::<rooms::RoomFires>()
            .init_resource::<rooms::BoardHeat>()
            .init_resource::<rooms::DustFlashes>()
            .init_resource::<ruin::RuinFlames>()
            .init_resource::<ruin::RuinLights>()
            .register_component::<rooms::FireRoom>(
                "A room (engine_world Room) that burns as a whole: lining (Timber/Plaster/Stone \
                 walls and ceiling; timber catches and burns), lining_kg_m2 (wood in them), pace \
                 (1 real time; 4 burns four times as fast, for a story). Without one a room still \
                 fills with smoke and heats, with stone walls.",
            )
            .register_component::<rooms::RoomLining>(
                "The walls and ceiling of `room` as drawn: they char and glow as the room's \
                 lining burns.",
            )
            .register_component::<rooms::Timber>(
                "A beam or post that chars in fire (about 3 mm a minute in a burning room) and gives way \
                 when its sound wood is below `holds` of its section: length_m, section_m [w, h], \
                 hinge (1/-1 swings down about that end, 0 drops flat). A Dynamic body falls by \
                 itself.",
            )
            .register_component::<rooms::Flour>(
                "A sack of flour (kg): when its sack burns, its dust flashes into a fireball \
                 that lights everything round it.",
            )
            .register_component::<objects::BurnTime>(
                "Seconds a Combustible burns at full flame, in place of the time its fuel alone \
                 gives (trees and logs in the open). Furniture: BurnTime::wood(kg, faces m²), \
                 about 11 g a second per m².",
            )
            .register_component::<FireVulnerable>(
                "Takes Fire damage (DamageEvent) in flames; `scale` multiplies \
                 FireSettings.damage_per_second.",
            )
            // The field steps beside physics (it needs nothing from this physics step); the
            // rest reacts after it, with ignitions and patch changes reaching the field at
            // the next step.
            .add_systems(FixedUpdate, sim::step_field.in_set(SimSet::DuringPhysics))
            .add_systems(
                FixedUpdate,
                (
                    sim::index_patches,
                    sim::handle_ignition,
                    douse::quench,
                    sim::wake_fire,
                    rooms::step_rooms,
                    sim::step_objects,
                    sim::emit_outputs,
                    sim::step_embers,
                    sim::apply_damage,
                )
                    .chain()
                    .in_set(SimSet::Environment),
            )
            // Unordered where nothing needs an order, so each runs beside other modules'
            // systems (AGENTS.md "Let systems run side by side").
            .add_systems(
                FixedUpdate,
                (
                    rooms::char_linings,
                    rooms::char_timbers,
                    rooms::flash_flour,
                    ruin::break_linings,
                    ruin::unroof,
                    ruin::smoulder,
                    ruin::drop_contents,
                )
                    .after(sim::step_objects)
                    .in_set(SimSet::Environment),
            )
            .add_systems(FixedUpdate, sim::add_burning.in_set(SimSet::Environment))
            .add_systems(FixedUpdate, sim::stamp_scorch.in_set(SimSet::Environment))
            .add_systems(
                Update,
                (
                    sim::sync_lights,
                    sim::apply_charring,
                    props::burn_foliage,
                    // Nothing waits on the whole-world demo runner, and it is queued only when
                    // a demo has work: a `&mut World` system waits for every other one to
                    // finish, even when its run condition then says no
                    // (engine_core::schedule::queue_when).
                    (
                        demo::tick_demos,
                        demo::demos_due.pipe(engine_core::schedule::queue_when(demo::run_demos)),
                    )
                        .chain(),
                    demo::contain_demos,
                    grass::update_grass,
                    rooms::fall_timbers,
                    hearth::blow_bellows,
                    hearth::lay_firewood,
                    lamps::drop_lamp_lights,
                ),
            )
            // Carried flames move every frame: their sprites and lights keep up with the hand.
            .init_resource::<lamps::LampFlames>()
            .init_resource::<douse::DouseStats>()
            .init_resource::<douse::Thrown>()
            .add_systems(Update, lamps::step_lamps)
            .add_systems(PostUpdate, shift::shift_fire.in_set(WorldShiftSet::Apply))
            // Fires in save games: kept the frame a save is asked for, set back after a load.
            .add_message::<engine_world::SaveRequest>()
            .add_message::<engine_world::GameLoaded>()
            .init_resource::<save::FireSave>()
            .save_resource::<save::FireSave>()
            .add_systems(PostUpdate, save::keep_for_save)
            .add_systems(Update, save::restore_after_load)
            .add_render_feature(fire)
            .add_render_feature(haze)
            .add_render_feature(flames)
            .add_render_feature(grass::GrassFeature::default())
            .add_render_feature(ground::GroundFeature::default());
        register_apis(app);
    }
}

fn vec3_arg(args: &Value, key: &str) -> Result<DVec3, String> {
    let v = args
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("missing '{key}': a world position like [10, 0, -5]"))?;
    let f = |i: usize| v.get(i).and_then(|x| x.as_f64());
    match (f(0), f(1), f(2)) {
        (Some(x), Some(y), Some(z)) => Ok(DVec3::new(x, y, z)),
        _ => Err(format!("'{key}' must be three numbers, like [10, 0, -5]")),
    }
}

fn f32_arg(args: &Value, key: &str, default: f32) -> f32 {
    args.get(key)
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(default)
}

fn register_apis(app: &mut App) {
    app.register_api(
        "fire.ignite",
        "Start a fire: ignites dry fuel within radius (m) of a point, and heats objects there. \
         Wet fuel won't light.",
        r#"{"at": [130, 0, 150], "radius": 1.5, "temperature_c": 900}"#,
        |world, args| {
            let at = vec3_arg(&args, "at")?;
            let radius = f32_arg(&args, "radius", 1.0).max(0.1);
            let temperature_c = f32_arg(&args, "temperature_c", 900.0);
            world
                .resource_mut::<FireCommands>()
                .0
                .push(FireCommand::Ignite {
                    at,
                    radius,
                    temperature_c,
                });
            // Indoors the floor is not fuel: where nothing that burns is in reach, a fire is
            // started on the floor so the room still catches.
            let room = {
                let fires = world.resource::<rooms::RoomFires>();
                fires.room_at(at).map(|i| fires.rooms[i].name.clone())
            };
            let mut started = false;
            if temperature_c >= 250.0 && room.is_some() {
                let mut q = world.query::<(&GlobalTransform, &engine_world::Combustible)>();
                let near = q
                    .iter(world)
                    .any(|(gt, _)| gt.translation().distance(at) <= radius as f64 + 0.5);
                if !near {
                    rooms::start_fire(world, at);
                    started = true;
                }
            }
            Ok(json!({"queued": true, "at": at.to_array(), "radius": radius,
                "room": room, "started_on_floor": started}))
        },
    )
    .register_api(
        "fire.ignite_room",
        "Set a room of a building alight by name (an engine_world Room, e.g. a place id): a \
         fire starts on its floor (at `at` if given, else the middle of the room) and grows \
         from what stands near it; smoke and flames then spread room by room. Stories hear \
         StoryEvents room_on_fire, room_flashover (fully alight) and beam_falls, place = room.",
        r#"{"room": "tavern.common", "at": [0.2, 0, 2.1]}"#,
        |world, args| {
            let name = args
                .get("room")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "needs \"room\": a room's name".to_string())?;
            let at = {
                let fires = world.resource::<rooms::RoomFires>();
                let Some(r) = fires.room(name) else {
                    let known: Vec<&str> = fires.rooms.iter().map(|r| r.name.as_str()).collect();
                    return Err(format!("no room named {name:?}; rooms: {known:?}"));
                };
                match args.get("at") {
                    Some(_) => vec3_arg(&args, "at")?,
                    None => r.point(0, Vec3::new(0.5, 0.0, 0.5)),
                }
            };
            let e = rooms::start_fire(world, at);
            world
                .resource_mut::<FireCommands>()
                .0
                .push(FireCommand::Ignite {
                    at,
                    radius: 0.5,
                    temperature_c: 700.0,
                });
            Ok(json!({"room": name, "at": at.to_array(), "fire": e.to_bits()}))
        },
    )
    .register_api(
        "fire.reset",
        "Put out every building fire and make what burnt whole: rooms clear and cold, things \
         back to their fuel, char gone, fallen beams back up, opened doors and windows as they \
         were; and clear the ground fire. (A load does this by itself, then sets the saved \
         fire back.)",
        "{}",
        |world, _| {
            save::reset_all(world);
            world
                .resource_mut::<FireCommands>()
                .0
                .push(FireCommand::Clear);
            Ok(json!({"reset": true}))
        },
    )
    .register_api(
        "fire.extinguish",
        "Douse fire within radius (m) with water (kg/m²; 2 is a bucket per square meter).",
        r#"{"at": [130, 0, 150], "radius": 3, "water_kg_m2": 2}"#,
        |world, args| {
            let at = vec3_arg(&args, "at")?;
            let radius = f32_arg(&args, "radius", 2.0).max(0.1);
            let water_kg_m2 = f32_arg(&args, "water_kg_m2", 2.0).max(0.0);
            world
                .resource_mut::<FireCommands>()
                .0
                .push(FireCommand::Extinguish {
                    at,
                    radius,
                    water_kg_m2,
                });
            Ok(json!({"queued": true}))
        },
    )
    .register_api(
        "fire.douse",
        "Throw water at a fire: kg of water (a bucket is about 10) lands within radius m of \
         at, wetting, cooling and steaming what burns there (thrown water: about 0.3 of it \
         reaches the fire, as a solid stream does at best). Returns the water that has reached fires and boiled so far.",
        r#"{"at": [130, 1, 150], "kg": 10, "radius": 1}"#,
        |world, args| {
            let at = vec3_arg(&args, "at")?;
            let water_kg = f32_arg(&args, "kg", 10.0).clamp(0.0, 10_000.0);
            let radius = f32_arg(&args, "radius", 1.0).clamp(0.2, 50.0);
            world.resource_mut::<FireCommands>().0.push(FireCommand::Douse {
                at,
                radius,
                water_kg,
            });
            let s = world.resource::<douse::DouseStats>();
            Ok(json!({"queued": true, "on_fire_kg": s.on_fire_kg, "steam_kg": s.steam_kg}))
        },
    )
    .register_api(
        "fire.molotov",
        "Break a Molotov at a point: kg of burning petrol (a 1 l bottle is 0.75) spills into a \
         ragged puddle about radius m across and burns for several seconds on anything, grass \
         or bare rock, lighting what's around it.",
        r#"{"at": [130, 0, 150], "kg": 0.75, "radius": 1.8}"#,
        |world, args| {
            let at = vec3_arg(&args, "at")?;
            let kg = f32_arg(&args, "kg", 0.75).clamp(0.0, 50.0);
            let radius = f32_arg(&args, "radius", 1.8).clamp(0.3, 20.0);
            let seed = (at.x * 13.0 + at.z * 7.0).to_bits() as u32;
            world.resource_mut::<FireCommands>().0.push(FireCommand::Splash {
                at,
                radius,
                kg,
                seed,
                lit: true,
            });
            Ok(json!({"queued": true, "at": at.to_array(), "kg": kg, "radius": radius}))
        },
    )
    .register_api(
        "fire.clear",
        "Remove every fire, coal and scorch mark (the fuel comes back).",
        "{}",
        |world, _| {
            world
                .resource_mut::<FireCommands>()
                .0
                .push(FireCommand::Clear);
            Ok(json!({"queued": true}))
        },
    )
    .register_api(
        "fire.demo",
        "Start the fire demo's next fire now, already `at_secs` along (0 = just lit); each of \
         its views (demo::VIEWS) jumps there and watches its smoke rise, like the plume at 25 for 20 s.",
        r#"{"at_secs": 54}"#,
        |world, args| {
            let at = f32_arg(&args, "at_secs", 0.0);
            if !at.is_finite() || at < 0.0 {
                return Err("'at_secs' must be 0 or more seconds".into());
            }
            match demo::jump_to(world, at) {
                0 => Err("there is no fire demo".into()),
                n => Ok(json!({"demos": n, "at_secs": at})),
            }
        },
    )
    .register_api(
        "fire.rooms",
        "Buildings on fire, room by room: each room's hot smoke layer (°C, depth under the \
         ceiling m, how far one sees in it m, how low it reaches, world y), heat released in it \
         and out of its openings (kW), whether it has flashed over, its walls burning (0..1); \
         and the flames out of doors and windows. Only rooms with smoke or fire, or `name` alone.",
        r#"{"name": "valley.inn.taproom"}"#,
        |world, args| {
            let fires = world.resource::<rooms::RoomFires>();
            let name = args.get("name").and_then(|v| v.as_str());
            let list: Vec<Value> = fires
                .rooms
                .iter()
                .filter(|r| match name {
                    Some(n) => r.name == n,
                    None => r.layer_kg > 1e-3 || r.hrr_w > 0.0,
                })
                .map(|r| {
                    json!({
                        "name": r.name,
                        "layer_c": r.layer_c(r.ambient_c),
                        "layer_depth_m": r.layer_depth(),
                        "smoke_down_to_y": r.interface_y(),
                        "visibility_m": r.visibility_m(),
                        "hrr_kw": r.hrr_w / 1000.0,
                        "out_of_openings_kw": r.ejected_w / 1000.0,
                        "alight": r.alight,
                        "flashed_over": r.flashed_over,
                        "walls_burning": r.lining_burning,
                        "pace": r.pace,
                    })
                })
                .collect();
            if let Some(n) = name
                && list.is_empty()
            {
                return Err(format!("no room named '{n}'"));
            }
            let flames: Vec<Value> = fires
                .flames
                .iter()
                .map(|f| json!({"at": f.top.to_array(), "kw": f.hrr_w / 1000.0, "height_m": f.height_m}))
                .collect();
            Ok(json!({"rooms": list, "flames_out_of_openings": flames}))
        },
    )
    .register_api(
        "fire.status",
        "What is burning: area in flames (m²), heat release (MW), tiles, embers, burning objects.",
        "{}",
        |world, _| {
            let field = world.resource::<FireField>();
            let stats = field.stats;
            let time = field.time;
            let embers = world.resource::<Embers>().list.len();
            let mut q = world.query::<(Entity, &engine_world::Combustible, Option<&Name>)>();
            let objects: Vec<Value> = q
                .iter(world)
                .filter(|(_, c, _)| c.state != engine_world::BurnState::Intact)
                .take(64)
                .map(|(e, c, n)| {
                    json!({
                        "id": e.to_bits(),
                        "name": n.map(|n| n.as_str().to_string()),
                        "state": format!("{:?}", c.state),
                        "fuel_kg": c.fuel_kg,
                        "temperature_c": c.temperature_c,
                    })
                })
                .collect();
            Ok(json!({
                "burning_m2": stats.burning_m2,
                "burning_cells": stats.burning_cells,
                "hrr_mw": stats.hrr_mw,
                "tiles": stats.tiles,
                "active_tiles": stats.active_tiles,
                "embers": embers,
                "sim_seconds": time,
                "objects": objects,
            }))
        },
    )
    .register_api(
        "fire.sample",
        "The fire cell at a point: state, fuel left (kg/m²), moisture, temperature, scorch.",
        r#"{"at": [130, 0, 150]}"#,
        |world, args| {
            let at = vec3_arg(&args, "at")?;
            let field = world.resource::<FireField>();
            Ok(match field.cell_at(at) {
                Some(c) => json!({
                    "state": format!("{:?}", c.state()),
                    "fuel": format!("{:?}", c.kind),
                    "fuel_kg_m2": c.fuel,
                    "moisture": c.effective_moisture(),
                    "temperature_c": c.temp,
                    "flame_m": c.flame_length(),
                    "scorch": c.scorch,
                }),
                None => json!({"state": "untouched"}),
            })
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::{BurnState, Combustible, IgniteRequest};

    fn app() -> App {
        let mut app = App::new();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(FirePlugin);
        app
    }

    /// Still air, so a lamp feels only its own motion.
    fn calm(app: &mut App) {
        let mut w = app.world.resource_mut::<engine_world::WindField>();
        w.prevailing = Vec3::ZERO;
        w.gustiness = 0.0;
        app.world.resource_mut::<engine_world::WeatherState>().wind = Vec3::ZERO;
    }

    fn lamp_state(app: &mut App, e: Entity) -> (lamps::Lamp, lamps::LampState) {
        let mut q = app.world.query::<(&lamps::Lamp, &lamps::LampState)>();
        let (l, s) = q.get(&app.world, e).unwrap();
        (*l, *s)
    }

    #[test]
    fn a_carried_torch_flares_and_smokes_and_a_still_one_burns_low() {
        let mut app = app();
        calm(&mut app);
        let still = app
            .world
            .spawn((lamps::Lamp::torch(), Transform::from_xyz(0.0, 1.0, 0.0)))
            .id();
        let carried = app
            .world
            .spawn((lamps::Lamp::torch(), Transform::from_xyz(0.0, 1.0, 5.0)))
            .id();
        let mut smoke = 0;
        for i in 0..120 {
            // A walk down the lane, 1.4 m/s.
            app.world
                .get_mut::<Transform>(carried)
                .unwrap()
                .translation
                .x = i as f64 * 1.4 / 30.0;
            app.update();
            smoke += app
                .world
                .resource::<Messages<engine_world::SmokeEmission>>()
                .iter_current_update_messages()
                .filter(|e| e.darkness > 0.6)
                .count();
        }
        let (_, a) = lamp_state(&mut app, still);
        let (_, b) = lamp_state(&mut app, carried);
        assert!(
            b.vigor > a.vigor + 0.2,
            "still {} carried {}",
            a.vigor,
            b.vigor
        );
        assert!(a.vigor > 0.2, "a torch held still stays lit");
        let flames = &app.world.resource::<lamps::LampFlames>().0;
        assert_eq!(flames.len(), 2);
        // The carried one streams back, against its way.
        let back = flames.iter().find(|f| f.base.z > 2.0).unwrap();
        assert!(back.lean[0] < -0.2, "{:?}", back.lean);
        assert!(smoke > 0, "no torch smoke");
        // Each has its light, as bright as it burns.
        let mut lights = app.world.query::<&engine_render::PointLight>();
        let lm: Vec<f32> = lights.iter(&app.world).map(|l| l.intensity_lm).collect();
        assert_eq!(lm.len(), 2);
        assert!(lm.iter().all(|&l| l > 50.0), "{lm:?}");
    }

    #[test]
    fn a_lantern_knocked_off_its_hook_breaks_and_its_oil_burns() {
        let mut app = app();
        calm(&mut app);
        let e = app
            .world
            .spawn((lamps::Lamp::lantern(), Transform::from_xyz(3.0, 2.4, 3.0)))
            .id();
        let (mut y, mut vy) = (2.4f64, 0.0f64);
        let mut seen = 0;
        for i in 0..150 {
            if i > 10 && y > 0.0 {
                vy -= 9.81 / 30.0;
                y = (y + vy / 30.0).max(0.0);
                app.world.get_mut::<Transform>(e).unwrap().translation.y = y;
            }
            app.update();
            seen = seen.max(
                app.world
                    .resource::<FireField>()
                    .cells_near(DVec3::new(3.0, 0.0, 3.0), 3.0)
                    .filter(|(_, c)| c.is_burning())
                    .count(),
            );
        }
        let (lamp, s) = lamp_state(&mut app, e);
        assert!(lamp.broken && !lamp.lit, "{lamp:?}");
        assert!(s.vigor < 0.05);
        assert!(seen > 3, "its oil burnt in {seen} cells");
    }

    #[test]
    fn a_torch_dropped_in_the_grass_lights_it_and_a_candle_carried_at_a_run_goes_out() {
        let mut app = app();
        calm(&mut app);
        // Lying on its side, its head a few centimeters over the grass.
        app.world.spawn((
            lamps::Lamp::torch(),
            Transform::from_xyz(0.55, 0.06, 0.0)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        ));
        let candle = app
            .world
            .spawn((lamps::Lamp::candle(), Transform::from_xyz(0.0, 1.0, 8.0)))
            .id();
        for i in 0..240 {
            if i > 30 {
                app.world
                    .get_mut::<Transform>(candle)
                    .unwrap()
                    .translation
                    .x = (i - 30) as f64 * 4.5 / 30.0;
            }
            app.update();
            if i == 30 {
                assert!(lamp_state(&mut app, candle).0.lit, "a still candle burns");
            }
        }
        let field = app.world.resource::<FireField>();
        assert!(field.stats.burning_m2 > 0.2, "{:?}", field.stats);
        assert!(!lamp_state(&mut app, candle).0.lit, "the candle blew out");
    }

    #[test]
    fn a_candle_indoors_burns_through_a_gale_unless_it_stands_in_an_open_door() {
        use engine_world::{Portal, PortalKind, Room, RoomBox};
        let mut app = app();
        {
            let mut w = app.world.resource_mut::<engine_world::WindField>();
            w.prevailing = Vec3::new(6.0, 0.0, 0.0);
            w.gustiness = 0.0;
        }
        app.world.resource_mut::<engine_world::WeatherState>().wind = Vec3::new(6.0, 0.0, 0.0);
        app.world.spawn((
            Transform::from_xyz(0.0, 1.4, 0.0),
            Room {
                name: "inn.taproom".into(),
                boxes: vec![RoomBox {
                    center: Vec3::ZERO,
                    half_extents: Vec3::new(3.0, 1.4, 2.5),
                }],
                indoor: true,
                ..Default::default()
            },
        ));
        // The front door, wide open, in the room's -X wall.
        app.world.spawn((
            Transform::from_xyz(-3.0, 1.05, 0.0)
                .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
            Portal {
                kind: PortalKind::Door,
                open: 1.0,
                back: "inn.taproom".into(),
                ..Default::default()
            },
        ));
        let table = app
            .world
            .spawn((lamps::Lamp::candle(), Transform::from_xyz(1.0, 0.9, 0.0)))
            .id();
        let doorway = app
            .world
            .spawn((lamps::Lamp::candle(), Transform::from_xyz(-2.9, 1.0, 0.0)))
            .id();
        let outside = app
            .world
            .spawn((lamps::Lamp::candle(), Transform::from_xyz(-8.0, 1.0, 0.0)))
            .id();
        app.update_n(90);
        assert!(lamp_state(&mut app, table).0.lit, "the table candle burns");
        assert!(
            !lamp_state(&mut app, outside).0.lit,
            "the gale blows one outside out"
        );
        let air = lamp_state(&mut app, doorway).1.air.length();
        assert!(air > 0.5 && air < 3.0, "a draught in the door: {air} m/s");
    }

    #[test]
    fn a_room_set_alight_by_name_catches_and_tells_the_story() {
        use engine_world::{Room, RoomBox, StoryEvent};
        let mut app = app();
        app.world.spawn((
            Transform::from_xyz(0.0, 1.4, 0.0),
            Room {
                name: "inn.taproom".into(),
                boxes: vec![RoomBox {
                    center: Vec3::ZERO,
                    half_extents: Vec3::new(3.0, 1.4, 2.5),
                }],
                indoor: true,
                ..Default::default()
            },
            rooms::FireRoom {
                pace: 4.0,
                ..Default::default()
            },
        ));
        app.update_n(3);
        let err = engine_core::registry::call_api(
            &mut app.world,
            "fire.ignite_room",
            json!({"room": "inn.cellar"}),
        )
        .unwrap_err();
        assert!(err.contains("inn.taproom"), "{err}");
        let r = engine_core::registry::call_api(
            &mut app.world,
            "fire.ignite_room",
            json!({"room": "inn.taproom"}),
        )
        .unwrap();
        // On the floor in the middle of the room.
        assert!(r["at"][1].as_f64().unwrap().abs() < 0.01, "{r}");
        let mut heard = Vec::new();
        for _ in 0..90 {
            app.update();
            let msgs = app.world.resource::<Messages<StoryEvent>>();
            let mut cursor = msgs.get_cursor();
            heard.extend(cursor.read(msgs).map(|e| (e.kind.clone(), e.place.clone())));
        }
        assert!(
            heard.contains(&("room_on_fire".to_string(), "inn.taproom".to_string())),
            "{heard:?}"
        );
        let room = engine_core::registry::call_api(
            &mut app.world,
            "fire.rooms",
            json!({"name": "inn.taproom"}),
        )
        .unwrap();
        assert!(room.to_string().contains("hrr_kw"), "{room}");
        let hot = room["rooms"][0]["layer_c"].as_f64().unwrap_or(0.0);
        assert!(hot > 30.0, "{room}");
        // People in and by the room feel it (residents flee heat in the shared field).
        let felt = app
            .world
            .resource::<engine_world::HeatField>()
            .sample(DVec3::new(1.5, 0.0, 1.0));
        assert!(felt > 12.0, "heat field {felt}");
    }

    #[test]
    fn a_hearth_warms_its_room_without_setting_it_alight_and_smokes_up_the_chimney() {
        use engine_world::{Room, RoomBox, SmokeEmission, StoryEvent};
        let mut app = app();
        app.world.spawn((
            Transform::from_xyz(0.0, 1.4, 0.0),
            Room {
                name: "cottage.kitchen".into(),
                boxes: vec![RoomBox {
                    center: Vec3::ZERO,
                    half_extents: Vec3::new(3.0, 1.4, 2.5),
                }],
                indoor: true,
                ..Default::default()
            },
            rooms::FireRoom {
                pace: 4.0,
                ..Default::default()
            },
        ));
        // On the hearthstone by the back wall, its chimney's top 5 m up through the roof.
        app.world.spawn((
            hearth(1.1, Vec3::new(0.0, 5.0, -0.3)),
            Transform::from_xyz(0.0, 0.0, -2.2),
        ));
        let (mut caught, mut up_chimney, mut in_room) = (false, 0, 0);
        for _ in 0..150 {
            app.update();
            let msgs = app.world.resource::<Messages<StoryEvent>>();
            caught |= msgs
                .get_cursor()
                .read(msgs)
                .any(|e| e.kind == "room_on_fire");
            let msgs = app.world.resource::<Messages<SmokeEmission>>();
            for e in msgs.get_cursor().read(msgs) {
                if (e.position - DVec3::new(0.0, 5.0, -2.5)).length() < 0.01 {
                    up_chimney += 1;
                    assert!(e.velocity.y > 0.0 && e.darkness < 0.5, "{e:?}");
                } else {
                    in_room += 1;
                }
            }
        }
        assert!(!caught, "a kept fire set its room alight");
        assert!(up_chimney > 0, "no smoke left by the chimney");
        assert_eq!(in_room, 0, "a hearth smoked into its room");
        let room = engine_core::registry::call_api(
            &mut app.world,
            "fire.rooms",
            json!({"name": "cottage.kitchen"}),
        )
        .unwrap();
        let layer = room["rooms"][0]["layer_c"].as_f64().unwrap_or(0.0);
        assert!(layer < 30.0, "{room}");
        // And it still burns, and lights the room (a kept fire alarms no one: no heat in the
        // shared field).
        let mut burning = app.world.query::<&Burning>();
        let b = burning.iter(&app.world).next().unwrap();
        assert!(b.intensity > 0.5, "{b:?}");
        assert!(!app.world.resource::<sim::FireLights>().targets.is_empty());
    }

    #[test]
    fn a_flour_sack_bursting_in_the_flames_burns_whoever_stands_by_it() {
        use engine_world::{DamageEvent, StoryEvent};
        let mut app = app();
        let sack = app
            .world
            .spawn((
                Transform::from_xyz(0.0, 0.3, 0.0),
                rooms::Flour {
                    kg: 40.0,
                    ..Default::default()
                },
                Combustible {
                    fuel_kg: 40.0,
                    ..Default::default()
                },
            ))
            .id();
        let miller = app
            .world
            .spawn((
                Transform::from_xyz(0.8, 0.0, 0.0),
                sim::FireVulnerable::default(),
            ))
            .id();
        let bystander = app
            .world
            .spawn((
                Transform::from_xyz(12.0, 0.0, 0.0),
                sim::FireVulnerable::default(),
            ))
            .id();
        app.update_n(2);
        app.world
            .get_mut::<Combustible>(sack)
            .unwrap()
            .temperature_c = 400.0;
        let (mut hurt, mut far, mut told) = (0.0, 0.0, false);
        for _ in 0..20 {
            app.update();
            let msgs = app.world.resource::<Messages<DamageEvent>>();
            for d in msgs.get_cursor().read(msgs) {
                if d.target == miller {
                    hurt += d.amount;
                    assert_eq!(d.source, Some(sack));
                } else if d.target == bystander {
                    far += d.amount;
                }
            }
            let msgs = app.world.resource::<Messages<StoryEvent>>();
            told |= msgs
                .get_cursor()
                .read(msgs)
                .any(|e| e.kind == "flour_flash" && e.target == Some(sack));
        }
        assert!(told, "no flour_flash story event");
        assert!(hurt > 5.0, "the miller took {hurt}");
        assert_eq!(far, 0.0);
    }

    #[test]
    fn a_save_keeps_a_burning_room_and_a_load_sets_it_back() {
        use engine_world::{GameLoaded, Room, RoomBox, SaveRequest};
        let mut app = app();
        app.world.spawn((
            Transform::from_xyz(0.0, 1.4, 0.0),
            Room {
                name: "inn.taproom".into(),
                boxes: vec![RoomBox {
                    center: Vec3::ZERO,
                    half_extents: Vec3::new(3.0, 1.4, 2.5),
                }],
                indoor: true,
                ..Default::default()
            },
            rooms::FireRoom {
                pace: 4.0,
                ..Default::default()
            },
        ));
        let table = app
            .world
            .spawn((
                Transform::from_xyz(1.0, 0.4, 0.5),
                Combustible {
                    fuel_kg: 20.0,
                    ..Default::default()
                },
            ))
            .id();
        let beam = app
            .world
            .spawn((
                Transform::from_xyz(0.0, 2.7, 0.0),
                rooms::Timber {
                    length_m: 6.0,
                    section_m: [0.1, 0.12],
                    holds: 0.9,
                    ..Default::default()
                },
            ))
            .id();
        app.update_n(3);
        let save = |app: &mut App| -> save::FireSave {
            app.world.write_message(SaveRequest::default());
            app.update();
            // Through JSON, as a save file.
            let json = serde_json::to_string(app.world.resource::<save::FireSave>()).unwrap();
            serde_json::from_str(&json).unwrap()
        };
        let load = |app: &mut App, s: &save::FireSave| {
            app.world.insert_resource(s.clone());
            app.world.write_message(GameLoaded {
                slot: "test".into(),
                result: Ok(()),
            });
            app.update();
        };
        let before = save(&mut app);
        assert!(
            before.rooms.is_empty() && before.things.is_empty(),
            "{before:?}"
        );
        engine_core::registry::call_api(
            &mut app.world,
            "fire.ignite_room",
            json!({"room": "inn.taproom", "at": [1.0, 0.0, 0.5]}),
        )
        .unwrap();
        app.update_n(150);
        let during = save(&mut app);
        let room = |app: &App| {
            app.world
                .resource::<rooms::RoomFires>()
                .room("inn.taproom")
                .cloned()
                .unwrap()
        };
        let saved_room = room(&app);
        assert!(
            saved_room.alight && saved_room.layer_kg > 1.0,
            "{saved_room:?}"
        );
        let saved_table = *app.world.get::<Combustible>(table).unwrap();
        assert_eq!(saved_table.state, BurnState::Burning);
        assert!(
            during.things.iter().any(|t| t.started),
            "{:?}",
            during.things
        );
        // Play on, then load the save made during the fire: as it was.
        app.update_n(60);
        load(&mut app, &during);
        let r = room(&app);
        assert!(r.alight, "{r:?}");
        assert!(
            (r.layer_kg - saved_room.layer_kg).abs() < saved_room.layer_kg * 0.2,
            "{} vs {}",
            r.layer_kg,
            saved_room.layer_kg
        );
        let t = app.world.get::<Combustible>(table).unwrap();
        assert_eq!(t.state, BurnState::Burning);
        assert!(
            (t.fuel_kg - saved_table.fuel_kg).abs() < 1.0,
            "{t:?} vs {saved_table:?}"
        );
        let started = app
            .world
            .query_filtered::<(), With<rooms::StartedFire>>()
            .iter(&app.world)
            .count();
        assert_eq!(started, 1);
        // Load the save from before: the room cold, the table whole, the beam sound.
        load(&mut app, &before);
        let r = room(&app);
        assert!(!r.alight && !r.flashed_over && r.layer_kg < 0.5, "{r:?}");
        let t = app.world.get::<Combustible>(table).unwrap();
        assert_eq!(t.state, BurnState::Intact);
        assert!((t.fuel_kg - 20.0).abs() < 1e-3, "{t:?}");
        let b = app.world.get::<rooms::Timber>(beam).unwrap();
        assert!(!b.fallen && b.charred_m == 0.0, "{b:?}");
        let started = app
            .world
            .query_filtered::<(), With<rooms::StartedFire>>()
            .iter(&app.world)
            .count();
        assert_eq!(started, 0);
        app.update_n(30);
        assert!(!room(&app).alight);
    }

    #[test]
    fn in_play_a_long_line_of_fire_asks_its_ground_off_the_frame() {
        use engine_core::ecs::system::RunSystemOnce;
        engine_core::tasks::init_task_pools();
        // The real clock, as in play.
        let mut app = App::new();
        app.add_plugins(FirePlugin);
        // A 100 m line, as the meadow demo lights: tiles every 16 m along it.
        for i in 0..=100 {
            app.world
                .resource_mut::<FireCommands>()
                .0
                .push(FireCommand::Ignite {
                    at: DVec3::new(i as f64, 0.0, 3.0),
                    radius: 0.8,
                    temperature_c: 900.0,
                });
        }
        // The step that gets the commands makes no tile itself: it asks for their ground.
        app.world.run_system_once(sim::handle_ignition).unwrap();
        assert_eq!(app.world.resource::<FireField>().tiles.len(), 0);
        // Once the answers are in, the whole line catches.
        let mut steps = 1;
        while !app.world.resource::<FireCommands>().0.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(2));
            app.world.run_system_once(sim::handle_ignition).unwrap();
            steps += 1;
            assert!(steps < 2000, "the line never finished");
        }
        let field = app.world.resource::<FireField>();
        for i in 0..=100 {
            let c = field.cell_at(DVec3::new(i as f64, 0.0, 3.0));
            assert!(
                c.is_some_and(|c| c.is_burning()),
                "{i} m along didn't catch"
            );
        }
    }

    #[test]
    fn ignite_request_starts_a_spreading_fire_that_writes_heat_smoke_and_scorch() {
        let mut app = app();
        app.world.write_message(IgniteRequest {
            position: DVec3::new(5.0, 0.0, 5.0),
            radius: 1.5,
            temperature_c: 900.0,
            source: None,
        });
        let mut smoke = 0usize;
        for _ in 0..300 {
            app.update();
            smoke += app
                .world
                .resource::<Messages<engine_world::SmokeEmission>>()
                .iter_current_update_messages()
                .count();
        }
        let field = app.world.resource::<FireField>();
        assert!(field.stats.burning_m2 > 5.0, "{:?}", field.stats);
        assert!(smoke > 0, "no smoke emitted");
        let heat = app.world.resource::<engine_world::HeatField>();
        assert!(heat.grid.data.iter().any(|h| *h > 300.0));
        let surface = app.world.resource::<engine_world::SurfaceLayers>();
        assert!(surface.grid.data.iter().any(|c| c.scorch > 0.5));
        assert!(!app.world.resource::<sim::FireLights>().targets.is_empty());
    }

    #[test]
    fn grass_fire_lights_a_tree_that_burns() {
        let mut app = app();
        let tree = app
            .world
            .spawn((
                Transform::from_xyz(8.0, 0.0, 0.0),
                Combustible {
                    fuel_kg: 60.0,
                    moisture: 0.2,
                    ..Default::default()
                },
                FlameShape {
                    radius: 1.5,
                    height: 4.0,
                    offset: [0.0, 0.5, 0.0],
                },
            ))
            .id();
        app.world.resource_mut::<engine_world::WeatherState>().wind =
            engine_core::math::Vec3::new(4.0, 0.0, 0.0);
        app.world
            .resource_mut::<FireCommands>()
            .0
            .push(FireCommand::Ignite {
                at: DVec3::new(0.0, 0.0, 0.0),
                radius: 3.0,
                temperature_c: 900.0,
            });
        let mut burned = false;
        for _ in 0..(90 * 30) {
            app.update();
            if app.world.get::<Combustible>(tree).unwrap().state == BurnState::Burning {
                burned = true;
                break;
            }
        }
        assert!(burned, "{:?}", app.world.get::<Combustible>(tree));
    }

    #[test]
    fn apis_respond() {
        let mut app = app();
        let r = engine_core::registry::call_api(
            &mut app.world,
            "fire.ignite",
            json!({"at": [0, 0, 0], "radius": 2}),
        )
        .unwrap();
        assert_eq!(r["queued"], true);
        app.update_n(30);
        let s = engine_core::registry::call_api(&mut app.world, "fire.status", json!({})).unwrap();
        assert!(s["burning_m2"].as_f64().unwrap() > 1.0, "{s}");
        let c = engine_core::registry::call_api(
            &mut app.world,
            "fire.sample",
            json!({"at": [0, 0, 0]}),
        )
        .unwrap();
        assert_eq!(c["state"], "Burning", "{c}");
        assert!(engine_core::registry::call_api(&mut app.world, "fire.ignite", json!({})).is_err());
    }

    /// A thing burning at `at` on bare ground, lit and left to catch well.
    fn burning(app: &mut App, at: DVec3, fuel_kg: f32, shape: FlameShape) -> Entity {
        app.world.spawn((
            Name::new("bare yard"),
            Transform::from_translation(at),
            FuelPatch::firebreak(PatchShape::Disc { radius: 20.0 }),
        ));
        let e = app
            .world
            .spawn((
                Transform::from_translation(at),
                Combustible {
                    fuel_kg,
                    moisture: 0.1,
                    ..Default::default()
                },
                shape,
            ))
            .id();
        app.update();
        app.world
            .resource_mut::<FireCommands>()
            .0
            .push(FireCommand::Ignite {
                at: shape.center(at),
                radius: shape.radius,
                temperature_c: 900.0,
            });
        app.update_n(30 * 40);
        e
    }

    fn flames(app: &App, e: Entity) -> f32 {
        app.world.get::<Burning>(e).map_or(0.0, |b| b.intensity)
    }

    fn bucket(app: &mut App, at: DVec3) {
        app.world
            .resource_mut::<FireCommands>()
            .0
            .push(FireCommand::Douse {
                at,
                radius: 0.8,
                water_kg: 10.0,
            });
    }

    #[test]
    fn two_buckets_put_out_a_burning_chair_in_a_cloud_of_steam() {
        let mut app = app();
        calm(&mut app);
        let shape = FlameShape {
            radius: 0.4,
            height: 1.0,
            offset: [0.0, 0.5, 0.0],
        };
        let at = DVec3::new(0.0, 0.0, 0.0);
        let chair = burning(&mut app, at, 15.0, shape);
        assert!(
            flames(&app, chair) > 0.5,
            "it burns: {}",
            flames(&app, chair)
        );
        let mut steam = 0.0f32;
        for k in 0..2 {
            if k == 0 {
                bucket(&mut app, shape.center(at));
            } else {
                // The second from a villager in the game (the shared contract).
                app.world.write_message(engine_world::Douse {
                    at: shape.center(at),
                    radius: 0.8,
                    water_kg: 10.0,
                    velocity: Vec3::new(0.0, -2.0, 4.0),
                    source: None,
                });
            }
            for _ in 0..90 {
                app.update();
                steam += app
                    .world
                    .resource::<Messages<engine_world::SmokeEmission>>()
                    .iter_current_update_messages()
                    .filter(|e| e.darkness == 0.0)
                    .map(|e| e.mass_kg)
                    .sum::<f32>();
            }
        }
        assert_eq!(flames(&app, chair), 0.0, "out");
        assert!(steam > 0.0, "it steamed");
        let stats = app.world.resource::<douse::DouseStats>().clone();
        assert_eq!(stats.count, 2, "both buckets landed: {stats:?}");
        assert!(stats.on_fire_kg > 2.0 && stats.steam_kg > 0.5, "{stats:?}");
        // Wet through, it doesn't light again by itself.
        app.update_n(30 * 60);
        assert_eq!(flames(&app, chair), 0.0, "stays out");
    }

    #[test]
    fn one_bucket_knocks_a_bonfire_down_and_it_flares_back() {
        let mut app = app();
        calm(&mut app);
        let shape = FlameShape {
            radius: 1.2,
            height: 2.5,
            offset: [0.0, 0.8, 0.0],
        };
        let at = DVec3::new(0.0, 0.0, 0.0);
        let pile = burning(&mut app, at, 250.0, shape);
        let before = flames(&app, pile);
        assert!(before > 0.6, "it blazes: {before}");
        bucket(&mut app, shape.center(at));
        app.update_n(15);
        let knocked = flames(&app, pile);
        assert!(
            knocked < before * 0.9,
            "knocked down: {before} -> {knocked}"
        );
        app.update_n(30 * 60);
        let back = flames(&app, pile);
        assert!(back > before * 0.9, "flares back: {knocked} -> {back}");
    }

    #[test]
    fn a_bucket_puts_out_a_torch_but_a_lantern_keeps_burning_in_a_splash() {
        let mut app = app();
        calm(&mut app);
        let torch = app
            .world
            .spawn((lamps::Lamp::torch(), Transform::from_xyz(0.0, 1.0, 0.0)))
            .id();
        let lantern = app
            .world
            .spawn((lamps::Lamp::lantern(), Transform::from_xyz(5.0, 1.0, 0.0)))
            .id();
        app.update_n(5);
        bucket(&mut app, DVec3::new(0.0, 1.5, 0.0));
        app.world
            .resource_mut::<FireCommands>()
            .0
            .push(FireCommand::Douse {
                at: DVec3::new(5.0, 1.1, 0.0),
                radius: 0.5,
                water_kg: 1.0,
            });
        app.update_n(5);
        assert!(!lamp_state(&mut app, torch).0.lit, "the torch is out");
        assert!(lamp_state(&mut app, lantern).0.lit, "the lantern burns on");
    }

    /// A fire light keeps to its fire when a stronger fire appears (no jumping across the
    /// scene), new fires fade in, gone ones fade out, and none strobes from frame to frame.
    #[test]
    fn fire_lights_stay_with_their_fires_and_waver_gently() {
        let mut app = App::new();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.world.init_resource::<FireSettings>();
        app.world.init_resource::<sim::FireLights>();
        app.add_systems(Update, sim::sync_lights);
        let fire = |x: f64, lumens: f32, seed: u32| sim::FireLightTarget {
            position: DVec3::new(x, 1.0, 0.0),
            lumens,
            range: 10.0,
            seed,
            merge_m: 10.0,
            size_m: 0.0,
        };
        let lit = |app: &mut App| -> Vec<(DVec3, f32)> {
            let mut q = app
                .world
                .query::<(&sim::FireLight, &Transform, &engine_render::PointLight)>();
            let mut v: Vec<_> = q
                .iter(&app.world)
                .map(|(l, t, p)| (l.slot, t.translation, p.intensity_lm))
                .collect();
            v.sort_by_key(|x| x.0);
            v.into_iter().map(|(_, p, i)| (p, i)).collect()
        };
        app.world.resource_mut::<sim::FireLights>().targets = vec![fire(0.0, 3000.0, 1)];
        let mut last = 0.0;
        let mut worst: f32 = 0.0;
        for frame in 0..90 {
            app.update();
            let i = lit(&mut app)[0].1;
            // (Once it has faded in.)
            if frame > 45 {
                worst = worst.max((i / last - 1.0).abs());
            }
            last = i;
        }
        assert!(worst < 0.1, "frame-to-frame change {worst}");
        assert!(last > 1800.0 && last < 3500.0, "{last}");
        // A stronger fire far off comes first in the list now.
        app.world.resource_mut::<sim::FireLights>().targets =
            vec![fire(20.0, 9000.0, 2), fire(0.0, 3000.0, 1)];
        app.update();
        let now = lit(&mut app);
        assert!(
            now[0].0.distance(DVec3::new(0.0, 1.0, 0.0)) < 0.5,
            "{now:?}"
        );
        assert!((now[0].1 / last - 1.0).abs() < 0.15, "{now:?} after {last}");
        // (Its light is made this frame and lit from the next.)
        app.update();
        let now = lit(&mut app);
        assert!(
            now[1].1 > 0.0 && now[1].1 < 4000.0,
            "the new fire's light popped on: {now:?}"
        );
        // The first fire goes out: its light fades rather than snapping off.
        app.world.resource_mut::<sim::FireLights>().targets = vec![fire(20.0, 9000.0, 2)];
        app.update();
        assert!(lit(&mut app)[0].1 > 500.0, "{:?}", lit(&mut app));
        app.update_n(60);
        let now = lit(&mut app);
        assert!(now[0].1 < 10.0, "{now:?}");
        assert!(now[1].1 > 5000.0, "{now:?}");
    }
}
