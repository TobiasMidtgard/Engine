//! Speech bubbles: what people say in the world, over their heads, while play goes on.
//!
//! Whoever presents a line writes an [`engine_world::SpokenLine`]; the engine puts
//! [`Speaking`] on the speaker for as long as it lasts. Every speaker saying a bark, a shout or
//! a line of a conversation the player is only near gets a bubble over the head: the name in
//! small capitals, the words wrapped under it, a tail down to the speaker. A bubble fades in,
//! fades out at the end of the line, shrinks with distance and goes when the line is too far
//! to hear (Audio's loudness from [`Subtitles`] when there is one, else the distance), and
//! bubbles that would overlap stack upward. Nothing shows while a modal screen (the
//! conversation screen, a menu) is open, or while the HUD that [`crate::hud::MarkerSettings`]
//! names is faded out.
//!
//! World markers with `style: "speech"` (`hud.marker {"style": "speech", ...}`) are drawn as
//! the same bubble, their title as the name and their subtitle as the words: a prompt that
//! stays up over a speaker while the player walks to answer. A line already shown by a marker
//! with the same words gets no second bubble.
//!
//! The bubble follows the active preset's palette and type ([`crate::kit::Preset`]): smoke
//! and ivory with Cinzel capitals in Meridian, the theme's own panel and font elsewhere.
//! Settings: [`SpeechBubbles`] (`$SpeechBubbles.enabled`, `hud.bubbles`).

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec2};
use engine_core::prelude::{GlobalTransform, Name, Time};
use engine_world::{LineKind, Speaking, Subtitles};
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::draw::DrawCtx;
use crate::el::El;
use crate::hud::{Marker, MarkerSettings};
use crate::layout::{UiViewport, active_camera, project};
use crate::node::*;
use crate::screens;
use crate::style::Pick;
use crate::text::{TITLE_FONT, TextSpec};
use crate::theme::Theme;

const KEY: &str = "speech_bubbles";
/// The painter's kind.
pub const PAINT: &str = "speech_bubbles";

/// How speech bubbles show. Patch it live (`resource.set SpeechBubbles`) or with
/// `hud.bubbles`.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechBubbles {
    pub enabled: bool,
    /// Meters over the speaker's origin (the feet) the tail points at.
    pub head_m: f32,
    /// Without Audio's loudness: full up to `near_m`, gone at `far_m` (shouts carry twice as
    /// far).
    pub near_m: f32,
    pub far_m: f32,
    /// Lines of conversations the player is not in (people talking near by) get bubbles too.
    pub overheard: bool,
    /// Widest bubble's text, logical px.
    pub width_px: f32,
    /// Text size, logical px.
    pub text_px: f32,
    /// At most this many at once (the nearest win).
    pub max: usize,
    /// No bubble rises above this many logical px from the top (a HUD's compass band).
    pub top_px: f32,
}

impl Default for SpeechBubbles {
    fn default() -> Self {
        Self {
            enabled: true,
            head_m: 2.05,
            near_m: 14.0,
            far_m: 28.0,
            overheard: true,
            width_px: 300.0,
            text_px: 19.0,
            max: 6,
            top_px: 0.0,
        }
    }
}

/// One bubble to draw this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Bubble {
    /// Screen point the tail touches (physical px).
    pub at: Vec2,
    pub name: String,
    pub text: String,
    pub shout: bool,
    /// 0..1.
    pub alpha: f32,
    /// 1 near, smaller far.
    pub scale: f32,
    /// Meters from the camera (nearer draw on top).
    pub distance: f32,
}

/// How much of a line's bubble shows `age` s into a line `secs` long.
pub fn life_fade(age: f32, secs: f32) -> f32 {
    (age / 0.15).min((secs - age) / 0.3).clamp(0.0, 1.0)
}

/// How much shows at `d` m without Audio's loudness.
pub fn distance_fade(d: f32, near: f32, far: f32) -> f32 {
    if far <= near {
        return 1.0;
    }
    1.0 - ((d - near) / (far - near)).clamp(0.0, 1.0)
}

