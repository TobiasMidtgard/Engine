//! The hunt (sound only): you are the thief, crouched behind a cart in a farmyard, and three
//! villagers search for you. One jabs a pitchfork into the hay pile, then searches right by
//! the cart (the breath held), then moves off; one turns the barn over and searches by its
//! door; one beats the hedges and knocks the barrels far off. After half a minute they give up and
//! you breathe out (`--found`: the first comes round the cart and finds you instead).
//!
//! ```text
//! cargo run -p engine_audio --release --example hunt -- [out.wav] [--before] [--found]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    ContactKind, GroundContact, Room, RoomBox, SpotKind, StoryEvent, SurfaceMaterials, UseSpot,
    WorldPlugin,
};

/// Where a searcher is at `t`: walked between `(time, x, z)` stops.
fn along(path: &[(f64, f64, f64)], t: f64) -> DVec3 {
    let mut p = DVec3::new(path[0].1, 0.0, path[0].2);
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t >= a.0 {
            let x = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            p = DVec3::new(a.1 + (b.1 - a.1) * x, 0.0, a.2 + (b.2 - a.2) * x);
        }
    }
    p
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let found = args.iter().any(|a| a == "--found");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hunt.wav"));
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
        water: false,
        moorings: false,
        frogs: false,
        hunt: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let thief = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.0, 0.0)))
        .id();
    // The hay pile (a place to hide), and the barn.
    app.world.spawn((
        UseSpot {
            kind: SpotKind::Other("hide".into()),
            ..Default::default()
        },
        Transform::from_xyz(7.0, 0.0, -5.0),
    ));
    app.world.spawn((
        Room {
            name: "farm.barn".into(),
            boxes: vec![RoomBox {
                center: Vec3::new(0.0, 2.0, 0.0),
                half_extents: Vec3::new(4.0, 2.5, 5.0),
            }],
            indoor: true,
            reverb_s: 0.9,
            ..Default::default()
        },
        Transform::from_xyz(-14.0, 0.0, -8.0),
    ));
    // Their ways: (time, x, z), standing still where two stops share a place.
    let first: Vec<(f64, f64, f64)> = if found {
        vec![
            (0.0, 22.0, 12.0),
            (4.5, 7.0, -4.0),
            (7.5, 7.0, -4.0),
            (10.0, 2.6, 1.6),
            (13.5, 2.6, 1.6),
            (16.0, 1.2, 0.9),
        ]
    } else {
        vec![
            (0.0, 22.0, 12.0),
            (4.5, 7.0, -4.0),
            (7.5, 7.0, -4.0),
            (10.0, 2.6, 1.6),
            (14.0, 2.6, 1.6),
            (19.0, 16.0, -14.0),
            (22.0, 16.0, -14.0),
            (27.0, 30.0, -30.0),
        ]
    };
    let ways: [Vec<(f64, f64, f64)>; 3] = [
        first,
        vec![
            (0.0, -2.0, 18.0),
            (5.0, -14.0, -8.0),
            (8.5, -14.0, -8.0),
            (11.0, -9.0, -2.0),
            (14.0, -9.0, -2.0),
            (18.0, -20.0, 8.0),
            (21.0, -20.0, 8.0),
        ],
        vec![
            (0.0, 30.0, 0.0),
            (4.0, 26.0, -18.0),
            (7.0, 26.0, -18.0),
            (11.0, 12.0, -28.0),
            (14.0, 12.0, -28.0),
            (19.0, -4.0, -32.0),
            (22.0, -4.0, -32.0),
        ],
    ];
    let searchers: Vec<Entity> = ways
        .iter()
        .map(|w| {
            let p = along(w, 0.0);
            app.world.spawn(Transform::from_translation(p)).id()
        })
        .collect();
    let dirt = app.world.resource::<SurfaceMaterials>().id("dirt");
    let mut walked = [0.0f64; 3];
    let mut was: Vec<DVec3> = ways.iter().map(|w| along(w, 0.0)).collect();
    let secs = if found { 22.0 } else { 38.0 };
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let now = |at: f64| (t - at).abs() < 0.5 / fps;
        for (k, (&who, way)) in searchers.iter().zip(&ways).enumerate() {
            let p = along(way, t);
            // Their steps on the yard's dirt.
            let d = p.distance(was[k]);
            was[k] = p;
            walked[k] += d;
            if walked[k] > 0.8 {
                walked[k] = 0.0;
                app.world.write_message(GroundContact {
                    position: p,
                    normal: Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: 0.0,
                    load_kg: 75.0,
                    speed: (d * fps) as f32,
                    kind: ContactKind::Foot,
                    surface: dirt,
                    entity: Some(who),
                });
            }
            app.world.get_mut::<Transform>(who).unwrap().translation = p;
            if now(0.5 + 0.4 * k as f64) {
                app.world.write_message(StoryEvent {
                    kind: "hunt".into(),
                    actor: Some(thief),
                    target: Some(who),
                    item: "theft".into(),
                    ..Default::default()
                });
            }
        }
        if found && now(16.2) {
            app.world.write_message(StoryEvent {
                kind: "found".into(),
                actor: Some(thief),
                target: Some(searchers[0]),
                item: "theft".into(),
                ..Default::default()
            });
        }
        if !found && now(29.0) {
            app.world.write_message(StoryEvent {
                kind: "lost".into(),
                actor: Some(thief),
                item: "theft".into(),
                ..Default::default()
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("hunt.") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
