//! Retargets a stretch of a `.bvh` take onto the stock humanoid and prints every bone's
//! model-space position per key as JSON lines (for checking a take before it becomes a clip).
//!
//! ```text
//! cargo run -p engine_anim --example mocap_probe -- <file.bvh> <from> <to> [loop_seam] [rise] [reverse]
//! ```

use engine_anim::build::humanoid;
use engine_anim::bvh::Bvh;
use engine_anim::clip::ClipBinding;
use engine_anim::mocap::{Take, humanoid_clip};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("bvh file");
    let from: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(0.0);
    let to: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(1.0);
    let seam: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(0.0);
    let rise = args.next().is_some_and(|a| a == "1");
    let reverse = args.next().is_some_and(|a| a == "1");
    let bvh = Bvh::parse(&std::fs::read_to_string(&path).expect("read")).expect("parse");
    let mut take = Take::new("probe", from, to);
    if seam > 0.0 {
        take = take.looped(seam);
    }
    if rise {
        take = take.rising();
    }
    if reverse {
        take = take.reversed();
    }
    let s = humanoid::skeleton();
    let (clip, info) = humanoid_clip(&bvh, &s, &take).expect("retarget");
    eprintln!("travel {:?}", info.travel);
    let binding = ClipBinding::new(&clip, &s);
    let names: Vec<String> = s.names.to_vec();
    println!("{}", serde_json::to_string(&names).unwrap());
    let parents: Vec<i32> = s
        .parents
        .iter()
        .map(|p| p.map_or(-1, |p| usize::from(p) as i32))
        .collect();
    println!("{}", serde_json::to_string(&parents).unwrap());
    let mut model = Vec::new();
    let keys = (clip.duration * 30.0).round() as usize + 1;
    for k in 0..keys {
        let t = clip.duration * k as f32 / (keys - 1).max(1) as f32;
        let mut local = s.rest.clone();
        clip.sample(t.min(clip.duration - 1e-4), &binding, &mut local);
        s.to_model(&local, &mut model);
        let p: Vec<[f32; 3]> = model.iter().map(|x| x.t.to_array()).collect();
        println!("{}", serde_json::to_string(&p).unwrap());
    }
}
