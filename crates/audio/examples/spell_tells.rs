//! A magus's tells on the ground (sound only): you in a meadow. At 1 s the ring of a meteor
//! appears 7 m ahead and to the left, its count growing to the edge over 2.4 s, and the
//! spell leaves. At 6 s a wall of fire is marked across your way, 5 m ahead, and the cast is
//! broken half-gathered (1.4 s would have been the whole). At 10 s a rain of fire is marked
//! behind you, gathering over 2 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example spell_tells -- [out.wav] [--before]
//! ```
//!
//! The marks are magic's: four pieces named "Spell tell" on one spot, the count's scale the
//! share gathered. Only the tells are heard here, not the spells that land (those have their
//! own sounds). `--before` is as it was: the tells are silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

struct Mark {
    at: DVec3,
    from: f64,
    gather: f64,
    /// Broken at this share, or left.
    breaks_at: Option<f64>,
    radius: f32,
    parts: Vec<Entity>,
    gone_at: Option<f64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("spell_tells.wav"));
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
        spells: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.7, -10.0), Vec3::Y),
    ));
    let mut marks = [
        Mark {
            at: DVec3::new(-4.0, 0.05, -6.0),
            from: 1.0,
            gather: 2.4,
            breaks_at: None,
            radius: 3.5,
            parts: Vec::new(),
            gone_at: None,
        },
        Mark {
            at: DVec3::new(0.0, 0.05, -5.0),
            from: 6.0,
            gather: 1.4,
            breaks_at: Some(0.55),
            radius: 4.0,
            parts: Vec::new(),
            gone_at: None,
        },
        Mark {
            at: DVec3::new(1.0, 0.05, 6.0),
            from: 10.0,
            gather: 2.0,
            breaks_at: None,
            radius: 3.0,
            parts: Vec::new(),
            gone_at: None,
        },
    ];
    let secs = 14.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for m in marks.iter_mut() {
            if t < m.from {
                continue;
            }
            // The edge, the count, the ground and the curtain, as magic sizes them.
            let share = ((t - m.from) / m.gather).min(m.breaks_at.unwrap_or(1.0));
            let size = |k: usize, done: f32| match k {
                0 => Vec3::ONE,
                1 => Vec3::new(done.max(0.03), 1.0, done.max(0.03)),
                2 => Vec3::new(m.radius, 1.0, m.radius),
                _ => Vec3::new(m.radius, 0.6, m.radius),
            };
            if m.parts.is_empty() && m.gone_at.is_none() {
                for k in 0..4 {
                    let mut tf = Transform::from_translation(m.at);
                    tf.scale = size(k, 0.0);
                    m.parts
                        .push(app.world.spawn((Name::new("Spell tell"), tf)).id());
                }
            }
            let ends = match m.breaks_at {
                Some(b) => m.from + m.gather * b + 0.15,
                None => m.from + m.gather,
            };
            if m.gone_at.is_none() && t >= ends {
                m.gone_at = Some(t);
            }
            let fading = m.gone_at.map(|g| t - g);
            if let Some(f) = fading
                && f > if m.breaks_at.is_some() { 0.22 } else { 0.3 }
            {
                for e in m.parts.drain(..) {
                    app.world.despawn(e);
                }
                continue;
            }
            for (k, &e) in m.parts.iter().enumerate() {
                let done = match (fading, m.breaks_at) {
                    // Left: the count flashes out past the edge.
                    (Some(f), None) => 1.0 + 0.12 * (f / 0.3) as f32,
                    _ => share as f32,
                };
                app.world.get_mut::<Transform>(e).unwrap().scale = size(k, done);
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("spell.tell"))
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
