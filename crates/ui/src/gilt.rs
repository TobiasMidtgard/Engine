//! Gilt: the role-playing HUD's dark-fantasy pieces, drawn in fine gold over the scene.
//!
//! Thin gold filigree, diamonds as the one ornament, a serif for names and numbers. Each
//! piece is a painter (`paint: "gilt_*"`) with a component that says what it shows:
//!
//! * [`GiltPortrait`] (`gilt_portrait`): a portrait in a diamond with a double gold edge and
//!   small diamonds at its points.
//! * [`GiltBar`] (`gilt_bar`): a vital as a slanted bar ending in a point, its colour lit from
//!   above, "now / most" in the middle, a gold hairline round it.
//! * [`GiltDiamond`] (`gilt_diamond`): a small diamond with an icon in it (a status, a
//!   quest's mark); dim unless `lit`.
//! * [`GiltCompass`] (`gilt_compass`): the heading as one fine gold line, the cardinal points
//!   over it, diamonds where they fall, the followed quest's diamond on it with the distance
//!   under it.
//! * `gilt_row` (no component): a menu row's ground, a gold bracketed box when it has focus.
//! * [`GiltMinimap`] (`gilt_minimap`): the [`LocalMap`] round the player in a gold ring, north
//!   up, quests on the ring when they are farther.
//!
//! The gold is [`gold`] and its two shades; the cities' accents ([`crate::kit::meridian`])
//! tint highlights, never the filigree.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec2};
use engine_core::prelude::Time;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::draw::{DrawCtx, Painters};
use crate::localmap::{
    FeatureKind, LocalMap, Shape, bearing, camera_heading, marker_points, tracked_title, words,
};
use crate::node::*;
use crate::text::{BOOK_FONT, TextSpec};

/// The filigree's gold.
pub fn gold() -> Color {
    Color::hex(0xc9a86a)
}
/// Gold catching the light.
pub fn gold_light() -> Color {
    Color::hex(0xecd8a4)
}
/// Gold in shadow.
pub fn gold_dark() -> Color {
    Color::hex(0x6e5734)
}
/// Text on the scene: warm ivory.
pub fn ivory() -> Color {
    Color::hex(0xefe7d6)
}
/// The dark behind gilt pieces.
pub fn umber() -> Color {
    Color::hex(0x0e0c09)
}
const SHADE: u32 = 0x0000008c;

// ------------------------------------------------------------------------------- shapes

/// A filled diamond (a square on its point) of half-diagonal `r` at `c`.
pub fn diamond_fill(ctx: &mut DrawCtx, c: Vec2, r: f32, color: Color) {
    let step = (1.0 * ctx.px).max(1.0);
    let mut y = -r;
    while y < r {
        let half = r - (y + step * 0.5).abs();
        if half > 0.0 {
            ctx.line(
                Vec2::new(c.x - half, c.y + y + step * 0.5),
                Vec2::new(c.x + half, c.y + y + step * 0.5),
                step + 0.6,
                color,
                0.0,
            );
        }
        y += step;
    }
}

/// A diamond's edge.
pub fn diamond_line(ctx: &mut DrawCtx, c: Vec2, r: f32, width: f32, color: Color) {
    let pts = [
        Vec2::new(c.x, c.y - r),
        Vec2::new(c.x + r, c.y),
        Vec2::new(c.x, c.y + r),
        Vec2::new(c.x - r, c.y),
    ];
    for i in 0..4 {
        ctx.line(pts[i], pts[(i + 1) % 4], width, color, 0.0);
    }
}

/// A small gold diamond with a dark heart (the ornament at a line's end, a tick).
pub fn jewel(ctx: &mut DrawCtx, c: Vec2, r: f32, lit: bool) {
    diamond_fill(ctx, c, r + 1.2 * ctx.px, Color::hexa(SHADE));
    diamond_fill(ctx, c, r, if lit { gold_light() } else { gold() });
    if r > 3.5 * ctx.px {
        diamond_fill(ctx, c, r * 0.45, umber().with_alpha(0.85));
    }
}

/// A gold hairline from `a` to `b` with a soft shadow under it.
pub fn hairline(ctx: &mut DrawCtx, a: Vec2, b: Vec2, color: Color) {
    let px = ctx.px;
    ctx.line(a, b, 3.0 * px, Color::hexa(0x00000060), 0.0);
    ctx.line(a, b, 1.1 * px, color, 0.0);
}

/// Words in the gilt serif.
fn serif(text: &str, size: f32, weight: u16, color: Color) -> TextSpec {
    TextSpec {
        text: text.to_string(),
        size,
        weight,
        color,
        wrap: false,
        rich: false,
        family: Some(BOOK_FONT.to_string()),
        ..Default::default()
    }
}

/// Words with a dark halo, so they read on any sky.
fn shaded(ctx: &mut DrawCtx, spec: &TextSpec, pos: Vec2, anchor: Vec2) -> Rect {
    let mut halo = spec.clone();
    halo.color = Color::hexa(0x000000a0);
    let size = ctx.measure(spec);
    let tl = pos - size * anchor;
    for d in [
        Vec2::new(1.0, 1.0),
        Vec2::new(-1.0, 1.0),
        Vec2::new(0.0, 1.6),
    ] {
        ctx.label(&halo, tl + d * ctx.px);
    }
    ctx.label(spec, tl);
    Rect::new(tl.x, tl.y, size.x, size.y)
}

