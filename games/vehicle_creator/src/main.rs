//! Vehicle creator. `cargo run -p vehicle_creator --release` opens the creator on a launch
//! apron. Take a part from the shelf and it snaps onto the craft where the cursor goes; move,
//! turn and size it by the handles in the view (keys 1 to 5, or G, R and S); order the
//! stages in the column beside the craft; read its physics live (mass, delta-v per stage,
//! thrust-to-weight, stability margin, draft, lift, 0-100). Build, Paint and Analyse are the
//! three workspaces, F1 lists the keys. Launch takes the design out as a real vehicle to its
//! site on the test ground (circuit, harbour basin, runway, launch pad) with a test pilot, or
//! you at the keys, and the creator leaves the screen until the flight ends. EDITOR.md says
//! how the editor is built and why.
//!
//! `cargo run -p vehicle_creator --release -- --headless --size 2560x1440 --shots <dir>`
//! renders every preset from three views to `<dir>`; `--only coupe,missile` limits the
//! designs, `--views 34,side` the views, `--design <file>` adds a saved design, `--ui` shows
//! the panel and `--markers` the centre-of-mass, lift and thrust markers; the `fly` view
//! shoots each design `--fly-s <seconds>` into a test flight (`--air 2` starts aircraft
//! 600 m up). `--quick` leaves the scenery out for fast looks at the editor.

mod airfield;
mod apron;
mod breakup;
mod cam;
mod comms;
mod country;
mod cutaway;
mod dock;
mod editor;
mod entry;
mod flight;
mod flight_cam;
mod flight_hud;
mod flight_map;
mod float;
mod ground;
mod hangar;
mod hold;
mod icons;
mod keep;
mod land;
mod life;
mod mark;
mod mission;
mod moon_pilot;
mod orbit;
mod overlay;
mod panel;
mod partui;
mod power;
mod sections;
mod shape;
mod shots;
mod space_flight;
mod structure;
mod tailor;
mod thumbs;
mod tools;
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
    let asked = std::env::args().skip_while(|a| a != "--preset").nth(1);
    let mut first = editor::Editor::new(asked.as_deref().unwrap_or("heavy_launcher"));
    // The craft of the last sitting is still on the apron.
    if asked.is_none()
        && !headless
        && plan.is_none()
        && let Some(d) = keep::previous()
    {
        first.come_back(d);
    }
    app.add_plugins(DefaultPlugins)
        .add_plugins((
            engine_physics::PhysicsPlugin,
            engine_vehicles::VehiclesPlugin,
            engine_vfx::VfxPlugin,
            // Engines and tyres are heard on test flights: vehicles write `EngineState` and
            // `WheelContacts`, Audio voices them.
            engine_audio::AudioPlugin,
        ))
        // Space flight (`space_flight`): rockets leave from the field set into the real-scale
        // Earth, with the Moon to fly to. Both modules sleep while there are no bodies.
        .add_plugins((engine_space::SpacePlugin, engine_terrain::TerrainPlugin))
        .insert_resource(first)
        .insert_resource(keep::Pieces::at_home())
        .insert_resource(tools::Tools::new())
        .init_resource::<cam::BuildCam>()
        .init_resource::<overlay::Seen>()
        .init_resource::<flight::Flight>()
        .init_resource::<space_flight::SpaceFlight>()
        .init_resource::<moon_pilot::MoonPilot>()
        .init_resource::<flight_cam::FlightCam>()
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
                (
                    flight::pilot,
                    moon_pilot::fly,
                    moon_pilot::plan,
                    space_flight::leave_system,
                )
                    .chain(),
                breakup::breakup,
                vapour::vapour,
                flight::road_system,
                flight::force_arrows,
                editor::rebuild,
                hold::ghost,
                mark::ghost,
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
                cam::build_camera,
                overlay::look,
            )
                .chain(),
        );
    app.add_systems(
        First,
        (
            space_flight::keep_ground,
            space_flight::water_near_ground,
            space_flight::foliage_near_ground,
        ),
    )
    .add_systems(
        PostUpdate,
        (flight_cam::follow, space_flight::haze_table)
            .chain()
            .after(engine_space::SpacePlaced)
            .before(UpdateSet::Propagate),
    );
    let ui = std::env::args().any(|a| a == "--ui");
    let shooting = plan.is_some();
    // `--quick`: pictures of the screens in a minute, without woods, grass, water and
    // clouds.
    if !std::env::args().any(|a| a == "--quick") {
        // Real woods on the field's edges and out over the country (`country`).
        app.add_plugins((engine_foliage::FoliagePlugin, engine_water::WaterPlugin));
        country::install(&mut app, shooting);
        // Cumulus over the field (`weather`): lit by the hangar's sun, the air kept still.
        weather::install(&mut app, shooting);
    }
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
                .after(overlay::look),
        );
    }
    if !headless && !shooting {
        app.world.resource_mut::<cam::BuildCam>().on = true;
        app.add_systems(
            Update,
            (shape::shape_tool, tools::hands)
                .chain()
                .before(editor::rebuild),
        );
        app.add_systems(Update, keep::autosave.after(editor::rebuild));
    }
    if ui || (!headless && !shooting) {
        app.world.resource_mut::<editor::Editor>().show_nodes = true;
        app.add_plugins(engine_ui::UiPlugin)
            .init_resource::<thumbs::Thumbs>()
            .add_systems(Startup, panel::setup.after(hangar::setup))
            .add_systems(Update, thumbs::collect)
            .add_systems(
                Update,
                (panel::keys, panel::apply_actions, panel::sync)
                    .chain()
                    .before(editor::rebuild),
            );
        // The flight screen (`flight_hud`): instruments, readouts and the way back.
        app.init_resource::<flight_hud::FlightHud>().add_systems(
            Update,
            (flight_hud::actions, flight_hud::feed)
                .chain()
                .after(panel::sync),
        );
        {
            let mut theme = app.world.resource_mut::<engine_ui::Theme>();
            engine_ui::kit::glass::install(&mut theme);
            // Small print that reads against the sky.
            for name in ["caption", "label_caps"] {
                if let Some(c) = theme.classes.get_mut(name) {
                    c.base.color = Some(engine_ui::Color::hex(0x9cc3d2));
                    c.base.font_weight = Some(if name == "caption" { 500 } else { 700 });
                }
            }
            if let Some(c) = theme.classes.get_mut("chip") {
                c.base.color = Some(engine_ui::Color::hex(0xd3e9f0));
                c.base.font_size = Some(13.0);
            }
        }
        icons::install(&mut app.world.resource_mut::<engine_ui::IconLibrary>());
        app.world
            .resource_mut::<engine_ui::Painters>()
            .add("vc.overlay", overlay::paint);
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
