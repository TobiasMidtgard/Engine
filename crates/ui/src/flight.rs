//! Flight instruments for spacecraft, in a glass-cockpit look (dark glass, cyan lines, amber
//! warnings), fed through [`UiData`] paths a game writes each frame:
//!
//! * [`FlightNavball`] (`paint: "flight_navball"`): the attitude ball, sky over ground with
//!   pitch rings and heading meridians, turned by the ship's attitude; the prograde,
//!   retrograde, normal, anti-normal, radial, target and manoeuvre markers on it; the ship's
//!   reticle; a heading box on its bezel, the speed (with its mode) over it, and the throttle
//!   as an arc down its left side. Reads under `prefix` (default `flight.nav`): `att`
//!   [x, y, z, w] (ship to horizon frame: +X east, +Y up, -Z north), `prograde`, `normal`,
//!   `radial`, `target`, `maneuver` (unit vectors in the horizon frame; missing or zero:
//!   hidden), `mode` ("Surface", "Orbit", "Target"), `speed` (m/s) and `throttle` (0..1).
//! * [`FlightStages`] (`paint: "flight_stages"`): the staging stack, the next stage at the
//!   foot: each stage's name, its parts' pictures with counts, its delta-v and propellant,
//!   the burning one lit. Reads an array at `bind` (default `flight.stages`) of
//!   `{"name", "parts": [{"kind", "count"}], "dv", "fuel", "active"}`; kinds `engine`,
//!   `booster`, `decoupler`, `radial_decoupler`, `parachute`, `legs`, `fairing` (others draw
//!   as a plain part).
//! * [`FlightGauges`] (`paint: "flight_gauges"`): upright gauges for propellant,
//!   monopropellant and electric charge, reading `prefix` (default `flight.gauge`) `.fuel`,
//!   `.mono`, `.elec` (0..1); one turns amber under a quarter and red under a tenth.
//! * [`FlightWarp`] (`paint: "flight_warp"`): the time-warp strip, a chevron per step, lit up
//!   to the current one, the rate and "On rails". Reads `prefix` (default `flight.warp`)
//!   `.steps` (array of rates), `.index` and `.rails` (bool).
//!
//! The ship's axes for the navball are [`FlightNavball::forward`] (the nose, the ball's
//! middle; default +Y, a rocket's) and [`FlightNavball::top`] (up on the ball; default +Z).

pub mod orbit;

use bevy_ecs::prelude::*;
use engine_core::math::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::color::Color;
use crate::data::UiData;
use crate::draw::{DrawCtx, Painters};
use crate::node::Rect;
use crate::style::Fill;
use crate::text::TextSpec;

// ------------------------------------------------------------------------------ the look

/// The glass under every instrument.
pub fn glass() -> Color {
    Color::hexa(0x09111be6)
}
/// The instruments' line and lit colour.
pub fn cyan() -> Color {
    Color::hex(0x5fd4ff)
}
/// Warnings and the throttle.
pub fn amber() -> Color {
    Color::hex(0xffb347)
}
/// Empty, failing.
pub fn red() -> Color {
    Color::hex(0xff5a4a)
}
/// Good, burning.
pub fn green() -> Color {
    Color::hex(0x7cf29a)
}
/// Numbers and names.
pub fn ink() -> Color {
    Color::hex(0xdbe8f2)
}
/// Small captions.
pub fn dim() -> Color {
    Color::hex(0x7f93a6)
}
/// An edge that isn't lit.
pub fn edge() -> Color {
    Color::hex(0x2b3d4f)
}

fn mono_text(
    ctx: &mut DrawCtx,
    text: &str,
    size: f32,
    weight: u16,
    color: Color,
    pos: Vec2,
    anchor: Vec2,
) -> Rect {
    ctx.text(text, size, weight, color, pos, anchor)
}

fn caps_w(ctx: &mut DrawCtx, text: &str, size: f32, weight: u16) -> f32 {
    ctx.measure(&TextSpec {
        text: text.to_string(),
        size: size * ctx.px,
        weight,
        wrap: false,
        rich: false,
        ..Default::default()
    })
    .x
}

fn data(world: &World) -> Option<&UiData> {
    world.get_resource::<UiData>()
}

fn num(world: &World, path: &str) -> Option<f64> {
    data(world).and_then(|d| d.get_f64(path))
}

fn vec3_at(world: &World, path: &str) -> Option<Vec3> {
    let a = data(world)?.get(path)?.as_array()?;
    let f = |i: usize| a.get(i).and_then(Value::as_f64).map(|v| v as f32);
    let v = Vec3::new(f(0)?, f(1)?, f(2)?);
    (v.length_squared() > 1e-8).then(|| v.normalize())
}

fn quat_at(world: &World, path: &str) -> Quat {
    let Some(a) = data(world)
        .and_then(|d| d.get(path))
        .and_then(Value::as_array)
    else {
        return Quat::IDENTITY;
    };
    let f = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let q = Quat::from_xyzw(f(0), f(1), f(2), f(3));
    if q.length_squared() > 1e-8 {
        q.normalize()
    } else {
        Quat::IDENTITY
    }
}

/// "2,287.4 m/s", "12.3 km/s".
pub fn speed_text(v: f64) -> String {
    let a = v.abs();
    if a >= 100_000.0 {
        format!("{:.1} km/s", v / 1000.0)
    } else {
        let whole = crate::data::group_thousands(format!("{:.0}", v.trunc()));
        let tenth = ((a.fract() * 10.0).floor() as i64).clamp(0, 9);
        format!("{whole}.{tenth} m/s")
    }
}

