//! Texture compression (`RenderSettings::texture_compression`): once a material image has been
//! drawn unchanged for `COMPRESS_AFTER_FRAMES`, the renderer block-compresses it on the GPU and
//! swaps it in. The picture stays close to the RGBA8 one, color goes BC7 and one-channel slots
//! BC4, and images that can't be compressed stay as they were. Needs a GPU or a software Vulkan
//! driver (lavapipe); passes with a note when neither is available.

use std::path::Path;
use std::time::Instant;

use engine_assets::{AssetPlugin, Assets, Handle};
use engine_core::prelude::*;
use engine_render::image_cache::{COMPRESS_AFTER_FRAMES, DEFAULT_MS_PER_MTEXEL, ImageMemoryStats};
use engine_render::prelude::*;
use engine_render::{Exposure, RenderDisabled, Renderer, TextureUse, capture_now, wgpu};
use image::RgbaImage;

const SIZE: u32 = 192;

/// A still headless scene (no jitter, grain or temporal effects) looking at the origin from +Z.
fn still_app(compression: TextureCompression) -> App {
    engine_core::log::init("error");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = SIZE;
        w.height = SIZE;
    }
    app.add_plugins(AssetPlugin {
        hot_reload: false,
        root: None,
    });
    app.add_plugins(RenderPlugin);
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.texture_compression = compression;
        s.texture_compression_on_cpu = true;
        s.anti_aliasing = AntiAliasing::None;
        s.film_grain = 0.0;
        s.sky_cloud_layer = false;
        s.volumetric_fog = false;
        s.screen_space_reflections = false;
        s.screen_space_gi = false;
        s.ambient_occlusion = false;
        s.contact_shadow_length = 0.0;
        s.shadow_map_size = 512;
        s.far_shadow_distance = 0.0;
        // The probes' light and the frame's ray scene settle over frames, and the scenes
        // compared here run different counts (until compressed): on CI 70 against 133 frames
        // read "mean 2.2" with the ray-traced lighting on by default. Neither is the subject.
        s.probe_gi = false;
        s.trial_cuts_more &= !engine_render::settings::trial_cut_more::RAYS;
    }
    app.world.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 14.0 },
            ..Camera::perspective(60.0)
        },
        Transform::from_xyz(0.0, 0.0, 2.2).looking_at(DVec3::ZERO, Vec3::Y),
    ));
    app.world.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(0.3, -0.3, -1.0), Vec3::Y),
    ));
    app
}

/// A photo-like texture: smooth gradients (where BC1 bands and BC7 doesn't) with fine detail.
fn photo(size: u32) -> Image {
    let mut image = Image::from_fn(size, size, true, |x, y| {
        let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
        let detail = ((x * 7 + y * 13) % 17) as f32 / 17.0 * 24.0;
        [
            (40.0 + 180.0 * u + detail) as u8,
            (60.0 + 140.0 * v) as u8,
            (200.0 - 120.0 * u * v + detail * 0.5) as u8,
            255,
        ]
    });
    image.generate_mips();
    image
}

fn add(app: &mut App, image: Image) -> Handle<Image> {
    app.world.resource_mut::<Assets<Image>>().add(image)
}

/// Run `frames` frames; false (with a note) when there is no GPU.
fn run(app: &mut App, frames: usize, test: &str) -> bool {
    app.update_n(frames);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping {test}: no GPU ({})", d.0);
        return false;
    }
    true
}

fn bc_supported(app: &App) -> bool {
    let shared = &app.world.resource::<Renderer>().shared;
    let ok = shared
        .features
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        && shared.adapter_info.backend != wgpu::Backend::Gl;
    if !ok {
        eprintln!("skipping: the GPU has no BC formats");
    }
    ok
}

fn cache(app: &App) -> ImageMemoryStats {
    app.world.resource::<Renderer>().shared.images.stats()
}

/// Render a frame and read it back. Panics on GPU validation errors.
fn shot(app: &mut App, name: &str) -> RgbaImage {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("texture_compression_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(&path, Path::new(&out).join(format!("{name}.png")));
    }
    let gpu_errors: Vec<String> = engine_core::log::log_buffer()
        .tail(64, Some("error"))
        .into_iter()
        .filter(|l| l.message.contains("GPU error"))
        .map(|l| l.message)
        .collect();
    assert!(
        gpu_errors.is_empty(),
        "GPU errors in {name}: {gpu_errors:#?}"
    );
    image::open(&path).expect("png").to_rgba8()
}

