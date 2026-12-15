//! Weapon swings (sound only), made only and then with the recorded swishes under them: a
//! dagger, a sword light and heavy, a spear, a torch, an axe, a mace, a two-handed sword and a
//! great axe cutting the air, then three sword cuts that land in flesh.
//!
//! ```text
//! cargo run -p engine_audio --release --example swings -- [out.wav] [--synth]
//! ```
//!
//! Run from the repository root (the recordings are read from `assets/`).

use std::path::PathBuf;

use engine_audio::Sound;
use engine_audio::combat::{Blow, MeleeHitSound, Striker, Struck, SwingSound};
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
        .unwrap_or_else(|| PathBuf::from("swings.wav"));
    let fs = 48_000.0;
    let mut recordings = Recordings::with_root("assets");
    // (striker, swing s, strength)
    let swings = [
        (Striker::Dagger, 0.22, 1.0),
        (Striker::Blade, 0.3, 1.0),
        (Striker::Blade, 0.4, 1.3),
        (Striker::Spear, 0.32, 1.0),
        (Striker::Torch, 0.4, 1.0),
        (Striker::Axe, 0.42, 1.2),
        (Striker::Mace, 0.42, 1.2),
        (Striker::GreatBlade, 0.55, 1.4),
        (Striker::GreatAxe, 0.6, 1.5),
    ];
    let gap = 1.0;
    let cuts = 3;
    let total = ((swings.len() + cuts + 2) as f32 * gap * fs) as usize;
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
    let swing = |st: Striker, secs: f32, strength: f32, seed: u64, rec: &mut Recordings| {
        let s = SwingSound::new(fs, st, secs, strength, seed);
        if synth_only { s } else { s.recorded(rec, true) }
    };
    for (k, &(st, secs, strength)) in swings.iter().enumerate() {
        let at = 0.3 + k as f32 * gap;
        println!("{at:5.2} s  {st:?} swung");
        let mut s = swing(st, secs, strength, 31 + k as u64, &mut recordings);
        add(at, &mut s);
    }
    for k in 0..cuts {
        let at = 0.3 + (swings.len() + k) as f32 * gap;
        println!("{at:5.2} s  a sword cut lands");
        let mut s = swing(Striker::Blade, 0.32, 1.1, 71 + k as u64, &mut recordings);
        add(at, &mut s);
        let blow = Blow::new(Striker::Blade, Struck::Flesh, 1.0)
            .clean(0.9)
            .kind(DamageKind::Slash);
        let mut hit = MeleeHitSound::new(fs, blow, 91 + k as u64);
        if !synth_only {
            hit = hit.recorded(&mut recordings, true);
        }
        add(at + 0.22, &mut hit);
    }
    write_wav(&out, &mix, 1, fs as u32).expect("write wav");
    println!("wrote {}", out.display());
}