// ------------------------------------------------------------------------------ portrait

/// A portrait in a gold diamond (`paint: "gilt_portrait"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltPortrait {
    /// The picture (`portrait:hood`, any icon), or a data path to one (`{player.portrait}`).
    pub picture: String,
}

impl Default for GiltPortrait {
    fn default() -> Self {
        Self {
            picture: "portrait:hood".into(),
        }
    }
}

fn paint_portrait(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(p) = world.get::<GiltPortrait>(e).cloned() else {
        return;
    };
    let picture = match p
        .picture
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
    {
        Some(path) => tracked_title(world, path),
        None => p.picture.clone(),
    };
    let r = ctx.rect;
    let px = ctx.px;
    let c = r.center();
    let big = r.w.min(r.h) * 0.5 - 10.0 * px;
    // Shadow, dark ground, the picture cut to the diamond (drawn row by row from the
    // picture's middle band, so it fills the diamond without spilling).
    ctx.glow(c, big * 1.25, Color::hexa(0x00000090), 1.0);
    diamond_fill(ctx, c, big, umber());
    let inner = big - 6.0 * px;
    if !picture.is_empty() {
        let step = (1.0 * px).max(1.0);
        let mut y = -inner;
        while y < inner {
            let half = inner - (y + step * 0.5).abs();
            if half > 0.5 {
                let band = Rect::new(c.x - half, c.y + y, half * 2.0, step + 0.5);
                ctx.with_clip(band, |ctx| {
                    ctx.icon(
                        &picture,
                        Rect::new(c.x - inner, c.y - inner, inner * 2.0, inner * 2.0),
                        Color::WHITE,
                    );
                });
            }
            y += step;
        }
    }
    // A vignette into the edge, then the double gold edge.
    for k in 0..4 {
        let t = k as f32 / 4.0;
        diamond_line(
            ctx,
            c,
            inner - t * 5.0 * px,
            2.2 * px,
            umber().with_alpha(0.55 * (1.0 - t)),
        );
    }
    diamond_line(ctx, c, big + 1.5 * px, 3.0 * px, Color::hexa(0x00000080));
    diamond_line(ctx, c, big, 1.6 * px, gold());
    diamond_line(
        ctx,
        c,
        big - 4.5 * px,
        1.0 * px,
        gold_dark().lerp(gold(), 0.5),
    );
    // An outer frame of fine lines, broken at the points by small diamonds.
    let outer = big + 9.0 * px;
    let gap = 7.0 * px;
    let pts = [
        Vec2::new(c.x, c.y - outer),
        Vec2::new(c.x + outer, c.y),
        Vec2::new(c.x, c.y + outer),
        Vec2::new(c.x - outer, c.y),
    ];
    for i in 0..4 {
        let (a, b) = (pts[i], pts[(i + 1) % 4]);
        let d = (b - a).normalize_or_zero();
        hairline(ctx, a + d * gap, b - d * gap, gold().with_alpha(0.75));
    }
    for (i, pt) in pts.iter().enumerate() {
        jewel(ctx, *pt, if i == 0 { 5.0 } else { 3.6 } * px, i == 0);
    }
    // Filigree: scrolls curling away on both sides of the top and bottom points, a drop
    // under the bottom point, and short spurs off the side points.
    let tau = std::f32::consts::TAU;
    for (pt, down) in [(pts[2], 1.0_f32), (pts[0], -1.0)] {
        for side in [-1.0_f32, 1.0] {
            let rc = 5.5 * px;
            let cc = pt + Vec2::new(side * 11.0 * px, down * -3.0 * px);
            // A half turn opening toward the point, then a smaller inner curl.
            let start = if side > 0.0 { 0.5 } else { 0.0 } * tau;
            ctx.ring(
                cc,
                Vec2::splat(rc + 1.0 * px),
                2.6 * px,
                Color::hexa(0x00000060),
                start,
                tau * 0.5,
                0.0,
            );
            ctx.ring(
                cc,
                Vec2::splat(rc),
                1.1 * px,
                gold().with_alpha(0.9),
                start,
                tau * 0.5,
                0.0,
            );
            let curl = cc + Vec2::new(side * rc * 0.45, 0.0);
            ctx.ring(
                curl,
                Vec2::splat(rc * 0.45),
                1.0 * px,
                gold().with_alpha(0.8),
                start + tau * 0.5,
                tau * 0.45,
                0.0,
            );
            hairline(
                ctx,
                pt + Vec2::new(side * 4.0 * px, 0.0),
                cc + Vec2::new(side * -rc, 0.0),
                gold().with_alpha(0.7),
            );
        }
    }
    let drop = pts[2] + Vec2::new(0.0, 12.0 * px);
    hairline(ctx, pts[2] + Vec2::new(0.0, 5.0 * px), drop, gold());
    jewel(ctx, drop + Vec2::new(0.0, 3.0 * px), 3.0 * px, false);
    for (pt, dir) in [(pts[1], 1.0_f32), (pts[3], -1.0)] {
        let tip = pt + Vec2::new(dir * 16.0 * px, 0.0);
        hairline(
            ctx,
            pt + Vec2::new(dir * 4.5 * px, 0.0),
            tip,
            gold().with_alpha(0.8),
        );
        diamond_fill(ctx, tip, 1.8 * px, gold_light());
    }
    // A four-pointed star at the frame's upper left (a mark of the house).
    let star = Vec2::new(c.x - outer * 0.62, c.y - outer * 0.62);
    let s = 7.0 * px;
    hairline(
        ctx,
        star - Vec2::new(s, 0.0),
        star + Vec2::new(s, 0.0),
        gold(),
    );
    hairline(
        ctx,
        star - Vec2::new(0.0, s),
        star + Vec2::new(0.0, s),
        gold(),
    );
    jewel(ctx, star, 2.4 * px, true);
}