/// Mean and largest per-channel difference between two shots.
fn difference(a: &RgbaImage, b: &RgbaImage) -> (f32, u8) {
    let (mut sum, mut max) = (0u64, 0u8);
    for (p, q) in a.pixels().zip(b.pixels()) {
        for k in 0..3 {
            let d = p.0[k].abs_diff(q.0[k]);
            sum += d as u64;
            max = max.max(d);
        }
    }
    (sum as f32 / (a.width() * a.height() * 3) as f32, max)
}

/// The scene: a textured quad with a color map and an occlusion map, drawn until compressed.
fn scene(compression: TextureCompression, name: &str) -> Option<(App, RgbaImage)> {
    let mut app = still_app(compression);
    let color = add(&mut app, photo(256));
    let mut ao = Image::from_fn(128, 128, false, |x, y| {
        let g = (128 + (x as i32 - 64) + (y as i32 - 64) / 2).clamp(0, 255) as u8;
        [g, g, g, 255]
    });
    ao.generate_mips();
    let ao = add(&mut app, ao);
    let mut material = StandardMaterial::color(1.0, 1.0, 1.0)
        .with_roughness(0.9)
        .with_base_color_texture(color);
    material.occlusion_texture = Some(ao);
    app.world.spawn((
        Transform::default(),
        MeshRenderer::new(Shape::Quad { size: [2.0, 2.0] }, material),
    ));
    if !run(&mut app, 4, name) || !bc_supported(&app) {
        return None;
    }
    assert_eq!(cache(&app).compressed, 0, "compressed before the delay");
    // The encoders build on a thread (slowly under a software GPU): draw until both slots are
    // compressed, or for as many frames as the delay when nothing is to be compressed.
    let started = Instant::now();
    app.update_n(COMPRESS_AFTER_FRAMES as usize + 2);
    let mut frames = COMPRESS_AFTER_FRAMES + 2;
    while compression != TextureCompression::Off && cache(&app).compressed < 2 && frames < 2000 {
        app.update();
        frames += 1;
    }
    eprintln!(
        "{name}: {frames} frames in {:.2} s",
        started.elapsed().as_secs_f32()
    );
    let shot = shot(&mut app, name);
    Some((app, shot))
}

#[test]
fn material_images_compress_and_look_the_same() {
    let Some((_, plain)) = scene(TextureCompression::Off, "plain") else {
        return;
    };
    let Some((app, compressed)) = scene(TextureCompression::Quality, "bc7") else {
        return;
    };
    let stats = cache(&app);
    eprintln!("compressed: {stats:?}");
    // Color (BC7, 256² with mips) and occlusion (BC4, 128² with mips).
    assert_eq!(stats.compressed, 2, "both slots compressed: {stats:?}");
    let rgba = |s: u64| (1..=8).map(|l| (s >> (l - 1)).pow(2)).sum::<u64>() * 4;
    let saved = rgba(256) * 3 / 4 + rgba(128) * 7 / 8;
    assert!(
        stats.bytes_compressed_away.abs_diff(saved) < saved / 50,
        "saved {} bytes, expected about {saved}",
        stats.bytes_compressed_away
    );
    let renderer = app.world.resource::<Renderer>();
    let images = app.world.resource::<Assets<Image>>();
    let handles: Vec<_> = images.iter().map(|(h, _)| h).collect();
    // Each image only has the view it was drawn with (with released pixels no other view can
    // be made).
    let format = |usage| -> Vec<_> {
        handles
            .iter()
            .filter_map(|&h| renderer.shared.image_texture_for(images, h, usage))
            .map(|t| t.format())
            .collect()
    };
    let formats = (format(TextureUse::Color), format(TextureUse::Red));
    assert!(
        formats.0.contains(&wgpu::TextureFormat::Bc7RgbaUnormSrgb),
        "the color map is BC7 sRGB: {formats:?}"
    );
    assert!(
        formats.1.contains(&wgpu::TextureFormat::Bc4RUnorm),
        "the occlusion map is BC4: {formats:?}"
    );

    let (mean, max) = difference(&plain, &compressed);
    eprintln!("BC7 vs RGBA8: mean {mean:.3}, max {max}");
    assert!(mean < 1.5, "the picture changed: mean {mean}");
    assert!(max < 24, "a pixel changed a lot: {max}");
}

