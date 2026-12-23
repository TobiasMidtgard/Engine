//! Hiding in a chest (sound only): a stable yard in the rain at night. At 2 s you fold down
//! into a chest and the lid drops shut; the rain goes dull, your breath is close in the dark.
//! At 9 s a guard walks up past the chest and lingers: you hold your breath and hear your
//! heart. At 17 s he has gone; at 21 s you push the lid up and climb out.
//!
//! ```text
//! cargo run -p engine_audio --release --example hiding -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's story words `hid` and `came_out` (actor the hero, an
//! `engine_world::Interactor`); the lid's own creak and slam are the RPG's `lid_shut` and
//! `lid_opened`, sent here too. `--before` is as it was: the lid, and the rain unchanged.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Interactor, PrecipitationKind, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hiding.wav"));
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
        stealthy: !before,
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
    let rain = |app: &mut App| {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 23.0;
        w.precipitation_mm_h = 5.0;
        w.precipitation_kind = PrecipitationKind::Rain;
        w.cloud_cover = 1.0;
    };
    rain(&mut app);
    // The camera over the chest, as the RPG keeps it while you hide.
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.6, 1.2))
            .looking_at(DVec3::new(0.0, 0.4, 0.0), Vec3::Y),
    ));
    let chest = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let hero = app
        .world
        .spawn((
            Interactor,
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.1, 0.0),
        ))
        .id();
    let guard = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-14.0, 0.0, 3.0),
        ))
        .id();
    let say = |app: &mut App, kind: &str, actor: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target: Some(chest),
            item: "chest".into(),
            amount: 1.0,
            ..Default::default()
        });
    };
    let secs = 25.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let at = |t: f64, when: f64| (t - when).abs() < 0.5 / fps;
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        rain(&mut app);
        if at(t, 2.0) {
            say(&mut app, "lid_shut", hero);
            say(&mut app, "hid", hero);
        }
        if at(t, 20.6) {
            say(&mut app, "lid_opened", hero);
        }
        if at(t, 21.0) {
            // Over the rim and out.
            app.world.get_mut::<Transform>(hero).unwrap().translation = DVec3::new(0.6, 0.0, 0.8);
            say(&mut app, "came_out", hero);
        }
        // The guard walks up, lingers by the chest, and walks on.
        let gx = if t < 9.0 {
            -14.0 + (t - 2.0) * 12.0 / 7.0
        } else if t < 13.0 {
            -2.0 + (t - 9.0) * 0.4
        } else {
            -0.4 + (t - 13.0) * 1.4
        };
        app.world.get_mut::<Transform>(guard).unwrap().translation = DVec3::new(gx, 0.0, 1.5);
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("hide") || c.name.starts_with("delve"))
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