// ----------------------------------------------------------------------------------- bar

/// A vital as a slanted bar (`paint: "gilt_bar"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltBar {
    /// Data paths of the value and its most.
    pub bind: String,
    pub max: String,
    /// The fill, dark (below) to lit (above).
    pub dark: Color,
    pub lit: Color,
    /// Show "now / most".
    pub numbers: bool,
    /// Eased toward the value (drawn), and a trail that follows a loss.
    #[serde(skip)]
    pub shown: f32,
    #[serde(skip)]
    pub trail: f32,
}

impl Default for GiltBar {
    fn default() -> Self {
        Self {
            bind: String::new(),
            max: String::new(),
            dark: Color::hex(0x5a1612),
            lit: Color::hex(0xc4463a),
            numbers: true,
            shown: -1.0,
            trail: -1.0,
        }
    }
}

impl GiltBar {
    pub fn bound(bind: &str, max: &str, dark: u32, lit: u32) -> Self {
        Self {
            bind: bind.into(),
            max: max.into(),
            dark: Color::hex(dark),
            lit: Color::hex(lit),
            ..Default::default()
        }
    }
}

/// The bar's right end at row `t` (0 top, 1 bottom): a point at the middle.
fn bar_end(w: f32, tip: f32, t: f32) -> f32 {
    w - tip * (2.0 * (t - 0.5)).abs()
}

fn paint_bar(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(b) = world.get::<GiltBar>(e).cloned() else {
        return;
    };
    let value = crate::data::lookup_f64(world, &b.bind).unwrap_or(0.0) as f32;
    let most = crate::data::lookup_f64(world, &b.max)
        .unwrap_or(1.0)
        .max(1e-3) as f32;
    let frac = (value / most).clamp(0.0, 1.0);
    let dt = world
        .get_resource::<Time>()
        .map_or(1.0 / 60.0, |t| t.real_delta_secs())
        .min(0.1);
    let shown = if b.shown < 0.0 {
        frac
    } else {
        b.shown + (frac - b.shown) * (1.0 - (-dt * 12.0).exp())
    };
    let trail = if b.trail < 0.0 || b.trail < shown {
        shown
    } else {
        (b.trail - dt * 0.35).max(shown)
    };
    if let Some(mut bb) = world.get_mut::<GiltBar>(e) {
        bb.shown = shown;
        bb.trail = trail;
    }
    let r = ctx.rect;
    let px = ctx.px;
    let tip = r.h * 0.55;
    let step = (1.0 * px).max(1.0);
    let rows = (r.h / step).ceil() as i32;
    // Track, the trail of a loss, the fill lit from above, a gloss along the top third.
    for i in 0..rows {
        let y = r.y + i as f32 * step;
        let t = (i as f32 + 0.5) / rows as f32;
        let end = bar_end(r.w, tip, t);
        let row = |x1: f32| {
            (
                Vec2::new(r.x, y + step * 0.5),
                Vec2::new(r.x + x1, y + step * 0.5),
            )
        };
        let (a, z) = row(end);
        ctx.line(a, z, step + 0.6, Color::hexa(0x0c0a08b8), 0.0);
        let usable = r.w - tip;
        if trail > shown {
            let (a, z) = row((usable * trail).min(end));
            ctx.line(
                a,
                z,
                step + 0.6,
                b.lit.lerp(Color::WHITE, 0.3).with_alpha(0.45),
                0.0,
            );
        }
        if shown > 0.0 {
            let x1 = if shown >= 0.999 {
                end
            } else {
                (usable * shown).min(end)
            };
            let mut col = b.dark.lerp(b.lit, (1.0 - t).powf(0.8));
            if t < 0.3 {
                col = col.lerp(Color::WHITE, 0.18 * (1.0 - t / 0.3));
            }
            let (a, z) = row(x1);
            ctx.line(a, z, step + 0.6, col, 0.0);
        }
    }
    // The gold hairline round it: top, bottom, the pointed end, the square start.
    let g = gold().with_alpha(0.9);
    let top_end = Vec2::new(r.x + bar_end(r.w, tip, 0.0), r.y);
    let bot_end = Vec2::new(r.x + bar_end(r.w, tip, 1.0), r.y + r.h);
    let point = Vec2::new(r.x + r.w, r.y + r.h * 0.5);
    hairline(ctx, Vec2::new(r.x, r.y), top_end, g);
    hairline(ctx, Vec2::new(r.x, r.y + r.h), bot_end, g);
    hairline(ctx, top_end, point, g);
    hairline(ctx, point, bot_end, g);
    hairline(
        ctx,
        Vec2::new(r.x, r.y),
        Vec2::new(r.x, r.y + r.h),
        g.with_alpha(0.5),
    );
    if b.numbers {
        let text = format!("{} / {}", value.round() as i64, most.round() as i64);
        let spec = serif(&text, r.h * 0.78, 400, ivory());
        shaded(
            ctx,
            &spec,
            Vec2::new(r.x + (r.w - tip) * 0.5, r.y + r.h * 0.5 + 0.5 * px),
            Vec2::splat(0.5),
        );
    }
}