/// Whether anything modal is open (the conversation screen, menus): bubbles step aside.
fn modal_open(world: &mut World) -> bool {
    let mut q = world.query::<&Screen>();
    q.iter(world).any(|s| s.modal && !s.closing)
}

/// How present the HUD is (markers' host): bubbles fade with it. 1 when there is none.
fn hud_presence(world: &mut World) -> f32 {
    let host = world
        .get_resource::<MarkerSettings>()
        .map(|m| m.host.clone())
        .unwrap_or_else(|| "hud".into());
    screens::find_screen(world, &host).map_or(1.0, |e| {
        let presence = world.get::<Screen>(e).map_or(1.0, |s| s.presence);
        let shown = world
            .get::<Node>(e)
            .and_then(|n| n.style.opacity)
            .unwrap_or(1.0);
        presence * shown
    })
}

/// The bubbles to draw now, nearest last.
pub fn gather(world: &mut World) -> Vec<Bubble> {
    let settings = world
        .get_resource::<SpeechBubbles>()
        .cloned()
        .unwrap_or_default();
    if !settings.enabled || modal_open(world) {
        return Vec::new();
    }
    let hud = hud_presence(world);
    if hud <= 0.01 {
        return Vec::new();
    }
    let Some(camera) = active_camera(world) else {
        return Vec::new();
    };
    let vp = world
        .get_resource::<UiViewport>()
        .copied()
        .unwrap_or_default();
    let now = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    let mut out = Vec::new();
    // Markers drawn as bubbles, and the words markers already show.
    let mut marked: Vec<String> = Vec::new();
    {
        let mut q = world.query::<(&Marker, &WorldAnchor, &ComputedNode, &Node)>();
        for (m, a, c, n) in q.iter(world) {
            if !m.subtitle.is_empty() {
                marked.push(m.subtitle.clone());
            }
            if m.style != "speech" || !a.on_screen || m.subtitle.is_empty() {
                continue;
            }
            let alpha = n.style.opacity.unwrap_or(1.0);
            if alpha <= 0.01 {
                continue;
            }
            out.push(Bubble {
                at: c.rect.center(),
                name: m.title.clone(),
                text: m.subtitle.clone(),
                shout: false,
                alpha,
                scale: (12.0 / a.distance.max(0.1)).clamp(0.86, 1.0),
                distance: a.distance,
            });
        }
    }
    let heard: Vec<(Entity, f32, String)> = world
        .get_resource::<Subtitles>()
        .map(|s| {
            s.lines
                .iter()
                .filter_map(|l| l.speaker.map(|e| (e, l.loudness, l.speaker_name.clone())))
                .collect()
        })
        .unwrap_or_default();
    let audio = world
        .get_resource::<Subtitles>()
        .is_some_and(|s| s.version > 0);
    let mut q = world.query::<(Entity, &Speaking, &GlobalTransform, Option<&Name>)>();
    for (e, s, g, name) in q.iter(world) {
        if s.text.is_empty() || s.kind == LineKind::Narration {
            continue;
        }
        if s.kind == LineKind::Conversation && !settings.overheard {
            continue;
        }
        if marked.contains(&s.text) {
            continue;
        }
        let age = (now - s.started) as f32;
        let life = life_fade(age, s.duration);
        if life <= 0.0 {
            continue;
        }
        let head = g.translation() + DVec3::Y * settings.head_m as f64;
        let (screen, _, front) = project(camera, &vp, head);
        let margin = 40.0 * vp.scale;
        if !front
            || screen.x < -margin
            || screen.x > vp.width + margin
            || screen.y < -margin
            || screen.y > vp.height + margin * 4.0
        {
            continue;
        }
        let d = (head - camera.0).length() as f32;
        let shout = s.kind == LineKind::Shout;
        let reach = if shout { 2.0 } else { 1.0 };
        let heard_here = heard.iter().find(|(h, _, _)| *h == e);
        let hear = match heard_here {
            Some((_, loud, _)) if *loud < crate::subtitles::QUIET => 0.0,
            Some((_, loud, _)) => 0.8 + 0.2 * loud.clamp(0.0, 1.0),
            // Audio judged this line inaudible (or hasn't heard it yet): only near ones show.
            None if audio && age > 0.2 => distance_fade(d, settings.near_m * 0.5, settings.near_m),
            None => distance_fade(d, settings.near_m * reach, settings.far_m * reach),
        };
        let alpha = life * hear * hud;
        if alpha <= 0.01 {
            continue;
        }
        let name = name
            .map(|n| n.as_str().to_string())
            .filter(|n| !n.is_empty())
            .or_else(|| heard_here.map(|h| h.2.clone()))
            .unwrap_or_default();
        out.push(Bubble {
            at: screen,
            name,
            text: s.text.clone(),
            shout,
            alpha,
            scale: (12.0 / d.max(0.1)).clamp(0.86, 1.0) * (0.92 + 0.08 * (age / 0.15).min(1.0)),
            distance: d,
        });
    }
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    out.truncate(settings.max.max(1));
    out.reverse();
    out
}