fn circle(ctx: &mut DrawCtx, c: Vec2, r: f32, width: f32, color: Color) {
    ctx.rect(
        Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0),
        Color::TRANSPARENT,
        r,
        width,
        color,
    );
}

fn disc(ctx: &mut DrawCtx, c: Vec2, r: f32, color: Color) {
    ctx.rect(
        Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0),
        color,
        r,
        0.0,
        Color::TRANSPARENT,
    );
}

// ------------------------------------------------------------------------------- navball

/// The attitude ball (`paint: "flight_navball"`); see the module notes for its data.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightNavball {
    /// Data path the ball's values sit under.
    pub prefix: String,
    /// The ship's nose in its own axes: the ball's middle.
    pub forward: [f32; 3],
    /// The ship's top in its own axes: up on the ball.
    pub top: [f32; 3],
}

impl Default for FlightNavball {
    fn default() -> Self {
        Self {
            prefix: "flight.nav".into(),
            forward: [0.0, 1.0, 0.0],
            top: [0.0, 0.0, 1.0],
        }
    }
}

/// The ball's projection: the ship's frame on the screen disc.
struct Ball {
    c: Vec2,
    r: f32,
    q: Quat,
    fwd: Vec3,
    top: Vec3,
    right: Vec3,
}

impl Ball {
    /// The direction (horizon frame) seen at a point of the disc (-1..1, y up).
    fn dir_at(&self, x: f32, y: f32) -> Vec3 {
        let z = (1.0 - x * x - y * y).max(0.0).sqrt();
        self.q * (self.right * x + self.top * y + self.fwd * z)
    }

    /// Where a horizon-frame direction falls on the disc, and how far it faces us (> 0:
    /// on the near side).
    fn project(&self, d: Vec3) -> (Vec2, f32) {
        let s = self.q.inverse() * d;
        let (x, y, z) = (s.dot(self.right), s.dot(self.top), s.dot(self.fwd));
        (Vec2::new(self.c.x + x * self.r, self.c.y - y * self.r), z)
    }
}

/// A point on the horizon sphere at latitude `lat` and heading `hdg` (radians; heading 0
/// north, clockwise to the east).
fn sphere(lat: f32, hdg: f32) -> Vec3 {
    Vec3::new(lat.cos() * hdg.sin(), lat.sin(), -lat.cos() * hdg.cos())
}

/// The heading (degrees, 0 north, clockwise) and pitch (degrees) of a horizon direction.
pub fn heading_pitch(d: Vec3) -> (f32, f32) {
    let h = d.x.atan2(-d.z).to_degrees().rem_euclid(360.0);
    let p = d.y.clamp(-1.0, 1.0).asin().to_degrees();
    (h, p)
}

fn sky(up: f32, shade: f32) -> Color {
    Color::hex(0x4a93d6)
        .lerp(Color::hex(0x173f73), up.clamp(0.0, 1.0))
        .scale(shade)
}

fn ground(down: f32, shade: f32) -> Color {
    Color::hex(0xa8672f)
        .lerp(Color::hex(0x4f2a12), down.clamp(0.0, 1.0))
        .scale(shade)
}