// ------------------------------------------------------------------------------- diamond

/// A small diamond with an icon in it (`paint: "gilt_diamond"`).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltDiamond {
    pub icon: String,
    /// Lit: a status in effect, the followed quest.
    pub lit: bool,
    /// The icon's tint (`None`: ivory).
    pub tint: Option<Color>,
}

fn paint_diamond(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(d) = world.get::<GiltDiamond>(e).cloned() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let c = r.center();
    let big = r.w.min(r.h) * 0.5 - 1.5 * px;
    diamond_fill(ctx, c, big + 1.5 * px, Color::hexa(0x00000070));
    diamond_fill(ctx, c, big, umber().with_alpha(0.82));
    if d.lit {
        ctx.glow(c, big * 1.4, gold().with_alpha(0.22), 1.3);
    }
    diamond_line(
        ctx,
        c,
        big,
        1.2 * px,
        if d.lit { gold_light() } else { gold() },
    );
    let s = big * 1.02;
    if !d.icon.is_empty() {
        ctx.icon(
            &d.icon,
            Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
            d.tint.unwrap_or(if d.lit {
                gold_light()
            } else {
                ivory().with_alpha(0.88)
            }),
        );
    }
}

// ------------------------------------------------------------------------------- compass

/// The heading as a fine gold line (`paint: "gilt_compass"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltCompass {
    /// Degrees of heading across the line.
    pub fov_deg: f32,
    /// Data path of the followed quest's title (its markers get the big diamond).
    pub tracked: String,
}

impl Default for GiltCompass {
    fn default() -> Self {
        Self {
            fov_deg: 150.0,
            tracked: "quest.title".into(),
        }
    }
}

fn paint_compass(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(c) = world.get::<GiltCompass>(e).cloned() else {
        return;
    };
    let tracked = tracked_title(world, &c.tracked);
    let marks = marker_points(world, &tracked);
    let (heading, cam) = camera_heading(world).unwrap_or((0.0, DVec3::ZERO));
    let from = world
        .get_resource::<LocalMap>()
        .and_then(|m| m.player)
        .map_or(cam, |p| p.at);
    let r = ctx.rect;
    let px = ctx.px;
    let cx = r.x + r.w * 0.5;
    let line_y = r.y + 30.0 * px;
    let fov = c.fov_deg.max(30.0);
    let half = r.w * 0.5 - 14.0 * px;
    let offset = |deg: f32| {
        let mut d = (deg - heading).rem_euclid(360.0);
        if d > 180.0 {
            d -= 360.0;
        }
        d
    };
    let x_of = |deg: f32| cx + offset(deg) / (fov * 0.5) * half;
    let fade = |x: f32| (1.0 - ((x - cx).abs() / half).powf(3.0)).clamp(0.0, 1.0);
    // The line, its two end diamonds and a faint second line under it.
    let (l, rr) = (Vec2::new(cx - half, line_y), Vec2::new(cx + half, line_y));
    hairline(ctx, l, rr, gold().with_alpha(0.92));
    ctx.line(
        l + Vec2::new(30.0 * px, 3.0 * px),
        rr - Vec2::new(30.0 * px, -3.0 * px),
        0.8 * px,
        gold_dark().with_alpha(0.6),
        0.0,
    );
    // The ends: a jewel, a fork of fine lines opening outward and a small jewel past it.
    for (end, dir) in [(l, -1.0_f32), (rr, 1.0)] {
        for up in [-1.0_f32, 1.0] {
            hairline(
                ctx,
                end + Vec2::new(dir * 3.0 * px, 0.0),
                end + Vec2::new(dir * 11.0 * px, up * 5.0 * px),
                gold().with_alpha(0.8),
            );
            hairline(
                ctx,
                end - Vec2::new(dir * 3.0 * px, 0.0),
                end - Vec2::new(dir * 12.0 * px, up * 4.0 * px),
                gold().with_alpha(0.55),
            );
        }
        jewel(ctx, end, 3.6 * px, false);
        diamond_fill(
            ctx,
            end + Vec2::new(dir * 14.0 * px, 0.0),
            1.8 * px,
            gold_light(),
        );
    }
    // Cardinal letters over the line with diamonds on it; small ticks between.
    let start = ((heading - fov * 0.5) / 15.0).floor() as i32 * 15;
    let end = ((heading + fov * 0.5) / 15.0).ceil() as i32 * 15;
    for deg in (start..=end).step_by(15) {
        let d = deg.rem_euclid(360);
        let x = x_of(deg as f32);
        if (x - cx).abs() > half - 8.0 * px {
            continue;
        }
        let a = fade(x);
        let label = match d {
            0 => Some("N"),
            90 => Some("E"),
            180 => Some("S"),
            270 => Some("W"),
            45 => Some("NE"),
            135 => Some("SE"),
            225 => Some("SW"),
            315 => Some("NW"),
            _ => None,
        };
        ctx.faded(a, |ctx| match label {
            Some(t) => {
                let cardinal = t.len() == 1;
                jewel(
                    ctx,
                    Vec2::new(x, line_y),
                    if cardinal { 3.4 } else { 2.4 } * px,
                    false,
                );
                let spec = serif(
                    t,
                    if cardinal { 19.0 } else { 13.0 } * px,
                    if cardinal { 700 } else { 400 },
                    if t == "N" {
                        gold_light()
                    } else {
                        ivory().with_alpha(0.9)
                    },
                );
                shaded(
                    ctx,
                    &spec,
                    Vec2::new(x, line_y - 6.0 * px),
                    Vec2::new(0.5, 1.0),
                );
            }
            None => {
                ctx.line(
                    Vec2::new(x, line_y - 3.0 * px),
                    Vec2::new(x, line_y + 3.0 * px),
                    1.0 * px,
                    gold().with_alpha(0.55),
                    0.0,
                );
            }
        });
    }
    // Markers: the followed quest's as the big diamond with its distance, others small.
    let mut sorted = marks;
    sorted.sort_by_key(|m| m.tracked);
    for m in &sorted {
        let b = bearing(from, m.at);
        let d = offset(b);
        let off = d.abs() > fov * 0.5;
        if off && !m.tracked {
            continue;
        }
        let x = x_of(b).clamp(cx - half + 12.0 * px, cx + half - 12.0 * px);
        let at = Vec2::new(x, line_y);
        if m.tracked {
            let pulse = 0.8 + 0.2 * (ctx.time * 2.4).sin();
            ctx.glow(at, 20.0 * px, gold().with_alpha(0.32 * pulse), 1.4);
            diamond_fill(ctx, at, 13.0 * px, Color::hexa(0x000000a0));
            diamond_fill(ctx, at, 11.5 * px, umber());
            diamond_line(ctx, at, 11.5 * px, 1.6 * px, gold_light());
            diamond_line(ctx, at, 7.5 * px, 1.0 * px, gold());
            diamond_fill(ctx, at, 3.6 * px, gold_light());
            let dist = (m.at - from).length();
            let spec = serif(&crate::hud::format_distance(dist), 17.0 * px, 400, ivory());
            shaded(
                ctx,
                &spec,
                Vec2::new(x, line_y + 16.0 * px),
                Vec2::new(0.5, 0.0),
            );
            if off {
                let dir = if d < 0.0 { -1.0 } else { 1.0 };
                crate::localmap::chevron(
                    ctx,
                    Vec2::new(x + dir * 22.0 * px, line_y),
                    Vec2::new(dir, 0.0),
                    7.0 * px,
                    gold_light(),
                );
            }
        } else {
            ctx.faded(0.85 * fade(x).max(0.3), |ctx| {
                diamond_fill(ctx, at, 6.0 * px, umber());
                diamond_line(ctx, at, 6.0 * px, 1.0 * px, m.color);
            });
        }
    }
}

