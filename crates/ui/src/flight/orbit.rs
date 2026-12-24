//! The orbit map (`paint: "flight_orbit_map"`): the planet and its moons, the ship's predicted
//! path leg by leg with its high and low points, the target and the planned burns, in the
//! flight instruments' glass look. Drag to turn the view, wheel to zoom, click a burn to pick
//! it and drag its handles to change it: each drag step is sent as a
//! [`UiEvent::Action`](crate::input::UiEvent) `"{action}:{burn}:{prograde|normal|radial}:{delta m/s}"`
//! (default action `fl.node`), which the game applies to its plan.
//!
//! Reads under `prefix` (default `flight.map`), all positions in metres in one frame centred
//! on the body the ship orbits:
//!
//! * `bodies`: `[{"name", "pos": [x, y, z], "radius", "kind": "planet" | "moon"}]`
//! * `ship`: `{"pos", "vel"}`
//! * `legs`: `[{"body", "points": [[x, y, z]...], "ap": {"pos", "height", "in"}, "pe": {...}}]`
//!   (`height` m above the body, `in` s from now; a missing ap or pe is not drawn)
//! * `target`: `{"name"}`
//! * `burns`: `[{"at" (s from now), "pos", "dv": [x, y, z] (m/s), "name"}]`
//!
//! The view looks down on the plane of the ship's orbit ([`FlightOrbitMap::pitch`] 90) and
//! fits everything in (or, with [`FlightOrbitMap::focus`] set by clicking a body, that body
//! and its own legs); [`FlightOrbitMap::zoom`], `yaw` and `pitch` change as the player turns it.

use bevy_ecs::prelude::*;
use engine_core::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{amber, caps_w, circle, cyan, dim, disc, green, ink, marker, mono_text, red};
use crate::color::Color;
use crate::data::{UiData, group_thousands};
use crate::draw::DrawCtx;
use crate::input::UiEvent;
use crate::node::{ComputedNode, Rect};
use crate::style::Fill;

/// The orbit map; see the module notes.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightOrbitMap {
    /// Data path the map's values sit under.
    pub prefix: String,
    /// Action sent for a dragged burn handle.
    pub action: String,
    /// Turn round the orbit's axis, degrees.
    pub yaw: f32,
    /// 90 looks straight down on the orbit's plane, lower tilts it toward edge-on.
    pub pitch: f32,
    /// Over the fitted scale.
    pub zoom: f32,
    /// The burn whose handles show (-1: none).
    pub selected: i32,
    /// The body the view closes in on (its own legs fill the map); empty: the whole trip.
    /// Clicking a body picks it, clicking it again lets go.
    pub focus: String,
    /// What was drawn where, kept for the input system (not saved).
    #[serde(skip)]
    pub cache: MapCache,
}

impl Default for FlightOrbitMap {
    fn default() -> Self {
        Self {
            prefix: "flight.map".into(),
            action: "fl.node".into(),
            yaw: 0.0,
            pitch: 90.0,
            zoom: 1.0,
            selected: -1,
            focus: String::new(),
            cache: MapCache::default(),
        }
    }
}

/// What the painter drew where, for the input system next frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapCache {
    fitted: f32,
    px: f32,
    centre: Vec2,
    burns: Vec<Vec2>,
    bodies: Vec<(String, Vec2, f32)>,
    handles: Vec<Handle>,
    hover: Option<usize>,
    drag: Option<Drag>,
    readout: Option<(usize, f32)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Handle {
    burn: usize,
    axis: &'static str,
    sign: f32,
    at: Vec2,
    dir: Vec2,
}

#[derive(Debug, Clone, PartialEq)]
enum Drag {
    Turn { last: Vec2 },
    Handle { index: usize, from: Vec2, sent: f32 },
}

// ------------------------------------------------------------------------------ the data

#[derive(Debug, Clone, Default)]
struct Body {
    name: String,
    pos: Vec3,
    radius: f32,
    moon: bool,
}

#[derive(Debug, Clone)]
struct Apsis {
    pos: Vec3,
    height: f64,
    eta: f64,
}

#[derive(Debug, Clone, Default)]
struct Leg {
    body: String,
    points: Vec<Vec3>,
    ap: Option<Apsis>,
    pe: Option<Apsis>,
}

#[derive(Debug, Clone)]
struct Burn {
    at: f64,
    pos: Vec3,
    dv: Vec3,
    name: String,
}

#[derive(Debug, Clone, Default)]
struct MapData {
    bodies: Vec<Body>,
    ship: Option<(Vec3, Vec3)>,
    legs: Vec<Leg>,
    target: Option<String>,
    burns: Vec<Burn>,
}

