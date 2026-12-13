//! Stand-in voices by look (sound only): the RPG's people talk by the well. Before, a voice's
//! register was picked from the speaker's name alone, so some women spoke in a man's voice;
//! now it follows their look (sex and age). Prints how many of the RPG's people the name alone
//! got wrong.
//!
//! ```text
//! cargo run -p engine_audio --release --example voices -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::babble::VoiceProfile;
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Appearance, SpokenLine, WorldPlugin};

struct Person {
    name: String,
    sex: f32,
    age: f32,
}

fn people() -> Vec<Person> {
    let text = std::fs::read_to_string("assets/records/rpg/people.json").unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    v["records"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|p| {
                    let look = p.get("look")?;
                    let age = look["age"]
                        .as_array()
                        .map(|a| {
                            let a: Vec<f64> = a.iter().filter_map(|x| x.as_f64()).collect();
                            a.iter().sum::<f64>() / a.len().max(1) as f64
                        })
                        .unwrap_or(35.0);
                    Some(Person {
                        name: p["name"].as_str()?.to_string(),
                        sex: look["sex"].as_f64()? as f32,
                        age: age as f32,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("voices.wav"));
    let all = people();
    let wrong = |p: &Person| {
        let hz = VoiceProfile::from_name(&p.name).pitch_hz;
        (p.sex < 0.5) != (hz > 155.0)
    };
    let wrongs: Vec<&Person> = all.iter().filter(|p| wrong(p)).collect();
    println!(
        "the name alone gave {} of {} people the wrong register: {}",
        wrongs.len(),
        all.len(),
        wrongs
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    // Three women the name got wrong, and an old one.
    let mut cast: Vec<&Person> = wrongs
        .iter()
        .copied()
        .filter(|p| p.sex < 0.5)
        .take(3)
        .collect();
    if let Some(old) = all
        .iter()
        .find(|p| p.age > 60.0 && !cast.iter().any(|c| c.name == p.name))
    {
        cast.push(old);
    }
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let spots = [(-1.8, -2.0), (1.6, -2.4), (0.2, -3.2), (2.4, -0.6)];
    let speakers: Vec<(Entity, String)> = cast
        .iter()
        .zip(spots)
        .map(|(p, (x, z))| {
            let mut e = app
                .world
                .spawn((Name::new(p.name.clone()), Transform::from_xyz(x, 0.0, z)));
            if !before {
                e.insert(Appearance {
                    sex: p.sex,
                    age: p.age,
                    ..Default::default()
                });
            }
            println!(
                "{} (sex {}, about {:.0}): {}",
                p.name,
                p.sex,
                p.age,
                if before {
                    "voice from the name"
                } else {
                    "voice from the look"
                }
            );
            (e.id(), p.name.clone())
        })
        .collect();
    let lines = [
        "Did you see the carter come in this morning? Three barrels and not a word to anyone.",
        "He owes the miller still. I'd not drink anything he brought.",
        "Hush, he'll hear you. And his sister's at the gate.",
        "Let her hear. In my day a debt was paid by harvest.",
        "Well, it's not your day any more, is it?",
    ];
    let secs = 22.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        for (k, text) in lines.iter().enumerate() {
            if (t - (0.5 + k as f64 * 4.2)).abs() < 0.5 / fps {
                let (who, name) = &speakers[k % speakers.len()];
                app.world
                    .write_message(SpokenLine::new(*who, name.clone(), *text));
            }
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
