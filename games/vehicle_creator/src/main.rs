//! Vehicle creator. `cargo run -p vehicle_creator --release` opens the creator on a launch
//! apron: pick a part in the palette to add it to the selected part, click parts to select
//! them, shape them with sliders, set symmetry, stages and paint, and read the craft's
//! physics live (mass, delta-v per stage, thrust-to-weight, stability margin, draft, lift,
//! 0–100). Left-drag orbits, right-drag pans, scroll zooms. Fly takes the design out as a
//! real vehicle to its site on the test ground (circuit, harbour basin, runway, launch pad)
//! with a test pilot, or you at the keys (Pilot); Fly again comes back.
//!
//! `cargo run -p vehicle_creator --release -- --headless --size 2560x1440 --shots <dir>`
//! renders every preset from three views to `<dir>`; `--only coupe,missile` limits the
//! designs, `--views 34,side` the views, `--design <file>` adds a saved design, `--ui` shows
//! the panel and `--markers` the centre-of-mass, lift and thrust markers; the `fly` view
//! shoots each design `--fly-s <seconds>` into a test flight (`--air 2` starts aircraft
//! 600 m up).

mod airfield;
mod apron;
mod breakup;
mod comms;
mod country;
mod cutaway;
mod editor;
mod entry;
mod flight;
mod float;
mod ground;
mod hangar;
mod land;
mod life;
mod mission;
mod orbit;
mod panel;
mod partui;
mod power;
mod sections;
mod shape;
mod shots;
mod structure;
mod tunnel;
mod vapour;
mod weather;

use engine::prelude::*;

fn main() {
    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    engine::apply_cli_args(&mut app);
    // The player's own materials, beside the built-in ones.
    if let Ok(text) = std::fs::read_to_string(format!("{}/materials.json", editor::DESIGN_DIR)) {
        match engine_vehicles::craft::materials::load_json(&text) {
            Ok(n) => tracing::info!("loaded {n} materials from designs/materials.json"),
            Err(e) => tracing::warn!("designs/materials.json: {e}"),
        }
    }
    let plan = shots::ShotPlan::from_args();
    let headless = app.world.resource::<EngineConfig>().headless;
    let start = std::env::args()
        .skip_while(|a| a != "--preset")
        .nth(1)
        .unwrap_or_else(|| "heavy_launcher".into());
    app.add_plugins(DefaultPlugins)
        .add_plugins((
            engine_physics::PhysicsPlugin,
            engine_vehicles::VehiclesPlugin,
            engine_vfx::VfxPlugin,
            engine_water::WaterPlugin,
            // Engines and tyres are heard on test flights: vehicles write `EngineState` and
            // `WheelContacts`, Audio voices them.
            engine_audio::AudioPlugin,
            // Real woods on the field's edges and out over the country (`country`).
            engine_foliage::FoliagePlugin,
        ))
        .insert_resource(editor::Editor::new(&start))
        .init_resource::<flight::Flight>()
        .init_resource::<vapour::AirNow>()
        .init_resource::<tunnel::TunnelLab>()
        .add_systems(
            Startup,
            (
                hangar::setup,
                ground::setup,
                country::setup,
                airfield::setup,
            ),
        )
        .add_systems(
            Update,
            (
                flight::pilot,
                breakup::breakup,
                vapour::vapour,
                flight::road_system,
                flight::force_arrows,
                editor::rebuild,
                entry::glow,
                orbit::thermal_paint,
                structure::stress_paint,
                structure::bend_view,
                cutaway::cut,
                power::wiring_view,
                tunnel::poll,
                tunnel::overlays,
                editor::markers,
                hangar::orbit_camera,
            )
                .chain(),
        );
    let ui = std::env::args().any(|a| a == "--ui");
    let shooting = plan.is_some();
    country::install(&mut app, shooting);
    // Cumulus over the field (`weather`): lit by the hangar's sun, the air kept still.
    weather::install(&mut app, shooting);
    if shooting {
        // Picture sheets stay quick: no offline mixing.
        app.world
            .resource_mut::<engine_audio::AudioSettings>()
            .output = engine_audio::AudioOutput::Off;
    }
    if let Some(plan) = plan {
        app.insert_resource(plan).add_systems(
            Update,
            (
                shots::tunnel_shots,
                shots::fly_shots,
                shots::hot_brakes,
                shots::scripted,
                shots::run_shots,
            )
                .chain()
                .after(hangar::orbit_camera),
        );
    }
    if !headless && !shooting {
        app.add_systems(
            Update,
            (shape::shape_tool, editor::pick)
                .chain()
                .before(editor::rebuild),
        );
    }
    if ui || (!headless && !shooting) {
        app.world.resource_mut::<editor::Editor>().show_nodes = true;
        app.add_plugins(engine_ui::UiPlugin)
            .add_systems(Startup, panel::setup.after(hangar::setup))
            .add_systems(
                Update,
                (panel::keys, panel::apply_actions, panel::sync)
                    .chain()
                    .before(editor::rebuild),
            );
        engine_ui::kit::glass::install(&mut app.world.resource_mut::<engine_ui::Theme>());
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.comms_map", comms::paint_map);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.life_flow", life::paint_flow);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.float_section", float::paint_section);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.float_gz", float::paint_gz);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.power_bus", power::paint_bus);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.power_sweep", power::paint_sweep);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.struct_joints", structure::paint_joints);
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.struct_swaps", structure::paint_swaps);
    }
    app.run();
}