/// A quad whose metallic-roughness map also holds its occlusion in red (the usual packing),
/// drawn until its maps are compressed. `shared`: the material names one image for both
/// slots; else the occlusion slot gets its own image with the same pixels.
fn packed_scene(shared: bool, name: &str) -> Option<(App, RgbaImage)> {
    let mut app = still_app(TextureCompression::Quality);
    let color = add(&mut app, photo(256));
    let packed = || {
        let mut image = Image::from_fn(256, 256, false, |x, y| {
            // Occlusion in soft blotches, roughness in stripes, a metal patch.
            let (u, v) = (x as f32 / 256.0, y as f32 / 256.0);
            let occlusion = 150.0 + 100.0 * (u * 9.0).sin() * (v * 7.0).cos();
            let roughness = 90.0 + 120.0 * ((x / 16) % 2) as f32 + ((x * 5 + y * 3) % 11) as f32;
            let metal = if (x / 64 + y / 64) % 2 == 0 { 255 } else { 0 };
            [occlusion as u8, roughness as u8, metal, 255]
        });
        image.generate_mips();
        image
    };
    let orm = add(&mut app, packed());
    let occlusion = if shared { orm } else { add(&mut app, packed()) };
    let mut material = StandardMaterial::color(1.0, 1.0, 1.0)
        .with_base_color_texture(color)
        .with_metallic_roughness_texture(orm);
    material.occlusion_texture = Some(occlusion);
    app.world.spawn((
        Transform::default(),
        MeshRenderer::new(Shape::Quad { size: [2.0, 2.0] }, material),
    ));
    if !run(&mut app, 4, name) || !bc_supported(&app) {
        return None;
    }
    let maps = if shared { 2 } else { 3 };
    let mut frames = 0;
    while cache(&app).compressed < maps && frames < 2000 {
        app.update();
        frames += 1;
    }
    // The compressed copies are bound at the next material check.
    app.update_n(70);
    let shot = shot(&mut app, name);
    Some((app, shot))
}

#[test]
fn an_occlusion_map_packed_with_roughness_goes_to_the_gpu_once() {
    let Some((split_app, split)) = packed_scene(false, "packed_split") else {
        return;
    };
    let Some((shared_app, shared)) = packed_scene(true, "packed_shared") else {
        return;
    };
    let (split_stats, shared_stats) = (cache(&split_app), cache(&shared_app));
    eprintln!("split {split_stats:?}\nshared {shared_stats:?}");
    // Color and the packed map, each once; the split scene adds a one-channel occlusion map.
    assert_eq!(
        (shared_stats.uploads, shared_stats.compressed),
        (2, 2),
        "the packed map went up or was compressed more than once: {shared_stats:?}"
    );
    assert_eq!((split_stats.uploads, split_stats.compressed), (3, 3));
    // Occlusion read from the full copy's red looks like occlusion read from its own map.
    let (mean, max) = difference(&split, &shared);
    eprintln!("occlusion from the packed map vs its own: mean {mean:.3}, max {max}");
    // Measured: mean 0.35, largest 2 (BC7's red against BC4's).
    assert!(mean < 0.7, "the picture changed: mean {mean}");
    assert!(max < 6, "a pixel changed a lot: {max}");
}

/// Frames each preset scene runs after its first four, at least.
const PRESET_FRAMES: usize = 240;