fn paint_navball(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(v) = world.get::<FlightNavball>(e).cloned() else {
        return;
    };
    let p = |k: &str| format!("{}.{k}", v.prefix);
    let q = quat_at(world, &p("att"));
    let markers: Vec<(&str, Option<Vec3>)> = ["prograde", "normal", "radial", "target", "maneuver"]
        .into_iter()
        .map(|k| (k, vec3_at(world, &p(k))))
        .collect();
    let mode = data(world)
        .and_then(|d| d.get_str(&p("mode")))
        .unwrap_or("Orbit")
        .to_string();
    let speed = num(world, &p("speed"));
    let throttle = num(world, &p("throttle")).map(|t| t.clamp(0.0, 1.0) as f32);

    let r = ctx.rect;
    let px = ctx.px;
    // The speed pill takes the top; the ball and its bezel the square under it.
    let top_band = 46.0 * px;
    let side = r.w.min(r.h - top_band);
    let c = Vec2::new(r.x + r.w * 0.5, r.y + top_band + side * 0.5);
    let bezel = side * 0.5;
    let rad = bezel * 0.80;
    let fwd = Vec3::from(v.forward).normalize_or(Vec3::Y);
    let top = Vec3::from(v.top).normalize_or(Vec3::Z);
    let ball = Ball {
        c,
        r: rad,
        q,
        fwd,
        top,
        right: fwd.cross(top).normalize_or(Vec3::X),
    };

    // The bezel: dark glass, a cyan hairline in and out, a shade under it.
    ctx.glow(c, bezel * 1.25, Color::hexa(0x000000b0), 1.3);
    disc(ctx, c, bezel, glass());
    circle(ctx, c, bezel - 1.0 * px, 1.2 * px, cyan().with_alpha(0.45));
    circle(ctx, c, rad + 3.0 * px, 2.0 * px, Color::hexa(0x000000d0));

    // The ball: sky over ground in rows of segments, lit from the upper left (a sphere),
    // the colour deepening toward the zenith and the nadir.
    let rows = 120;
    let cols = 56;
    let row_h = 2.0 * rad / rows as f32;
    for i in 0..rows {
        let y = 1.0 - (i as f32 + 0.5) / rows as f32 * 2.0;
        let half = (1.0 - y * y).max(0.0).sqrt();
        if half <= 0.0 {
            continue;
        }
        let mut run: Option<(f32, Color)> = None;
        for j in 0..=cols {
            let x = -half + 2.0 * half * j as f32 / cols as f32;
            let color = if j < cols {
                let xm = -half + 2.0 * half * (j as f32 + 0.5) / cols as f32;
                let d = ball.dir_at(xm, y);
                let z = (1.0 - xm * xm - y * y).max(0.0).sqrt();
                let light = (0.30 * -xm + 0.35 * y + 0.88 * z).max(0.0);
                let shade = 0.42 + 0.62 * light;
                // Quantised so neighbours of one colour are drawn as one stroke.
                let shade = (shade * 40.0).round() / 40.0;
                if d.y >= 0.0 {
                    sky((d.y * 24.0).round() / 24.0, shade)
                } else {
                    ground((-d.y * 24.0).round() / 24.0, shade)
                }
            } else {
                Color::TRANSPARENT
            };
            match run {
                Some((x0, col)) if col == color => {
                    let _ = x0;
                }
                Some((x0, col)) => {
                    let yy = c.y - y * rad;
                    ctx.line(
                        Vec2::new(c.x + x0 * rad - 0.6 * px, yy),
                        Vec2::new(c.x + x * rad + 0.6 * px, yy),
                        row_h + 0.9 * px,
                        col,
                        0.0,
                    );
                    run = Some((x, color));
                }
                None => run = Some((x, color)),
            }
        }
    }

    // Pitch rings every 10 degrees (the horizon bold), heading meridians every 30.
    let steps = 72;
    for lat in (-8..=8).map(|k| k as f32 * 10.0) {
        let horizon = lat == 0.0;
        let (w, col) = if horizon {
            (2.4 * px, Color::hexa(0xffffffe6))
        } else if lat as i32 % 30 == 0 {
            (1.3 * px, Color::hexa(0xffffff8c))
        } else {
            (0.8 * px, Color::hexa(0xffffff4a))
        };
        let mut last: Option<(Vec2, f32)> = None;
        for k in 0..=steps {
            let h = k as f32 / steps as f32 * std::f32::consts::TAU;
            let (pt, z) = ball.project(sphere(lat.to_radians(), h));
            if let Some((a, za)) = last
                && za > 0.0
                && z > 0.0
            {
                ctx.line(a, pt, w, col, 0.0);
            }
            last = Some((pt, z));
        }
    }
    for hd in (0..12).map(|k| k as f32 * 30.0) {
        let cardinal = hd as i32 % 90 == 0;
        let col = Color::hexa(if cardinal { 0xffffff99 } else { 0xffffff4a });
        let mut last: Option<(Vec2, f32)> = None;
        for k in 0..=36 {
            let lat = -85.0 + 170.0 * k as f32 / 36.0;
            let (pt, z) = ball.project(sphere(lat.to_radians(), hd.to_radians()));
            if let Some((a, za)) = last
                && za > 0.0
                && z > 0.0
            {
                ctx.line(a, pt, if cardinal { 1.1 } else { 0.8 } * px, col, 0.0);
            }
            last = Some((pt, z));
        }
    }
    // The headings named on the horizon, the pitches on the meridian the nose is on.
    let nose = q * fwd;
    let (nose_hdg, nose_pitch) = heading_pitch(nose);
    for (hd, name) in [
        (0.0, "N"),
        (45.0, "45"),
        (90.0, "E"),
        (135.0, "135"),
        (180.0, "S"),
        (225.0, "225"),
        (270.0, "W"),
        (315.0, "315"),
    ] {
        let (pt, z) = ball.project(sphere(3.5_f32.to_radians(), (hd as f32).to_radians()));
        if z > 0.25 {
            let cardinal = name.len() == 1;
            ctx.faded(((z - 0.25) / 0.3).clamp(0.0, 1.0), |ctx| {
                mono_text(
                    ctx,
                    name,
                    if cardinal { 15.0 } else { 11.0 },
                    700,
                    Color::hexa(0xffffffee),
                    pt,
                    Vec2::new(0.5, 1.0),
                );
            });
        }
    }
    for lat in [-60.0_f32, -30.0, 30.0, 60.0] {
        let (pt, z) = ball.project(sphere(lat.to_radians(), nose_hdg.to_radians() + 0.18));
        if z > 0.3 {
            ctx.faded(((z - 0.3) / 0.3).clamp(0.0, 1.0), |ctx| {
                mono_text(
                    ctx,
                    &format!("{}", lat.abs() as i32),
                    11.0,
                    700,
                    Color::hexa(0xffffffcc),
                    pt,
                    Vec2::new(0.0, 0.5),
                );
            });
        }
    }

    // The markers on the ball (behind it: hidden).
    for (kind, d) in &markers {
        let Some(d) = d else { continue };
        let pairs: &[(f32, bool)] = match *kind {
            "maneuver" => &[(1.0, true)],
            _ => &[(1.0, true), (-1.0, false)],
        };
        for (sign, primary) in pairs {
            let (pt, z) = ball.project(*d * *sign);
            if z <= 0.02 {
                continue;
            }
            // Fade in from the rim, clamp a hair inside it.
            let k = (z / 0.18).clamp(0.0, 1.0);
            ctx.faded(k, |ctx| marker(ctx, kind, *primary, pt, 11.0 * px));
        }
    }

    // The ship's reticle: a wide orange W and a dot, dark under it.
    let w = 30.0 * px;
    let pts = [
        Vec2::new(-w, 0.0),
        Vec2::new(-w * 0.45, 0.0),
        Vec2::new(-w * 0.22, w * 0.32),
        Vec2::new(0.0, 0.0),
        Vec2::new(w * 0.22, w * 0.32),
        Vec2::new(w * 0.45, 0.0),
        Vec2::new(w, 0.0),
    ];
    for (width, col) in [(6.0 * px, Color::hexa(0x000000b0)), (3.0 * px, amber())] {
        for pair in pts.windows(2) {
            ctx.line(c + pair[0], c + pair[1], width, col, 0.0);
        }
    }
    disc(ctx, c, 2.6 * px, amber());

    // A glassy sheen over the top of the ball and a dark rim (the sphere's edge).
    ctx.glow(
        Vec2::new(c.x - rad * 0.28, c.y - rad * 0.42),
        rad * 0.55,
        Color::hexa(0xffffff1c),
        1.6,
    );
    circle(ctx, c, rad, 3.0 * px, Color::hexa(0x00000080));
    circle(ctx, c, rad + 1.0 * px, 1.0 * px, cyan().with_alpha(0.7));

    // Roll ticks round the bezel, every 30 degrees, the top one a cyan wedge.
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let dir = Vec2::new(a.sin(), -a.cos());
        let (r0, r1) = if k % 3 == 0 {
            (rad + 6.0 * px, rad + 14.0 * px)
        } else {
            (rad + 7.0 * px, rad + 11.0 * px)
        };
        ctx.line(
            c + dir * r0,
            c + dir * r1,
            1.4 * px,
            cyan().with_alpha(if k % 3 == 0 { 0.9 } else { 0.5 }),
            0.0,
        );
    }

    // The throttle: an arc down the bezel's left side, amber to where it stands.
    if let Some(t) = throttle {
        let a0 = 200.0_f32.to_radians();
        let a1 = 340.0_f32.to_radians();
        let ra = rad + (bezel - rad) * 0.62;
        let segs = 40;
        for k in 0..segs {
            let f0 = k as f32 / segs as f32;
            let f1 = (k + 1) as f32 / segs as f32;
            let at = |f: f32| {
                let a = a0 + (a1 - a0) * f;
                c + Vec2::new(a.sin(), -a.cos()) * ra
            };
            let lit = f1 <= t + 1e-4;
            ctx.line(
                at(f0),
                at(f1),
                if lit { 7.0 } else { 5.0 } * px,
                if lit {
                    amber().lerp(Color::hex(0xffe08a), f1)
                } else {
                    Color::hexa(0xffffff14)
                },
                0.0,
            );
        }
        let text = format!("{:.0}%", t * 100.0);
        let tw = caps_w(ctx, "THR 100%", 11.0, 700) + 16.0 * px;
        let tb = Rect::new(c.x - tw * 0.5, c.y + bezel - 22.0 * px, tw, 22.0 * px);
        ctx.rect(
            tb,
            Color::hexa(0x05090ff2),
            4.0 * px,
            1.2 * px,
            amber().with_alpha(0.8),
        );
        mono_text(
            ctx,
            "THR",
            9.0,
            700,
            amber().with_alpha(0.75),
            Vec2::new(tb.x + 8.0 * px, tb.y + tb.h * 0.5),
            Vec2::new(0.0, 0.5),
        );
        mono_text(
            ctx,
            &text,
            12.0,
            700,
            amber(),
            Vec2::new(tb.x + tb.w - 8.0 * px, tb.y + tb.h * 0.5),
            Vec2::new(1.0, 0.5),
        );
    }

    // The heading box on the bezel's top, the pitch on its right.
    let hdg = format!("{:03.0}°", nose_hdg.round() % 360.0);
    let hw = caps_w(ctx, "000°", 15.0, 700) + 18.0 * px;
    let hb = Rect::new(c.x - hw * 0.5, c.y - bezel - 2.0 * px, hw, 24.0 * px);
    ctx.rect(hb, Color::hexa(0x05090ff2), 4.0 * px, 1.2 * px, cyan());
    mono_text(
        ctx,
        &hdg,
        15.0,
        700,
        ink(),
        hb.center(),
        Vec2::new(0.5, 0.5),
    );
    let pw = caps_w(ctx, "+00°", 12.0, 700) + 12.0 * px;
    let pb = Rect::new(c.x + bezel - pw + 2.0 * px, c.y - 11.0 * px, pw, 22.0 * px);
    ctx.rect(
        pb,
        Color::hexa(0x05090ff2),
        4.0 * px,
        1.2 * px,
        cyan().with_alpha(0.7),
    );
    mono_text(
        ctx,
        &format!("{:+.0}°", nose_pitch),
        12.0,
        700,
        ink(),
        pb.center(),
        Vec2::new(0.5, 0.5),
    );

    // The speed over it all: its mode in cyan capitals, the number big.
    if let Some(s) = speed {
        let text = speed_text(s);
        let mode = mode.to_uppercase();
        let tw = caps_w(ctx, &text, 20.0, 700);
        let mw = caps_w(ctx, &mode, 11.0, 700);
        let w = tw + mw + 44.0 * px;
        let pill = Rect::new(c.x - w * 0.5, r.y + 2.0 * px, w, 36.0 * px);
        ctx.shadow(pill, 8.0 * px, 10.0 * px, Color::hexa(0x00000090));
        ctx.rect(pill, glass(), 8.0 * px, 1.2 * px, cyan().with_alpha(0.6));
        mono_text(
            ctx,
            &mode,
            11.0,
            700,
            cyan(),
            Vec2::new(pill.x + 14.0 * px, pill.y + pill.h * 0.5),
            Vec2::new(0.0, 0.5),
        );
        mono_text(
            ctx,
            &text,
            20.0,
            700,
            ink(),
            Vec2::new(pill.x + pill.w - 14.0 * px, pill.y + pill.h * 0.5),
            Vec2::new(1.0, 0.5),
        );
    }
}

