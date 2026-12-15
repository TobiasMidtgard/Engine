//! Out in the wilds (sound only): a clearing at the wood's edge on a cold evening, you a few
//! steps from a hunter. It kneels to read a track (0.5 s), skins the kill lying before it from
//! 6 s, rolls the hide up and takes it onto its shoulder (20 s), and shivers in the cold on
//! the way to its fire (23 s), where it warms its hands from 30 s. At 41 s it yawns.
//!
//! ```text
//! cargo run -p engine_audio --release --example afield -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are what Animation's hunting layers take from the game: the params `skin`,
//! `carry_hide`, `chill` and `warm_hands` and the triggers `study_track`, `take_hide` and
//! `yawn`. `--before` is as it was: none of it heard. `--alone` leaves the wood's own sounds
//! out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("afield.wav"));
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
        afield: !before,
        nature: !alone,
        weather_ambience: !alone,
        town: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 18.2;
        w.temperature_c = 1.0;
        w.sun_direction = Vec3::new(-0.7, 0.12, 0.3).normalize();
        w.wind = Vec3::new(1.2, 0.0, 0.6);
    }
    // The track and the kill lie ahead of you at z = -3; the fire 3 m to the right.
    let track = DVec3::new(-0.6, 0.0, -2.6);
    let kill = DVec3::new(0.2, 0.0, -2.8);
    let fire = DVec3::new(2.6, 0.0, -2.2);
    let facing = |p: DVec3, to: DVec3| {
        let mut to = to;
        to.y = p.y;
        Transform::from_translation(p).looking_at(to, Vec3::Y)
    };
    let hunter = app
        .world
        .spawn((AnimationParams::default(), facing(track, track - DVec3::Z)))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.6, 1.7, 0.4))
            .looking_at(DVec3::new(0.6, 1.0, -3.0), Vec3::Y),
    ));
    let secs = 45.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let moments = [(0.5, "study_track"), (20.0, "take_hide"), (41.0, "yawn")];
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for (when, name) in moments {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: hunter,
                    name: name.into(),
                });
            }
        }
        // Over to the kill after the track, to the fire with the hide.
        let stand_at_kill = kill + DVec3::Z * 0.45;
        let stand_at_fire = fire - DVec3::X * 0.9;
        let (pos, look) = match t {
            t if t < 5.0 => (track, track - DVec3::Z),
            t if t < 6.0 => (track.lerp(stand_at_kill, (t - 5.0).clamp(0.0, 1.0)), kill),
            t if t < 23.0 => (stand_at_kill, kill),
            t if t < 29.5 => (
                stand_at_kill.lerp(stand_at_fire, ((t - 23.0) / 6.5).clamp(0.0, 1.0)),
                fire,
            ),
            _ => (stand_at_fire, fire),
        };
        *app.world.get_mut::<Transform>(hunter).unwrap() = facing(pos, look);
        {
            let mut p = app.world.get_mut::<AnimationParams>(hunter).unwrap();
            p.set("skin", if (6.0..20.0).contains(&t) { 1.0 } else { 0.0 });
            p.set(
                "carry_hide",
                if (20.0..30.0).contains(&t) { 1.0 } else { 0.0 },
            );
            p.set("chill", if (22.0..31.0).contains(&t) { 0.8 } else { 0.0 });
            p.set(
                "warm_hands",
                if (30.0..40.5).contains(&t) { 1.0 } else { 0.0 },
            );
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("afield"))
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
