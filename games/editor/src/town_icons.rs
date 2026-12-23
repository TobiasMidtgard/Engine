//! Pictures for the Build palette: every piece of the kit and every blueprint drawn small, in
//! the style and roof picked, so that one chooses a thing by its looks and not by its name.
//!
//! A worker thread builds the pieces themselves ([`KitPiece::build`]) and draws them with a
//! small rasterizer: the kit's own colours and cloths, a high sun from the left and light from
//! the sky, seen from the front three-quarter view. A picture takes a few milliseconds and is
//! made the first time its tile comes on the screen.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use engine::core::math::{Quat, Vec2, Vec3, Vec4};
use engine::prelude::*;
use engine_kit::{Art, KitPiece, Mat, material};

use crate::theme;

/// Edge of a picture, pixels (a tile shows it at half that on a 2x screen).
pub const SIZE: usize = 128;
/// How many tiles stand in a row of the palette.
const ROW: f32 = 4.0;
/// What is between two tiles, and the height of a tile's name, points.
pub const GAP: f32 = 3.0;
const WORDS: f32 = 17.0;

/// What a picture shows: pieces, each in its place.
pub type Scene = Vec<(KitPiece, Transform)>;
type Drawn = (String, Vec<u8>);

/// The pictures made so far and the worker that makes the rest.
#[derive(Resource, Default)]
pub struct Icons {
    ready: HashMap<String, egui::TextureHandle>,
    asked: HashSet<String>,
    to_worker: Option<Sender<(String, Scene)>>,
    /// (A resource must be `Sync`; only the palette ever reads it.)
    from_worker: Option<Mutex<Receiver<Drawn>>>,
}

impl Icons {
    /// The picture called `key`; asks for one of `scene` the first time.
    pub fn get(
        &mut self,
        key: &str,
        scene: impl FnOnce() -> Scene,
    ) -> Option<&egui::TextureHandle> {
        if self.asked.insert(key.to_string()) {
            if self.to_worker.is_none() {
                let (to_worker, jobs) = channel::<(String, Scene)>();
                let (done, from_worker) = channel();
                std::thread::Builder::new()
                    .name("palette pictures".into())
                    .spawn(move || {
                        let mut arts = HashMap::new();
                        for (key, scene) in jobs {
                            if done.send((key, draw(&scene, SIZE, &mut arts))).is_err() {
                                break;
                            }
                        }
                    })
                    .ok()?;
                self.to_worker = Some(to_worker);
                self.from_worker = Some(Mutex::new(from_worker));
            }
            if let Some(tx) = &self.to_worker {
                let _ = tx.send((key.to_string(), scene()));
            }
        }
        self.ready.get(key)
    }

    /// Turn finished pictures into textures (once a frame, before the palette is drawn).
    pub fn receive(&mut self, ctx: &egui::Context) {
        let Some(Ok(rx)) = self.from_worker.as_mut().map(Mutex::get_mut) else {
            return;
        };
        for (key, pixels) in rx.try_iter() {
            let image = egui::ColorImage::from_rgba_unmultiplied([SIZE, SIZE], &pixels);
            let name = format!("palette:{key}");
            let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
            self.ready.insert(key, texture);
        }
    }

    /// Whether pictures are still being made.
    pub fn busy(&self) -> bool {
        self.asked.len() > self.ready.len()
    }
}

/// How wide a tile is so that a row of them fills `ui`.
pub fn width(ui: &egui::Ui) -> f32 {
    ((ui.available_width() - GAP * (ROW - 1.0)) / ROW)
        .floor()
        .clamp(56.0, 96.0)
}