/// A navball marker: `kind` and whether it is the primary (prograde) or its opposite.
fn marker(ctx: &mut DrawCtx, kind: &str, primary: bool, c: Vec2, s: f32) {
    let px = ctx.px;
    let col = match kind {
        "prograde" => Color::hex(0xd8ff5a),
        "normal" => Color::hex(0xe05cff),
        "radial" => Color::hex(0x5ce8ff),
        "target" => Color::hex(0xff5ce1),
        _ => Color::hex(0x4a9bff),
    };
    let dark = Color::hexa(0x000000c0);
    let line = |ctx: &mut DrawCtx, a: Vec2, b: Vec2| {
        ctx.line(c + a, c + b, 4.4 * px, dark, 0.0);
        ctx.line(c + a, c + b, 2.2 * px, col, 0.0);
    };
    let ring = |ctx: &mut DrawCtx, r: f32| {
        circle(ctx, c, r, 4.4 * px, dark);
        circle(ctx, c, r, 2.2 * px, col);
    };
    match kind {
        "normal" => {
            // A triangle, point up; the anti-normal's with its spokes to the corners.
            let pts = [
                Vec2::new(0.0, -s),
                Vec2::new(s * 0.9, s * 0.6),
                Vec2::new(-s * 0.9, s * 0.6),
            ];
            for i in 0..3 {
                line(ctx, pts[i], pts[(i + 1) % 3]);
            }
            if primary {
                disc(ctx, c, 2.2 * px, col);
            } else {
                for p in pts {
                    line(ctx, Vec2::ZERO, p * 0.55);
                }
            }
        }
        "maneuver" => {
            ring(ctx, s * 0.8);
            for a in [0.0_f32, 120.0, 240.0] {
                let d = Vec2::new(a.to_radians().sin(), -a.to_radians().cos());
                line(ctx, d * s * 0.8, d * s * 1.45);
            }
        }
        _ => {
            ring(ctx, s * 0.75);
            if primary {
                disc(ctx, c, 2.2 * px, col);
            } else {
                let k = s * 0.5;
                line(ctx, Vec2::new(-k, -k), Vec2::new(k, k));
                line(ctx, Vec2::new(-k, k), Vec2::new(k, -k));
            }
            // Ticks: prograde three (up, left, right), radial four on the diagonals (out:
            // pointing away; in: toward), target four square.
            let ticks: Vec<f32> = match kind {
                "radial" => vec![45.0, 135.0, 225.0, 315.0],
                "target" => vec![0.0, 90.0, 180.0, 270.0],
                _ => vec![0.0, 90.0, 270.0],
            };
            for a in ticks {
                let d = Vec2::new(a.to_radians().sin(), -a.to_radians().cos());
                let (r0, r1) = if kind == "radial" && !primary {
                    (s * 0.75, s * 0.35)
                } else {
                    (s * 0.75, s * 1.35)
                };
                line(ctx, d * r0, d * r1);
            }
        }
    }
}

