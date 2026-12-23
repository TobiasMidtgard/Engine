//! First aid, and a cloak taken (sound only): a field behind the lines at dusk, you standing
//! over the wounded. At 1 s a helper kneels by one lying 2 m off and binds the thigh wound;
//! at 10 s another kneels at their head and gives them water from a flask; at 19 s a looter
//! takes the cloak off a body lying 3.5 m away.
//!
//! ```text
//! cargo run -p engine_audio --release --example first_aid -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's paired triggers: `bind_leg` / `leg_bound`, `give_drink` /
//! `drink_given`, and `strip_cloak` (the body's `cloak_stripped` makes no sound of its own).
//! `--before` is as it was: nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("first_aid.wav"));
    let fps = 60.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / fps,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        rescue: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.resource_mut::<WeatherState>().time_of_day_h = 19.5;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.5, -2.0), Vec3::Y),
    ));
    let at = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    let hurt = at(0.6, -1.9);
    let binder = at(1.1, -2.2);
    let waterer = at(1.1, -1.4);
    let body = at(-2.8, -2.1);
    let looter = at(-2.3, -1.8);
    let ids: Vec<Entity> = [hurt, binder, waterer, body, looter]
        .into_iter()
        .map(|p| app.world.spawn(Transform::from_translation(p)).id())
        .collect();
    let (hurt, binder, waterer, body, looter) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
    let moments = [
        (1.0, binder, "bind_leg"),
        (1.0, hurt, "leg_bound"),
        (10.0, waterer, "give_drink"),
        (10.0, hurt, "drink_given"),
        (19.0, looter, "strip_cloak"),
        (19.0, body, "cloak_stripped"),
    ];
    let secs = 28.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for &(when, who, name) in &moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rescue"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
