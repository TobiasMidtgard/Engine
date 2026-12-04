//! Draw the baked continent as a shaded relief map, to check the trace by eye:
//!
//! ```sh
//! cargo run -p engine_continent --release --example continent_relief -- out.png [cx cz half_m px]
//! ```
//!
//! Without a window: the whole map. With one: a square of `2 * half_m` around world (cx, cz),
//! `px` pixels wide (the Bell Road: `-9000 -20000 22000 1400`).

use std::path::Path;

use engine_continent::{Continent, Water};
use engine_core::math::DVec2;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).map_or("continent-relief.png", String::as_str);
    let c = Continent::load(Path::new("assets/world/continent")).expect("load");
    let num = |i: usize| args.get(i).and_then(|v| v.parse::<f64>().ok());
    let (center, half, size) = match (num(2), num(3), num(4), num(5)) {
        (Some(x), Some(z), Some(h), Some(p)) => (DVec2::new(x, z), DVec2::splat(h), p as u32),
        _ => {
            let s = c.size_m();
            let mid = c.to_world(DVec2::new(
                c.spec.size_px[0] as f64 / 2.0,
                c.spec.size_px[1] as f64 / 2.0,
            ));
            (mid, s / 2.0, 1536)
        }
    };
    let (w, h) = (size, (size as f64 * half.y / half.x) as u32);
    let m = half.x * 2.0 / w as f64;
    // East is −X: the image's right is −X, its top +Z.
    let at = |i: f64, j: f64| DVec2::new(center.x + half.x - i * m, center.y + half.y - j * m);
    let mut img = image::RgbImage::new(w, h);
    let rows: Vec<Vec<[u8; 3]>> = (0..h)
        .map(|j| {
            (0..w)
                .map(|i| {
                    let p = at(i as f64, j as f64);
                    let s = c.sample(p.x, p.y);
                    let hz = s.height_m;
                    let e = m.max(4.0);
                    let dx = c.height(p.x - e, p.y) - c.height(p.x + e, p.y);
                    let dz = c.height(p.x, p.y + e) - c.height(p.x, p.y - e);
                    let n = engine_core::math::DVec3::new(-dx, 2.0 * e, -dz).normalize();
                    let light = engine_core::math::DVec3::new(0.6, 0.7, 0.4).normalize();
                    let shade = n.dot(light).clamp(0.0, 1.0) * 0.85 + 0.15;
                    let base: [f64; 3] = match s.water {
                        Water::Sea => [0.10, 0.22, 0.45],
                        Water::Lake => [0.20, 0.45, 0.70],
                        Water::Land if s.river > 0.5 => [0.25, 0.50, 0.80],
                        Water::Land if s.road > 0.5 => [0.85, 0.70, 0.45],
                        Water::Land => {
                            let snow = ((hz - 1800.0) / 600.0).clamp(0.0, 1.0);
                            let a = s.arid as f64;
                            let f = s.forest as f64 * 0.5;
                            let g = [0.30 + 0.45 * a, 0.45 + 0.15 * a - 0.12 * f, 0.20 + 0.05 * a];
                            let rock = ((hz - 700.0) / 900.0).clamp(0.0, 1.0) * 0.7;
                            [0, 1, 2].map(|k| {
                                let v = g[k] * (1.0 - rock) + 0.5 * rock;
                                v * (1.0 - snow) + 0.95 * snow
                            })
                        }
                    };
                    let k = if s.water == Water::Land {
                        shade
                    } else {
                        0.6 + 0.4 * shade
                    };
                    base.map(|v| ((v * k).clamp(0.0, 1.0) * 255.0) as u8)
                })
                .collect()
        })
        .collect();
    for (j, row) in rows.iter().enumerate() {
        for (i, px) in row.iter().enumerate() {
            img.put_pixel(i as u32, j as u32, image::Rgb(*px));
        }
    }
    img.save(out).expect("save");
    println!("{out}: {w}x{h}, {m:.1} m a pixel");
}