// ------------------------------------------------------------------------------ staging

/// The staging stack (`paint: "flight_stages"`); see the module notes for its data.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightStages {
    pub bind: String,
}

impl Default for FlightStages {
    fn default() -> Self {
        Self {
            bind: "flight.stages".into(),
        }
    }
}

/// The picture for a part kind.
pub fn part_icon(kind: &str) -> &'static str {
    match kind {
        "engine" => "flight_engine",
        "booster" => "flight_booster",
        "decoupler" => "flight_decoupler",
        "radial_decoupler" => "flight_radial_decoupler",
        "parachute" => "flight_parachute",
        "legs" => "flight_legs",
        "fairing" => "flight_fairing",
        _ => "flight_part",
    }
}

fn level_color(f: f32) -> Color {
    if f < 0.1 {
        red()
    } else if f < 0.25 {
        amber()
    } else {
        green()
    }
}

fn paint_stages(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(v) = world.get::<FlightStages>(e).cloned() else {
        return;
    };
    let stages: Vec<Value> = data(world)
        .and_then(|d| d.get(&v.bind))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let r = ctx.rect;
    let px = ctx.px;
    let card_h = 58.0 * px;
    let gap = 6.0 * px;
    // The next stage at the foot, the later ones stacked over it while they fit.
    let fit = (((r.h + gap) / (card_h + gap) + 0.01).floor() as usize).max(1);
    for (i, s) in stages.iter().take(fit).enumerate() {
        let y = r.y + r.h - (i as f32 + 1.0) * card_h - i as f32 * gap;
        let card = Rect::new(r.x, y, r.w, card_h);
        let active = s.get("active").and_then(Value::as_bool).unwrap_or(false);
        let next = i == 0;
        let fuel = s
            .get("fuel")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0) as f32;
        let dv = s.get("dv").and_then(Value::as_f64).unwrap_or(0.0);
        let name = s.get("name").and_then(Value::as_str).unwrap_or("Stage");
        ctx.shadow(card, 6.0 * px, 10.0 * px, Color::hexa(0x00000080));
        if active {
            ctx.glow(card.center(), card.w * 0.55, green().with_alpha(0.10), 1.4);
        }
        ctx.rect(
            card,
            glass(),
            6.0 * px,
            if active || next { 1.4 } else { 1.0 } * px,
            if active {
                green()
            } else if next {
                cyan().with_alpha(0.8)
            } else {
                edge()
            },
        );
        // The stage's number in its own box down the left.
        let num_txt: String = name
            .rsplit(' ')
            .next()
            .filter(|t| t.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or("")
            .to_string();
        let nb = Rect::new(
            card.x + 6.0 * px,
            card.y + 6.0 * px,
            34.0 * px,
            card_h - 12.0 * px,
        );
        ctx.rect(
            nb,
            if active {
                green().with_alpha(0.16)
            } else {
                Color::hexa(0xffffff0a)
            },
            4.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
        mono_text(
            ctx,
            if num_txt.is_empty() { "·" } else { &num_txt },
            20.0,
            700,
            if active { green() } else { ink() },
            nb.center(),
            Vec2::new(0.5, 0.5),
        );
        // The name small over the parts' pictures and their counts.
        let x0 = nb.x + nb.w + 10.0 * px;
        mono_text(
            ctx,
            &if active {
                format!("{}  ·  BURNING", name.to_uppercase())
            } else {
                name.to_uppercase()
            },
            10.0,
            700,
            if active { green() } else { dim() },
            Vec2::new(x0, card.y + 8.0 * px),
            Vec2::new(0.0, 0.0),
        );
        let mut x = x0;
        let iy = card.y + 22.0 * px;
        let is = 24.0 * px;
        let dv_text = if dv > 0.5 {
            format!("{} m/s", crate::data::group_thousands(format!("{dv:.0}")))
        } else {
            "—".to_string()
        };
        let dv_w = caps_w(ctx, &dv_text, 15.0, 700) + 14.0 * px;
        let room = card.x + card.w - dv_w - x0;
        if let Some(parts) = s.get("parts").and_then(Value::as_array) {
            for p in parts {
                let kind = p.get("kind").and_then(Value::as_str).unwrap_or("part");
                let count = p.get("count").and_then(Value::as_u64).unwrap_or(1);
                let label = if count > 1 {
                    format!("×{count}")
                } else {
                    String::new()
                };
                let lw = if label.is_empty() {
                    0.0
                } else {
                    caps_w(ctx, &label, 11.0, 700) + 2.0 * px
                };
                if x + is + lw - x0 > room {
                    break;
                }
                ctx.icon(
                    part_icon(kind),
                    Rect::new(x, iy, is, is),
                    if active {
                        ink()
                    } else {
                        ink().with_alpha(0.78)
                    },
                );
                x += is + 1.0 * px;
                if !label.is_empty() {
                    mono_text(
                        ctx,
                        &label,
                        11.0,
                        700,
                        dim(),
                        Vec2::new(x, iy + is),
                        Vec2::new(0.0, 1.0),
                    );
                    x += lw;
                }
                x += 7.0 * px;
            }
        }
        // Delta-v on the right, propellant as a thin bar along the foot.
        mono_text(
            ctx,
            &dv_text,
            15.0,
            700,
            ink(),
            Vec2::new(card.x + card.w - 10.0 * px, card.y + 12.0 * px),
            Vec2::new(1.0, 0.0),
        );
        mono_text(
            ctx,
            "ΔV",
            9.0,
            700,
            dim(),
            Vec2::new(card.x + card.w - 10.0 * px, card.y + 32.0 * px),
            Vec2::new(1.0, 0.0),
        );
        let bar = Rect::new(
            x0,
            card.y + card_h - 9.0 * px,
            card.x + card.w - x0 - 10.0 * px,
            3.0 * px,
        );
        ctx.rect(
            bar,
            Color::hexa(0xffffff14),
            1.5 * px,
            0.0,
            Color::TRANSPARENT,
        );
        if fuel > 0.0 {
            ctx.rect(
                Rect::new(bar.x, bar.y, bar.w * fuel, bar.h),
                level_color(fuel),
                1.5 * px,
                0.0,
                Color::TRANSPARENT,
            );
        }
    }
}

// ------------------------------------------------------------------------------- gauges

/// Propellant, monopropellant and electric charge (`paint: "flight_gauges"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightGauges {
    pub prefix: String,
}

