//! The Valley loaded as a library by a game that keeps time (RPG wave 1): a shot of the
//! village in the morning, the player waits, a shot in the evening. The sky follows the game's
//! `GameClock`; the wait is a `WaitRequest`, as a bed or the wait menu sends.
//!
//! ```text
//! cargo run -p showcase --release --example valley_wait -- [out_dir] [place] [hours]
//! ```
//!
//! Headless at 2560x1440 (`--size WxH` overrides); writes `1_before.png` and `2_after.png`.

use engine::prelude::*;
use engine::world::{GameClock, WaitRequest};

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let out = args
        .first()
        .cloned()
        .unwrap_or_else(|| "screenshots/valley_wait".into());
    let place = args.get(1).cloned().unwrap_or_else(|| "market".into());
    let hours: f64 = args.get(2).and_then(|h| h.parse().ok()).unwrap_or(10.5);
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
        .add_plugins(showcase::Valley::default());
    // Morning of the first day; the clock stands still between the two shots but for the wait.
    app.world.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 8.5)
    });
    let mut frames = 0;
    while frames < 20 || showcase::building(&app.world) {
        app.update();
        frames += 1;
        assert!(frames < 20_000, "the valley never finished building");
    }
    let shot = |app: &mut App, name: &str| {
        engine::core::registry::call_api(
            &mut app.world,
            "showcase.goto",
            serde_json::json!({ "place": place }),
        )
        .expect("place");
        app.update_n(90);
        let path = format!("{out}/{name}.png");
        engine::render::capture_now(&mut app.world, &path).expect("capture");
        let c = *app.world.resource::<GameClock>();
        engine::core::log::info!("{path}: day {} {:.2} h", c.day(), c.hour());
    };
    shot(&mut app, "1_before");
    app.world.write_message(WaitRequest { hours });
    shot(&mut app, "2_after");
}