/// Keeps the bubble layer open while there is something to show (in the UI's screen pass).
pub fn bubbles_system(world: &mut World) {
    let any = {
        let enabled = world
            .get_resource::<SpeechBubbles>()
            .is_none_or(|s| s.enabled);
        let mut speaking = world.query::<&Speaking>();
        let mut markers = world.query::<&Marker>();
        enabled
            && (speaking.iter(world).next().is_some()
                || markers.iter(world).any(|m| m.style == "speech"))
    };
    let root = screens::find_screen(world, KEY);
    match (any, root) {
        (true, None) => {
            let el = El::new()
                .class("screen")
                .with_style(|s| s.pick(Pick::Ignore))
                .child(
                    El::new()
                        .paint(PAINT)
                        .with_style(|s| s.fill_parent().pick(Pick::Ignore)),
                );
            let _ = screens::spawn_screen(
                world,
                Screen {
                    key: KEY.into(),
                    modal: false,
                    layer: 4,
                    closable: false,
                    ..Default::default()
                },
                &el,
            );
        }
        (false, Some(r)) => screens::close_screen(world, r, true),
        _ => {}
    }
}

/// How the bubble looks in the active preset.
struct Look {
    fill: Color,
    edge: Color,
    name: Color,
    text: Color,
    title_font: Option<&'static str>,
    caps: bool,
    radius: f32,
    /// Drawn in the gilt look: a smoked warm plate in a double gold frame, jewels at its
    /// corners, the words in the book serif and a gold-edged tail.
    gilt: bool,
}

fn look(world: &World) -> (Look, String) {
    let theme = world.resource::<Theme>();
    let p = &theme.palette;
    let body = theme.font_family.clone();
    let l = match crate::kit::active(world) {
        crate::kit::Preset::Meridian => Look {
            fill: Color::hexa(0x0d0a07f0),
            edge: crate::gilt::gold().with_alpha(0.78),
            name: crate::gilt::gold_light(),
            text: crate::gilt::ivory(),
            title_font: Some(TITLE_FONT),
            caps: true,
            radius: 3.0,
            gilt: true,
        },
        crate::kit::Preset::Brass => Look {
            fill: Color::hex(0xefe3c6).with_alpha(0.95),
            edge: Color::hex(0x8a6a35),
            name: Color::hex(0x6b4a1c),
            text: Color::hex(0x2a2116),
            title_font: Some(crate::text::DISPLAY_FONT),
            caps: false,
            radius: 6.0,
            gilt: false,
        },
        _ => Look {
            fill: p.panel_top.with_alpha(0.92),
            edge: p.line,
            name: p.accent_light,
            text: p.text,
            title_font: None,
            caps: false,
            radius: 10.0,
            gilt: false,
        },
    };
    (l, body)
}