impl Default for FlightGauges {
    fn default() -> Self {
        Self {
            prefix: "flight.gauge".into(),
        }
    }
}

fn icon_for(kind: &str) -> &'static str {
    match kind {
        "fuel" => "flight_fuel",
        "mono" => "flight_mono",
        _ => "flight_elec",
    }
}

fn paint_gauges(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(v) = world.get::<FlightGauges>(e).cloned() else {
        return;
    };
    let gauges: Vec<(&str, &str, Color, Option<f32>)> = [
        ("fuel", "FUEL", amber()),
        ("mono", "MONO", Color::hex(0xc9d4de)),
        ("elec", "POWER", cyan()),
    ]
    .into_iter()
    .map(|(k, caption, col)| {
        let val = num(world, &format!("{}.{k}", v.prefix)).map(|x| x.clamp(0.0, 1.0) as f32);
        (caption, icon_for(k), col, val)
    })
    .collect();
    let r = ctx.rect;
    let px = ctx.px;
    ctx.shadow(r, 8.0 * px, 12.0 * px, Color::hexa(0x00000080));
    ctx.rect(r, glass(), 8.0 * px, 1.0 * px, edge());
    let n = gauges.len() as f32;
    let col_w = r.w / n;
    for (i, (caption, icon, col, val)) in gauges.iter().enumerate() {
        let cx = r.x + col_w * (i as f32 + 0.5);
        let top = r.y + 26.0 * px;
        let foot = r.y + r.h - 48.0 * px;
        let bw = 10.0 * px;
        let track = Rect::new(cx - bw * 0.5, top, bw, foot - top);
        ctx.rect(
            track,
            Color::hexa(0xffffff10),
            3.0 * px,
            1.0 * px,
            Color::hexa(0xffffff1a),
        );
        let f = val.unwrap_or(0.0);
        let low = val.is_some() && f < 0.25;
        let fill = if f < 0.1 && val.is_some() {
            red()
        } else if low {
            amber()
        } else {
            *col
        };
        if f > 0.0 {
            let h = track.h * f;
            ctx.rect_fill(
                Rect::new(track.x, track.y + track.h - h, track.w, h),
                Fill::Linear {
                    from: fill.scale(0.6),
                    to: fill,
                    angle_deg: 90.0,
                },
                [3.0 * px; 4],
                0.0,
                Color::TRANSPARENT,
            );
            ctx.glow(
                Vec2::new(cx, track.y + track.h - h),
                12.0 * px,
                fill.with_alpha(0.35),
                1.4,
            );
        }
        // Quarter ticks beside the track.
        for k in 1..4 {
            let y = track.y + track.h * k as f32 / 4.0;
            ctx.line(
                Vec2::new(track.x - 5.0 * px, y),
                Vec2::new(track.x - 1.5 * px, y),
                1.0 * px,
                dim().with_alpha(0.7),
                0.0,
            );
        }
        mono_text(
            ctx,
            &val.map_or("—".into(), |f| format!("{:.0}", f * 100.0)),
            11.0,
            700,
            if low { fill } else { ink() },
            Vec2::new(cx, r.y + 8.0 * px),
            Vec2::new(0.5, 0.0),
        );
        let is = 18.0 * px;
        ctx.icon(
            icon,
            Rect::new(cx - is * 0.5, foot + 7.0 * px, is, is),
            if low { fill } else { col.with_alpha(0.9) },
        );
        mono_text(
            ctx,
            caption,
            8.5,
            700,
            dim(),
            Vec2::new(cx, r.y + r.h - 7.0 * px),
            Vec2::new(0.5, 1.0),
        );
    }
}

