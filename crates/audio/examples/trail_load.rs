//! Times loading the footsteps trail's art: the longest main-thread frame, the main thread's total
//! and the time until the walkers are in, with the art built off the frame (the default) or in
//! the spawning command as before (`inline`).
//!
//! ```sh
//! cargo run -p engine_audio --release --example trail_load
//! cargo run -p engine_audio --release --example trail_load -- inline
//! ```
//!
//! No GPU needed: it counts the meshes the trail spawns without drawing them.

use std::time::Instant;

use engine_core::math::DVec3;
use engine_core::off_frame::{OffFrameJobs, OffFrameSettings};
use engine_core::prelude::*;
use engine_render::{Image, Mesh, MeshRenderer, StandardMaterial};

fn main() {
    let inline = std::env::args().any(|a| a == "inline");
    engine_core::log::init("warn");
    let mut app = App::new();
    app.add_plugins(engine_world::WorldPlugin);
    app.world.init_resource::<engine_audio::demo::SoundRings>();
    engine_assets::AssetAppExt::init_asset::<Mesh>(&mut app);
    engine_assets::AssetAppExt::init_asset::<StandardMaterial>(&mut app);
    engine_assets::AssetAppExt::init_asset::<Image>(&mut app);
    app.world.resource_mut::<OffFrameSettings>().inline = inline;

    let start = Instant::now();
    let mut frames = Vec::new();
    {
        let t = Instant::now();
        let mut commands = app.world.commands();
        engine_audio::demo::spawn_demo(&mut commands, DVec3::ZERO);
        app.world.flush();
        frames.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    loop {
        let t = Instant::now();
        app.update();
        frames.push(t.elapsed().as_secs_f64() * 1000.0);
        if app.world.resource::<OffFrameJobs>().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let all_in = start.elapsed().as_secs_f64();
    let meshes = app.world.query::<&MeshRenderer>().iter(&app.world).count();
    let worst = frames.iter().copied().fold(0.0, f64::max);
    let total: f64 = frames.iter().sum();
    let over_33 = frames.iter().filter(|&&ms| ms > 33.0).count();
    let mut images: Vec<(usize, u32, u32)> = app
        .world
        .resource::<engine_assets::Assets<Image>>()
        .iter()
        .map(|(_, i)| (i.data.len(), i.width, i.height))
        .collect();
    images.sort_unstable_by(|a, b| b.cmp(a));
    let image_mb = images.iter().map(|i| i.0).sum::<usize>() as f64 / 1e6;
    let (mesh_count, mesh_mb) = {
        let meshes = app.world.resource::<engine_assets::Assets<Mesh>>();
        let bytes: usize = meshes
            .iter()
            .map(|(_, m)| {
                m.vertices.len() * std::mem::size_of::<engine_render::Vertex>()
                    + m.indices.len() * 4
            })
            .sum();
        let mut sizes: Vec<(usize, usize)> = meshes
            .iter()
            .map(|(_, m)| (m.vertices.len(), m.indices.len()))
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        println!(
            "largest meshes (vertices, indices): {:?}",
            &sizes[..sizes.len().min(24)]
        );
        let small = sizes.iter().filter(|s| s.0 < 5000).count();
        println!("{small} meshes under 5000 vertices");
        (meshes.iter().count(), bytes as f64 / 1e6)
    };
    println!(
        "{}: {meshes} meshes in {all_in:.2} s over {} frames; main thread {total:.0} ms in all, \
         longest frame {worst:.1} ms, {over_33} frames over 33 ms",
        if inline { "inline" } else { "off-frame" },
        frames.len(),
    );
    println!(
        "assets: {} images {image_mb:.1} MB (largest {:?}), {mesh_count} meshes {mesh_mb:.1} MB",
        images.len(),
        &images[..images.len().min(8)],
    );
}
