//! Halfbell's gate at night (sound only): you stand in the caravanserai's yard, 6 m inside
//! its gate, at nine. At 1 s the guards swing the two leaves shut and at 2 s drop the bar
//! across them. At 6 s the hero outside gives the night's word: the bar comes off and is laid
//! along the wall, the leaves swing open at 8 s, and once the hero is in they are shut again
//! at 11 s and barred at 12.2 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example gate_bar -- [out.wav]
//! ```
//!
//! The leaves are doors (`Portal`); the bar is the RPG's "halfbell gate bar" prop, moved
//! between its place along the wall and across the leaves; the watch's story events are
//! `gate_opened` (the guard as target) and `gate_shut`.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Portal, PortalKind, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gate_bar.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 21.0;
    // The gate in the yard's west wall, x = 0; the yard to +x; you at x = 6.
    let leaves: Vec<Entity> = [-1.1, 1.1]
        .into_iter()
        .map(|z| {
            app.world
                .spawn((
                    Portal {
                        kind: PortalKind::Door,
                        half_size: Vec2::new(1.1, 1.6),
                        open: 1.0,
                        ..Default::default()
                    },
                    Transform::from_xyz(0.0, 1.6, z),
                ))
                .id()
        })
        .collect();
    let across = Transform::from_xyz(0.14, 1.25, 0.0);
    let aside = Transform::from_xyz(0.45, 0.08, -7.2);
    let bar = app
        .world
        .spawn((Name::new("halfbell gate bar"), aside))
        .id();
    let guard = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(2.4, 0.0, 0.6),
        ))
        .id();
    let hero = app.world.spawn(Transform::from_xyz(-1.5, 0.0, 0.0)).id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(6.0, 1.7, 1.0))
            .looking_at(DVec3::new(0.0, 1.5, 0.0), Vec3::Y),
    ));
    let secs = 16.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let swing = |app: &mut App, open: f32| {
        for &e in &leaves {
            if let Some(mut p) = app.world.get_mut::<Portal>(e) {
                p.open = open;
            }
        }
    };
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(1.0) || at(11.0) {
            swing(&mut app, 0.0);
        }
        if at(2.0) || at(12.2) {
            *app.world.get_mut::<Transform>(bar).unwrap() = across;
        }
        if at(6.0) {
            app.world.write_message(StoryEvent {
                kind: "gate_opened".into(),
                actor: Some(hero),
                target: Some(guard),
                item: "word".into(),
                ..Default::default()
            });
        }
        if at(6.5) {
            *app.world.get_mut::<Transform>(bar).unwrap() = aside;
        }
        if at(8.0) {
            swing(&mut app, 1.0);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("gate") || c.name.starts_with("door"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, c) in cues {
        println!("{t:6.2}s  {c}");
    }
    println!("wrote {}", out.display());
}