/// A wall of generated brick beside one of generated rock, drawn until their maps are
/// compressed and bound (or for as many frames when nothing is to be compressed).
fn preset_scene(compression: TextureCompression, name: &str) -> Option<(App, RgbaImage)> {
    let mut app = still_app(compression);
    app.world
        .resource_mut::<RenderSettings>()
        .material_texture_size = 256;
    for (x, preset) in [(-0.75, MaterialPreset::Brick), (0.75, MaterialPreset::Rock)] {
        app.world.spawn((
            Transform::from_xyz(x, 0.0, 0.0),
            MeshRenderer::new(
                Shape::Quad { size: [1.4, 2.0] },
                StandardMaterial::preset(preset),
            ),
        ));
    }
    if !run(&mut app, 4, name) || !bc_supported(&app) {
        return None;
    }
    let started = Instant::now();
    let mut frames = 0;
    // Four maps a preset.
    while compression != TextureCompression::Off && cache(&app).compressed < 8 && frames < 2000 {
        app.update();
        frames += 1;
    }
    // Materials look for new textures every 64 frames (`mesh_feature`). Both scenes then
    // end at the same frame (unless compressing took longer), so what settles over frames
    // has settled as far in each: 70 against 133 frames once differed by "mean 2.2" on CI.
    let settle = 70.max(PRESET_FRAMES.saturating_sub(frames));
    app.update_n(settle);
    eprintln!(
        "{name}: {} frames in {:.2} s",
        frames + settle,
        started.elapsed().as_secs_f32()
    );
    let shot = shot(&mut app, name);
    Some((app, shot))
}

#[test]
fn generated_material_maps_compress_and_look_the_same() {
    let Some((plain_app, plain)) = preset_scene(TextureCompression::Off, "presets_plain") else {
        return;
    };
    let sets = |app: &App| {
        let shared = &app.world.resource::<Renderer>().shared;
        [MaterialPreset::Brick, MaterialPreset::Rock].map(|p| shared.material_textures(p, 256))
    };
    assert!(sets(&plain_app).iter().all(|s| !s.compressed()));
    drop(plain_app);
    let Some((app, compressed)) = preset_scene(TextureCompression::Quality, "presets_bc") else {
        return;
    };
    let stats = cache(&app);
    assert_eq!(stats.compressed, 8, "four maps of two presets: {stats:?}");
    // Base color, normal and ORM go BC7 (a quarter), height BC4 (an eighth).
    let rgba = (1..=9).map(|l| (256u64 >> (l - 1)).pow(2)).sum::<u64>() * 4;
    let saved = 2 * (rgba * 3 / 4 * 3 + rgba * 7 / 8);
    assert!(
        stats.bytes_compressed_away.abs_diff(saved) < saved / 50,
        "saved {} bytes, expected about {saved}",
        stats.bytes_compressed_away
    );
    assert!(
        sets(&app).iter().all(|s| s.compressed()),
        "materials get the compressed sets"
    );
    // The maps can still be read back as pixels.
    let maps = app
        .world
        .resource::<Renderer>()
        .shared
        .read_material_maps(MaterialPreset::Brick, 256)
        .expect("maps");
    assert_eq!(maps.base_color.data.len(), 256 * 256 * 4);
    assert_eq!(maps.non_finite_texels, 0);

    let (mean, max) = difference(&plain, &compressed);
    let off = plain
        .pixels()
        .zip(compressed.pixels())
        .filter(|(p, q)| (0..3).any(|k| p.0[k].abs_diff(q.0[k]) > 12))
        .count();
    eprintln!("generated maps, BC vs RGBA8: mean {mean:.3}, max {max}, {off} pixels over 12");
    // This comparison fails now and then on CI (mean 2.2 and max 130, twice in a dozen runs on
    // 2 Dec) and never in 17 runs here: say where the pictures differ and on what machine.
    let where_ = || where_they_differ(&plain, &compressed, &app);
    // As close as compressed material images are (above), but for the dark cracks between
    // stones and bricks, where a pixel on a crack's edge can change more.
    assert!(mean < 1.5, "the picture changed: mean {mean}\n{}", where_());
    assert!(
        off < (SIZE * SIZE) as usize * 3 / 1000,
        "{off} pixels changed by more than 12 of 255\n{}",
        where_()
    );
    assert!(max < 64, "a pixel changed a lot: {max}\n{}", where_());
}