/// One thing to pick, `wide` points across: its picture over its name, or its icon until
/// there is one.
pub fn tile(
    ui: &mut egui::Ui,
    wide: f32,
    picture: Option<&egui::TextureHandle>,
    icon: &str,
    label: &str,
    on: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(wide, wide * 0.86 + WORDS), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    let fill = match (on, response.hovered()) {
        (true, _) => theme::ACCENT_DIM,
        (false, true) => theme::HOVER,
        _ => theme::WIDGET.gamma_multiply(0.75),
    };
    p.rect_filled(rect, 4.0, fill);
    if on {
        let edge = egui::Stroke::new(1.5, theme::ACCENT);
        p.rect_stroke(rect, 4.0, edge, egui::StrokeKind::Inside);
    }
    let mut pic = rect;
    pic.max.y -= WORDS;
    match picture {
        Some(t) => {
            let edge = pic.height().min(pic.width()) - 2.0;
            let at = egui::Rect::from_center_size(pic.center(), egui::Vec2::splat(edge));
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            p.image(t.id(), at, uv, egui::Color32::WHITE);
        }
        None => {
            let font = egui::FontId::proportional(24.0);
            let color = theme::TEXT_DIM;
            p.text(pic.center(), egui::Align2::CENTER_CENTER, icon, font, color);
        }
    }
    let color = if on {
        egui::Color32::WHITE
    } else {
        theme::TEXT
    };
    let mut job = egui::text::LayoutJob::single_section(
        label.to_string(),
        egui::TextFormat::simple(egui::FontId::proportional(10.5), color),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 6.0);
    let text = p.layout_job(job);
    let at = egui::pos2(
        rect.center().x - text.size().x * 0.5,
        rect.max.y - WORDS + (WORDS - text.size().y) * 0.5 - 1.0,
    );
    p.galley(at, text, color);
    response
}

// ------------------------------------------------------------------------------- the picture