fn v3(v: Option<&Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    let f = |i: usize| a.get(i).and_then(Value::as_f64).map(|x| x as f32);
    Some(Vec3::new(f(0)?, f(1)?, f(2)?))
}

fn apsis(v: Option<&Value>) -> Option<Apsis> {
    let v = v?;
    Some(Apsis {
        pos: v3(v.get("pos"))?,
        height: v.get("height").and_then(Value::as_f64).unwrap_or(0.0),
        eta: v.get("in").and_then(Value::as_f64).unwrap_or(0.0),
    })
}

fn read(world: &World, prefix: &str) -> MapData {
    let Some(d) = world.get_resource::<UiData>() else {
        return MapData::default();
    };
    let at = |k: &str| d.get(&format!("{prefix}.{k}")).cloned();
    let list = |k: &str| {
        at(k)
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    };
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    MapData {
        bodies: list("bodies")
            .iter()
            .filter_map(|b| {
                Some(Body {
                    name: text(b, "name"),
                    pos: v3(b.get("pos"))?,
                    radius: b.get("radius").and_then(Value::as_f64).unwrap_or(1.0) as f32,
                    moon: text(b, "kind") == "moon",
                })
            })
            .collect(),
        ship: at("ship").and_then(|s| Some((v3(s.get("pos"))?, v3(s.get("vel"))?))),
        legs: list("legs")
            .iter()
            .map(|l| Leg {
                body: text(l, "body"),
                points: l
                    .get("points")
                    .and_then(Value::as_array)
                    .map(|p| p.iter().filter_map(|q| v3(Some(q))).collect())
                    .unwrap_or_default(),
                ap: apsis(l.get("ap")),
                pe: apsis(l.get("pe")),
            })
            .collect(),
        target: at("target")
            .and_then(|t| t.get("name").and_then(Value::as_str).map(str::to_string))
            .filter(|t| !t.is_empty()),
        burns: list("burns")
            .iter()
            .filter_map(|b| {
                Some(Burn {
                    at: b.get("at").and_then(Value::as_f64).unwrap_or(0.0),
                    pos: v3(b.get("pos"))?,
                    dv: v3(b.get("dv")).unwrap_or(Vec3::ZERO),
                    name: text(b, "name"),
                })
            })
            .collect(),
    }
}

// ------------------------------------------------------------------------------ the view

/// An orthographic view of the orbit: screen right and up, and the way the camera looks.
#[derive(Debug, Clone, Copy)]
struct View {
    right: Vec3,
    up: Vec3,
    look: Vec3,
    mid: Vec2,
    scale: f32,
    c: Vec2,
}

impl View {
    /// The orbit's frame turned by yaw and tilted by pitch (degrees).
    fn turned(normal: Vec3, along: Vec3, yaw: f32, pitch: f32) -> Self {
        let n = normal.normalize_or(Vec3::Y);
        let x = (along - n * along.dot(n)).normalize_or(n.any_orthonormal_vector());
        let y = n.cross(x);
        let (ys, yc) = yaw.to_radians().sin_cos();
        let right = x * yc + y * ys;
        let flat_up = n.cross(right);
        let (ps, pc) = pitch.clamp(5.0, 90.0).to_radians().sin_cos();
        Self {
            right,
            up: flat_up * ps + n * pc,
            look: flat_up * pc - n * ps,
            mid: Vec2::ZERO,
            scale: 1.0,
            c: Vec2::ZERO,
        }
    }

    fn flat(&self, p: Vec3) -> Vec2 {
        Vec2::new(p.dot(self.right), p.dot(self.up))
    }

    fn at(&self, p: Vec3) -> Vec2 {
        let f = self.flat(p) - self.mid;
        self.c + Vec2::new(f.x, -f.y) * self.scale
    }

    fn depth(&self, p: Vec3) -> f32 {
        p.dot(self.look)
    }

    /// A direction on the screen (unit, y down), or none when it points at the camera.
    fn dir(&self, d: Vec3) -> Option<Vec2> {
        let s = Vec2::new(d.dot(self.right), -d.dot(self.up));
        (s.length() > 0.2).then(|| s.normalize())
    }
}

/// "8.2 km", "619,347 km".
pub fn km_text(m: f64) -> String {
    let km = m / 1000.0;
    if km.abs() < 100.0 {
        format!("{km:.1} km")
    } else {
        format!("{} km", group_thousands(format!("{km:.0}")))
    }
}

/// "12 s", "4 m 10 s", "2 h 14 m", "3 d 4 h".
pub fn eta_text(s: f64) -> String {
    let s = s.max(0.0);
    let (d, h, m, sec) = (
        (s / 86400.0).floor(),
        (s % 86400.0 / 3600.0).floor(),
        (s % 3600.0 / 60.0).floor(),
        (s % 60.0).floor(),
    );
    if s < 60.0 {
        format!("{sec:.0} s")
    } else if s < 3600.0 {
        format!("{m:.0} m {sec:.0} s")
    } else if s < 86400.0 {
        format!("{h:.0} h {m:.0} m")
    } else {
        format!("{d:.0} d {h:.0} h")
    }
}