/// Where `a` and `b` differ (the mean difference over each of 4x4 cells of the picture, and
/// each picture's mean), the adapter and the CPU: for a comparison that fails only on CI.
fn where_they_differ(a: &RgbaImage, b: &RgbaImage, app: &App) -> String {
    let cell = SIZE / 4;
    let mut grid = String::new();
    for cy in 0..4 {
        for cx in 0..4 {
            let (mut sum, mut n) = (0u64, 0u64);
            for y in cy * cell..(cy + 1) * cell {
                for x in cx * cell..(cx + 1) * cell {
                    let (p, q) = (a.get_pixel(x, y), b.get_pixel(x, y));
                    sum += (0..3).map(|k| p.0[k].abs_diff(q.0[k]) as u64).sum::<u64>();
                    n += 3;
                }
            }
            grid += &format!("{:6.2}", sum as f64 / n as f64);
        }
        grid += "\n";
    }
    let mean = |i: &RgbaImage| {
        let s: u64 = i
            .pixels()
            .map(|p| (0..3).map(|k| p.0[k] as u64).sum::<u64>())
            .sum();
        s as f64 / (i.width() * i.height() * 3) as f64
    };
    let info = &app.world.resource::<Renderer>().shared.adapter_info;
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|c| {
            c.lines()
                .find(|l| l.starts_with("model name"))
                .map(|l| l.to_string())
        })
        .unwrap_or_default();
    format!(
        "mean difference by cell (top row first):\n{grid}picture means: plain {:.2}, compressed {:.2}\n\
         adapter: {} ({}, {}); {cpu}",
        mean(a),
        mean(b),
        info.name,
        info.driver,
        info.driver_info
    )
}

/// A quad drawn small, so its texture's smaller levels show, with an image of 200×120 texels:
/// its levels halve to 50×30, 25×15, 12×7, 6×3, which are not whole 4×4 blocks. The right and
/// lower edges are bright against a dark middle, where a block fitted to black texels past the
/// edge would show.
fn odd_levels_scene(compression: TextureCompression, name: &str) -> Option<(App, RgbaImage)> {
    let mut app = still_app(compression);
    let mut image = Image::from_fn(200, 120, true, |x, y| {
        let edge = x >= 192 || y >= 112;
        let detail = ((x * 5 + y * 11) % 13) as u8 * 3;
        if edge {
            [250, 240 - detail, 200, 255]
        } else {
            [40 + detail, 70 + (x / 2) as u8, 30 + y as u8, 255]
        }
    });
    image.generate_mips();
    let image = add(&mut app, image);
    // Five quads, each half the size of the one before: about 120 pixels wide down to 8.
    let places = [
        (-0.4, 0.45),
        (-0.8, -0.5),
        (-0.1, -0.5),
        (0.3, -0.5),
        (0.55, -0.5),
    ];
    for (i, (x, y)) in places.into_iter().enumerate() {
        let size = 1.6 / (1 << i) as f32;
        app.world.spawn((
            Transform::from_xyz(x, y, 0.0),
            MeshRenderer::new(
                Shape::Quad {
                    size: [size, size * 0.6],
                },
                StandardMaterial::color(1.0, 1.0, 1.0)
                    .with_roughness(0.9)
                    .with_base_color_texture(image),
            ),
        ));
    }
    if !run(&mut app, 4, name) || !bc_supported(&app) {
        return None;
    }
    app.update_n(COMPRESS_AFTER_FRAMES as usize + 2);
    let mut frames = COMPRESS_AFTER_FRAMES + 2;
    while compression != TextureCompression::Off && cache(&app).compressed < 1 && frames < 2000 {
        app.update();
        frames += 1;
    }
    let shot = shot(&mut app, name);
    Some((app, shot))
}

#[test]
fn an_image_whose_smaller_levels_are_not_whole_blocks_compresses_and_looks_the_same() {
    let Some((_, plain)) = odd_levels_scene(TextureCompression::Off, "odd_plain") else {
        return;
    };
    let Some((app, compressed)) = odd_levels_scene(TextureCompression::Quality, "odd_bc7") else {
        return;
    };
    let stats = cache(&app);
    assert_eq!(stats.compressed, 1, "the image is compressed: {stats:?}");
    let renderer = app.world.resource::<Renderer>();
    let images = app.world.resource::<Assets<Image>>();
    let formats: Vec<_> = images
        .iter()
        .filter_map(|(h, _)| {
            renderer
                .shared
                .image_texture_for(images, h, TextureUse::Color)
        })
        .map(|t| (t.format(), t.mip_levels))
        .collect();
    assert!(
        formats.contains(&(wgpu::TextureFormat::Bc7RgbaUnormSrgb, 8)),
        "BC7 with every level: {formats:?}"
    );
    let (mean, max) = difference(&plain, &compressed);
    eprintln!("odd levels, BC7 vs RGBA8: mean {mean:.3}, max {max}");
    assert!(mean < 1.5, "the picture changed: mean {mean}");
    assert!(max < 24, "a pixel changed a lot: {max}");
}

