//! Melee blows (sound only), synthesized only and then with the recorded layers under them:
//! a parry, a sword on a shield, a clean cut, a mace and a fist to the body, a sword on mail,
//! a mace on plate, an axe in wood, and a body falling.
//!
//! ```text
//! cargo run -p engine_audio --release --example melee -- [out.wav] [--synth]
//! ```
//!
//! Run from the repository root (the recordings are read from `assets/`).

use std::path::PathBuf;

use engine_audio::Sound;
use engine_audio::combat::{Blow, MeleeHitSound, Striker, Struck, take};
use engine_audio::dsp::Noise;
use engine_audio::recordings::Recordings;
use engine_audio::wav::write_wav;
use engine_world::DamageKind;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let synth_only = args.iter().any(|a| a == "--synth");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("melee.wav"));
    let fs = 48_000.0;
    let mut recordings = Recordings::with_root("assets");
    let blows = [
        Blow::new(Striker::Blade, Struck::Steel, 1.0).clean(0.3),
        Blow::new(Striker::Blade, Struck::Shield, 1.1),
        Blow::new(Striker::Blade, Struck::Flesh, 1.0)
            .clean(0.9)
            .kind(DamageKind::Slash),
        Blow::new(Striker::Mace, Struck::Cloth, 1.2),
        Blow::new(Striker::Fist, Struck::Flesh, 0.8),
        Blow::new(Striker::Blade, Struck::Mail, 1.0),
        Blow::new(Striker::Mace, Struck::Plate, 1.2),
        Blow::new(Striker::Axe, Struck::Wood, 1.2),
        Blow::new(Striker::GreatBlade, Struck::Steel, 1.6).clean(0.2),
    ];
    let gap = 1.3;
    let total = ((blows.len() as f32 + 2.0) * gap * fs) as usize;
    let mut mix = vec![0.0f32; total];
    let mut add = |at: f32, s: &mut dyn Sound| {
        let start = (at * fs) as usize;
        let mut buf = vec![0.0; (3.0 * fs) as usize];
        let n = s.fill(&mut buf);
        for (i, v) in buf[..n].iter().enumerate() {
            if start + i < mix.len() {
                mix[start + i] += v;
            }
        }
    };
    for (k, b) in blows.iter().enumerate() {
        let mut hit = MeleeHitSound::new(fs, *b, 11 + k as u64);
        if !synth_only {
            hit = hit.recorded(&mut recordings, true);
        }
        println!(
            "{:5.2} s  {:?} on {:?}",
            0.3 + k as f32 * gap,
            b.striker,
            b.struck
        );
        add(0.3 + k as f32 * gap, &mut hit);
    }
    if !synth_only {
        let mut rng = Noise::new(5);
        if let Some(mut fall) = take(fs, "fall", 0.035, 1.4, &mut recordings, true, &mut rng) {
            println!("{:5.2} s  a body falls", 0.3 + blows.len() as f32 * gap);
            add(0.3 + blows.len() as f32 * gap, &mut fall);
        }
    }
    write_wav(&out, &mix, 1, fs as u32).expect("write wav");
    println!("wrote {}", out.display());
}
