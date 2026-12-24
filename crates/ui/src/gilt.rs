//! Gilt: the role-playing HUD's dark-fantasy pieces, drawn in fine gold over the scene.
//!
//! Thin gold filigree, diamonds as the one ornament, a serif for names and numbers. Each
//! piece is a painter (`paint: "gilt_*"`) with a component that says what it shows:
//!
//! * [`GiltPortrait`] (`gilt_portrait`): a portrait in a diamond, under the frame picture
//!   `gilt_portrait_frame` (a dark ground, a metal edge, sparkles in its points).
//! * [`GiltBar`] (`gilt_bar`): a vital as a bar that leans at its start and ends in a point,
//!   its colour lit from above, "now / most" in the middle.
//! * [`GiltDiamond`] (`gilt_diamond`): a status or a quest's mark; a `gilt_*` picture is
//!   drawn as it is (dim unless `lit`), any other icon in a small dark diamond.
//! * [`GiltCompass`] (`gilt_compass`): the heading as one gold line on smoke, the cardinal
//!   points over it, diamonds where they fall, the followed quest's diamond on it with the
//!   distance under it.
//! * [`GiltRow`] (`gilt_row`): a menu row: its glyph and word in tan gold, and when it has
//!   focus a dark box with a lit gold edge and the word in ivory.
//! * [`GiltMinimap`] (`gilt_minimap`): the [`LocalMap`] round the player under the ring
//!   picture `gilt_ring`, north up, quests on the ring when they are farther.
//! * [`GiltSmoke`] (`gilt_smoke`): the dark band behind words and bars, so they read on a
//!   bright sky.
//! * [`GiltSlot`] (`gilt_slot`): a spell or ability slot: a dark square with cut corners in a
//!   double gold edge, its icon, the cooldown as a dark sweep, its key in a diamond on its
//!   foot; dim and cold when there is not enough mana, lit in hand or at a cast.
//! * [`GiltCast`] (`gilt_cast`): the name of the spell just cast, in gold over the bar.
//! * [`GiltWide`] (`gilt_wide`): a long bar pointed at both ends in a gold edge: a foe's
//!   health under its name, a boss's across the top.
//!
//! The metal is drawn once, as pictures (`assets/make_gilt.py`: one gradient for every
//! piece); lines the painters add use [`gold`] and its two shades. The cities' accents
//! ([`crate::kit::meridian`]) tint highlights, never the filigree. [`blocks`] builds the
//! HUD's four corners, the spell bar and the menu from these.

pub mod blocks;
pub mod field;

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec2};
use engine_core::prelude::Time;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::draw::{DrawCtx, Painters};
use crate::localmap::{
    FeatureKind, LocalMap, Shape, bearing, camera_heading, marker_points, tracked_title,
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
/// Words that are not the one in hand (an unchosen menu row, a lesser cardinal): tan.
pub fn tan() -> Color {
    Color::hex(0xbfa980)
}
/// Words on a dark band: near white, warm.
pub fn bright() -> Color {
    Color::hex(0xf8f3e8)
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
    // The frame picture is 256 units a side: the picture's hole is the diamond of 90 units
    // about its middle, cut here row by row from the picture's middle band.
    let r = ctx.rect;
    let px = ctx.px;
    let side = r.w.min(r.h);
    let u = side / 256.0;
    let c = r.center();
    let inner = 91.0 * u;
    diamond_fill(ctx, c, inner, umber());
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
    ctx.icon(
        "gilt_portrait_frame",
        Rect::new(c.x - side * 0.5, c.y - side * 0.5, side, side),
        Color::WHITE,
    );
}

// ----------------------------------------------------------------------------------- bar

/// A vital as a bar that leans at its start and ends in a point (`paint: "gilt_bar"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltBar {
    /// Data paths of the value and its most.
    pub bind: String,
    pub max: String,
    /// The fill, dark (at its start) to lit (toward its point).
    pub dark: Color,
    pub lit: Color,
    /// Show "now / most".
    pub numbers: bool,
    /// How the start leans, in bar heights: below 0 like `\` (its top to the left), above 0
    /// like `/` (its foot to the left), 0 square. Two bars leaning opposite ways close on a
    /// point between them (the portrait's corner).
    pub slant: f32,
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
            dark: Color::hex(0x4e100e),
            lit: Color::hex(0x8e2822),
            numbers: true,
            slant: 0.0,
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

    pub fn slant(mut self, slant: f32) -> Self {
        self.slant = slant;
        self
    }
}

/// The bar's start at row `t` for a lean of `lean` px (see [`GiltBar::slant`]).
fn bar_start(lean: f32, t: f32) -> f32 {
    if lean < 0.0 {
        -lean * t
    } else {
        lean * (1.0 - t)
    }
}

/// The bar's shape over `r`, filled from `from` at its start to `to` at its point, up to
/// `frac` of its length: a box, a leaning start and a pointed end, each one crisp piece cut
/// to the bar's rect (thin rows would show seams).
fn bar_shape(ctx: &mut DrawCtx, r: Rect, slant: f32, frac: f32, from: Color, to: Color) {
    let tip = r.h * 0.5;
    let l = (slant * r.h).abs();
    let (bx0, bx1) = (r.x + l, r.x + r.w - tip);
    if bx1 <= bx0 || frac <= 0.0 {
        return;
    }
    let at = |x: f32| from.lerp(to, ((x - r.x) / r.w).clamp(0.0, 1.0));
    ctx.with_clip(Rect::new(r.x, r.y, r.w * frac.min(1.0), r.h), |ctx| {
        ctx.rect_fill(
            Rect::new(bx0 - 1.0, r.y - 2.0, bx1 - bx0 + 2.0, r.h + 4.0),
            crate::style::Fill::Linear {
                from: at(bx0 - 1.0),
                to: at(bx1 + 1.0),
                angle_deg: 0.0,
            },
            [0.0; 4],
            0.0,
            Color::TRANSPARENT,
        );
        if l > 0.0 {
            // The start: a broad stroke laid along the leaning edge, cut to the corner.
            let len = (l * l + r.h * r.h).sqrt();
            let (p0, p1, n) = if slant < 0.0 {
                (
                    Vec2::new(r.x, r.y),
                    Vec2::new(r.x + l, r.y + r.h),
                    Vec2::new(r.h, -l) / len,
                )
            } else {
                (
                    Vec2::new(r.x + l, r.y),
                    Vec2::new(r.x, r.y + r.h),
                    Vec2::new(r.h, l) / len,
                )
            };
            let w = l * r.h / len + 3.0;
            let d = (p1 - p0) / len;
            ctx.with_clip(Rect::new(r.x - 1.0, r.y, l + 1.5, r.h), |ctx| {
                ctx.line(
                    p0 - d * w + n * (w * 0.5),
                    p1 + d * w + n * (w * 0.5),
                    w,
                    at(r.x + l * 0.5),
                    0.0,
                );
            });
        }
        // The point: a square on its corner, its right half showing.
        let side = tip * std::f32::consts::SQRT_2;
        let c = Vec2::new(bx1, r.y + r.h * 0.5);
        let d = Vec2::splat(std::f32::consts::FRAC_1_SQRT_2);
        ctx.with_clip(Rect::new(bx1 - 0.5, r.y, tip + 2.0, r.h), |ctx| {
            ctx.line(
                c - d * (side * 0.5),
                c + d * (side * 0.5),
                side,
                at(bx1 + tip * 0.4),
                0.0,
            );
        });
    });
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
    let tip = r.h * 0.5;
    let lean = b.slant * r.h;
    // A dark bed a little larger than the bar, the empty track, the trail of a loss, the
    // fill (deep at its start, lit toward its point) cut where it stops short, then a light
    // along its top and a shade along its foot.
    let bed = Color::hex(0x050403);
    bar_shape(ctx, r.inflate(1.6 * px), b.slant, 1.0, bed, bed);
    bar_shape(
        ctx,
        r,
        b.slant,
        1.0,
        Color::hex(0x15110d),
        Color::hex(0x0c0a08),
    );
    if trail > shown + 0.002 {
        let c = b.lit.lerp(Color::WHITE, 0.5).with_alpha(0.6);
        bar_shape(ctx, r, b.slant, trail, c, c);
    }
    if shown > 0.0 {
        bar_shape(ctx, r, b.slant, shown, b.dark, b.lit);
        let cut = Rect::new(r.x, r.y, r.w * shown.min(1.0), r.h);
        ctx.with_clip(cut, |ctx| {
            let (xa, xb) = (r.x + bar_start(lean, 0.04), r.x + r.w - tip);
            let top = r.y + 1.1 * px;
            ctx.line(
                Vec2::new(xa, top),
                Vec2::new(xb + 1.5 * px, top),
                1.7 * px,
                Color::WHITE.with_alpha(0.17),
                0.0,
            );
            let (xa, foot) = (r.x + bar_start(lean, 0.96), r.y + r.h - 1.3 * px);
            ctx.line(
                Vec2::new(xa, foot),
                Vec2::new(xb + 1.5 * px, foot),
                2.4 * px,
                Color::BLACK.with_alpha(0.30),
                0.0,
            );
        });
    }
    // A gold line along a leaning start (two bars' lines close on the portrait's corner).
    if lean != 0.0 {
        let off = 5.0 * px;
        let a = Vec2::new(r.x + bar_start(lean, 0.0) - off, r.y - 2.0 * px);
        let z = Vec2::new(r.x + bar_start(lean, 1.0) - off, r.y + r.h + 2.0 * px);
        ctx.line(a, z, 3.4 * px, Color::hexa(0x000000a0), 0.0);
        ctx.line(a, z, 1.5 * px, gold(), 0.0);
        ctx.line(a, z, 0.6 * px, gold_light(), 0.0);
    }
    if b.numbers {
        let text = format!("{} / {}", value.round() as i64, most.round() as i64);
        let spec = serif(&text, r.h * 0.7, 400, bright());
        let mid = r.x + (lean.abs() + r.w - tip) * 0.5;
        shaded(
            ctx,
            &spec,
            Vec2::new(mid, r.y + r.h * 0.5 + 0.5 * px),
            Vec2::splat(0.5),
        );
    }
}

