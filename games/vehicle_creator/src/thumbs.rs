//! Pictures of parts and whole craft for the shelf, the staging list and the design gallery:
//! their real drawn meshes, lit and rasterized on the processor on background threads, so
//! the shelf shows exactly the part you get and the frame never waits for it.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

use engine::prelude::*;
use engine_vehicles::craft::catalog::{CATALOG, Category, PartKind};
use engine_vehicles::craft::geometry::Form;
use engine_vehicles::craft::mesh::materials::Mat;
use engine_vehicles::craft::mesh::parts::{self, Context, Mover, Paint};
use engine_vehicles::craft::{self, CraftDesign, Part, Placed};

/// Part pictures are square, craft pictures wide (pixels).
const PART_PX: usize = 160;
const CRAFT_PX: (usize, usize) = (400, 225);
/// Samples a pixel's side is cut into.
const SS: usize = 2;

/// The picture of a part.
pub fn part_key(kind: PartKind) -> String {
    format!("vc.part.{}", kind.id())
}

/// The picture of an example craft or a saved design.
pub fn craft_key(name: &str) -> String {
    format!("vc.craft.{name}")
}

/// The picture of a marking shape.
pub fn mark_key(shape: u8) -> String {
    format!("vc.mark.{shape}")
}

struct Shot {
    key: String,
    w: usize,
    h: usize,
    px: Vec<u8>,
}

#[derive(Resource)]
pub struct Thumbs {
    rx: Mutex<Receiver<Shot>>,
    tx: Sender<Shot>,
    /// Asked for already.
    asked: HashSet<String>,
    waiting: usize,
}

impl Default for Thumbs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            rx: Mutex::new(rx),
            tx,
            asked: HashSet::new(),
            waiting: 0,
        }
    }
}

impl Thumbs {
    /// Draw every part of the catalogue in the background.
    pub fn parts(&mut self) {
        let jobs: Vec<(String, Job)> = CATALOG
            .iter()
            .map(|d| (part_key(d.kind), Job::Part(d.kind)))
            .chain((0..craft::DECALS.len() as u8).map(|k| (mark_key(k), Job::Mark(k))))
            .collect();
        self.ask(jobs);
    }

    /// Draw whole designs in the background (each once, unless `again`).
    pub fn crafts(&mut self, designs: Vec<(String, CraftDesign)>, again: bool) {
        if again {
            for (n, _) in &designs {
                self.asked.remove(&craft_key(n));
            }
        }
        let jobs = designs
            .into_iter()
            .map(|(n, d)| (craft_key(&n), Job::Craft(Box::new(d))))
            .collect();
        self.ask(jobs);
    }

    fn ask(&mut self, jobs: Vec<(String, Job)>) {
        let jobs: Vec<(String, Job)> = jobs
            .into_iter()
            .filter(|(k, _)| self.asked.insert(k.clone()))
            .collect();
        if jobs.is_empty() {
            return;
        }
        self.waiting += jobs.len();
        let n = std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 2)
            .clamp(1, 6);
        let queue = std::sync::Arc::new(Mutex::new(jobs));
        for _ in 0..n {
            let (queue, tx) = (queue.clone(), self.tx.clone());
            std::thread::spawn(move || {
                loop {
                    let Some((key, job)) = queue.lock().ok().and_then(|mut q| q.pop()) else {
                        return;
                    };
                    if tx.send(job.draw(key)).is_err() {
                        return;
                    }
                }
            });
        }
    }
}

/// Ask for pictures of saved crafts, drawn afresh. A blank stands in for each new one: the
/// UI remembers a picture it did not find and would never look for it again.
pub fn saved(world: &mut World, designs: Vec<(String, CraftDesign)>) {
    if let Some(mut lib) = world.get_resource_mut::<engine_ui::icons::IconLibrary>() {
        for (n, _) in &designs {
            let key = craft_key(n);
            if lib.revision(&key) == 0 {
                let (w, h) = CRAFT_PX;
                lib.add_picture_rgba(&key, w as u32, h as u32, vec![0; w * h * 4]);
            }
        }
    }
    if let Some(mut t) = world.get_resource_mut::<Thumbs>() {
        t.crafts(designs, true);
    }
}