#[test]
fn images_that_dont_split_into_blocks_and_exact_slots_stay_rgba8() {
    let mut app = still_app(TextureCompression::Quality);
    // 102 texels are not whole 4×4 blocks.
    let mut odd = Image::from_fn(102, 102, true, |x, _| [x as u8, 90, 40, 255]);
    odd.generate_mips();
    let odd = add(&mut app, odd);
    let lut = add(&mut app, photo(64));
    app.world.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Quad { size: [2.0, 2.0] },
            StandardMaterial::color(1.0, 1.0, 1.0).with_base_color_texture(odd),
        ),
    ));
    if !run(&mut app, 2, "stay_rgba8") || !bc_supported(&app) {
        return;
    }
    {
        let renderer = app.world.resource::<Renderer>();
        let images = app.world.resource::<Assets<Image>>();
        renderer
            .shared
            .image_texture_for(images, lut, TextureUse::Exact)
            .expect("uploaded");
    }
    app.update_n(COMPRESS_AFTER_FRAMES as usize + 4);
    let renderer = app.world.resource::<Renderer>();
    let images = app.world.resource::<Assets<Image>>();
    // Keep asking, as a feature drawing it would.
    let exact = renderer
        .shared
        .image_texture_for(images, lut, TextureUse::Exact)
        .expect("uploaded");
    let odd = renderer
        .shared
        .image_texture_for(images, odd, TextureUse::Color)
        .expect("uploaded");
    assert_eq!(
        exact.format(),
        wgpu::TextureFormat::Rgba8UnormSrgb.remove_srgb_suffix()
    );
    assert_eq!(odd.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
    assert_eq!(cache(&app).compressed, 0);
}

#[test]
fn compact_mode_uses_bc1_for_opaque_color_and_two_channel_slots_get_bc5() {
    let mut app = still_app(TextureCompression::Compact);
    let opaque = add(&mut app, photo(64));
    let mut cutout = photo(64);
    cutout
        .data
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .step_by(3)
        .for_each(|p| p[3] = 0);
    cutout.generate_mips();
    let cutout = add(&mut app, cutout);
    let mut normals = Image::from_fn(64, 64, false, |x, y| [x as u8 * 4, y as u8 * 4, 255, 255]);
    normals.generate_mips();
    let normals = add(&mut app, normals);
    if !run(&mut app, 1, "compact") || !bc_supported(&app) {
        return;
    }
    let ask = |app: &App, h, usage| {
        let images = app.world.resource::<Assets<Image>>();
        app.world
            .resource::<Renderer>()
            .shared
            .image_texture_for(images, h, usage)
            .expect("uploaded")
    };
    let first = ask(&app, opaque, TextureUse::Color);
    ask(&app, cutout, TextureUse::Color);
    ask(&app, normals, TextureUse::RedGreen);
    app.update_n(COMPRESS_AFTER_FRAMES as usize + 2);
    let mut frames = 0;
    while cache(&app).compressed < 3 && frames < 2000 {
        app.update();
        frames += 1;
    }
    let (opaque, cutout, normals) = (
        ask(&app, opaque, TextureUse::Color),
        ask(&app, cutout, TextureUse::Color),
        ask(&app, normals, TextureUse::RedGreen),
    );
    assert_eq!(opaque.format(), wgpu::TextureFormat::Bc1RgbaUnormSrgb);
    assert_eq!(cutout.format(), wgpu::TextureFormat::Bc7RgbaUnormSrgb);
    assert_eq!(normals.format(), wgpu::TextureFormat::Bc5RgUnorm);
    // A feature sees the swap as a new id and rebuilds its bind groups.
    assert_ne!(first.id, opaque.id);
    assert_eq!(
        (opaque.width, opaque.height, opaque.mip_levels),
        (first.width, first.height, first.mip_levels)
    );
    let _ = shot(&mut app, "compact");
}