// --------------------------------------------------------------------------------- smoke

/// The dark band behind gilt words and bars (`paint: "gilt_smoke"`), so they read on a
/// bright sky.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltSmoke {
    /// Where it thins out: -1 toward the left, 1 toward the right, 0 softly all round.
    pub fade: i8,
    /// How dark at its fullest (0..1).
    pub alpha: f32,
    /// A gold hairline: 1 along its top, 2 along its foot, 3 both.
    pub rule: u8,
}

impl Default for GiltSmoke {
    fn default() -> Self {
        Self {
            fade: 0,
            alpha: 0.6,
            rule: 0,
        }
    }
}

impl GiltSmoke {
    pub fn new(fade: i8, alpha: f32, rule: u8) -> Self {
        Self { fade, alpha, rule }
    }
}

/// A band of smoke over `r` (see [`GiltSmoke`]): soft-edged, so it never reads as a box
/// on a bright sky; with a fade it is clouds of growing reach laid over each other, full
/// at the near end and thinning toward the far one.
pub fn smoke(ctx: &mut DrawCtx, r: Rect, fade: i8, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    // `alpha` is how dark it looks; colours blend in linear light, where a dark veil needs
    // far more cover to look as dark.
    let alpha = 1.0 - (1.0 - alpha.clamp(0.0, 1.0)).powf(2.2);
    let dark = Color::hex(0x070605);
    let soft = r.h.min(150.0 * ctx.px);
    if fade == 0 {
        let blur = soft * 0.30;
        ctx.shadow(
            r.inflate(-blur * 0.8),
            r.h * 0.5,
            blur,
            dark.with_alpha(alpha),
        );
        return;
    }
    // Many thin clouds, each reaching a little further: full for the near half, then
    // thinning evenly with no step to see.
    const CLOUDS: i32 = 9;
    let each = dark.with_alpha(1.0 - (1.0 - alpha).powf(1.0 / CLOUDS as f32));
    let blur = soft * 0.2;
    // A tall band also thins toward its top and foot (the clouds that reach furthest are
    // the lowest), so it is a soft shape on a bright sky and not a box; a low band (a menu
    // row, a title) keeps its whole height.
    let taper = ((r.h / ctx.px - 70.0) / 100.0).clamp(0.0, 1.0) * 0.30;
    for k in 0..CLOUDS {
        let t = k as f32 / (CLOUDS - 1) as f32;
        let w = r.w * (0.52 + 0.48 * t);
        let lower = r.h * taper * t;
        let cloud = if fade > 0 {
            Rect::new(r.x, r.y + lower, w, r.h - 2.0 * lower)
        } else {
            Rect::new(r.x + r.w - w, r.y + lower, w, r.h - 2.0 * lower)
        };
        ctx.shadow(cloud.inflate(-blur), blur, blur, each);
    }
}

/// A gold rule `w` wide from `a`, bright at `a` and gone at its far end (`w` below 0 runs
/// to the left).
pub fn rule(ctx: &mut DrawCtx, a: Vec2, w: f32, color: Color) {
    let px = ctx.px;
    let n = 18;
    for k in 0..n {
        let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
        let alpha = 1.0 - t0.powf(1.6);
        let (p, q) = (
            Vec2::new(a.x + w * t0, a.y),
            Vec2::new(a.x + w * t1 + w.signum() * 0.5, a.y),
        );
        ctx.line(
            p,
            q,
            3.6 * px,
            Color::BLACK.with_alpha(0.45 * color.a * alpha),
            0.0,
        );
        ctx.line(p, q, 1.5 * px, color.with_alpha(color.a * alpha), 0.0);
    }
}