// --------------------------------------------------------------------------------- warp

/// The time-warp strip (`paint: "flight_warp"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightWarp {
    pub prefix: String,
}

impl Default for FlightWarp {
    fn default() -> Self {
        Self {
            prefix: "flight.warp".into(),
        }
    }
}

/// "×1", "×50", "×10,000", "×1M".
pub fn warp_text(rate: f64) -> String {
    if rate >= 1e6 {
        format!(
            "×{}M",
            crate::data::group_thousands(format!("{:.0}", rate / 1e6))
        )
    } else {
        format!("×{}", crate::data::group_thousands(format!("{rate:.0}")))
    }
}

fn paint_warp(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(v) = world.get::<FlightWarp>(e).cloned() else {
        return;
    };
    let p = |k: &str| format!("{}.{k}", v.prefix);
    let steps: Vec<f64> = data(world)
        .and_then(|d| d.get(&p("steps")))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_else(|| vec![1.0, 2.0, 5.0, 10.0, 50.0, 100.0, 1e3, 1e4, 1e5, 1e6]);
    let index = num(world, &p("index")).unwrap_or(0.0).max(0.0) as usize;
    let rails = data(world)
        .and_then(|d| d.get(&p("rails")))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let r = ctx.rect;
    let px = ctx.px;
    ctx.shadow(r, r.h * 0.5, 10.0 * px, Color::hexa(0x00000080));
    ctx.rect(r, glass(), r.h * 0.5, 1.0 * px, edge());
    let rate = steps.get(index).copied().unwrap_or(1.0);
    let text = warp_text(rate);
    let warping = index > 0;
    let lit = if warping { green() } else { cyan() };
    // The rate on the right, "On rails" before it when the ship is on rails.
    let tw = caps_w(ctx, "×1,000,000", 15.0, 700);
    let right = r.x + r.w - 14.0 * px;
    mono_text(
        ctx,
        &text,
        15.0,
        700,
        if warping { green() } else { ink() },
        Vec2::new(right, r.y + r.h * 0.5),
        Vec2::new(1.0, 0.5),
    );
    let mut chev_end = right - tw - 12.0 * px;
    if rails {
        let tag = "ON RAILS";
        let w = caps_w(ctx, tag, 10.0, 700) + 14.0 * px;
        let tb = Rect::new(chev_end - w, r.y + r.h * 0.5 - 9.0 * px, w, 18.0 * px);
        ctx.rect(tb, amber().with_alpha(0.16), 4.0 * px, 1.0 * px, amber());
        mono_text(
            ctx,
            tag,
            10.0,
            700,
            amber(),
            tb.center(),
            Vec2::new(0.5, 0.5),
        );
        chev_end = tb.x - 10.0 * px;
    }
    // A chevron per step, lit up to the current one.
    let n = steps.len().max(1);
    let x0 = r.x + 16.0 * px;
    let span = (chev_end - x0).max(10.0);
    let cw = span / n as f32;
    let h = r.h * 0.38;
    let cy = r.y + r.h * 0.5;
    for i in 0..n {
        let x = x0 + cw * i as f32;
        let on = i <= index;
        let col = if on { lit } else { Color::hexa(0xffffff26) };
        let w = cw * 0.62;
        let a = Vec2::new(x, cy - h * 0.5);
        let b = Vec2::new(x + w * 0.7, cy);
        let c = Vec2::new(x, cy + h * 0.5);
        let width = if on { 3.0 } else { 2.0 } * px;
        ctx.line(a, b, width, col, 0.0);
        ctx.line(b, c, width, col, 0.0);
    }
}