/// Hand finished pictures to the UI. `wait` (picture runs) stays for all of them.
pub fn collect(world: &mut World) {
    let wait = world.contains_resource::<crate::shots::ShotPlan>();
    let mut got = Vec::new();
    {
        let Some(mut t) = world.get_resource_mut::<Thumbs>() else {
            return;
        };
        while t.waiting > 0 {
            let next = {
                let Ok(rx) = t.rx.lock() else { return };
                if wait {
                    rx.recv().ok()
                } else {
                    rx.try_recv().ok()
                }
            };
            let Some(s) = next else { break };
            t.waiting -= 1;
            got.push(s);
        }
    }
    if got.is_empty() {
        return;
    }
    if let Some(mut lib) = world.get_resource_mut::<engine_ui::icons::IconLibrary>() {
        for s in got {
            lib.add_picture_rgba(&s.key, s.w as u32, s.h as u32, s.px);
        }
    }
    if let Some(mut ui) = world.get_resource_mut::<crate::panel::CreatorUi>() {
        ui.bump();
    }
}

enum Job {
    Part(PartKind),
    Craft(Box<CraftDesign>),
    Mark(u8),
}

impl Job {
    fn draw(self, key: String) -> Shot {
        match self {
            Job::Part(kind) => {
                let mut d = CraftDesign::new("t", craft::CraftKind::Rocket);
                d.livery = craft::Livery {
                    primary: 0xe9e7e2,
                    secondary: 0x1d6f7c,
                    accent: 0xe0a21b,
                    trim: 0x9aa0a6,
                    ..Default::default()
                };
                let mut part = Part::new(kind);
                if kind == PartKind::Propeller {
                    // At their full reach thin blades leave the engine a speck.
                    part.set("diameter", 1.3);
                }
                d.add(part, None);
                let placed = craft::resolve(&d);
                let (yaw, pitch) = match kind.def().category {
                    Category::Aero => (0.7, 0.75),
                    Category::Ground => (0.75, 0.3),
                    _ => (0.62, 0.3),
                };
                // Something flat is seen from above, or it is a sliver.
                let (lo, hi) = Form::of(kind, &placed[0].params).bounds();
                let flat = (hi - lo).y < 0.12 * (hi - lo).max_element();
                let pitch = if flat { 0.8 } else { pitch };
                picture(key, &d, &placed, (PART_PX, PART_PX), yaw, pitch)
            }
            Job::Mark(k) => marking(key, k),
            Job::Craft(d) => {
                let placed = craft::resolve(&d);
                let (yaw, pitch) = if d.kind.vertical() {
                    (0.75, 0.12)
                } else {
                    // Nose to the left, from a little above.
                    (std::f32::consts::PI + 0.75, 0.24)
                };
                picture(key, &d, &placed, CRAFT_PX, yaw, pitch)
            }
        }
    }
}

/// A marking shape, flat on nothing: a long one shows its middle.
fn marking(key: String, shape: u8) -> Shot {
    let (w, h) = (198usize, 108usize);
    let mut d = craft::Decal::new(shape, 1.0, 0x2fa7b5, 0xe0a21b);
    d.text = "ABC".into();
    let (wide, layers) = engine_vehicles::craft::mesh::decal::layers(&d);
    // Units a pixel: all of it, unless that would leave a stripe a thread.
    let k = (1.0 / (h as f32 * 0.92)).max(wide.min(3.2) / (w as f32 * 0.98));
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let q = Vec2::new(
                x as f32 + 0.5 - w as f32 * 0.5,
                h as f32 * 0.5 - y as f32 - 0.5,
            ) * k;
            let (mut c, mut a) = (Vec3::ZERO, 0.0f32);
            for (hex, sdf) in &layers {
                let on = (0.5 - sdf(q) / k).clamp(0.0, 1.0);
                let col = Vec3::new(
                    (hex >> 16 & 255) as f32,
                    (hex >> 8 & 255) as f32,
                    (hex & 255) as f32,
                );
                let out = on + a * (1.0 - on);
                if out > 0.0 {
                    c = (col * on + c * a * (1.0 - on)) / out;
                }
                a = out;
            }
            let o = (y * w + x) * 4;
            for (i, v) in [c.x, c.y, c.z, a * 255.0].into_iter().enumerate() {
                px[o + i] = v.round() as u8;
            }
        }
    }
    Shot { key, w, h, px }
}