fn paint_smoke(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let s = world.get::<GiltSmoke>(e).cloned().unwrap_or_default();
    let r = ctx.rect;
    smoke(ctx, r, s.fade, s.alpha);
    let g = gold().with_alpha(0.9);
    let run = |ctx: &mut DrawCtx, y: f32| match s.fade {
        f if f < 0 => rule(ctx, Vec2::new(r.x + r.w, y), -r.w * 0.92, g),
        f if f > 0 => rule(ctx, Vec2::new(r.x, y), r.w * 0.92, g),
        _ => {
            rule(ctx, Vec2::new(r.x + r.w * 0.5, y), r.w * 0.46, g);
            rule(ctx, Vec2::new(r.x + r.w * 0.5, y), -r.w * 0.46, g);
        }
    };
    if s.rule & 1 != 0 {
        run(ctx, r.y);
    }
    if s.rule & 2 != 0 {
        run(ctx, r.y + r.h);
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
    if d.icon.starts_with("gilt_") {
        // A gilt picture carries its own frame and metal: lit as drawn, else dimmed.
        if d.lit && d.tint.is_none() {
            ctx.glow(c, r.w * 0.5, gold().with_alpha(0.30), 1.2);
        }
        let tint = d.tint.unwrap_or(if d.lit {
            Color::WHITE
        } else {
            Color::hex(0xb3a58a).with_alpha(0.86)
        });
        ctx.icon(&d.icon, r, tint);
        return;
    }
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

// ------------------------------------------------------------------------------- effect

/// Something on the body (a draught, a poison, a blade's coating) as a round gilt mark with
/// a ring for the time it has left (`paint: "gilt_effect"`): gold for what helps, red for
/// what harms; a count (a coating's doses) at its foot.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltEffect {
    pub icon: String,
    pub harmful: bool,
    /// The time left, 1 full .. 0 (below 0: no ring, it lasts).
    pub left: f32,
    /// A number at its foot (0: none).
    pub count: u32,
}

fn paint_effect(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(f) = world.get::<GiltEffect>(e).cloned() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let c = r.center();
    let rad = r.w.min(r.h) * 0.5 - 2.0 * px;
    let ember = Color::hex(0xc0473a);
    let hue = if f.harmful { ember } else { gold() };
    // The bed: dark, a dark track round it, the time left as a bright arc on the track.
    ctx.rect(
        Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0),
        umber().with_alpha(0.9),
        rad,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.ring(
        c,
        Vec2::splat(rad - 1.6 * px),
        3.2 * px,
        Color::hexa(0x000000b0),
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    let left = if f.left < 0.0 {
        1.0
    } else {
        f.left.clamp(0.0, 1.0)
    };
    if left > 0.0 {
        ctx.ring(
            c,
            Vec2::splat(rad - 1.6 * px),
            2.2 * px,
            hue.lerp(Color::WHITE, 0.15),
            0.0,
            std::f32::consts::TAU * left,
            0.0,
        );
    }
    // Running low: a soft glow of its colour.
    if f.left >= 0.0 && f.left < 0.2 {
        let pulse = 0.5 + 0.5 * (ctx.time * 5.0).sin();
        ctx.glow(c, rad * 1.3, hue.with_alpha(0.25 * pulse), 1.3);
    }
    let s = rad * 1.15;
    ctx.icon(
        &f.icon,
        Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
        if f.harmful {
            Color::hex(0xf0b0a0)
        } else {
            Color::WHITE
        },
    );
    if f.count > 0 {
        let spec = serif(&f.count.to_string(), rad * 0.62, 700, bright());
        shaded(
            ctx,
            &spec,
            Vec2::new(c.x + rad * 0.95, c.y + rad * 1.05),
            Vec2::new(1.0, 1.0),
        );
    }
}

// ------------------------------------------------------------------------------- reticle

/// An aiming reticle in gilt (`paint: "gilt_reticle"`): four fine arcs of a ring with gaps
/// at the cardinals, a gold tick and jewel at each gap pointing in, a diamond at the heart.
/// The ring is `spread` logical px across (it closes as a bow is drawn, opens with sway);
/// `tone` 0 at rest (ivory), 1 ready (gold, a soft glow), 2 shaking (ember), 3 loading;
/// `fill` 0..1 draws a gold arc round a dark track (a gun loading; below 0 none).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltReticle {
    pub spread: f32,
    pub tone: u8,
    pub fill: f32,
}

fn paint_reticle(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
    let Some(g) = world.get::<GiltReticle>(e).cloned() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let c = r.center();
    let room = r.w.min(r.h) * 0.5 - 14.0 * px;
    let rad = (g.spread * 0.5 * px).clamp(6.0 * px, room.max(6.0 * px));
    let ember = Color::hex(0xd8684e);
    let hue = match g.tone {
        1 => gold_light(),
        2 => ember,
        3 => gold(),
        _ => ivory().with_alpha(0.86),
    };
    let shade = Color::hexa(0x000000a0);
    if g.tone == 1 {
        ctx.glow(c, rad * 1.6 + 8.0 * px, gold().with_alpha(0.22), 1.4);
    }
    // Four arcs, each a quarter less its gap, centred on the diagonals.
    let gap = (10.0 * px / rad).clamp(0.22, 0.75);
    let sweep = FRAC_PI_2 - gap;
    let ring = Vec2::splat(rad);
    for i in 0..4 {
        let start = FRAC_PI_4 + i as f32 * FRAC_PI_2 - sweep * 0.5;
        ctx.ring(c, ring, 3.4 * px, shade, start, sweep, 0.0);
        ctx.ring(c, ring, 1.2 * px, hue, start, sweep, 0.0);
    }
    // Loading: the dark track, and the gold arc as far as it has come.
    if g.fill >= 0.0 {
        let track = Vec2::splat(rad + 5.0 * px);
        ctx.ring(c, track, 3.6 * px, Color::hexa(0x000000b0), 0.0, TAU, 0.0);
        let f = g.fill.clamp(0.0, 1.0);
        if f > 0.0 {
            ctx.ring(c, track, 2.0 * px, gold_light(), 0.0, TAU * f, 0.0);
        }
    }
    // A tick in each gap, from just inside the ring outward, a jewel at its outer end.
    let out = if g.fill >= 0.0 { 8.0 } else { 2.0 } * px;
    for (dx, dy) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
        let d = Vec2::new(dx, dy);
        let a = c + d * (rad - (rad * 0.18).min(4.0 * px));
        let b = c + d * (rad + out + 5.0 * px);
        ctx.line(a, b, 3.4 * px, shade, 0.0);
        ctx.line(a, b, 1.4 * px, hue, 0.0);
        let j = c + d * (rad + out + 7.5 * px);
        diamond_fill(ctx, j, 3.4 * px, shade);
        diamond_fill(ctx, j, 2.3 * px, hue);
    }
    // The heart.
    diamond_fill(ctx, c, 2.9 * px, shade);
    let heart = match g.tone {
        1 => gold_light(),
        2 => ember,
        _ => bright(),
    };
    diamond_fill(ctx, c, 1.9 * px, heart);
}

// ------------------------------------------------------------------------------- gait

/// A ridden horse's gait as four diamonds on a fine line, walk to gallop, lit up to the
/// gait in hand (`paint: "gilt_gait"`). Blown, the lit ones burn a dull red.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltGait {
    /// Data path of the gait, 0 standing .. 4 galloping.
    pub bind: String,
    /// Data path that is 1 while the horse is blown.
    pub blown: String,
}