/// A cloth's picture as the rasterizer reads it.
struct Painted {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

/// How a surface looks from across the room.
struct Look {
    color: Vec4,
    glow: Vec3,
    art: Option<Arc<Painted>>,
}

type Arts = HashMap<Art, Arc<Painted>>;

fn look(mat: Mat, tint: [f32; 3], arts: &mut Arts) -> Look {
    let m = material(mat);
    let mean = mat.under(&m);
    let k = |i: usize| m.base_color[i] * mean[i] * tint[i];
    let glow = Vec3::from_array(m.emissive) * m.emissive_strength.min(1.2);
    let art = match mat {
        Mat::Drawn(art) => Some(
            arts.entry(art)
                .or_insert_with(|| {
                    let image = art.paint();
                    Arc::new(Painted {
                        width: image.width as usize,
                        height: image.height as usize,
                        pixels: image.data,
                    })
                })
                .clone(),
        ),
        _ => None,
    };
    Look {
        color: Vec4::new(k(0), k(1), k(2), m.base_color[3]),
        glow,
        art,
    }
}

fn to_linear(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let c = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

impl Painted {
    fn at(&self, uv: Vec2) -> Vec4 {
        let x = ((uv.x * self.width as f32) as usize).min(self.width - 1);
        let y = ((uv.y * self.height as f32) as usize).min(self.height - 1);
        let p = &self.pixels[(y * self.width + x) * 4..][..4];
        Vec4::new(
            to_linear(p[0]),
            to_linear(p[1]),
            to_linear(p[2]),
            p[3] as f32 / 255.0,
        )
    }
}

/// A corner of a triangle, seen by the camera.
#[derive(Clone, Copy)]
struct Corner {
    /// Right, up and toward the eye, metres.
    at: Vec3,
    normal: Vec3,
    uv: Vec2,
    color: Vec3,
}

/// Draw `scene` as a `size` by `size` picture (RGBA, clear round it).
fn draw(scene: &Scene, size: usize, arts: &mut Arts) -> Vec<u8> {
    // The pieces' triangles, one list a surface.
    let mut parts = Vec::new();
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (piece, at) in scene {
        for (mat, dye, mesh) in piece.build().meshes {
            if matches!(mat, Mat::Runnel | Mat::Drawn(Art::Shaft)) {
                continue;
            }
            let rot: Quat = at.rotation;
            let place = |p: [f32; 3]| rot * Vec3::from(p) + at.translation.as_vec3();
            let corners: Vec<Corner> = mesh
                .vertices
                .iter()
                .map(|v| Corner {
                    at: place(v.position),
                    normal: rot * Vec3::from(v.normal),
                    uv: Vec2::from(v.uv),
                    color: Vec3::new(v.color[0], v.color[1], v.color[2]),
                })
                .collect();
            for c in &corners {
                (low, high) = (low.min(c.at), high.max(c.at));
            }
            let look = look(mat, dye.color(piece.seed), arts);
            parts.push((look, corners, mesh.indices));
        }
    }
    let mut out = vec![0; size * size * 4];
    if parts.is_empty() {
        return out;
    }
    // From in front, a little right and above; what lies flat is seen from higher up.
    let wide = high - low;
    let flat = wide.y < 0.2 * wide.x.max(wide.z);
    let back = if flat {
        Vec3::new(0.4, 1.0, 0.8)
    } else {
        Vec3::new(0.6, 0.5, 1.0)
    }
    .normalize();
    let right = Vec3::Y.cross(back).normalize();
    let up = back.cross(right);
    let seen = |p: Vec3| Vec3::new(p.dot(right), p.dot(up), p.dot(back));
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for c in parts.iter_mut().flat_map(|(_, c, _)| c) {
        c.at = seen(c.at);
        (lo, hi) = (lo.min(c.at), hi.max(c.at));
    }
    let ss = size * 2;
    let scale = ss as f32 * 0.94 / (hi - lo).truncate().max_element().max(1e-4);
    let mid = (lo + hi) * 0.5;
    for c in parts.iter_mut().flat_map(|(_, c, _)| c) {
        c.at.x = (c.at.x - mid.x) * scale + ss as f32 * 0.5;
        c.at.y = (mid.y - c.at.y) * scale + ss as f32 * 0.5;
    }
    let mut depth = vec![f32::NEG_INFINITY; ss * ss];
    let mut color = vec![Vec4::ZERO; ss * ss];
    // What is solid first, then glass, water and fire over it.
    for clear in [false, true] {
        for (look, corners, indices) in &parts {
            let fire = look.art.is_some() && look.glow != Vec3::ZERO;
            if (look.color.w < 0.95 || fire) != clear {
                continue;
            }
            for t in indices.as_chunks::<3>().0 {
                let c = [0, 1, 2].map(|k| corners[t[k] as usize]);
                fill(&c, look, clear, back, ss, &mut depth, &mut color);
            }
        }
    }
    // Black boards and white cloth each get the exposure that shows them.
    let light = |c: &Vec4| c.truncate().min(Vec3::ONE).dot(Vec3::new(0.21, 0.72, 0.07));
    let (sum, n) = color
        .iter()
        .filter(|c| c.w > 0.5)
        .fold((0.0, 0.0), |(s, n), c| (s + light(c), n + 1.0));
    let gain = (0.22 * n / f32::max(sum, 1e-3)).powf(0.7).clamp(0.75, 3.5);
    for y in 0..size {
        for x in 0..size {
            let mut sum = Vec4::ZERO;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let c = color[(y * 2 + dy) * ss + x * 2 + dx];
                sum += (c.truncate() * c.w).extend(c.w);
            }
            let rgb = sum.truncate() * gain / sum.w.max(1e-6);
            let at = (y * size + x) * 4;
            out[at] = to_srgb(rgb.x);
            out[at + 1] = to_srgb(rgb.y);
            out[at + 2] = to_srgb(rgb.z);
            out[at + 3] = (sum.w * 0.25 * 255.0).round() as u8;
        }
    }
    out
}

fn fill(
    t: &[Corner; 3],
    look: &Look,
    clear: bool,
    back: Vec3,
    ss: usize,
    depth: &mut [f32],
    color: &mut [Vec4],
) {
    let [a, b, c] = t.map(|c| c.at);
    let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
    if area.abs() < 1e-9 {
        return;
    }
    let edge = ss as f32 - 1.0;
    let lo = a
        .min(b)
        .min(c)
        .truncate()
        .floor()
        .clamp(Vec2::ZERO, Vec2::splat(edge));
    let hi = a
        .max(b)
        .max(c)
        .truncate()
        .ceil()
        .clamp(Vec2::ZERO, Vec2::splat(edge));
    let sun = Vec3::new(-0.45, 0.8, 0.55).normalize();
    for y in lo.y as usize..=hi.y as usize {
        for x in lo.x as usize..=hi.x as usize {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = ((b.x - px) * (c.y - py) - (c.x - px) * (b.y - py)) / area;
            let w1 = ((c.x - px) * (a.y - py) - (a.x - px) * (c.y - py)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let i = y * ss + x;
            let z = a.z * w0 + b.z * w1 + c.z * w2;
            if z <= depth[i] {
                continue;
            }
            let mut albedo = look.color;
            let mut glow = look.glow;
            if let Some(art) = &look.art {
                let s = art.at(t[0].uv * w0 + t[1].uv * w1 + t[2].uv * w2);
                if !clear && s.w < 0.45 {
                    continue;
                }
                albedo *= s;
                glow *= s.truncate();
            }
            let tint = t[0].color * w0 + t[1].color * w1 + t[2].color * w2;
            let mut n = (t[0].normal * w0 + t[1].normal * w1 + t[2].normal * w2).normalize_or(back);
            // (Both sides lit: cloth is one sheet.)
            if n.dot(back) < 0.0 {
                n = -n;
            }
            let light = 1.5 * n.dot(sun).max(0.0) + 0.55 * (0.5 + 0.5 * n.y) + 0.12;
            let rim = (1.0 - n.dot(back).max(0.0)).powi(3) * 0.05;
            let lit = albedo.truncate() * tint * light + Vec3::splat(rim) + glow;
            if clear {
                let under = color[i];
                let cover = albedo.w;
                let whole = cover + under.w * (1.0 - cover);
                let mix = lit * cover + under.truncate() * under.w * (1.0 - cover);
                color[i] = (mix / whole.max(1e-4)).extend(whole);
            } else {
                depth[i] = z;
                color[i] = lit.extend(1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_kit::Style;

    /// Every piece of the palette and every blueprint has a picture that fills its tile.
    /// (`TOWN_ICONS=<folder>` writes them there, to be looked at, `TOWN_ICONS_SIZE` pixels
    /// wide; `TOWN_ICONS_ONLY="tent,Abbey"` only those, every piece in all its kinds
    /// and its first eight seeds.)
    #[test]
    fn everything_in_the_palette_has_a_picture() {
        let folder = std::env::var("TOWN_ICONS").ok();
        let size = std::env::var("TOWN_ICONS_SIZE").ok();
        let size = size.and_then(|s| s.parse().ok()).unwrap_or(SIZE);
        let only = std::env::var("TOWN_ICONS_ONLY").ok();
        let wanted = |key: &str| {
            only.as_ref()
                .is_none_or(|o| o.split(',').any(|k| key.split('.').next() == Some(k)))
        };
        let mut arts = Arts::new();
        let pieces = crate::kit::PIECES.iter().map(|p| {
            let piece = KitPiece::new(p.key, Style::Timber);
            (p.key.to_string(), vec![(piece, Transform::IDENTITY)])
        });
        let kinds = crate::kit::PIECES.iter().flat_map(|p| {
            let kinds = if only.is_some() {
                crate::kit::kinds(p.key)
            } else {
                &[]
            };
            kinds.iter().map(|&(name, flags)| {
                let piece = KitPiece::new(p.key, Style::Timber).flags(flags);
                let key = format!("{}.{}", p.key, name.replace(' ', "_"));
                (key, vec![(piece, Transform::IDENTITY)])
            })
        });
        let plans = crate::town_blueprints::BLUEPRINTS.iter().map(|b| {
            let plan = crate::town_blueprints::plan(b.key, b.size, Style::Timber, None, false);
            (
                b.key.to_string(),
                plan.items.into_iter().map(|i| (i.piece, i.at)).collect(),
            )
        });
        let places = crate::town_settle::Kind::ALL.iter().map(|k| {
            let scene = crate::town_settle::picture(*k);
            (k.label().to_string(), scene)
        });
        // (And what the dice make of a piece that is looked at: its next seven seeds.)
        let rolls = crate::kit::PIECES.iter().filter(|_| only.is_some());
        let rolls = rolls.flat_map(|p| {
            (1..8).map(|seed| {
                let piece = KitPiece::new(p.key, Style::Timber).seed(seed);
                let key = format!("{}.seed_{seed}", p.key);
                (key, vec![(piece, Transform::IDENTITY)])
            })
        });
        let all = pieces.chain(kinds).chain(rolls).chain(plans).chain(places);
        for (key, scene) in all.filter(|(key, _)| wanted(key)) {
            let scene: Scene = scene;
            let pixels = draw(&scene, 64, &mut arts);
            let seen = pixels.chunks(4).filter(|p| p[3] > 100).count();
            assert!(seen > 40, "{key}: {seen} pixels");
            if let Some(folder) = &folder {
                let pixels = draw(&scene, size, &mut arts);
                let kind = if scene.len() > 1 { "plan_" } else { "" };
                std::fs::write(format!("{folder}/{kind}{key}.rgba"), pixels).expect("written");
            }
        }
    }
}