/// A surface's look, near enough for a small picture: linear colour, metal, roughness,
/// light of its own.
fn look(m: Mat, paint: &Paint) -> ([f32; 3], f32, f32, f32) {
    let c = |hex: u32| {
        let f = |v: u32| {
            let s = v as f32 / 255.0;
            s.powf(2.2)
        };
        [f((hex >> 16) & 255), f((hex >> 8) & 255), f(hex & 255)]
    };
    let _ = paint;
    match m {
        Mat::Panels(h) => (c(h), 0.0, 0.42, 0.0),
        Mat::Gloss(h) => (c(h), 0.0, 0.15, 0.0),
        Mat::Satin(h) | Mat::Fabric(h) => (c(h), 0.0, 0.55, 0.0),
        Mat::Glow(h) => (c(h), 0.0, 0.5, 1.0),
        Mat::Foam => (c(0xc8752f), 0.0, 0.85, 0.0),
        Mat::Stainless | Mat::Rotor => (c(0xc6c7ca), 1.0, 0.3, 0.0),
        Mat::Aluminium | Mat::Alloy => (c(0xd9dbde), 1.0, 0.32, 0.0),
        Mat::Carbon => (c(0x23262b), 0.0, 0.35, 0.0),
        Mat::Gunmetal => (c(0x6d727a), 1.0, 0.45, 0.0),
        Mat::Trim | Mat::Rubber => (c(0x1c1e21), 0.0, 0.7, 0.0),
        Mat::Chrome => (c(0xeef0f2), 1.0, 0.1, 0.0),
        Mat::Copper => (c(0xc98a5e), 1.0, 0.35, 0.0),
        Mat::Niobium => (c(0x5c5a62), 1.0, 0.45, 0.0),
        Mat::HotSteel => (c(0x8a7f86), 1.0, 0.35, 0.0),
        Mat::Glass | Mat::CarGlass | Mat::Blur => (c(0x14202b), 0.0, 0.06, 0.0),
        Mat::Lamp | Mat::LampLens => (c(0xf3f6fb), 0.0, 0.1, 0.35),
        Mat::TailLamp | Mat::TailLens => (c(0xc22a20), 0.0, 0.15, 0.2),
        Mat::Ablator => (c(0x4b3526), 0.0, 0.9, 0.0),
        Mat::Gold => (c(0xe2ac3f), 1.0, 0.28, 0.0),
        Mat::Deck => (c(0xa87a48), 0.0, 0.6, 0.0),
        Mat::Antifoul => (c(0x7c2e24), 0.0, 0.6, 0.0),
        Mat::Solar => (c(0x16264f), 0.0, 0.2, 0.0),
        Mat::Soot => (c(0x151413), 0.0, 0.9, 0.0),
        Mat::Bronze => (c(0xc79a56), 1.0, 0.3, 0.0),
        Mat::Made(_) => (c(0x9aa7b4), 0.4, 0.4, 0.0),
    }
}

/// Triangles with a normal at each corner, and what they are made of.
struct Tri {
    p: [Vec3; 3],
    n: [Vec3; 3],
    look: usize,
}