fn paint_gait(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(g) = world.get::<GiltGait>(e).cloned() else {
        return;
    };
    let gait = crate::data::lookup_f64(world, &g.bind)
        .unwrap_or(0.0)
        .round() as i32;
    let blown = crate::data::lookup_f64(world, &g.blown).unwrap_or(0.0) > 0.5;
    let r = ctx.rect;
    let px = ctx.px;
    let y = r.y + r.h * 0.5;
    let big = (r.h * 0.5 - 1.5 * px).min(r.w / 10.0);
    let step = (r.w - 2.0 * big - 2.0 * px) / 3.0;
    let x0 = r.x + big + px;
    let (a, b) = (Vec2::new(x0, y), Vec2::new(x0 + 3.0 * step, y));
    ctx.line(a, b, 3.4 * px, Color::hexa(0x000000a0), 0.0);
    ctx.line(a, b, 1.0 * px, gold().with_alpha(0.7), 0.0);
    let ember = Color::hex(0xc0573a);
    for i in 0..4 {
        let c = Vec2::new(x0 + i as f32 * step, y);
        let lit = i < gait;
        // Each gait's diamond a little larger than the last.
        let s = big * (0.68 + 0.107 * i as f32);
        diamond_fill(ctx, c, s + 1.4 * px, Color::hexa(SHADE));
        diamond_fill(ctx, c, s, umber());
        if lit {
            let hot = if blown { ember } else { gold_light() };
            ctx.glow(c, s * 1.6, hot.with_alpha(0.28), 1.3);
            diamond_fill(ctx, c, s * 0.82, if blown { ember } else { gold() });
            diamond_fill(ctx, c, s * 0.34, umber().with_alpha(0.8));
        }
        diamond_line(
            ctx,
            c,
            s,
            1.2 * px,
            if lit { gold_light() } else { gold_dark() },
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
    // The line sits in from the box's edges, so the smoke behind it ends inside the box.
    let line_y = r.y + 52.0 * px;
    let fov = c.fov_deg.max(30.0);
    let half = r.w * 0.5 - 78.0 * px;
    let offset = |deg: f32| {
        let mut d = (deg - heading).rem_euclid(360.0);
        if d > 180.0 {
            d -= 360.0;
        }
        d
    };
    let x_of = |deg: f32| cx + offset(deg) / (fov * 0.5) * half;
    let fade = |x: f32| (1.0 - ((x - cx).abs() / half).powf(3.0)).clamp(0.0, 1.0);
    let at_icon = |ctx: &mut DrawCtx, name: &str, at: Vec2, s: f32| {
        ctx.icon(
            name,
            Rect::new(at.x - s * 0.5, at.y - s * 0.5, s, s),
            Color::WHITE,
        );
    };
    // Smoke behind it all, so the line and the letters read on a bright sky.
    smoke(
        ctx,
        Rect::new(
            cx - half - 44.0 * px,
            line_y - 42.0 * px,
            2.0 * half + 88.0 * px,
            94.0 * px,
        ),
        0,
        0.62,
    );
    // The line: a dark bed, the metal, heavier through the middle, a light along its top;
    // past a small diamond at each end it thins away.
    let (l, rr) = (Vec2::new(cx - half, line_y), Vec2::new(cx + half, line_y));
    ctx.line(l, rr, 4.6 * px, Color::hexa(0x000000a8), 0.0);
    ctx.line(l, rr, 1.6 * px, gold(), 0.0);
    let mid = half * 0.74;
    let (ml, mr) = (Vec2::new(cx - mid, line_y), Vec2::new(cx + mid, line_y));
    ctx.line(ml, mr, 2.6 * px, gold(), 0.0);
    let lift = Vec2::new(0.0, -0.7 * px);
    ctx.line(ml + lift, mr + lift, 0.9 * px, gold_light(), 0.0);
    for (end, dir) in [(l, -1.0_f32), (rr, 1.0)] {
        rule(
            ctx,
            end + Vec2::new(0.0, -0.6 * px),
            dir * 40.0 * px,
            gold().with_alpha(0.9),
        );
        at_icon(ctx, "gilt_tick", end, 13.0 * px);
    }
    // Cardinal letters over the line with diamonds on it; fine ticks between.
    let start = ((heading - fov * 0.5) / 15.0).floor() as i32 * 15;
    let end = ((heading + fov * 0.5) / 15.0).ceil() as i32 * 15;
    for deg in (start..=end).step_by(15) {
        let d = deg.rem_euclid(360);
        let x = x_of(deg as f32);
        if (x - cx).abs() > half - 10.0 * px {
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
                at_icon(
                    ctx,
                    "gilt_tick",
                    Vec2::new(x, line_y),
                    if cardinal { 17.0 } else { 10.0 } * px,
                );
                let spec = serif(
                    t,
                    if cardinal { 23.0 } else { 14.0 } * px,
                    if cardinal { 700 } else { 400 },
                    if cardinal { gold_light() } else { tan() },
                );
                shaded(
                    ctx,
                    &spec,
                    Vec2::new(x, line_y - 9.0 * px),
                    Vec2::new(0.5, 1.0),
                );
            }
            None => {
                ctx.line(
                    Vec2::new(x, line_y + 2.0 * px),
                    Vec2::new(x, line_y + 7.0 * px),
                    1.0 * px,
                    gold().with_alpha(0.6),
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
            // The marker picture is 64 units a side with its diamond's middle at (32, 36).
            let s = 62.0 * px;
            let pulse = 0.8 + 0.2 * (ctx.time * 2.4).sin();
            ctx.glow(at, 30.0 * px, gold().with_alpha(0.30 * pulse), 1.4);
            ctx.icon(
                "gilt_marker",
                Rect::new(x - s * 0.5, line_y - s * 36.0 / 64.0, s, s),
                Color::WHITE,
            );
            let dist = (m.at - from).length();
            let spec = serif(&crate::hud::format_distance(dist), 21.0 * px, 400, bright());
            shaded(
                ctx,
                &spec,
                Vec2::new(x, line_y + 29.0 * px),
                Vec2::new(0.5, 0.0),
            );
            if off {
                let dir = if d < 0.0 { -1.0 } else { 1.0 };
                crate::localmap::chevron(
                    ctx,
                    Vec2::new(x + dir * 34.0 * px, line_y),
                    Vec2::new(dir, 0.0),
                    8.0 * px,
                    gold_light(),
                );
            }
        } else {
            ctx.faded(0.9 * fade(x).max(0.3), |ctx| {
                if m.icon.starts_with("gilt_") {
                    // A mark with its own gilt picture (your horse) shows it on the line.
                    at_icon(ctx, &m.icon, at, 26.0 * px);
                } else {
                    diamond_fill(ctx, at, 7.0 * px, umber());
                    diamond_line(ctx, at, 7.0 * px, 1.2 * px, m.color);
                }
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

/// A box of ground cut to the circle at `c` of radius `r`: the box's middle `mid`, its
/// length as the vector `along` (end to end) and its breadth `w`, all in pixels. Where the
/// whole circle lies on the box it is one disc; otherwise the box is laid down as strips
/// along its length, each ended where it meets the circle. (One stroke as broad as the box
/// would have to stop far short of the rim, and a box broader than the map could not be
/// cut at all.)
fn area_in_circle(ctx: &mut DrawCtx, mid: Vec2, along: Vec2, w: f32, c: Vec2, r: f32, col: Color) {
    let len = along.length();
    if len < 1e-3 || w < 1e-3 {
        return;
    }
    let dir = along / len;
    let nrm = Vec2::new(-dir.y, dir.x);
    let (half_l, half_w) = (len * 0.5, w * 0.5);
    // The circle's middle in the box's own frame.
    let (sc, tc) = ((c - mid).dot(dir), (c - mid).dot(nrm));
    if sc.abs() + r <= half_l && tc.abs() + r <= half_w {
        ctx.rect(
            Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0),
            col,
            r,
            0.0,
            Color::TRANSPARENT,
        );
        return;
    }
    // Strips four pixels broad, their edges on whole multiples of four across the box, so a
    // box square to the screen tiles without seams.
    let step = 4.0;
    let (t0, t1) = ((-half_w).max(tc - r), half_w.min(tc + r));
    if t0 >= t1 {
        return;
    }
    let base = mid.dot(nrm);
    let mut lo = t0;
    while lo < t1 - 1e-3 {
        let next = (((base + lo) / step).floor() + 1.0) * step - base;
        let hi = if next <= lo + 1e-3 { lo + step } else { next }.min(t1);
        // The strip's edge farther from the circle's middle decides where it ends.
        let far = (lo - tc).abs().max((hi - tc).abs());
        if far < r {
            let reach = (r * r - far * far).sqrt();
            let (s0, s1) = ((sc - reach).max(-half_l), (sc + reach).min(half_l));
            if s0 < s1 {
                let at = mid + nrm * ((lo + hi) * 0.5);
                ctx.line(at + dir * s0, at + dir * s1, hi - lo, col, 0.0);
            }
        }
        lo = hi;
    }
}

fn ink(kind: FeatureKind) -> Option<Color> {
    // A night-map palette in one warm grey, as in Tobias's picture: roofs dark, the ways
    // between them light, green and blue only as a tint.
    Some(match kind {
        FeatureKind::Meadow => Color::hexa(0x26261d70),
        FeatureKind::Field => Color::hexa(0x3b3829c0),
        FeatureKind::Road => Color::hexa(0x8f8676f0),
        FeatureKind::Path => Color::hexa(0x6f675ae0),
        FeatureKind::Building => Color::hexa(0x221e19ff),
        FeatureKind::Water => Color::hexa(0x2f3e48f0),
        FeatureKind::Fence => Color::hexa(0x5e5546c0),
        FeatureKind::Wall => Color::hexa(0x7a7161e0),
        FeatureKind::Tree => Color::hexa(0x272a20f0),
        FeatureKind::Rock => Color::hexa(0x4e493fe0),
        FeatureKind::Well => Color::hexa(0x6f8090f0),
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
    // The ring picture is 256 units a side: its metal at 117 units from the middle, the
    // map inside 111.
    let side = r.w.min(r.h);
    let u = side / 256.0;
    let ring = 117.0 * u;
    let inner = 111.5 * u;
    let player = map.player.unwrap_or_default();
    let scale = inner * 2.0 / v.span_m.max(1.0);
    // North = +Z up, east = -X right.
    let at = |x: f64, z: f64| {
        Vec2::new(
            c.x - ((x - player.at.x) as f32) * scale,
            c.y - ((z - player.at.z) as f32) * scale,
        )
    };
    // The ground: dark and solid (the scene must not show through), a little lighter
    // toward the middle.
    ctx.rect(
        Rect::new(c.x - inner, c.y - inner, inner * 2.0, inner * 2.0),
        Color::hexa(0x14120ffa),
        inner,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.glow(c, inner * 0.8, Color::hex(0x4a4334).with_alpha(0.30), 1.4);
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
                Color::hex(0x4a4230).with_alpha(0.08 + 0.05 * h[2])
            } else {
                Color::hex(0x060504).with_alpha(0.16 + 0.08 * h[2])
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
                    let edged = matches!(kind, FeatureKind::Building | FeatureKind::Wall);
                    if !edged && w > 10.0 * px {
                        // Ground (a meadow, a field, a yard): too broad for one stroke.
                        area_in_circle(ctx, (pa + pb) * 0.5, pa - pb, w, c, inner, col);
                    } else if w * 0.5 >= inner {
                        // Broader than the map itself: nothing to draw as a stroke.
                    } else if let Some((a, b)) = clip_to_circle(pa, pb, c, inner - w * 0.5) {
                        if kind == FeatureKind::Building {
                            // A dark roof in a lit edge (the lane's light along its eaves),
                            // a cast shadow down and to the right.
                            let off = Vec2::new(1.6, 1.6) * px;
                            ctx.line(a + off, b + off, w + 1.4 * px, Color::hexa(0x00000090), 0.0);
                            ctx.line(a, b, w + 2.0 * px, Color::hexa(0x766d5cd0), 0.0);
                        } else if edged {
                            let off = Vec2::new(1.5, 1.5) * px;
                            ctx.line(a + off, b + off, w + 1.2 * px, Color::hexa(0x00000070), 0.0);
                            ctx.line(a, b, w + 1.6 * px, Color::hexa(0x1a140ee0), 0.0);
                        }
                        ctx.line(a, b, w, col, 0.0);
                        if kind == FeatureKind::Building {
                            // The ridge, a fine lighter line, and a lit window or two: warm
                            // gold dots along the long sides, where the building's own
                            // number puts them.
                            ctx.line(a, b, (1.0 * px).max(w * 0.07), Color::hexa(0x4a4236c0), 0.0);
                            let nrm = Vec2::new(-(b - a).y, (b - a).x).normalize_or_zero();
                            let h = grain((center[0] * 7.0) as i64, (center[1] * 7.0) as i64);
                            let lights = 1 + (h[0] * 2.4) as usize;
                            for k in 0..lights {
                                let t = 0.2 + 0.6 * ((h[1] + k as f32 * 0.37).fract());
                                let side = if (h[2] + k as f32 * 0.5).fract() > 0.5 {
                                    1.0
                                } else {
                                    -1.0
                                };
                                let q = a.lerp(b, t) + nrm * side * (w * 0.5 + 1.6 * px);
                                if (q - c).length() < inner - 3.0 * px {
                                    ctx.glow(q, 4.5 * px, gold_light().with_alpha(0.35), 1.2);
                                    let d = 1.3 * px;
                                    ctx.rect(
                                        Rect::new(q.x - d, q.y - d, d * 2.0, d * 2.0),
                                        Color::hex(0xffe3a0),
                                        d,
                                        0.0,
                                        Color::TRANSPARENT,
                                    );
                                }
                            }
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
                                Color::hexa(0x4a4c3a48),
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
    // What the player looks at: a fan of light ahead, brightest along its middle and near
    // the player.
    let look = player.heading_deg.to_radians();
    let fan = 36.0_f32.to_radians();
    let rays = 36;
    for k in 0..=rays {
        let f = 2.0 * k as f32 / rays as f32 - 1.0;
        let a = look + fan * f;
        let dir = Vec2::new(a.sin(), -a.cos());
        let edge = 1.0 - f.abs();
        for (reach, alpha) in [(0.72, 0.035), (0.5, 0.05), (0.3, 0.06)] {
            ctx.line(
                c,
                c + dir * inner * reach,
                3.4 * px,
                Color::hex(0xfff0c8).with_alpha(alpha * (0.35 + 0.65 * edge)),
                0.0,
            );
        }
    }
    // Places inside, each in a round gilt badge as the picture has them: a dark disc in a
    // gold ring, the place's gilt picture (or its plain icon in ivory) in it.
    for p in map.places.iter().filter(|p| p.discovered) {
        let q = at(p.at[0], p.at[1]);
        let rad = 12.5 * px;
        if (q - c).length() < inner - rad - 2.0 * px {
            place_badge_as(ctx, q, rad, &p.icon, p.rumoured);
        }
    }
    // The ring over the map's edge (its shade falls on the map like a lens's), N on it.
    ctx.icon(
        "gilt_ring",
        Rect::new(c.x - side * 0.5, c.y - side * 0.5, side, side),
        Color::WHITE,
    );
    // Quest marks: inside as diamonds, farther ones on the ring where they lie.
    for m in &marks {
        let q = at(m.at.x, m.at.z);
        let d = q - c;
        let own = !m.tracked && m.icon.starts_with("gilt_");
        let big = if m.tracked {
            20.0
        } else if own {
            24.0
        } else {
            14.0
        } * px;
        let p = if d.length() < inner - big * 0.5 {
            q
        } else {
            c + d.normalize_or_zero() * ring
        };
        let spot = Rect::new(p.x - big * 0.5, p.y - big * 0.5, big, big);
        if m.tracked {
            ctx.glow(p, big, gold().with_alpha(0.35), 1.3);
            ctx.icon("gilt_bullet_diamond", spot, Color::WHITE);
        } else if own {
            // A mark with its own gilt picture (your horse).
            ctx.glow(p, big * 0.7, Color::hexa(0x000000a0), 1.2);
            ctx.icon(&m.icon, spot, Color::WHITE);
        } else {
            ctx.icon("gilt_bullet_diamond", spot, m.color.lerp(Color::WHITE, 0.4));
        }
    }
    // The player: a gold arrowhead turned to the heading, dark under it.
    let h = player.heading_deg.to_radians();
    let fwd = Vec2::new(h.sin(), -h.cos());
    let side_v = Vec2::new(-fwd.y, fwd.x);
    ctx.glow(c, 18.0 * px, gold().with_alpha(0.40), 1.2);
    let tip = c + fwd * 14.0 * px;
    let (wl, wr) = (
        c - fwd * 9.0 * px + side_v * 10.0 * px,
        c - fwd * 9.0 * px - side_v * 10.0 * px,
    );
    let notch = c - fwd * 3.0 * px;
    for (a, b) in [(tip, wl), (tip, wr), (wl, notch), (wr, notch)] {
        ctx.line(a, b, 5.6 * px, Color::hexa(0x000000c0), 0.0);
    }
    for (a, b) in [(tip, wl), (tip, wr), (wl, notch), (wr, notch)] {
        ctx.line(a, b, 2.8 * px, gold_light(), 0.0);
    }
    for k in 0..6 {
        // Fill the arrowhead between its wings.
        let t = k as f32 / 6.0;
        ctx.line(
            tip.lerp(notch, t),
            wl.lerp(notch, t * 0.9),
            2.4 * px,
            gold().lerp(gold_light(), 1.0 - t),
            0.0,
        );
        ctx.line(
            tip.lerp(notch, t),
            wr.lerp(notch, t * 0.9),
            2.4 * px,
            gold().lerp(gold_light(), 1.0 - t),
            0.0,
        );
    }
}

/// A place on the minimap: a dark disc of radius `rad` at `c` in a gold ring with a fine
/// dark line inside it, a soft shade under it, and the place's picture in the middle.
/// [`place_badge`], or for a place only heard of (`rumoured`) the same faded, with a small
/// gold question mark on its shoulder.
pub fn place_badge_as(ctx: &mut DrawCtx, c: Vec2, rad: f32, icon: &str, rumoured: bool) {
    if !rumoured {
        place_badge(ctx, c, rad, icon);
        return;
    }
    let px = ctx.px;
    ctx.faded(0.55, |ctx| place_badge(ctx, c, rad, icon));
    let q = c + Vec2::new(rad * 0.72, -rad * 0.72);
    let qr = (rad * 0.46).max(5.0 * px);
    ctx.rect(
        Rect::new(q.x - qr, q.y - qr, qr * 2.0, qr * 2.0),
        Color::hex(0x120d07),
        qr,
        1.1 * px,
        gold(),
    );
    ctx.text(
        "?",
        qr * 1.5 / px,
        700,
        gold_light(),
        q + Vec2::new(0.0, 0.3 * px),
        Vec2::new(0.5, 0.5),
    );
}

pub fn place_badge(ctx: &mut DrawCtx, c: Vec2, rad: f32, icon: &str) {
    let px = ctx.px;
    ctx.glow(c, rad * 1.5, Color::hexa(0x000000b0), 1.2);
    let r = Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0);
    ctx.rect_fill(
        r,
        crate::style::Fill::Radial {
            inner: Color::hex(0x2a2116),
            outer: Color::hex(0x0b0906),
        },
        [rad; 4],
        1.3 * px,
        gold(),
    );
    let k = rad - 2.6 * px;
    ctx.rect(
        Rect::new(c.x - k, c.y - k, k * 2.0, k * 2.0),
        Color::TRANSPARENT,
        k,
        0.8 * px,
        gold_dark().with_alpha(0.8),
    );
    let s = rad * 1.25;
    let tint = if icon.starts_with("gilt_") {
        Color::WHITE
    } else {
        ivory().with_alpha(0.92)
    };
    ctx.icon(icon, Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s), tint);
}

// ----------------------------------------------------------------------------------- row

/// A menu row (`paint: "gilt_row"`): its glyph and word, drawn by the painter so both
/// change with the row's state.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltRow {
    /// The glyph (a `gilt_*` picture keeps its metal; it is dimmed unless the row is lit).
    pub icon: String,
    pub word: String,
    /// A rule over the row: 0 none, 1 faint (between rows), 2 plain (a new group).
    pub rule: u8,
}

/// A menu row: tan gold on smoke; focused, hovered or selected it is a dark box with a lit
/// gold edge (heavier brackets at its corners, a diamond on its left edge) and ivory words.
fn paint_row(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let i = world.get::<Interaction>(e).cloned().unwrap_or_default();
    let on = i.focused || i.hovered || i.selected || i.pressed;
    let row = world.get::<GiltRow>(e).cloned();
    let r = ctx.rect;
    let px = ctx.px;
    // The box sits inside the row's own rect (which is all a painter may draw on): a
    // margin on the left for the edge's diamond, above and below for the rules between rows.
    let (top, r) = (
        r.y,
        Rect::new(
            r.x + 14.0 * px,
            r.y + 4.75 * px,
            r.w - 54.0 * px,
            r.h - 9.5 * px,
        ),
    );
    let (x0, y0, y1) = (r.x, r.y, r.y + r.h);
    let mid = (y0 + y1) * 0.5;
    if on {
        // A warm light round the box, the dark box, its gold edge: lit along the top and
        // the foot, thinning to the right.
        ctx.shadow(r, 2.0 * px, 14.0 * px, gold().with_alpha(0.16));
        // The box itself: crisp along its top and foot (the rules sit on them), thinning to
        // the right. Three veils over each other hold the dark for most of its length
        // (colours blend in linear light, where one veil fades too soon).
        for _ in 0..3 {
            ctx.rect_fill(
                Rect::new(r.x, r.y, r.w * 1.12, r.h),
                crate::style::Fill::Linear {
                    from: Color::hex(0x070605).with_alpha(0.9),
                    to: Color::hex(0x070605).with_alpha(0.0),
                    angle_deg: 0.0,
                },
                [0.0; 4],
                0.0,
                Color::TRANSPARENT,
            );
        }
        for y in [y0, y1] {
            ctx.shadow(
                Rect::new(x0, y - 1.0 * px, r.w * 0.8, 2.0 * px),
                1.0 * px,
                6.0 * px,
                gold_light().with_alpha(0.22),
            );
            rule(ctx, Vec2::new(x0, y), r.w * 1.1, gold_light());
            rule(ctx, Vec2::new(x0, y), r.w * 0.9, gold_light());
        }
        ctx.line(
            Vec2::new(x0, y0),
            Vec2::new(x0, y1),
            4.0 * px,
            Color::hexa(0x00000090),
            0.0,
        );
        ctx.line(
            Vec2::new(x0, y0),
            Vec2::new(x0, y1),
            1.8 * px,
            gold_light(),
            0.0,
        );
        // Corner brackets on the left, a diamond on the left edge.
        let l = 12.0 * px;
        let w = 3.0 * px;
        for (cy, dy) in [(y0, 1.0_f32), (y1, -1.0)] {
            let c = Vec2::new(x0, cy);
            ctx.line(
                c - Vec2::new(w * 0.5, 0.0),
                c + Vec2::new(l, 0.0),
                w,
                gold_light(),
                0.0,
            );
            ctx.line(c, c + Vec2::new(0.0, dy * l), w, gold_light(), 0.0);
        }
        let s = 19.0 * px;
        ctx.icon(
            "gilt_tick",
            Rect::new(x0 - s * 0.5, mid - s * 0.5, s, s),
            Color::WHITE,
        );
    } else if let Some(row) = &row
        && row.rule > 0
    {
        let strong = row.rule > 1;
        rule(
            ctx,
            Vec2::new(x0 + if strong { 4.0 } else { 34.0 } * px, top + 0.5 * px),
            r.w * if strong { 1.15 } else { 0.9 },
            gold().with_alpha(if strong { 0.8 } else { 0.16 }),
        );
    }
    let Some(row) = row else { return };
    let s = (r.h * 0.88).min(46.0 * px);
    let ic = Vec2::new(x0 + 48.0 * px, mid);
    if !row.icon.is_empty() {
        ctx.icon(
            &row.icon,
            Rect::new(ic.x - s * 0.5, ic.y - s * 0.5, s, s),
            if on {
                Color::WHITE
            } else {
                Color::hex(0xc9b68f)
            },
        );
    }
    let spec = serif(&row.word, 23.5 * px, 400, if on { bright() } else { tan() });
    shaded(
        ctx,
        &spec,
        Vec2::new(x0 + 86.0 * px, mid + 0.5 * px),
        Vec2::new(0.0, 0.5),
    );
}

// ---------------------------------------------------------------------------------- wide

/// A long bar pointed at both ends in a fine gold edge (`paint: "gilt_wide"`): a foe's
/// health under its name, a boss's across the top of the screen.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltWide {
    /// Data paths of the value and its most.
    pub bind: String,
    pub max: String,
    pub dark: Color,
    pub lit: Color,
    /// Show "now / most" in the middle.
    pub numbers: bool,
    #[serde(skip)]
    pub shown: f32,
    #[serde(skip)]
    pub trail: f32,
}

impl Default for GiltWide {
    fn default() -> Self {
        Self {
            bind: String::new(),
            max: String::new(),
            dark: Color::hex(0x4e100e),
            lit: Color::hex(0x9a2c24),
            numbers: false,
            shown: -1.0,
            trail: -1.0,
        }
    }
}

/// The long bar's shape over `r` up to `frac` of its length, `from` at its left to `to` at
/// its right: a box and a point at each end, each one crisp piece.
fn wide_shape(ctx: &mut DrawCtx, r: Rect, frac: f32, from: Color, to: Color) {
    let tip = r.h * 0.5;
    let (bx0, bx1) = (r.x + tip, r.x + r.w - tip);
    if bx1 <= bx0 || frac <= 0.0 {
        return;
    }
    let cy = r.y + r.h * 0.5;
    ctx.with_clip(
        Rect::new(r.x, r.y - 1.0, r.w * frac.min(1.0), r.h + 2.0),
        |ctx| {
            ctx.rect_fill(
                Rect::new(bx0 - 0.5, r.y, bx1 - bx0 + 1.0, r.h),
                crate::style::Fill::Linear {
                    from,
                    to,
                    angle_deg: 0.0,
                },
                [0.0; 4],
                0.0,
                Color::TRANSPARENT,
            );
            ctx.with_clip(Rect::new(r.x, r.y - 1.0, tip, r.h + 2.0), |ctx| {
                diamond_fill(ctx, Vec2::new(bx0, cy), tip, from);
            });
            ctx.with_clip(Rect::new(bx1, r.y - 1.0, tip, r.h + 2.0), |ctx| {
                diamond_fill(ctx, Vec2::new(bx1, cy), tip, to);
            });
        },
    );
}

fn paint_wide(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(b) = world.get::<GiltWide>(e).cloned() else {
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
        (b.trail - dt * 0.3).max(shown)
    };
    if let Some(mut bb) = world.get_mut::<GiltWide>(e) {
        bb.shown = shown;
        bb.trail = trail;
    }
    let full = ctx.rect;
    let px = ctx.px;
    // The edge and its end jewels stand outside the bar: keep them in the painter's rect.
    let r = Rect::new(
        full.x + 14.0 * px,
        full.y + 4.0 * px,
        full.w - 28.0 * px,
        full.h - 8.0 * px,
    );
    let tip = r.h * 0.5;
    let cy = r.y + r.h * 0.5;
    let bed = Color::hex(0x050403);
    wide_shape(ctx, r.inflate(2.0 * px), 1.0, bed, bed);
    wide_shape(ctx, r, 1.0, Color::hex(0x17120d), Color::hex(0x0c0a08));
    if trail > shown + 0.002 {
        let c = b.lit.lerp(Color::WHITE, 0.5).with_alpha(0.6);
        wide_shape(ctx, r, trail, c, c);
    }
    if shown > 0.0 {
        wide_shape(ctx, r, shown, b.dark, b.lit);
        ctx.with_clip(Rect::new(r.x, r.y, r.w * shown, r.h), |ctx| {
            let (xa, xb) = (r.x + tip * 0.6, r.x + r.w - tip * 0.6);
            ctx.line(
                Vec2::new(xa, r.y + 1.2 * px),
                Vec2::new(xb, r.y + 1.2 * px),
                1.6 * px,
                Color::WHITE.with_alpha(0.16),
                0.0,
            );
            ctx.line(
                Vec2::new(xa, r.y + r.h - 1.4 * px),
                Vec2::new(xb, r.y + r.h - 1.4 * px),
                2.4 * px,
                Color::BLACK.with_alpha(0.30),
                0.0,
            );
        });
    }
    // The gold edge a little outside the bar, its points, a jewel past each point and one
    // on the top edge's middle.
    let g = 3.0 * px;
    let (x0, x1) = (r.x - g, r.x + r.w + g);
    let (y0, y1) = (r.y - g, r.y + r.h + g);
    let (bx0, bx1) = (r.x + tip, r.x + r.w - tip);
    let pts = [
        Vec2::new(x0, cy),
        Vec2::new(bx0, y0),
        Vec2::new(bx1, y0),
        Vec2::new(x1, cy),
        Vec2::new(bx1, y1),
        Vec2::new(bx0, y1),
    ];
    for i in 0..6 {
        let (a, z) = (pts[i], pts[(i + 1) % 6]);
        ctx.line(a, z, 3.2 * px, Color::hexa(0x00000090), 0.0);
    }
    for i in 0..6 {
        let (a, z) = (pts[i], pts[(i + 1) % 6]);
        ctx.line(a, z, 1.2 * px, gold(), 0.0);
    }
    jewel(ctx, Vec2::new(x0 - 6.0 * px, cy), 4.0 * px, false);
    jewel(ctx, Vec2::new(x1 + 6.0 * px, cy), 4.0 * px, false);
    jewel(ctx, Vec2::new((x0 + x1) * 0.5, y0), 3.4 * px, true);
    if b.numbers {
        let text = format!("{} / {}", value.round() as i64, most.round() as i64);
        let spec = serif(&text, r.h * 0.72, 400, bright());
        shaded(
            ctx,
            &spec,
            Vec2::new((x0 + x1) * 0.5, cy + 0.5 * px),
            Vec2::splat(0.5),
        );
    }
}

// ---------------------------------------------------------------------------------- slot

/// One slot of a spell or ability bar (`paint: "gilt_slot"`), read from the data under
/// `bind` (`spells.0`): `icon`, `key` (the words on its key), `cooldown` and `total` (seconds
/// left and in full), `flash` (1 at a cast fading to 0, or true), `short` (not enough mana or
/// stamina: drawn dim and cold), `held` (in hand or being channelled: a lit edge). A slot
/// whose index is past `{prefix}.count` or with no icon is drawn empty.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltSlot {
    pub bind: String,
}

fn value_f32(v: Option<&serde_json::Value>) -> f32 {
    match v {
        Some(serde_json::Value::Bool(b)) => f32::from(u8::from(*b)),
        Some(v) => v.as_f64().unwrap_or(0.0) as f32,
        None => 0.0,
    }
}

/// What a slot shows, read from its data.
#[derive(Debug, Default)]
struct SlotData {
    icon: String,
    key: String,
    /// The part of the cooldown still to run, 0..1, and its seconds.
    left: f32,
    secs: f32,
    flash: f32,
    short: bool,
    held: bool,
}

fn slot_data(world: &World, bind: &str) -> SlotData {
    let Some(d) = world.get_resource::<crate::data::UiData>() else {
        return SlotData::default();
    };
    // `spells.3` is past the end when `spells.count` is 3 or less.
    if let Some((prefix, i)) = bind.rsplit_once('.')
        && let (Ok(i), Some(n)) = (i.parse::<f64>(), d.get_f64(&format!("{prefix}.count")))
        && i >= n
    {
        return SlotData::default();
    }
    let field = |k: &str| d.get(&format!("{bind}.{k}"));
    let text = |k: &str| match field(k) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let secs = value_f32(field("cooldown")).max(0.0);
    let total = value_f32(field("total"));
    SlotData {
        icon: text("icon"),
        key: text("key"),
        left: if total > 0.0 {
            (secs / total).clamp(0.0, 1.0)
        } else if secs > 0.0 {
            1.0
        } else {
            0.0
        },
        secs,
        flash: value_f32(field("flash")).clamp(0.0, 1.0),
        short: value_f32(field("short")) > 0.0,
        held: value_f32(field("held")) > 0.0,
    }
}

/// The slot's edge: a square with its corners cut, as `width` lines.
fn cut_square(ctx: &mut DrawCtx, r: Rect, cut: f32, width: f32, color: Color) {
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let pts = [
        Vec2::new(x0 + cut, y0),
        Vec2::new(x1 - cut, y0),
        Vec2::new(x1, y0 + cut),
        Vec2::new(x1, y1 - cut),
        Vec2::new(x1 - cut, y1),
        Vec2::new(x0 + cut, y1),
        Vec2::new(x0, y1 - cut),
        Vec2::new(x0, y0 + cut),
    ];
    for i in 0..8 {
        ctx.line(pts[i], pts[(i + 1) % 8], width, color, 0.0);
    }
}

/// A spell slot: a dark square with cut corners in a fine double gold edge, its icon, the
/// cooldown as a dark sweep with the seconds on it, its key in a small diamond on its foot.
fn paint_slot(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(slot) = world.get::<GiltSlot>(e).cloned() else {
        return;
    };
    let s = slot_data(world, &slot.bind);
    let full = ctx.rect;
    let px = ctx.px;
    // A painter draws only inside its own rect: the square keeps a 10 px margin for its
    // shadow and light, and the key's diamond hangs below it (a slot is laid out 16 px taller
    // than wide).
    let side = full.w.min(full.h - 16.0 * px) - 20.0 * px;
    let r = Rect::new(full.center().x - side * 0.5, full.y + 10.0 * px, side, side);
    let c = r.center();
    let cut = r.w * 0.14;
    let empty = s.icon.is_empty();
    let lit = s.held || s.flash > 0.0;
    // Shadow, a warm light round it when in hand or just cast.
    ctx.shadow(r, cut, 8.0 * px, Color::hexa(0x000000a0));
    if lit {
        ctx.shadow(
            r,
            cut,
            9.0 * px,
            gold().with_alpha(0.18 + 0.30 * s.flash.max(if s.held { 0.6 } else { 0.0 })),
        );
    }
    // The ground: near black, a little warmer in the middle; the corners cut by the edge.
    ctx.rect(
        r.inflate(-px),
        umber().with_alpha(0.93),
        cut * 0.6,
        0.0,
        Color::TRANSPARENT,
    );
    ctx.glow(
        c,
        r.w * 0.55,
        Color::hex(0x4a3c22).with_alpha(if empty { 0.10 } else { 0.30 }),
        1.4,
    );
    if !empty {
        let pad = r.w * 0.15;
        let tint = if s.short {
            Color::hex(0x8a93a6).with_alpha(0.55)
        } else if s.left > 0.0 {
            // Recharging: the whole icon dims, the part still to come darker (below).
            Color::hex(0x8f8574)
        } else if lit {
            Color::WHITE
        } else {
            Color::hex(0xe6dcc6)
        };
        ctx.icon(&s.icon, r.inflate(-pad), tint);
        if s.flash > 0.0 {
            ctx.glow(c, r.w * 0.5, gold_light().with_alpha(0.35 * s.flash), 1.2);
        }
    }
    // The cooldown: the part still to run is dark, sweeping away clockwise from the top; a
    // fine gold line on its leading edge.
    if s.left > 0.0 && !empty {
        let reach = r.w * 0.75;
        let done = std::f32::consts::TAU * (1.0 - s.left);
        let inner = r.inflate(-2.0 * px);
        ctx.with_clip(inner, |ctx| {
            // Twice: the UI blends in linear light, where one dark veil reads pale.
            for _ in 0..2 {
                ctx.ring(
                    c,
                    Vec2::splat(reach * 0.5),
                    reach,
                    Color::hexa(0x050403c8),
                    done,
                    std::f32::consts::TAU * s.left,
                    0.0,
                );
            }
            let edge = Vec2::new(done.sin(), -done.cos());
            ctx.line(
                c,
                c + edge * reach,
                1.4 * px,
                gold_light().with_alpha(0.8),
                0.0,
            );
        });
        if s.secs >= 0.95 {
            let spec = serif(
                &format!("{}", s.secs.ceil() as i32),
                r.w * 0.36,
                700,
                bright(),
            );
            shaded(ctx, &spec, c, Vec2::splat(0.5));
        }
    }
    // The edge: a dark bed, the gold line, a fainter line inside it; lit in hand.
    let edge = if lit { gold_light() } else { gold() };
    let edge = if empty { edge.with_alpha(0.45) } else { edge };
    cut_square(ctx, r, cut, 3.2 * px, Color::hexa(0x00000090));
    cut_square(ctx, r, cut, if lit { 1.8 } else { 1.3 } * px, edge);
    cut_square(
        ctx,
        r.inflate(-4.0 * px),
        (cut - 2.0 * px).max(1.0),
        0.8 * px,
        gold().with_alpha(if empty { 0.10 } else { 0.30 }),
    );
    // A small diamond on the top edge's middle (and on the foot when there is no key): the
    // gilt's one ornament.
    if !empty {
        jewel(ctx, Vec2::new(c.x, r.y), 3.4 * px, lit);
        if s.key.is_empty() {
            jewel(ctx, Vec2::new(c.x, r.y + r.h), 3.4 * px, lit);
        }
    }
    // The key on the foot: a diamond holding its numeral.
    if !s.key.is_empty() {
        let at = Vec2::new(c.x, r.y + r.h + 1.0 * px);
        let words = if empty {
            tan().with_alpha(0.6)
        } else {
            bright()
        };
        key_diamond(ctx, at, 12.5 * px, &s.key, edge, words);
    }
}

/// A key's words in a small dark diamond with a gold edge, of half-diagonal `d` at `at`.
pub fn key_diamond(ctx: &mut DrawCtx, at: Vec2, d: f32, key: &str, edge: Color, words: Color) {
    let px = ctx.px;
    diamond_fill(ctx, at, d + 1.5 * px, Color::hexa(0x000000a0));
    diamond_fill(ctx, at, d, umber());
    diamond_line(ctx, at, d, 1.2 * px, edge);
    let spec = serif(key, d * 1.2, 700, words);
    let size = ctx.measure(&spec);
    ctx.label(&spec, at - size * 0.5 + Vec2::new(0.0, 0.5 * px));
}

/// A key in a gilt diamond (`paint: "gilt_key"`): an answer's number, a shortcut.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltKey {
    pub key: String,
}

fn paint_key(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(k) = world.get::<GiltKey>(e).cloned() else {
        return;
    };
    let r = ctx.rect;
    let d = r.w.min(r.h) * 0.5 - 2.0 * ctx.px;
    key_diamond(ctx, r.center(), d, &k.key, gold(), bright());
}

/// The name of the spell just cast over a bar (`paint: "gilt_cast"`): the slot under `bind`
/// (`spells`, slots `0..slots`) whose `flash` is highest names itself in gold serif, fading
/// with it.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiltCast {
    pub bind: String,
    pub slots: u32,
}

fn paint_cast(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(cast) = world.get::<GiltCast>(e).cloned() else {
        return;
    };
    let Some(d) = world.get_resource::<crate::data::UiData>() else {
        return;
    };
    let best = (0..cast.slots)
        .filter_map(|i| {
            let k = format!("{}.{i}", cast.bind);
            let f = value_f32(d.get(&format!("{k}.flash")));
            let name = d.get_str(&format!("{k}.name"))?.to_string();
            (f > 0.0 && !name.is_empty()).then_some((f, name))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((f, name)) = best else { return };
    let r = ctx.rect;
    let px = ctx.px;
    let k = (f * 1.6).min(1.0);
    let c = r.center();
    ctx.faded(k, |ctx| {
        let spec = serif(&name, 30.0 * px, 700, gold_light());
        let box_ = shaded(ctx, &spec, c, Vec2::splat(0.5));
        let y = box_.y + box_.h + 3.0 * px;
        let half = box_.w * 0.5 + 26.0 * px;
        let mid = Vec2::new(c.x, y);
        rule(ctx, mid, half, gold().with_alpha(0.85));
        rule(ctx, mid, -half, gold().with_alpha(0.85));
        jewel(ctx, mid, 3.4 * px, true);
    });
}

// --------------------------------------------------------------------------------- plate

/// A plate of dark old iron in a gold edge (`paint: "gilt_plate"`): the face of a lock, a
/// strongbox or a mechanism the player works, drawn inside its rect (inset for its shadow).
/// A double gold rule round it, corner brackets with a diamond, a rivet in each corner, a
/// faint engraved scroll along the top and the foot.
fn paint_plate(_world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let px = ctx.px;
    let o = ctx.rect;
    let r = Rect::new(
        o.x + 16.0 * px,
        o.y + 16.0 * px,
        o.w - 32.0 * px,
        o.h - 32.0 * px,
    );
    ctx.shadow(r, 10.0 * px, 26.0 * px, Color::BLACK.with_alpha(0.7));
    // The iron: dark, a little warmer at the top, a sheen off the upper left.
    ctx.rect_fill(
        r,
        crate::style::Fill::Linear {
            from: Color::hex(0x2c2620),
            to: Color::hex(0x0d0b09),
            angle_deg: 90.0,
        },
        [10.0 * px; 4],
        0.0,
        Color::TRANSPARENT,
    );
    ctx.glow(
        Vec2::new(r.x + r.w * 0.3, r.y + r.h * 0.2),
        r.w * 0.45,
        Color::hex(0x8a7556).with_alpha(0.10),
        1.6,
    );
    // The gold edge and a finer rule inside it.
    ctx.rect(
        r,
        Color::TRANSPARENT,
        10.0 * px,
        2.0 * px,
        gold().with_alpha(0.9),
    );
    let inner = r.inflate(-9.0 * px);
    ctx.rect(
        inner,
        Color::TRANSPARENT,
        5.0 * px,
        1.0 * px,
        gold().with_alpha(0.38),
    );
    // Engraved scrolls along the top and the foot, a dark cut under a lit one.
    for (y, k) in [
        (inner.y + 14.0 * px, 1.0_f32),
        (inner.y + inner.h - 14.0 * px, -1.0),
    ] {
        let n = 48;
        let (x0, x1) = (inner.x + inner.w * 0.18, inner.x + inner.w * 0.82);
        for i in 0..n {
            let t0 = i as f32 / n as f32;
            let t1 = (i + 1) as f32 / n as f32;
            let wave = |t: f32| (t * std::f32::consts::TAU * 6.0).sin() * 4.0 * px * k;
            let a = Vec2::new(x0 + (x1 - x0) * t0, y + wave(t0));
            let b = Vec2::new(x0 + (x1 - x0) * t1, y + wave(t1));
            let fade = 1.0 - ((t0 - 0.5).abs() * 2.0).powf(2.0);
            ctx.line(
                a + Vec2::new(0.0, px),
                b + Vec2::new(0.0, px),
                1.4 * px,
                Color::BLACK.with_alpha(0.5 * fade),
                0.0,
            );
            ctx.line(a, b, 1.0 * px, gold().with_alpha(0.22 * fade), 0.0);
        }
        jewel(ctx, Vec2::new(inner.x + inner.w * 0.5, y), 3.2 * px, true);
    }
    // Corner brackets with a diamond, and a rivet in each corner.
    let l = 22.0 * px;
    let w = 2.4 * px;
    for (cx, cy, dx, dy) in [
        (inner.x, inner.y, 1.0_f32, 1.0_f32),
        (inner.x + inner.w, inner.y, -1.0, 1.0),
        (inner.x, inner.y + inner.h, 1.0, -1.0),
        (inner.x + inner.w, inner.y + inner.h, -1.0, -1.0),
    ] {
        let c = Vec2::new(cx, cy);
        ctx.line(c, c + Vec2::new(dx * l, 0.0), w, gold_light(), 0.0);
        ctx.line(c, c + Vec2::new(0.0, dy * l), w, gold_light(), 0.0);
        jewel(ctx, c, 4.2 * px, true);
        let rv = c + Vec2::new(dx * 20.0 * px, dy * 20.0 * px);
        let rr = 4.6 * px;
        ctx.rect(
            Rect::new(rv.x - rr, rv.y - rr + px, rr * 2.0, rr * 2.0),
            Color::BLACK.with_alpha(0.6),
            rr,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.rect_fill(
            Rect::new(rv.x - rr, rv.y - rr, rr * 2.0, rr * 2.0),
            crate::style::Fill::Linear {
                from: Color::hex(0xb89a62),
                to: Color::hex(0x3e3020),
                angle_deg: 135.0,
            },
            [rr; 4],
            0.6 * px,
            Color::hex(0x120d07),
        );
    }
}

/// Registers the gilt painters.
pub fn add_painters(p: &mut Painters) {
    p.add("gilt_slot", paint_slot);
    p.add("gilt_cast", paint_cast);
    p.add("gilt_key", paint_key);
    p.add("gilt_wide", paint_wide);
    p.add("gilt_portrait", paint_portrait);
    p.add("gilt_bar", paint_bar);
    p.add("gilt_diamond", paint_diamond);
    p.add("gilt_gait", paint_gait);
    p.add("gilt_field", field::paint_field);
    p.add("gilt_effect", paint_effect);
    p.add("gilt_reticle", paint_reticle);
    p.add("gilt_compass", paint_compass);
    p.add("gilt_minimap", paint_minimap);
    p.add("gilt_row", paint_row);
    p.add("gilt_smoke", paint_smoke);
    p.add("gilt_plate", paint_plate);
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
    fn a_bar_leans_at_its_start() {
        // Like a backslash: the top starts at the left, the foot a lean further in.
        assert_eq!(bar_start(-20.0, 0.0), 0.0);
        assert_eq!(bar_start(-20.0, 1.0), 20.0);
        // Like a slash: the other way round.
        assert_eq!(bar_start(20.0, 0.0), 20.0);
        assert_eq!(bar_start(20.0, 1.0), 0.0);
        assert_eq!(bar_start(0.0, 0.5), 0.0);
    }
}