// ------------------------------------------------------------------------------- minimap

/// The local map round the player in a gold ring, north up (`paint: "gilt_minimap"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltMinimap {
    /// Metres across the map.
    pub span_m: f32,
    /// Data path of the followed quest's title.
    pub tracked: String,
}

impl Default for GiltMinimap {
    fn default() -> Self {
        Self {
            span_m: 110.0,
            tracked: "quest.title".into(),
        }
    }
}

/// The part of the segment `a`-`b` inside the circle at `c` of radius `r`, if any.
pub fn clip_to_circle(a: Vec2, b: Vec2, c: Vec2, r: f32) -> Option<(Vec2, Vec2)> {
    let d = b - a;
    let f = a - c;
    let qa = d.dot(d);
    if qa < 1e-6 {
        return (f.length() <= r).then_some((a, b));
    }
    let qb = 2.0 * f.dot(d);
    let qc = f.dot(f) - r * r;
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let t0 = ((-qb - s) / (2.0 * qa)).max(0.0);
    let t1 = ((-qb + s) / (2.0 * qa)).min(1.0);
    (t0 < t1).then(|| (a + d * t0, a + d * t1))
}

fn ink(kind: FeatureKind) -> Option<Color> {
    Some(match kind {
        FeatureKind::Meadow => Color::hexa(0x33402a30),
        FeatureKind::Field => Color::hexa(0x4a4a2a80),
        FeatureKind::Road => Color::hexa(0xa8977699),
        FeatureKind::Path => Color::hexa(0x8a7b5e70),
        FeatureKind::Building => Color::hexa(0xbfae8ccc),
        FeatureKind::Water => Color::hexa(0x4f7088c0),
        FeatureKind::Fence => Color::hexa(0x7a6a5290),
        FeatureKind::Wall => Color::hexa(0x9a8e7ab0),
        FeatureKind::Tree => Color::hexa(0x2f3e26d0),
        FeatureKind::Rock => Color::hexa(0x6a645ab0),
        FeatureKind::Well => Color::hexa(0x8fa4b4d0),
    })
}

/// Four numbers in 0..1 from a grid cell (the ground's grain).
fn grain(x: i64, z: i64) -> [f32; 4] {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    let mut out = [0.0; 4];
    for o in &mut out {
        h ^= h >> 31;
        h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= h >> 29;
        *o = (h >> 40) as f32 / (1u64 << 24) as f32;
    }
    out
}