#[allow(clippy::type_complexity)]
fn gather(design: &CraftDesign, placed: &[Placed]) -> (Vec<Tri>, Vec<([f32; 3], f32, f32, f32)>) {
    let liv = design.livery;
    let mut tris = Vec::new();
    let mut looks: Vec<([f32; 3], f32, f32, f32)> = Vec::new();
    for p in placed {
        let paint = Paint {
            own: p.color.unwrap_or_else(|| liv.slot(p.paint)),
            primary: liv.primary,
            secondary: liv.secondary,
            accent: liv.accent,
            trim: liv.trim,
        };
        let drawn = parts::draw(p.kind, &p.params, paint, Context::default());
        // Part-local placing of a piece: turn, stretch along Y, shift.
        let mut push = |mat: Mat, mesh: &Mesh, turn: Quat, stretch: f32, at: Vec3| {
            looks.push(look(mat, &paint));
            let k = looks.len() - 1;
            let v = |i: u32| {
                let vx = &mesh.vertices[i as usize];
                let l = turn * (Vec3::from(vx.position) * Vec3::new(1.0, stretch, 1.0)) + at;
                let n = turn * Vec3::from(vx.normal);
                (p.to_craft(l), p.dir_to_craft(n).normalize_or(Vec3::Y))
            };
            for t in mesh.indices.as_chunks::<3>().0 {
                let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
                tris.push(Tri {
                    p: [a.0, b.0, c.0],
                    n: [a.1, b.1, c.1],
                    look: k,
                });
            }
        };
        for q in &drawn.fixed {
            push(q.mat, &q.mesh, Quat::IDENTITY, 1.0, Vec3::ZERO);
        }
        for m in &drawn.movers {
            match m {
                Mover::Surface { pieces, .. } | Mover::Swing { pieces, .. } => {
                    for q in pieces {
                        push(q.mat, &q.mesh, Quat::IDENTITY, 1.0, Vec3::ZERO);
                    }
                }
                Mover::Prop {
                    hub, axis, pieces, ..
                } => {
                    let turn = Quat::from_rotation_arc(Vec3::Z, axis.normalize_or(Vec3::Z));
                    for q in pieces {
                        push(q.mat, &q.mesh, turn, 1.0, *hub);
                    }
                }
                Mover::Wheel { center, pieces, .. } => {
                    for q in pieces {
                        push(q.mat, &q.mesh, Quat::IDENTITY, 1.0, *center);
                    }
                }
                Mover::Strut {
                    anchor,
                    tip,
                    pieces,
                    ..
                } => {
                    let along = *tip - *anchor;
                    let turn = Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y));
                    for q in pieces {
                        push(q.mat, &q.mesh, turn, along.length(), *anchor);
                    }
                }
                Mover::Link {
                    a,
                    b,
                    stretch,
                    pieces,
                    ..
                } => {
                    let along = *b - *a;
                    let turn = Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y));
                    let k = if *stretch { along.length() } else { 1.0 };
                    for q in pieces {
                        push(q.mat, &q.mesh, turn, k, *a);
                    }
                }
            }
        }
    }
    (tris, looks)
}

/// Light in a direction `r` seen in a mirror: a bright softbox high to the left, a pale
/// horizon, a dark floor.
fn studio(r: Vec3, rough: f32) -> Vec3 {
    let sky = Vec3::new(0.52, 0.6, 0.68);
    let floor = Vec3::new(0.1, 0.12, 0.14);
    let w = 0.12 + rough * 0.6;
    let t = ((r.y + 0.05) / w * 0.5 + 0.5).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let mut c = floor.lerp(sky, t);
    let box_dir = Vec3::new(-0.55, 0.62, 0.56).normalize();
    let sharp = 2.0 + 60.0 * (1.0 - rough).powi(3);
    c += Vec3::splat(2.6) * r.dot(box_dir).max(0.0).powf(sharp);
    c
}

