//! Footsteps at given times: hear a walker's steps as a game wrote them (to check that they
//! keep time with the feet, or to hear a step told twice).
//!
//! ```sh
//! cargo run -p engine_audio --release --example footstep_times -- steps.txt out.wav [--ground grass] [--guard] [--synth]
//! ```
//!
//! `steps.txt` has one step a line: its time (s), the walker's speed (m/s) and, optionally, who
//! walks (a number: each walker in its own shoes; 0 or none, nobody in particular). With
//! `--synth` the recordings are left out (as when they are not fetched). Each is played as
//! the game's footsteps play a contact of a 75 kg walker on `--ground` (with the
//! fetched recorded takes when there are any, as in the game). With `--guard` a step closer than
//! [`MIN_STEP_GAP_S`] after the last one is dropped, as the game's footsteps drop the same step
//! told twice.

use std::path::PathBuf;

use engine_audio::MIN_STEP_GAP_S;
use engine_audio::footstep::{FootstepSound, FootstepSurfaces, Step, render_mono};
use engine_audio::samples::{AUDIO_DIR, FootstepSamples, SampleBank};
use engine_audio::wav::write_wav;
use engine_world::{ContactKind, SurfaceCell, SurfaceMaterials};

const FS: f32 = 48_000.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let files: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--ground"))
        .map(|(_, a)| a)
        .collect();
    let (Some(input), Some(out)) = (files.first(), files.get(1)) else {
        eprintln!("usage: footstep_times <steps.txt> <out.wav> [--ground grass] [--guard]");
        std::process::exit(2);
    };
    let ground = value("--ground").unwrap_or_else(|| "grass".into());
    let guard = args.iter().any(|a| a == "--guard");
    let synth = args.iter().any(|a| a == "--synth");
    let text = std::fs::read_to_string(input).expect("read the steps");
    let steps: Vec<(f64, f32, u64)> = text
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let (t, speed) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?);
            Some((t, speed, w.next().and_then(|v| v.parse().ok()).unwrap_or(0)))
        })
        .collect();
    let mats = SurfaceMaterials::default();
    let material = mats.get(mats.id(&ground).expect("a default material"));
    let surfaces = FootstepSurfaces::default();
    let dry = surfaces.get(material);
    let cell = SurfaceCell::default();
    let worn = surfaces.worn_path(material, 0.0, &cell);
    let sound = worn.apply(&dry).with_state(
        &cell,
        worn.absorbency(material.absorbency),
        12.0,
        0.0,
        &worn.snow,
    );
    let bank = if synth {
        SampleBank::default()
    } else {
        SampleBank::load_all(&PathBuf::from("assets").join(AUDIO_DIR))
    };
    let mut samples = FootstepSamples::from_bank(bank);
    let end = steps.iter().map(|s| s.0).fold(0.0, f64::max) + 1.0;
    let mut track = vec![0.0f32; (end * FS as f64) as usize];
    let mut last: std::collections::HashMap<u64, f64> = Default::default();
    let mut heard = 0;
    for (k, &(t, speed, walker)) in steps.iter().enumerate() {
        if guard
            && last
                .get(&walker)
                .is_some_and(|l| t > *l && t - l < MIN_STEP_GAP_S)
        {
            continue;
        }
        last.insert(walker, t);
        heard += 1;
        let step = Step::from_contact(sound, ContactKind::Foot, 75.0, speed, 9_000 + k as u64 * 17)
            .by(walker);
        let recorded = samples.recorded(
            &material.name,
            &dry,
            &worn,
            &cell,
            0.0,
            &surfaces,
            &step,
            FS,
            true,
        );
        let mut voice = match &recorded {
            Some((synth, take)) => FootstepSound::with_sample(FS, synth, take),
            None => FootstepSound::new(FS, &step),
        };
        let x = render_mono(&mut voice, 1.5, FS);
        let start = (t * FS as f64) as usize;
        for (i, v) in x.iter().enumerate() {
            if let Some(o) = track.get_mut(start + i) {
                *o += v;
            }
        }
    }
    let peak = track.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak > 0.9 {
        track.iter_mut().for_each(|v| *v *= 0.9 / peak);
    }
    write_wav(&PathBuf::from(out), &track, 1, FS as u32).expect("write");
    println!("{heard} of {} steps heard into {out}", steps.len());
}