/// A 512² color map drawn until compressed, in play (with `play_ms` of GPU a frame) or behind
/// a loading screen (with all the time it wants). Returns the shot and, for each frame that
/// compressed any, the texels it compressed and the GPU time per million texels it budgeted with.
fn big_image(loading: bool, play_ms: f32, name: &str) -> Option<(RgbaImage, Vec<(u64, f32)>)> {
    let mut app = still_app(TextureCompression::Quality);
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.texture_compression_ms = play_ms;
        s.texture_compression_loading_ms = 1e9;
    }
    if loading {
        app.world
            .insert_resource(engine_world::LoadingBudget::default());
    }
    let color = add(&mut app, photo(512));
    app.world.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Quad { size: [2.0, 2.0] },
            StandardMaterial::color(1.0, 1.0, 1.0)
                .with_roughness(0.9)
                .with_base_color_texture(color),
        ),
    ));
    if !run(&mut app, 2, name) || !bc_supported(&app) {
        return None;
    }
    let mut slices = Vec::new();
    let mut before = cache(&app).texels_compressed;
    let mut frames = 0;
    while cache(&app).compressed < 1 && frames < 2000 {
        app.update();
        frames += 1;
        let now = cache(&app).texels_compressed;
        if now > before {
            // The rate is updated before the frame budgets, so after the frame it is the one
            // the frame used.
            let rate = app
                .world
                .resource::<Renderer>()
                .shared
                .images
                .compress_ms_per_mtexel();
            slices.push((now - before, rate));
        }
        before = now;
    }
    assert_eq!(
        cache(&app).compressed,
        1,
        "{name}: not compressed in {frames} frames"
    );
    Some((shot(&mut app, name), slices))
}

#[test]
fn big_images_compress_within_a_gpu_time_budget_in_play_and_at_once_while_loading() {
    const PLAY_MS: f32 = 0.2;
    let Some((play, slices)) = big_image(false, PLAY_MS, "big_play") else {
        return;
    };
    let Some((loading, at_once)) = big_image(true, PLAY_MS, "big_loading") else {
        return;
    };
    // Levels under a block across are padded to one.
    let texels: u64 = (0..10)
        .map(|l| (512u64 >> l).next_multiple_of(4).pow(2))
        .sum();
    let rates: Vec<f32> = slices.iter().map(|s| s.1).collect();
    eprintln!(
        "in play: {} frames, {:?} texels, rates {:?}; loading: {at_once:?}",
        slices.len(),
        slices.iter().map(|s| s.0).collect::<Vec<_>>(),
        rates
    );
    // Every level, once, spread over frames that each fit the budget at the rate measured so
    // far (or take one block row, at least; a slice may go over by part of one).
    assert_eq!(slices.iter().map(|s| s.0).sum::<u64>(), texels);
    assert!(slices.len() >= 3, "spread over {} frames", slices.len());
    for &(t, rate) in &slices {
        let budget = (PLAY_MS / rate * 1e6) as u64;
        assert!(
            t <= budget.max(4 * 512) + 4 * 512,
            "{t} texels in a frame, over {budget} at {rate} ms per million"
        );
    }
    let timestamps = app_features_have_timestamps();
    if timestamps {
        assert!(
            rates.iter().any(|&r| r != DEFAULT_MS_PER_MTEXEL),
            "the rate was never measured: {rates:?}"
        );
    }
    assert_eq!(
        at_once.iter().map(|s| s.0).collect::<Vec<_>>(),
        vec![texels],
        "behind a loading screen with time to spare it goes at once"
    );
    // The same profile either way: the same picture.
    let (mean, max) = difference(&play, &loading);
    eprintln!("sliced vs at once: mean {mean:.3}, max {max}");
    assert!(mean < 0.5, "slicing changed the picture: mean {mean}");
}

/// Whether the device can write timestamps (the renderer asks for them where there are).
fn app_features_have_timestamps() -> bool {
    let app = still_app(TextureCompression::Off);
    let mut app = app;
    if !run(&mut app, 1, "timestamps") {
        return false;
    }
    app.world
        .resource::<Renderer>()
        .shared
        .features
        .contains(wgpu::Features::TIMESTAMP_QUERY)
}