/// Rasterize a craft, transparent round it.
fn picture(
    key: String,
    design: &CraftDesign,
    placed: &[Placed],
    (w, h): (usize, usize),
    yaw: f32,
    pitch: f32,
) -> Shot {
    let (tris, looks) = gather(design, placed);
    let dir = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    );
    let right = Vec3::Y.cross(dir).normalize();
    let up = dir.cross(right);
    let view = |p: Vec3| Vec3::new(p.dot(right), p.dot(up), p.dot(dir));
    // Fitted to what is drawn.
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in tris.iter().flat_map(|t| t.p) {
        let q = view(v);
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let (sw, sh) = (w * SS, h * SS);
    let mut color = vec![Vec3::ZERO; sw * sh];
    let mut depth = vec![f32::MIN; sw * sh];
    if lo.x < hi.x {
        let ext = (hi - lo).max(Vec3::splat(1e-3));
        // Fitted to the frame, but nothing fills more than half of it: a slab stands beside a
        // strut without looking twice its size.
        let k = (sw as f32 * 0.88 / ext.x)
            .min(sh as f32 * 0.88 / ext.y)
            .min(((sw * sh) as f32 * 0.5 / (ext.x * ext.y)).sqrt());
        let mid = (lo + hi) * 0.5;
        let key_dir = (right * -0.5 + up * 0.72 + dir * 0.55).normalize();
        let rim_dir = (right * 0.8 + up * 0.25 - dir * 0.6).normalize();
        for t in &tris {
            let q = t.p.map(|p| {
                let v = view(p);
                Vec3::new(
                    (v.x - mid.x) * k + sw as f32 * 0.5,
                    sh as f32 * 0.5 - (v.y - mid.y) * k,
                    v.z,
                )
            });
            let area =
                (q[1].x - q[0].x) * (q[2].y - q[0].y) - (q[2].x - q[0].x) * (q[1].y - q[0].y);
            if area.abs() < 1e-6 {
                continue;
            }
            let x0 = q[0].x.min(q[1].x).min(q[2].x).floor().max(0.0) as usize;
            let x1 = (q[0].x.max(q[1].x).max(q[2].x).ceil().max(0.0) as usize).min(sw);
            let y0 = q[0].y.min(q[1].y).min(q[2].y).floor().max(0.0) as usize;
            let y1 = (q[0].y.max(q[1].y).max(q[2].y).ceil().max(0.0) as usize).min(sh);
            let (base, metal, rough, glow) = looks[t.look];
            let base = Vec3::from(base);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = |a: Vec3, b: Vec3| (b.x - a.x) * (py - a.y) - (px - a.x) * (b.y - a.y);
                    let (a, b, c) = (
                        e(q[1], q[2]) / area,
                        e(q[2], q[0]) / area,
                        e(q[0], q[1]) / area,
                    );
                    if a < 0.0 || b < 0.0 || c < 0.0 {
                        continue;
                    }
                    let z = q[0].z * a + q[1].z * b + q[2].z * c;
                    let i = y * sw + x;
                    if z <= depth[i] {
                        continue;
                    }
                    depth[i] = z;
                    let mut n = (t.n[0] * a + t.n[1] * b + t.n[2] * c).normalize_or(dir);
                    if n.dot(dir) < 0.0 {
                        n = -n;
                    }
                    let nl = n.dot(key_dir).max(0.0);
                    let rim = n.dot(rim_dir).max(0.0);
                    let hemi = 0.5 + 0.5 * n.dot(up);
                    let light = Vec3::new(1.9, 1.84, 1.72) * nl
                        + Vec3::new(0.3, 0.36, 0.44) * (0.35 + hemi)
                        + Vec3::new(0.35, 0.55, 0.62) * rim;
                    let r = dir * -1.0 + n * 2.0 * n.dot(dir);
                    // In the picture's own frame, so the softbox stays put.
                    let r = Vec3::new(r.dot(right), r.dot(up), r.dot(dir));
                    let fres = (1.0 - n.dot(dir).clamp(0.0, 1.0)).powi(5);
                    let f0 = Vec3::splat(0.04).lerp(base, metal);
                    let spec = (f0 + (Vec3::ONE - f0) * fres * (1.0 - rough)) * studio(r, rough);
                    color[i] = base * light * (1.0 - metal) * 0.62 + spec + base * glow * 1.6;
                }
            }
        }
    }
    let mut px = vec![0u8; w * h * 4];
    let tone = |v: f32| {
        // Filmic shoulder, then sRGB.
        let v = v * 0.92;
        let v = (v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14);
        (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8
    };
    for y in 0..h {
        for x in 0..w {
            let (mut c, mut n) = (Vec3::ZERO, 0);
            for j in 0..SS {
                for i in 0..SS {
                    let k = (y * SS + j) * sw + x * SS + i;
                    if depth[k] > f32::MIN {
                        c += color[k];
                        n += 1;
                    }
                }
            }
            if n == 0 {
                continue;
            }
            let c = c / n as f32;
            let o = (y * w + x) * 4;
            px[o] = tone(c.x);
            px[o + 1] = tone(c.y);
            px[o + 2] = tone(c.z);
            px[o + 3] = (n * 255 / (SS * SS)) as u8;
        }
    }
    Shot { key, w, h, px }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every part's picture shows something, inside its frame, and not one flat colour.
    #[test]
    fn every_part_has_a_picture() {
        for d in CATALOG.iter() {
            let s = Job::Part(d.kind).draw(part_key(d.kind));
            let solid: Vec<&[u8]> = s.px.chunks(4).filter(|p| p[3] > 128).collect();
            assert!(solid.len() > 250, "{}: {} pixels", d.id, solid.len());
            assert!(solid.len() < s.w * s.h * 9 / 10, "{}", d.id);
            let (lo, hi) = solid
                .iter()
                .fold((255u8, 0u8), |(l, h), p| (l.min(p[1]), h.max(p[1])));
            assert!(hi - lo > 25, "{}: flat", d.id);
        }
    }
}
