//! The Valley set into the continent traced from the world map (RPG wave 2): shots from above
//! the valley down the Bell Road, over Halfbell and the Burnt Mill, and from high up over the
//! coasts.
//!
//! ```text
//! cargo run -p showcase --release --example continent_shots -- [out_dir] [--off]
//! ```
//!
//! Headless at 2560x1440 (`--size WxH` overrides). `--off` shoots the same views without the
//! continent (the planet's own ground beyond the valley), for a before and after. Trees are
//! planted only near the walk and there are no kitchen gardens, to keep it small.

use engine::prelude::*;

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let off = std::env::args().any(|a| a == "--off");
    let out = args
        .first()
        .cloned()
        .unwrap_or_else(|| "screenshots/continent".into());
    std::fs::create_dir_all(&out).expect("output folder");

    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    {
        let mut config = app.world.resource_mut::<EngineConfig>();
        config.headless = true;
        config.width = 2560;
        config.height = 1440;
    }
    engine::apply_cli_args(&mut app);
    app.add_plugins(DefaultPlugins)
        .add_plugins(showcase::Valley {
            continent: !off,
            trees_within: Some(120.0),
            gardens: false,
            ..Default::default()
        });
    let mut frames = 0;
    while frames < 20 || showcase::building(&app.world) {
        app.update();
        frames += 1;
        assert!(frames < 20_000, "the valley never finished building");
    }
    // The map's stops, from the continent's file (the same with or without it in the world).
    let spec = engine_continent::Continent::load(std::path::Path::new("assets/world/continent"))
        .expect("continent");
    let home = spec.spec.home_height_m;
    let at = |id: &str| {
        let p = spec.place(id).expect(id);
        DVec3::new(p.at.x, p.height_m - home, p.at.y)
    };
    let call = |app: &mut App, name: &str, args: serde_json::Value| {
        engine::core::registry::call_api(&mut app.world, name, args).expect(name);
    };
    call(
        &mut app,
        "showcase.time",
        serde_json::json!({ "hour": 16.0 }),
    );
    // Clear air: the valley's clouds sit at the shots' heights.
    call(
        &mut app,
        "weather.set",
        serde_json::json!({ "preset": "clear", "transition_s": 0 }),
    );
    let (halfbell, mill) = (at("halfbell"), at("burnt_mill"));
    let views = [
        // Above the valley's north rim, down the Bell Road to Halfbell and the foothills.
        (
            "1_down_the_bell_road",
            DVec3::new(600.0, 1400.0, 2600.0),
            halfbell,
        ),
        // Over Halfbell, south along the road to Cold Ford and the Burnt Mill.
        (
            "2_halfbell_to_the_mill",
            halfbell + DVec3::new(1500.0, 1800.0, 3000.0),
            mill,
        ),
        // High above the valley: the bay, the coasts and the ranges to the south.
        (
            "3_the_coasts",
            DVec3::new(15_000.0, 45_000.0, 30_000.0),
            DVec3::new(-15_000.0, 0.0, -45_000.0),
        ),
    ];
    for (name, position, target) in views {
        call(
            &mut app,
            "showcase.look",
            serde_json::json!({ "position": position.to_array(), "target": target.to_array() }),
        );
        app.update_n(60);
        let path = format!("{out}/{name}.png");
        engine::render::capture_now(&mut app.world, &path).expect("capture");
        engine::core::log::info!("{path}");
    }
}