/// Draws one bubble whose tail tip is at `b.at`; returns its box (for stacking) unless
/// `draw` is false.
fn bubble(
    ctx: &mut DrawCtx,
    b: &Bubble,
    l: &Look,
    body: &str,
    s: &SpeechBubbles,
    lift: f32,
    draw: bool,
) -> Rect {
    let px = ctx.px * b.scale;
    let pad = Vec2::new(14.0, 9.0) * px;
    let tail = 11.0 * px;
    let mut text = TextSpec {
        text: b.text.clone(),
        size: s.text_px * px,
        weight: if b.shout { 700 } else { 500 },
        italic: false,
        color: l.text,
        line_height: 1.3,
        family: Some(if l.gilt {
            crate::text::BOOK_FONT.to_string()
        } else {
            body.to_string()
        }),
        ..Default::default()
    };
    if b.shout {
        text.text = text.text.to_uppercase();
        text.letter_spacing = 0.02;
    }
    let width = s.width_px * px;
    let ts = ctx.measure_paragraph(&text, width);
    let name = (!b.name.is_empty()).then(|| TextSpec {
        text: b.name.clone(),
        size: 12.0 * px,
        weight: if l.title_font.is_some() { 600 } else { 700 },
        color: l.name,
        letter_spacing: if l.caps { 0.16 } else { 0.02 },
        uppercase: l.caps,
        wrap: false,
        family: l.title_font.map(str::to_string),
        ..Default::default()
    });
    let ns = name.as_ref().map_or(Vec2::ZERO, |n| ctx.measure(n));
    let gap = if name.is_some() { 3.0 * px } else { 0.0 };
    let w = ts.x.max(ns.x) + pad.x * 2.0;
    let h = ts.y + ns.y + gap + pad.y * 2.0;
    let x = (b.at.x - w * 0.5).clamp(8.0, (ctx.rect.w - w - 8.0).max(8.0));
    let y = (b.at.y - tail - h - lift).max(s.top_px * ctx.px);
    let r = Rect::new(x, y, w, h);
    if !draw {
        return r;
    }
    ctx.faded(b.alpha, |ctx| {
        if l.gilt {
            gilt_plate(ctx, r, b, l, tail, lift);
        } else {
            ctx.shadow(r, l.radius * px, 14.0 * px, Color::hexa(0x00000070));
            ctx.rect(r, l.fill, l.radius * px, 1.0 * px, l.edge);
            if b.shout {
                // A shout's bubble rings in the accent.
                ctx.rect(
                    r.inflate(2.0 * px),
                    Color::TRANSPARENT,
                    (l.radius + 2.0) * px,
                    1.0 * px,
                    l.name.fade(0.7),
                );
            }
            // The tail: a wedge from under the bubble down to the speaker (only when the bubble
            // still sits over them, not when stacked away or pushed in from the edge).
            let cx = b.at.x.clamp(r.x + 14.0 * px, r.x + r.w - 14.0 * px);
            let steps = 7;
            let reach = tail + lift;
            if lift >= 1.0 {
                // Lifted clear of another bubble or a marker: a hairline down to the speaker.
                let top = Vec2::new(cx, r.y + r.h);
                ctx.line(top, b.at, 2.6 * px, Color::hexa(0x00000060), 0.0);
                ctx.line(top, b.at, 1.0 * px, l.edge.with_alpha(0.8), 0.0);
                ctx.rect(
                    Rect::new(b.at.x - 2.0 * px, b.at.y - 2.0 * px, 4.0 * px, 4.0 * px),
                    l.name,
                    2.0 * px,
                    0.0,
                    Color::TRANSPARENT,
                );
            }
            if lift < 1.0 {
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let yy = r.y + r.h - 0.5 * px + t * reach;
                    let half = 8.0 * px * (1.0 - t);
                    let lean = (b.at.x - cx) * t;
                    ctx.line(
                        Vec2::new(cx + lean - half, yy),
                        Vec2::new(cx + lean + half, yy),
                        reach / steps as f32 + 0.8 * px,
                        l.fill,
                        0.0,
                    );
                }
            }
        }
        let mut cy = r.y + pad.y;
        if let Some(n) = &name {
            ctx.label(n, Vec2::new(r.x + pad.x, cy));
            let run = r.w - pad.x * 2.0 - ns.x - 10.0 * px;
            if l.gilt && run > 12.0 * px {
                // The speaker's name trails a gold rule to the plate's far side.
                crate::gilt::rule(
                    ctx,
                    Vec2::new(r.x + pad.x + ns.x + 10.0 * px, cy + ns.y * 0.55),
                    run,
                    crate::gilt::gold().with_alpha(0.7),
                );
            }
            cy += ns.y + gap;
        }
        ctx.paragraph(&text, Vec2::new(r.x + pad.x, cy), width);
    });
    r
}

