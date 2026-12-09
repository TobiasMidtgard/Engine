//! The Valley's den hill round the RPG opening: the wolves' den in its rock face beyond the
//! woodline (Planets and terrain, RPG wave 2).
//!
//! ```text
//! cargo run -p showcase --release --example hills_shots -- [out_dir] [--size WxH] [view ...]
//! ```
//!
//! Headless at 2560x1440. Views are named on the command line to shoot only those.

use engine::prelude::*;

fn main() {
    // Plain arguments (not flags, nor the value after `--size`).
    let all: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<String> = all
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || all[i - 1] != "--size"))
        .map(|(_, a)| a.clone())
        .collect();
    let out = args
        .first()
        .cloned()
        .unwrap_or_else(|| "screenshots/hills".into());
    let only: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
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
            continent: true,
            gardens: false,
            ..Default::default()
        });
    let mut frames = 0;
    while frames < 20 || showcase::building(&app.world) {
        app.update();
        frames += 1;
        assert!(frames < 20_000, "the valley never finished building");
    }
    let call = |app: &mut App, name: &str, args: serde_json::Value| {
        engine::core::registry::call_api(&mut app.world, name, args).expect(name);
    };
    call(
        &mut app,
        "showcase.time",
        serde_json::json!({ "hour": 16.0 }),
    );
    call(
        &mut app,
        "weather.set",
        serde_json::json!({ "preset": "clear", "transition_s": 0 }),
    );
    let land = showcase::landscape::shared();
    // A point `up` m over the ground at world x, z.
    let at = |x: f64, z: f64, up: f64| DVec3::new(x, land.height(x, z) + up, z);
    let views = [
        // From the woodline, where the wolves came down, out to the hills behind the forest.
        (
            "den_from_woodline",
            at(-230.0, -140.0, 1.7),
            at(-430.0, -300.0, 10.0),
        ),
        // Over the forest's south-west edge, down onto the den.
        (
            "den_above",
            at(-250.0, -150.0, 70.0),
            at(-420.0, -300.0, 0.0),
        ),
    ];
    // The tour's forest stop, which sees the den hill over the trees.
    let stops = [("forest_stop", "forest")];
    let shots = views
        .iter()
        .map(|&(name, p, t)| (name, Some((p, t))))
        .chain(stops.iter().map(|&(name, _)| (name, None)));
    for (name, look) in shots {
        if !only.is_empty() && !only.contains(&name) {
            continue;
        }
        match look {
            Some((position, target)) => call(
                &mut app,
                "showcase.look",
                serde_json::json!({ "position": position.to_array(), "target": target.to_array() }),
            ),
            None => {
                let place = stops.iter().find(|s| s.0 == name).map(|s| s.1);
                call(
                    &mut app,
                    "showcase.goto",
                    serde_json::json!({ "place": place, "with_time": false }),
                );
            }
        }
        app.update_n(60);
        let path = format!("{out}/{name}.png");
        engine::render::capture_now(&mut app.world, &path).expect("capture");
        engine::core::log::info!("{path}");
    }
}