fn paint_minimap(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(v) = world.get::<GiltMinimap>(e).cloned() else {
        return;
    };
    let tracked = tracked_title(world, &v.tracked);
    let marks = marker_points(world, &tracked);
    let Some(map) = world.get_resource::<LocalMap>().cloned() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let c = r.center();
    let ring = r.w.min(r.h) * 0.5 - 8.0 * px;
    let inner = ring - 5.0 * px;
    let player = map.player.unwrap_or_default();
    let scale = inner * 2.0 / v.span_m.max(1.0);
    // North = +Z up, east = -X right.
    let at = |x: f64, z: f64| {
        Vec2::new(
            c.x - ((x - player.at.x) as f32) * scale,
            c.y - ((z - player.at.z) as f32) * scale,
        )
    };
    // The ground: dark, a little lighter toward the middle.
    ctx.glow(c, ring * 1.18, Color::hexa(0x00000080), 1.0);
    ctx.rect(
        Rect::new(c.x - inner, c.y - inner, inner * 2.0, inner * 2.0),
        Color::hexa(0x1a1813e6),
        inner,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.glow(c, inner * 0.9, Color::hex(0x4a4232).with_alpha(0.35), 1.2);
    // The ground's grain: soft patches of lighter and darker earth fixed to the world (they
    // slide under the player), so the map reads as land even where nothing is mapped.
    let cell = 9.0_f64;
    let half = v.span_m as f64 * 0.5 + cell;
    let (gx0, gz0) = (
        ((player.at.x - half) / cell).floor() as i64,
        ((player.at.z - half) / cell).floor() as i64,
    );
    let n = (2.0 * half / cell).ceil() as i64 + 1;
    for i in 0..n {
        for j in 0..n {
            let (gx, gz) = (gx0 + i, gz0 + j);
            let h = grain(gx, gz);
            let wx = (gx as f64 + 0.2 + 0.6 * f64::from(h[0])) * cell;
            let wz = (gz as f64 + 0.2 + 0.6 * f64::from(h[1])) * cell;
            let q = at(wx, wz);
            let rad = (cell as f32 * (0.55 + 0.5 * h[2])) * scale;
            if (q - c).length() + rad * 0.5 > inner {
                continue;
            }
            let tone = if h[3] > 0.5 {
                Color::hex(0x5a5038).with_alpha(0.16 + 0.1 * h[2])
            } else {
                Color::hex(0x0c0a07).with_alpha(0.22 + 0.1 * h[2])
            };
            ctx.glow(q, rad, tone, 1.0);
        }
    }
    // The features, cut to the circle: boxes as broad strokes along their length, lines,
    // dots.
    let order = [
        FeatureKind::Meadow,
        FeatureKind::Field,
        FeatureKind::Water,
        FeatureKind::Path,
        FeatureKind::Road,
        FeatureKind::Fence,
        FeatureKind::Wall,
        FeatureKind::Tree,
        FeatureKind::Rock,
        FeatureKind::Well,
        FeatureKind::Building,
    ];
    for kind in order {
        let Some(col) = ink(kind) else { continue };
        for f in map.features.iter().filter(|f| f.kind == kind) {
            match &f.shape {
                Shape::Box { center, half, yaw } => {
                    let (s, co) = yaw.sin_cos();
                    // Local x is along (cos, -sin) in (x, z) after a turn about +Y.
                    let ax = Vec2::new(co, -s);
                    let az = Vec2::new(s, co);
                    let (long, short, dir) = if half[0] >= half[1] {
                        (half[0], half[1], ax)
                    } else {
                        (half[1], half[0], az)
                    };
                    let w = (short * 2.0 * scale).max(1.0 * px);
                    let pa = at(
                        center[0] + (dir.x * long) as f64,
                        center[1] + (dir.y * long) as f64,
                    );
                    let pb = at(
                        center[0] - (dir.x * long) as f64,
                        center[1] - (dir.y * long) as f64,
                    );
                    if let Some((a, b)) = clip_to_circle(pa, pb, c, inner - w * 0.5) {
                        let edged = matches!(kind, FeatureKind::Building | FeatureKind::Wall);
                        if edged {
                            // A dark edge and a cast shadow down and to the right.
                            let off = Vec2::new(1.5, 1.5) * px;
                            ctx.line(a + off, b + off, w + 1.2 * px, Color::hexa(0x00000070), 0.0);
                            ctx.line(a, b, w + 1.6 * px, Color::hexa(0x1a140ee0), 0.0);
                        }
                        ctx.line(a, b, w, col, 0.0);
                        if kind == FeatureKind::Building {
                            // The roof's two pitches: a lit side and a shaded side of the ridge.
                            let nrm = Vec2::new(-(b - a).y, (b - a).x).normalize_or_zero();
                            ctx.line(
                                a + nrm * w * 0.25,
                                b + nrm * w * 0.25,
                                w * 0.5,
                                Color::hexa(0x00000038),
                                0.0,
                            );
                            ctx.line(a, b, (1.0 * px).max(w * 0.08), Color::hexa(0x5a4c3a90), 0.0);
                        }
                    }
                }
                Shape::Line { points, width } => {
                    let w = (width * scale).max(1.2 * px);
                    for pair in points.windows(2) {
                        let (a, b) = (at(pair[0][0], pair[0][1]), at(pair[1][0], pair[1][1]));
                        if let Some((a, b)) = clip_to_circle(a, b, c, inner - w * 0.5) {
                            ctx.line(a, b, w, col, 0.0);
                        }
                    }
                }
                Shape::Dot { at: p, radius } => {
                    let q = at(p[0], p[1]);
                    let rad = (radius * scale).max(1.5 * px);
                    if (q - c).length() + rad < inner {
                        if kind == FeatureKind::Tree {
                            // A crown: its shadow, the crown, a lit dab up and to the left.
                            let sh = Vec2::new(1.4, 1.4) * px;
                            ctx.rect(
                                Rect::new(q.x - rad + sh.x, q.y - rad + sh.y, rad * 2.0, rad * 2.0),
                                Color::hexa(0x00000060),
                                rad,
                                0.0,
                                Color::TRANSPARENT,
                            );
                        }
                        ctx.rect(
                            Rect::new(q.x - rad, q.y - rad, rad * 2.0, rad * 2.0),
                            col,
                            rad,
                            0.0,
                            Color::TRANSPARENT,
                        );
                        if kind == FeatureKind::Tree && rad > 2.5 * px {
                            let l = rad * 0.45;
                            let o = q - Vec2::splat(rad * 0.3);
                            ctx.rect(
                                Rect::new(o.x - l, o.y - l, l * 2.0, l * 2.0),
                                Color::hexa(0x5d6e3e50),
                                l,
                                0.0,
                                Color::TRANSPARENT,
                            );
                        }
                    }
                }
            }
        }
    }
    // What the player looks at: a soft fan of gold light ahead.
    let look = player.heading_deg.to_radians();
    let fan = 34.0_f32.to_radians();
    let rays = 28;
    for k in 0..=rays {
        let a = look - fan + 2.0 * fan * k as f32 / rays as f32;
        let dir = Vec2::new(a.sin(), -a.cos());
        let edge = 1.0 - (2.0 * k as f32 / rays as f32 - 1.0).abs();
        ctx.line(
            c,
            c + dir * inner * 0.62,
            3.0 * px,
            gold_light().with_alpha(0.05 + 0.05 * edge),
            0.0,
        );
    }
    // Shade toward the rim, so the ring sits on the map like a lens.
    for k in 0..6 {
        let t = k as f32 / 6.0;
        ctx.ring(
            c,
            Vec2::splat(inner - t * 14.0 * px),
            3.0 * px,
            Color::hexa(0x0e0c09).with_alpha(0.42 * (1.0 - t)),
            0.0,
            std::f32::consts::TAU,
            0.0,
        );
    }
    // Places inside, as small icons.
    for p in map.places.iter().filter(|p| p.discovered) {
        let q = at(p.at[0], p.at[1]);
        if (q - c).length() < inner - 10.0 * px {
            let s = 16.0 * px;
            ctx.icon(
                &p.icon,
                Rect::new(q.x - s * 0.5, q.y - s * 0.5, s, s),
                ivory().with_alpha(0.85),
            );
        }
    }
    // Quest marks: inside as diamonds, farther ones on the ring where they lie.
    for m in &marks {
        let q = at(m.at.x, m.at.z);
        let d = q - c;
        let big = if m.tracked { 6.5 } else { 4.5 } * px;
        let col = if m.tracked { gold_light() } else { m.color };
        if d.length() < inner - big {
            diamond_fill(ctx, q, big + 1.2 * px, Color::hexa(0x000000a0));
            diamond_fill(ctx, q, big, col);
        } else {
            let p = c + d.normalize_or_zero() * (ring - 0.5 * px);
            diamond_fill(ctx, p, big + 1.5 * px, Color::hexa(0x000000c0));
            diamond_fill(ctx, p, big, col);
        }
    }
    // The gold ring: an outer line, an inner line, ticks every 30 degrees, N at the top.
    ctx.ring(
        c,
        Vec2::splat(ring + 1.5 * px),
        3.2 * px,
        Color::hexa(0x00000080),
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    ctx.ring(
        c,
        Vec2::splat(ring),
        1.6 * px,
        gold(),
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    ctx.ring(
        c,
        Vec2::splat(inner + 0.5 * px),
        1.0 * px,
        gold_dark().lerp(gold(), 0.4),
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let dir = Vec2::new(a.sin(), -a.cos());
        if k % 3 == 0 {
            if k > 0 {
                jewel(ctx, c + dir * (ring + 0.5 * px), 3.0 * px, false);
            }
        } else {
            ctx.line(
                c + dir * (ring - 3.0 * px),
                c + dir * (ring + 3.0 * px),
                1.0 * px,
                gold().with_alpha(0.8),
                0.0,
            );
        }
    }
    let n = c + Vec2::new(0.0, -ring);
    ctx.rect(
        Rect::new(n.x - 10.0 * px, n.y - 10.0 * px, 20.0 * px, 20.0 * px),
        umber(),
        10.0 * px,
        1.2 * px,
        gold(),
    );
    words(
        ctx,
        "N",
        12.0,
        700,
        gold_light(),
        Some(BOOK_FONT),
        false,
        n + Vec2::new(0.0, 0.5 * px),
        Vec2::splat(0.5),
    );
    // The player: a gold arrow with a star's points, turned to the heading.
    let h = player.heading_deg.to_radians();
    let fwd = Vec2::new(h.sin(), -h.cos());
    let side = Vec2::new(-fwd.y, fwd.x);
    ctx.glow(c, 14.0 * px, gold().with_alpha(0.35), 1.2);
    for (a, b) in [
        (c + fwd * 11.0 * px, c - fwd * 6.0 * px + side * 7.0 * px),
        (c + fwd * 11.0 * px, c - fwd * 6.0 * px - side * 7.0 * px),
        (c - fwd * 6.0 * px + side * 7.0 * px, c - fwd * 2.0 * px),
        (c - fwd * 6.0 * px - side * 7.0 * px, c - fwd * 2.0 * px),
    ] {
        ctx.line(a, b, 3.4 * px, Color::hexa(0x000000a0), 0.0);
    }
    crate::localmap::chevron(ctx, c + fwd * 11.0 * px, fwd, 15.0 * px, gold_light());
    diamond_fill(ctx, c - fwd * 2.0 * px, 2.2 * px, umber());
}

// ----------------------------------------------------------------------------------- row

/// A menu row's ground (`paint: "gilt_row"`, no component): a fine rule under it; when it
/// is focused, hovered or selected, smoke to the right, a gold hairline box with heavier
/// corner brackets and a diamond on its left edge.
fn paint_row(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let i = world.get::<Interaction>(e).cloned().unwrap_or_default();
    let on = i.focused || i.hovered || i.selected || i.pressed;
    let r = ctx.rect;
    let px = ctx.px;
    let (x0, y0, x1, y1) = (
        r.x + 1.0 * px,
        r.y + 1.0 * px,
        r.x + r.w - 1.0 * px,
        r.y + r.h - 1.0 * px,
    );
    if !on {
        // The rule under the row, fading out to the right.
        let n = 6;
        for k in 0..n {
            let a = x0 + (x1 - x0) * k as f32 / n as f32;
            let b = x0 + (x1 - x0) * (k + 1) as f32 / n as f32;
            let t = k as f32 / n as f32;
            hairline(
                ctx,
                Vec2::new(a, y1),
                Vec2::new(b, y1),
                gold_dark().with_alpha(0.55 * (1.0 - t)),
            );
        }
        return;
    }
    // Smoke, darkest at the left, gone by the right edge.
    let step = (2.0 * px).max(1.0);
    let mut x = x0;
    while x < x1 {
        let t = (x - x0) / (x1 - x0);
        ctx.line(
            Vec2::new(x + step * 0.5, y0),
            Vec2::new(x + step * 0.5, y1),
            step + 0.5,
            Color::hexa(0x0e0c09).with_alpha(0.86 * (1.0 - t * 0.75)),
            0.0,
        );
        x += step;
    }
    // A warm light from the left.
    ctx.glow(
        Vec2::new(x0 + 40.0 * px, (y0 + y1) * 0.5),
        r.h * 1.1,
        gold().with_alpha(0.08),
        1.0,
    );
    let g = gold();
    hairline(
        ctx,
        Vec2::new(x0, y0),
        Vec2::new(x1, y0),
        g.with_alpha(0.55),
    );
    hairline(
        ctx,
        Vec2::new(x0, y1),
        Vec2::new(x1, y1),
        g.with_alpha(0.55),
    );
    hairline(
        ctx,
        Vec2::new(x1, y0),
        Vec2::new(x1, y1),
        g.with_alpha(0.35),
    );
    hairline(ctx, Vec2::new(x0, y0), Vec2::new(x0, y1), g.with_alpha(0.8));
    // Corner brackets.
    let l = 10.0 * px;
    let w = 2.0 * px;
    for (cx, cy, dx, dy) in [
        (x0, y0, 1.0, 1.0),
        (x1, y0, -1.0, 1.0),
        (x0, y1, 1.0, -1.0),
        (x1, y1, -1.0, -1.0),
    ] {
        let c = Vec2::new(cx, cy);
        ctx.line(c, c + Vec2::new(dx * l, 0.0), w, gold_light(), 0.0);
        ctx.line(c, c + Vec2::new(0.0, dy * l), w, gold_light(), 0.0);
    }
    jewel(ctx, Vec2::new(x0, (y0 + y1) * 0.5), 3.6 * px, true);
}

/// Registers the gilt painters.
pub fn add_painters(p: &mut Painters) {
    p.add("gilt_portrait", paint_portrait);
    p.add("gilt_bar", paint_bar);
    p.add("gilt_diamond", paint_diamond);
    p.add("gilt_compass", paint_compass);
    p.add("gilt_minimap", paint_minimap);
    p.add("gilt_row", paint_row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_cut_to_the_circle() {
        let c = Vec2::ZERO;
        let (a, b) = clip_to_circle(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 0.0), c, 10.0).unwrap();
        assert!((a.x + 10.0).abs() < 1e-3 && (b.x - 10.0).abs() < 1e-3);
        assert!(clip_to_circle(Vec2::new(-20.0, 15.0), Vec2::new(20.0, 15.0), c, 10.0).is_none());
        let (a, b) = clip_to_circle(Vec2::new(-2.0, 0.0), Vec2::new(2.0, 0.0), c, 10.0).unwrap();
        assert_eq!((a, b), (Vec2::new(-2.0, 0.0), Vec2::new(2.0, 0.0)));
    }

    #[test]
    fn the_bar_ends_in_a_point() {
        assert_eq!(bar_end(100.0, 10.0, 0.5), 100.0);
        assert_eq!(bar_end(100.0, 10.0, 0.0), 90.0);
        assert_eq!(bar_end(100.0, 10.0, 1.0), 90.0);
    }
}