// --------------------------------------------------------------------------- ring layout

/// Engine mounts as rings of dots (`paint: "flight_rings"`), for a chip about 28 px high:
/// `rings` from the middle out (`[1, 4]`: one in the middle and four round it; `[3, 10, 20]`:
/// three rings, none in the middle). `lit` draws the dots in the lit colour.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightRings {
    pub rings: Vec<u32>,
    pub lit: bool,
}

impl Default for FlightRings {
    fn default() -> Self {
        Self {
            rings: vec![1],
            lit: false,
        }
    }
}

/// Where each mount's dot sits (centre-relative, in units of the layout's radius) and the
/// dot radius in the same units.
pub fn ring_dots(rings: &[u32]) -> (Vec<Vec2>, f32) {
    let rings: Vec<u32> = rings.iter().copied().filter(|&n| n > 0).collect();
    if rings.is_empty() {
        return (Vec::new(), 0.0);
    }
    let centre = rings[0] == 1;
    let outer: Vec<u32> = rings.iter().skip(usize::from(centre)).copied().collect();
    let step = 0.68 / (outer.len() as f32).max(1.0);
    let mut dot = if outer.is_empty() { 0.3 } else { 0.2_f32 };
    let mut pts = Vec::new();
    if centre {
        pts.push(Vec2::ZERO);
    }
    for (k, &n) in outer.iter().enumerate() {
        let r = step * (k as f32 + 1.0);
        // Dots no wider than the gap between rings or between neighbours on the ring.
        dot = dot.min(step * 0.38);
        if n > 1 {
            dot = dot.min(std::f32::consts::PI * r / n as f32 * 0.8);
        }
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            pts.push(Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    (pts, dot.max(0.035))
}

fn paint_rings(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(v) = world.get::<FlightRings>(e).cloned() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let rad = r.w.min(r.h) * 0.5 - 1.0 * px;
    if rad <= 0.0 {
        return;
    }
    let c = r.center();
    let col = if v.lit {
        cyan()
    } else {
        ink().with_alpha(0.85)
    };
    // The stage's foot as a faint disc and rim, the mounts as dots on it.
    disc(ctx, c, rad, Color::hexa(0x16222fff));
    circle(ctx, c, rad, 1.0 * px, col.with_alpha(0.35));
    let (pts, dot) = ring_dots(&v.rings);
    let d = (dot * rad).max(0.9 * px);
    for p in pts {
        disc(ctx, c + p * rad, d, col);
    }
}

/// Registers the flight painters.
pub fn add_painters(p: &mut Painters) {
    p.add("flight_navball", paint_navball);
    p.add("flight_stages", paint_stages);
    p.add("flight_gauges", paint_gauges);
    p.add("flight_warp", paint_warp);
    p.add("flight_rings", paint_rings);
    p.add("flight_orbit_map", orbit::paint_orbit_map);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_run_clockwise_from_north() {
        let (h, p) = heading_pitch(Vec3::new(0.0, 0.0, -1.0));
        assert!(h.abs() < 1e-3 && p.abs() < 1e-3);
        let (h, _) = heading_pitch(Vec3::new(1.0, 0.0, 0.0));
        assert!((h - 90.0).abs() < 1e-3);
        let (_, p) = heading_pitch(Vec3::Y);
        assert!((p - 90.0).abs() < 1e-3);
    }

    #[test]
    fn the_nose_sits_in_the_middle_of_the_ball() {
        let ball = Ball {
            c: Vec2::new(100.0, 100.0),
            r: 50.0,
            q: Quat::from_rotation_x(0.4),
            fwd: Vec3::Y,
            top: Vec3::Z,
            right: Vec3::Y.cross(Vec3::Z),
        };
        let nose = ball.q * Vec3::Y;
        let (pt, z) = ball.project(nose);
        assert!((pt - ball.c).length() < 1e-3 && (z - 1.0).abs() < 1e-4);
        let d = ball.dir_at(0.0, 0.0);
        assert!((d - nose).length() < 1e-4);
    }

    #[test]
    fn ring_layouts_place_every_mount_inside() {
        for rings in [
            vec![1],
            vec![1, 4],
            vec![1, 12],
            vec![6, 24],
            vec![3, 10, 20],
        ] {
            let (pts, dot) = ring_dots(&rings);
            assert_eq!(pts.len() as u32, rings.iter().sum::<u32>());
            assert!(dot > 0.0);
            assert!(pts.iter().all(|p| p.length() + dot <= 0.9), "{rings:?}");
        }
        assert_eq!(ring_dots(&[1, 4]).0[0], Vec2::ZERO);
    }

    #[test]
    fn rates_and_speeds_read_short() {
        assert_eq!(warp_text(1.0), "×1");
        assert_eq!(warp_text(10_000.0), "×10,000");
        assert_eq!(warp_text(1e6), "×1M");
        assert_eq!(speed_text(2287.44), "2,287.4 m/s");
        assert_eq!(part_icon("legs"), "flight_legs");
        assert_eq!(part_icon("strut"), "flight_part");
    }
}