/// A round length for a scale bar about `want` metres long: 1, 2 or 5 times a power of ten.
pub fn nice_length(want: f64) -> f64 {
    if want <= 0.0 {
        return 1.0;
    }
    let p = 10f64.powf(want.log10().floor());
    [5.0, 2.0, 1.0]
        .into_iter()
        .map(|k| k * p)
        .find(|&l| l <= want)
        .unwrap_or(p)
}

fn leg_color(i: usize, moon: bool) -> Color {
    if moon {
        Color::hex(0xb68cff)
    } else if i == 0 {
        cyan()
    } else {
        green()
    }
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

/// The path's direction near a point (the nearest step of any leg), and the body it circles.
fn tangent_at(legs: &[Leg], bodies: &[Body], p: Vec3) -> (Vec3, Vec3) {
    let mut best = (f32::MAX, Vec3::X, Vec3::ZERO);
    for leg in legs {
        let centre = bodies
            .iter()
            .find(|b| b.name == leg.body)
            .map_or(Vec3::ZERO, |b| b.pos);
        for w in leg.points.windows(2) {
            let d = (w[0] - p).length_squared();
            if d < best.0 {
                best = (d, (w[1] - w[0]).normalize_or(Vec3::X), centre);
            }
        }
    }
    (best.1, best.2)
}

/// The burn's prograde, normal and radial-out directions.
fn burn_axes(legs: &[Leg], bodies: &[Body], b: &Burn) -> [(&'static str, Vec3); 3] {
    let (pro, centre) = tangent_at(legs, bodies, b.pos);
    let out = b.pos - centre;
    let radial = (out - pro * out.dot(pro)).normalize_or(Vec3::Y);
    let normal = radial.cross(pro).normalize_or(Vec3::Z);
    [("prograde", pro), ("normal", normal), ("radial", radial)]
}

fn axis_color(axis: &str) -> Color {
    match axis {
        "prograde" => Color::hex(0xd8ff5a),
        "normal" => Color::hex(0xe05cff),
        _ => Color::hex(0x5ce8ff),
    }
}

/// Words to set beside a point, as clear of everything as they can be.
struct Label {
    at: Vec2,
    clear: f32,
    rank: u8,
    lines: Vec<(String, f32, u16, Color)>,
}

fn overlap(a: &Rect, b: &Rect) -> f32 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// Sets each label at the first of 24 places round its point (eight, at three distances) that overlaps nothing
/// already drawn or set and stays inside `bounds` (else where it overlaps least).
fn place_labels(ctx: &mut DrawCtx, labels: &[Label], mut taken: Vec<Rect>, bounds: Rect) {
    let px = ctx.px;
    let inner = Rect::new(
        bounds.x + 8.0 * px,
        bounds.y + 30.0 * px,
        bounds.w - 16.0 * px,
        bounds.h - 60.0 * px,
    );
    for l in labels {
        let sizes: Vec<Vec2> = l
            .lines
            .iter()
            .map(|(t, size, weight, _)| Vec2::new(caps_w(ctx, t, *size, *weight), size * 1.3 * px))
            .collect();
        let w = sizes.iter().map(|s| s.x).fold(0.0, f32::max);
        let h: f32 = sizes.iter().map(|s| s.y).sum();
        let p = l.at;
        // (top-left, alignment 0 left / 0.5 centre / 1 right): eight places round the point,
        // then the same further out.
        let mut spots = Vec::new();
        for g in [0.0, 34.0, 70.0].map(|k| l.clear + (6.0 + k) * px) {
            spots.extend([
                (Vec2::new(p.x + g, p.y - h * 0.5), 0.0),
                (Vec2::new(p.x - g - w, p.y - h * 0.5), 1.0),
                (Vec2::new(p.x - w * 0.5, p.y + g), 0.5),
                (Vec2::new(p.x - w * 0.5, p.y - g - h), 0.5),
                (Vec2::new(p.x + g * 0.7, p.y + g * 0.7), 0.0),
                (Vec2::new(p.x + g * 0.7, p.y - g * 0.7 - h), 0.0),
                (Vec2::new(p.x - g * 0.7 - w, p.y + g * 0.7), 1.0),
                (Vec2::new(p.x - g * 0.7 - w, p.y - g * 0.7 - h), 1.0),
            ]);
        }
        let cost = |tl: Vec2| {
            let b = Rect::new(tl.x, tl.y, w, h);
            let outside = w * h - overlap(&b, &inner);
            taken.iter().map(|t| overlap(&b, t)).sum::<f32>() + outside * 4.0
        };
        let (tl, align) = spots
            .iter()
            .copied()
            .find(|(tl, _)| cost(*tl) <= 0.5)
            .unwrap_or_else(|| {
                spots
                    .iter()
                    .copied()
                    .min_by(|a, b| cost(a.0).total_cmp(&cost(b.0)))
                    .unwrap_or((p, 0.0))
            });
        // A dark backing, so words read over a path or a body.
        ctx.rect(
            Rect::new(tl.x - 4.0 * px, tl.y - 2.0 * px, w + 8.0 * px, h + 4.0 * px),
            Color::hexa(0x060b12c0),
            4.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        let mut y = tl.y;
        for ((t, size, weight, col), s) in l.lines.iter().zip(&sizes) {
            mono_text(
                ctx,
                t,
                *size,
                *weight,
                *col,
                Vec2::new(tl.x + w * align, y),
                Vec2::new(align, 0.0),
            );
            y += s.y;
        }
        taken.push(Rect::new(
            tl.x - 2.0 * px,
            tl.y - 2.0 * px,
            w + 4.0 * px,
            h + 4.0 * px,
        ));
    }
}

// --------------------------------------------------------------------------- the painter

pub(super) fn paint_orbit_map(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(map) = world.get::<FlightOrbitMap>(e).cloned() else {
        return;
    };
    let data = read(world, &map.prefix);
    let r = ctx.rect;
    let px = ctx.px;

    // The glass, a few faint stars, the heading and the hint.
    ctx.shadow(r, 10.0 * px, 16.0 * px, Color::hexa(0x00000090));
    ctx.rect(r, Color::hex(0x060b12), 10.0 * px, 0.0, Color::TRANSPARENT);
    ctx.rect_fill(
        r,
        Fill::Radial {
            inner: Color::hex(0x0e1b2a),
            outer: Color::hex(0x05090f),
        },
        [10.0 * px; 4],
        1.0 * px,
        Color::hexa(0x2b3d4fff),
    );
    for i in 0..70 {
        let p = Vec2::new(r.x + hash(i * 2) * r.w, r.y + hash(i * 2 + 1) * r.h);
        let k = hash(i * 7 + 3);
        disc(
            ctx,
            p,
            (0.5 + k * 0.8) * px,
            Color::WHITE.with_alpha(0.08 + k * 0.22),
        );
    }
    mono_text(
        ctx,
        "ORBIT",
        11.0,
        700,
        cyan(),
        Vec2::new(r.x + 16.0 * px, r.y + 14.0 * px),
        Vec2::ZERO,
    );
    if let Some(t) = &data.target {
        let x = r.x + r.w - 16.0 * px;
        let tr = mono_text(
            ctx,
            &t.to_uppercase(),
            11.0,
            700,
            Color::hex(0xff5ce1),
            Vec2::new(x, r.y + 14.0 * px),
            Vec2::new(1.0, 0.0),
        );
        mono_text(
            ctx,
            "TARGET",
            9.0,
            700,
            dim(),
            Vec2::new(tr.x - 8.0 * px, r.y + 15.5 * px),
            Vec2::new(1.0, 0.0),
        );
    }
    mono_text(
        ctx,
        "Drag to turn  ·  wheel to zoom  ·  pull a burn's handles to change it",
        10.0,
        600,
        dim().with_alpha(0.8),
        Vec2::new(r.x + 16.0 * px, r.y + r.h - 12.0 * px),
        Vec2::new(0.0, 1.0),
    );

    // The view: down on the ship's orbit, x toward the first moon (or the ship).
    let (normal, along) = match data.ship {
        Some((p, v)) if p.cross(v).length_squared() > 1e-6 => (
            p.cross(v),
            data.bodies.iter().find(|b| b.moon).map_or(p, |b| b.pos),
        ),
        _ => (Vec3::Y, Vec3::X),
    };
    let mut view = View::turned(normal, along, map.yaw, map.pitch);
    // Fit the path, the bodies and the ship.
    let mut lo = Vec2::splat(f32::MAX);
    let mut hi = Vec2::splat(f32::MIN);
    let mut grow = |p: Vec2, pad: f32| {
        lo = lo.min(p - Vec2::splat(pad));
        hi = hi.max(p + Vec2::splat(pad));
    };
    let focus = data.bodies.iter().find(|b| b.name == map.focus);
    if let Some(f) = focus {
        // The body and its own legs out to 25 of its radii: the close pass, not the arms.
        grow(view.flat(f.pos), f.radius * 4.0);
        for l in data.legs.iter().filter(|l| l.body == f.name) {
            for p in l
                .points
                .iter()
                .filter(|p| (**p - f.pos).length() < f.radius * 25.0)
            {
                grow(view.flat(*p), 0.0);
            }
        }
    } else {
        for b in &data.bodies {
            grow(view.flat(b.pos), b.radius);
        }
        for l in &data.legs {
            for p in &l.points {
                grow(view.flat(*p), 0.0);
            }
        }
        if let Some((p, _)) = data.ship {
            grow(view.flat(p), 0.0);
        }
    }
    if lo.x > hi.x {
        lo = Vec2::splat(-1.0);
        hi = Vec2::splat(1.0);
    }
    let room = Vec2::new(r.w - 380.0 * px, r.h - 200.0 * px).max(Vec2::splat(10.0));
    let span = (hi - lo).max(Vec2::splat(1.0));
    let world_span = span.max_element();
    let want = (room.x / span.x).min(room.y / span.y);
    // Ease toward the fit, so a path that updates twice a second doesn't jump.
    let fitted = if map.cache.fitted > 0.0 && (want / map.cache.fitted - 1.0).abs() < 0.5 {
        map.cache.fitted + (want - map.cache.fitted) * 0.2
    } else {
        want
    };
    view.scale = fitted * map.zoom.clamp(0.1, 60.0);
    view.mid = (lo + hi) * 0.5;
    view.c = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5 + 6.0 * px);

    let mut labels: Vec<Label> = Vec::new();
    let mut keep_clear: Vec<Rect> = Vec::new();
    let mut bodies_at = Vec::new();
    ctx.with_clip(r, |ctx| {
        // Moons' orbits round the planet, faint and dashed.
        for b in data.bodies.iter().filter(|b| b.moon) {
            let rad = b.pos.length();
            let n = normal.normalize_or(Vec3::Y);
            let x = (b.pos - n * b.pos.dot(n)).normalize_or(n.any_orthonormal_vector());
            let y = n.cross(x);
            let steps = 120;
            let mut last = view.at(x * rad);
            for k in 1..=steps {
                let a = k as f32 / steps as f32 * std::f32::consts::TAU;
                let p = view.at((x * a.cos() + y * a.sin()) * rad);
                ctx.line(last, p, 1.0 * px, Color::hexa(0xffffff24), 6.0 * px);
                last = p;
            }
        }

        // Bodies, far ones first.
        let mut order: Vec<&Body> = data.bodies.iter().collect();
        order.sort_by(|a, b| view.depth(b.pos).total_cmp(&view.depth(a.pos)));
        let discs: Vec<(Vec2, f32, f32)> = data
            .bodies
            .iter()
            .map(|b| {
                (
                    view.at(b.pos),
                    (b.radius * view.scale).max(4.0 * px),
                    view.depth(b.pos),
                )
            })
            .collect();
        let hidden = |p: Vec3| {
            let (s, d) = (view.at(p), view.depth(p));
            discs
                .iter()
                .any(|&(c, rad, depth)| (s - c).length() < rad && d > depth)
        };
        // The path legs: the parts behind a body faint, the rest with a soft glow.
        for (i, leg) in data.legs.iter().enumerate() {
            let moon = data.bodies.iter().any(|b| b.moon && b.name == leg.body);
            let col = leg_color(i, moon);
            for w in leg.points.windows(2) {
                let (a, b) = (view.at(w[0]), view.at(w[1]));
                if hidden((w[0] + w[1]) * 0.5) {
                    ctx.line(a, b, 1.2 * px, col.with_alpha(0.16), 0.0);
                } else {
                    ctx.line(a, b, 6.0 * px, col.with_alpha(0.10), 0.0);
                    ctx.line(a, b, 2.0 * px, col, 0.0);
                }
            }
        }
        for b in &order {
            let c = view.at(b.pos);
            let rad = (b.radius * view.scale).max(4.0 * px);
            let (lit, deep) = if b.moon {
                (Color::hex(0xc9ccd1), Color::hex(0x3a3d44))
            } else {
                (Color::hex(0x5fa8e8), Color::hex(0x0c2c52))
            };
            if !b.moon {
                ctx.glow(c, rad * 1.25 + 6.0 * px, cyan().with_alpha(0.22), 1.6);
            }
            ctx.rect_fill(
                Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0),
                Fill::Radial {
                    inner: lit,
                    outer: deep,
                },
                [rad; 4],
                0.0,
                Color::TRANSPARENT,
            );
            ctx.glow(
                c + Vec2::new(-rad * 0.35, -rad * 0.35),
                rad * 0.7,
                Color::hexa(0xffffff26),
                1.8,
            );
            circle(ctx, c, rad, 1.0 * px, lit.with_alpha(0.6));
            keep_clear.push(Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0));
            bodies_at.push((b.name.clone(), c, rad));
            if !b.name.is_empty() {
                let focused = b.name == map.focus;
                labels.push(Label {
                    at: c,
                    clear: rad,
                    rank: 2,
                    lines: vec![(
                        b.name.to_uppercase(),
                        10.0,
                        700,
                        if focused {
                            cyan()
                        } else {
                            ink().with_alpha(0.8)
                        },
                    )],
                });
            }
        }
        // The path again in front of the bodies it passes before.
        for (i, leg) in data.legs.iter().enumerate() {
            let moon = data.bodies.iter().any(|b| b.moon && b.name == leg.body);
            let col = leg_color(i, moon);
            for w in leg.points.windows(2) {
                let mid = (w[0] + w[1]) * 0.5;
                let near = discs.iter().any(|&(c, rad, depth)| {
                    (view.at(mid) - c).length() < rad && view.depth(mid) < depth
                });
                if near {
                    ctx.line(view.at(w[0]), view.at(w[1]), 2.0 * px, col, 0.0);
                }
            }
        }

        // High and low points, leg by leg.
        for leg in &data.legs {
            for (word, a) in [("Ap", &leg.ap), ("Pe", &leg.pe)] {
                let Some(a) = a else { continue };
                // Only where the leg goes: an apoapsis past the leg's end is never reached.
                let reach = leg
                    .points
                    .iter()
                    .map(|q| view.flat(*q).distance(view.flat(a.pos)))
                    .fold(f32::MAX, f32::min);
                if reach > world_span * 0.03 {
                    continue;
                }
                let p = view.at(a.pos);
                let impact = word == "Pe" && a.height < 0.0;
                let col = if impact { red() } else { amber() };
                let s = 5.0 * px;
                let corners = [
                    Vec2::new(0.0, -s),
                    Vec2::new(s, 0.0),
                    Vec2::new(0.0, s),
                    Vec2::new(-s, 0.0),
                ];
                for k in 0..4 {
                    ctx.line(p + corners[k], p + corners[(k + 1) % 4], 1.6 * px, col, 0.0);
                }
                disc(ctx, p, 1.8 * px, col);
                let head = if impact {
                    "Impact".to_string()
                } else {
                    format!("{word} {}", km_text(a.height))
                };
                labels.push(Label {
                    at: p,
                    clear: 6.0 * px,
                    rank: 1,
                    lines: vec![
                        (head, 11.0, 700, col),
                        (format!("in {}", eta_text(a.eta)), 9.5, 600, dim()),
                    ],
                });
            }
        }

        // The ship: a bright dart along its motion.
        if let Some((p, v)) = data.ship {
            let s = view.at(p);
            let d = view.dir(v).unwrap_or(Vec2::new(1.0, 0.0));
            let side = Vec2::new(-d.y, d.x);
            ctx.glow(s, 16.0 * px, Color::hexa(0xffffff40), 1.6);
            keep_clear.push(Rect::new(
                s.x - 9.0 * px,
                s.y - 9.0 * px,
                18.0 * px,
                18.0 * px,
            ));
            let tip = s + d * 9.0 * px;
            let l = s - d * 6.0 * px + side * 6.0 * px;
            let rr = s - d * 6.0 * px - side * 6.0 * px;
            for (w, col) in [
                (5.0 * px, Color::hexa(0x000000b0)),
                (2.2 * px, Color::WHITE),
            ] {
                ctx.line(tip, l, w, col, 0.0);
                ctx.line(l, s - d * 2.0 * px, w, col, 0.0);
                ctx.line(s - d * 2.0 * px, rr, w, col, 0.0);
                ctx.line(rr, tip, w, col, 0.0);
            }
        }
    });

    // Burns, with handles on the chosen one.
    let mut burns_at = Vec::new();
    let mut handles = Vec::new();
    for (i, b) in data.burns.iter().enumerate() {
        let p = view.at(b.pos);
        burns_at.push(p);
        let chosen = map.selected == i as i32;
        if chosen {
            ctx.glow(p, 26.0 * px, Color::hex(0x4a9bff).with_alpha(0.25), 1.6);
            let k = 50.0 * px;
            keep_clear.push(Rect::new(p.x - k, p.y - k, k * 2.0, k * 2.0));
            for (axis, d) in burn_axes(&data.legs, &data.bodies, b) {
                for sign in [1.0_f32, -1.0] {
                    let Some(sd) = view.dir(d * sign) else {
                        continue;
                    };
                    let at = p + sd * 48.0 * px;
                    let idx = handles.len();
                    let hot = map.cache.hover == Some(idx)
                        || matches!(map.cache.drag, Some(Drag::Handle { index, .. }) if index == idx);
                    let col = axis_color(axis);
                    ctx.line(p + sd * 16.0 * px, at, 1.4 * px, col.with_alpha(0.6), 0.0);
                    let kr = if hot { 8.5 } else { 6.5 } * px;
                    disc(ctx, at, kr + 2.0 * px, Color::hexa(0x000000c0));
                    if sign > 0.0 {
                        disc(ctx, at, kr, col);
                    } else {
                        circle(ctx, at, kr - 1.0 * px, 2.2 * px, col);
                    }
                    keep_clear.push(Rect::new(at.x - kr, at.y - kr, kr * 2.0, kr * 2.0));
                    handles.push(Handle {
                        burn: i,
                        axis,
                        sign,
                        at,
                        dir: sd,
                    });
                }
            }
        }
        marker(ctx, "maneuver", true, p, 11.0 * px);
        keep_clear.push(Rect::new(
            p.x - 16.0 * px,
            p.y - 16.0 * px,
            32.0 * px,
            32.0 * px,
        ));
        let dv = b.dv.length();
        labels.insert(
            0,
            Label {
                at: p,
                clear: 16.0 * px,
                rank: 0,
                lines: vec![
                    (
                        if b.name.is_empty() {
                            "Burn".into()
                        } else {
                            b.name.clone()
                        },
                        11.0,
                        700,
                        ink(),
                    ),
                    (
                        format!(
                            "{} m/s  ·  in {}",
                            group_thousands(format!("{dv:.0}")),
                            eta_text(b.at)
                        ),
                        9.5,
                        600,
                        Color::hex(0x8cc4ff),
                    ),
                ],
            },
        );
    }
    // Words last, each where it runs into nothing drawn or written.
    labels.sort_by_key(|l| l.rank);
    place_labels(ctx, &labels, keep_clear, r);
    // What a drag has added so far, by the handle.
    if let (Some((idx, sent)), true) = (map.cache.readout, map.cache.drag.is_some())
        && let Some(h) = handles.get(idx)
    {
        let text = format!("{:+.1} m/s {}", sent * h.sign, h.axis);
        mono_text(
            ctx,
            &text,
            11.0,
            700,
            axis_color(h.axis),
            h.at + h.dir * 16.0 * px,
            Vec2::new(if h.dir.x < 0.0 { 1.0 } else { 0.0 }, 0.5),
        );
    }

    // A scale bar, bottom right.
    let metres = nice_length((140.0 * px / view.scale) as f64);
    let w = metres as f32 * view.scale;
    let y = r.y + r.h - 16.0 * px;
    let x1 = r.x + r.w - 16.0 * px;
    let x0 = x1 - w;
    ctx.line(Vec2::new(x0, y), Vec2::new(x1, y), 1.4 * px, dim(), 0.0);
    for x in [x0, x1] {
        ctx.line(
            Vec2::new(x, y - 4.0 * px),
            Vec2::new(x, y),
            1.4 * px,
            dim(),
            0.0,
        );
    }
    mono_text(
        ctx,
        &km_text(metres),
        9.5,
        600,
        dim(),
        Vec2::new((x0 + x1) * 0.5, y - 5.0 * px),
        Vec2::new(0.5, 1.0),
    );

    if let Some(mut m) = world.get_mut::<FlightOrbitMap>(e) {
        m.cache.fitted = fitted;
        m.cache.px = px;
        m.cache.centre = view.c;
        m.cache.burns = burns_at;
        m.cache.bodies = bodies_at;
        m.cache.handles = handles;
    }
}