/// The gilt bubble's plate and tail (under its words): a smoked warm plate in a gold
/// frame with a darker inner line, jewels at the four corners and at the middle of the top
/// edge, and a tail whose two edges run in gold down to the speaker.
fn gilt_plate(ctx: &mut DrawCtx, r: Rect, b: &Bubble, l: &Look, tail: f32, lift: f32) {
    use crate::gilt::{gold, gold_dark, gold_light, hairline, jewel};
    use crate::style::Fill;
    let px = ctx.px * b.scale;
    ctx.shadow(r, 4.0 * px, 18.0 * px, Color::hexa(0x00000088));
    ctx.rect_fill(
        r,
        Fill::Linear {
            from: Color::hexa(0x1d1610f0),
            to: Color::hexa(0x0d0a07f0),
            angle_deg: 180.0,
        },
        [2.0 * px; 4],
        1.2 * px,
        gold().with_alpha(0.78),
    );
    // A warm light from the top: the plate is lit like the HUD's pieces.
    ctx.glow(
        Vec2::new(r.x + r.w * 0.5, r.y),
        r.w * 0.45,
        Color::hexa(0xc9a86a14),
        2.0,
    );
    ctx.rect(
        r.inflate(-3.5 * px),
        Color::TRANSPARENT,
        1.0 * px,
        1.0 * px,
        gold_dark().with_alpha(0.75),
    );
    if b.shout {
        // A shout rings twice in bright gold.
        ctx.rect(
            r.inflate(3.0 * px),
            Color::TRANSPARENT,
            3.0 * px,
            1.2 * px,
            gold_light().with_alpha(0.8),
        );
    }
    let cx = b.at.x.clamp(r.x + 16.0 * px, r.x + r.w - 16.0 * px);
    let foot = r.y + r.h;
    if lift >= 1.0 {
        // Lifted clear of another bubble or a marker: a gold hairline down to a jewel over
        // the speaker.
        hairline(ctx, Vec2::new(cx, foot), b.at, gold().with_alpha(0.8));
        jewel(ctx, b.at, 3.0 * px, false);
    } else {
        // The tail: the plate's dark carried down in a wedge, its two edges in gold.
        let reach = tail + 2.0 * px;
        let half = 8.0 * px;
        let tip = Vec2::new(b.at.x, foot + reach);
        let steps = 9;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let yy = foot - 1.0 * px + t * reach;
            let w = half * (1.0 - t);
            let x = cx + (tip.x - cx) * t;
            ctx.line(
                Vec2::new(x - w, yy),
                Vec2::new(x + w, yy),
                reach / steps as f32 + 0.8 * px,
                l.fill,
                0.0,
            );
        }
        let g = gold().with_alpha(0.85);
        ctx.line(Vec2::new(cx - half, foot), tip, 1.2 * px, g, 0.0);
        ctx.line(Vec2::new(cx + half, foot), tip, 1.2 * px, g, 0.0);
    }
    for c in [
        Vec2::new(r.x, r.y),
        Vec2::new(r.x + r.w, r.y),
        Vec2::new(r.x, r.y + r.h),
        Vec2::new(r.x + r.w, r.y + r.h),
    ] {
        jewel(ctx, c, 3.2 * px, false);
    }
    jewel(ctx, Vec2::new(r.x + r.w * 0.5, r.y), 4.2 * px, true);
}