// ---------------------------------------------------------------------------- the input

/// Turns, zooms and burn-handle drags on every orbit map under the cursor.
pub fn orbit_map_system(world: &mut World) {
    let (pos, scroll) = match world.get_resource::<engine_input::Mouse>() {
        Some(m) => (m.position, m.scroll.y),
        None => return,
    };
    let (down, held, up, right_down, right_held) = world
        .get_resource::<engine_input::ButtonInput<engine_input::MouseButton>>()
        .map(|b| {
            use engine_input::MouseButton as B;
            (
                b.just_pressed(B::Left),
                b.pressed(B::Left),
                b.just_released(B::Left),
                b.just_pressed(B::Right),
                b.pressed(B::Right),
            )
        })
        .unwrap_or_default();
    let mut q = world.query::<(Entity, &FlightOrbitMap, &ComputedNode)>();
    let maps: Vec<(Entity, Rect, f32)> = q
        .iter(world)
        .map(|(e, m, n)| (e, n.rect, if m.cache.px > 0.0 { m.cache.px } else { 1.0 }))
        .collect();
    let mut sends = Vec::new();
    for (e, rect, px) in maps {
        let Some(mut m) = world.get_mut::<FlightOrbitMap>(e) else {
            continue;
        };
        let inside = pos.is_some_and(|p| rect.contains(p));
        // Hover a handle.
        m.cache.hover = pos.and_then(|p| {
            m.cache
                .handles
                .iter()
                .position(|h| (h.at - p).length() < 12.0 * px)
        });
        if inside && scroll != 0.0 {
            m.zoom = (m.zoom * 1.15f32.powf(scroll)).clamp(0.1, 60.0);
        }
        if let Some(p) = pos {
            if inside && down {
                if let Some(index) = m.cache.hover {
                    m.cache.drag = Some(Drag::Handle {
                        index,
                        from: p,
                        sent: 0.0,
                    });
                    m.cache.readout = Some((index, 0.0));
                } else if let Some(b) = m
                    .cache
                    .burns
                    .iter()
                    .position(|b| (*b - p).length() < 16.0 * px)
                {
                    m.selected = if m.selected == b as i32 { -1 } else { b as i32 };
                } else if let Some(name) = m
                    .cache
                    .bodies
                    .iter()
                    .find(|(_, c, rad)| (*c - p).length() < rad + 8.0 * px)
                    .map(|(n, _, _)| n.clone())
                {
                    m.focus = if m.focus == name { String::new() } else { name };
                    m.zoom = 1.0;
                    m.cache.fitted = 0.0;
                } else {
                    m.cache.drag = Some(Drag::Turn { last: p });
                }
            } else if inside && right_down {
                m.cache.drag = Some(Drag::Turn { last: p });
            }
            match m.cache.drag.clone() {
                Some(Drag::Turn { last }) if held || right_held => {
                    let d = (p - last) / px;
                    m.yaw += d.x * 0.35;
                    m.pitch = (m.pitch + d.y * 0.35).clamp(5.0, 90.0);
                    m.cache.drag = Some(Drag::Turn { last: p });
                }
                Some(Drag::Handle { index, from, sent }) if held => {
                    if let Some(h) = m.cache.handles.get(index).cloned() {
                        // Faster the further it is pulled: 0.25 m/s a px near, ~1 m/s at 200.
                        let along = (p - from).dot(h.dir) / px;
                        let want = h.sign * (along * 0.25 + along * along.abs() * 0.004);
                        let want = (want * 10.0).round() / 10.0;
                        let delta = want - sent;
                        if delta.abs() >= 0.1 {
                            sends.push(format!("{}:{}:{}:{:.1}", m.action, h.burn, h.axis, delta));
                            m.cache.drag = Some(Drag::Handle {
                                index,
                                from,
                                sent: want,
                            });
                            m.cache.readout = Some((index, want * h.sign));
                        }
                    }
                }
                Some(_) if !held && !right_held => m.cache.drag = None,
                _ => {}
            }
        }
        if up && matches!(m.cache.drag, Some(Drag::Handle { .. })) {
            m.cache.drag = None;
        }
    }
    for action in sends {
        world.write_message(UiEvent::Action {
            action,
            id: None,
            alt: false,
            entity: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_lengths_and_times() {
        assert_eq!(km_text(8_200.0), "8.2 km");
        assert_eq!(km_text(619_346_900.0), "619,347 km");
        assert_eq!(eta_text(12.4), "12 s");
        assert_eq!(eta_text(250.0), "4 m 10 s");
        assert_eq!(eta_text(8040.0), "2 h 14 m");
        assert_eq!(eta_text(3.0 * 86400.0 + 4.0 * 3600.0), "3 d 4 h");
        assert_eq!(nice_length(130_000.0), 100_000.0);
        assert_eq!(nice_length(260.0), 200.0);
        assert_eq!(nice_length(7.0), 5.0);
    }

    #[test]
    fn top_down_view_keeps_the_orbit_flat() {
        let v = View::turned(Vec3::Y, Vec3::X, 0.0, 90.0);
        // Straight down the orbit's axis: the axis has no screen length.
        assert!(v.dir(Vec3::Y).is_none());
        assert!((v.flat(Vec3::X) - Vec2::new(1.0, 0.0)).length() < 1e-5);
        assert!(v.look.dot(Vec3::Y) < -0.99);
    }

    #[test]
    fn a_burn_knows_its_prograde() {
        let leg = Leg {
            body: "Earth".into(),
            points: vec![Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, -1.0)],
            ap: None,
            pe: None,
        };
        let b = Burn {
            at: 0.0,
            pos: Vec3::new(10.0, 0.0, 0.0),
            dv: Vec3::ZERO,
            name: String::new(),
        };
        let [(_, pro), (_, normal), (_, radial)] = burn_axes(&[leg], &[], &b);
        assert!((pro - Vec3::NEG_Z).length() < 1e-5);
        assert!((radial - Vec3::X).length() < 1e-5);
        assert!(normal.dot(pro).abs() < 1e-5 && normal.dot(radial).abs() < 1e-5);
    }
}