/// The bubble layer's painter.
pub fn paint_bubbles(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let list = gather(world);
    if list.is_empty() {
        return;
    }
    let settings = world
        .get_resource::<SpeechBubbles>()
        .cloned()
        .unwrap_or_default();
    let (l, body) = look(world);
    // World markers (quest icons, names) are kept clear: a bubble rises above them.
    let obstacles: Vec<Rect> = {
        let mut q = world.query::<(&Marker, &ComputedNode, &Node)>();
        q.iter(world)
            .filter(|(m, c, n)| {
                m.style != "speech"
                    && c.visible
                    && !c.rect.is_empty()
                    && n.style.opacity.unwrap_or(1.0) > 0.05
            })
            .map(|(_, c, _)| c.rect)
            .collect()
    };
    // Nearest first for placing (they keep their spot), drawn far to near.
    let mut placed: Vec<(usize, f32, Rect)> = Vec::new();
    for (i, b) in list.iter().enumerate().rev() {
        let mut lift = 0.0;
        for _ in 0..8 {
            let r = bubble(ctx, b, &l, &body, &settings, lift, false);
            let hit = placed
                .iter()
                .map(|(_, _, o)| *o)
                .chain(obstacles.iter().copied())
                .find(|o| !o.inflate(4.0 * ctx.px).intersect(&r).is_empty());
            match hit {
                Some(o) => lift += (r.y + r.h) - o.y + 6.0 * ctx.px,
                None => break,
            }
        }
        let r = bubble(ctx, b, &l, &body, &settings, lift, false);
        placed.push((i, lift, r));
    }
    placed.sort_by_key(|(i, _, _)| *i);
    for (i, lift, _) in placed {
        bubble(ctx, &list[i], &l, &body, &settings, lift, true);
    }
}

/// Registers the settings, the painter and `hud.bubbles`.
pub fn register(app: &mut engine_core::prelude::App) {
    use serde_json::{Value, json};
    app.world.init_resource::<SpeechBubbles>();
    app.world
        .resource_mut::<crate::draw::Painters>()
        .add(PAINT, paint_bubbles);
    app.register_resource::<SpeechBubbles>(
        "Speech bubbles over people saying barks, shouts and overheard lines: enabled, head_m, near_m/far_m, overheard, width_px, text_px, max, top_px.",
    );
    app.register_api(
        "hud.bubbles",
        "Speech bubbles over people who say something in the world: what shows now (name, text, x, y, alpha), and settings to change (enabled, overheard, head_m, near_m, far_m).",
        r#"{"enabled": true}"#,
        |world, args| {
            if let Some(obj) = args.as_object() {
                let mut s = world.resource::<SpeechBubbles>().clone();
                let f = |k: &str| obj.get(k).and_then(Value::as_f64).map(|v| v as f32);
                if let Some(b) = obj.get("enabled").and_then(Value::as_bool) {
                    s.enabled = b;
                }
                if let Some(b) = obj.get("overheard").and_then(Value::as_bool) {
                    s.overheard = b;
                }
                if let Some(v) = f("head_m") {
                    s.head_m = v;
                }
                if let Some(v) = f("near_m") {
                    s.near_m = v;
                }
                if let Some(v) = f("far_m") {
                    s.far_m = v;
                }
                world.insert_resource(s);
            }
            let shown: Vec<Value> = gather(world)
                .into_iter()
                .map(|b| json!({"name": b.name, "text": b.text, "x": b.at.x, "y": b.at.y, "alpha": b.alpha, "shout": b.shout}))
                .collect();
            Ok(json!({"enabled": world.resource::<SpeechBubbles>().enabled, "shown": shown}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades() {
        assert_eq!(life_fade(0.0, 3.0), 0.0);
        assert_eq!(life_fade(1.0, 3.0), 1.0);
        assert!(life_fade(2.9, 3.0) < 0.5);
        assert_eq!(distance_fade(5.0, 14.0, 28.0), 1.0);
        assert_eq!(distance_fade(40.0, 14.0, 28.0), 0.0);
        assert!((distance_fade(21.0, 14.0, 28.0) - 0.5).abs() < 1e-5);
    }
}
