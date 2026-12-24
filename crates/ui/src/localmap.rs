//! Maps and a compass at walking scale: a farm, a village, a valley (the star map in
//! [`crate::map`] is for planets and systems).
//!
//! The game fills [`LocalMap`] with what stands where (buildings, roads, paths, fields, water,
//! fences, trees, wells), the places worth naming and the player, in world metres on the
//! engine's compass (north +Z, east -X, as the weather and the continent have it). Two painters draw it, and both show the world markers ([`Marker`] +
//! [`WorldAnchor`], what the quests put over their objectives), the tracked quest's in gold:
//!
//! - `world_compass` ([`WorldCompass`]): a brass heading strip, turned by the camera, with the
//!   cardinal points, the places in range and the markers by bearing; the tracked quest's
//!   marker stays on the strip's edge when it is behind and shows its distance underneath
//!   (Skyrim's compass, Ghost of Tsushima's restraint).
//! - `local_map` ([`LocalMapView`]): the map sheet: an ink-on-parchment plan, north up, round
//!   the player (or panned by dragging), zoomed with the wheel, with a compass rose and a
//!   scale bar.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::data::UiData;
use crate::draw::{DrawCtx, Painters};
use crate::hud::{Marker, format_distance};
use crate::input::UiInputState;
use crate::kit::brass::Colors;
use crate::node::*;
use crate::style::Fill;
use crate::text::{BOOK_FONT, DISPLAY_CAPS_FONT, DISPLAY_FONT, TextSpec};
use engine_input::{
    ButtonInput, GamepadAxis, GamepadButton, Gamepads, KeyCode, Mouse, MouseButton,
};

// ------------------------------------------------------------------------------------ data

/// What a mapped thing is (it picks the ink).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureKind {
    /// A house, barn, shed: a roof seen from above.
    #[default]
    Building,
    Road,
    /// A footpath or yard of beaten earth.
    Path,
    /// A ploughed field or vegetable rows (drawn with its furrows along its longer side).
    Field,
    Water,
    Fence,
    /// A stone wall.
    Wall,
    Tree,
    Rock,
    Well,
    /// Open grass: a soft green wash with tufts (drawn under everything).
    Meadow,
}

/// Where a mapped thing is, in world metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "shape")]
pub enum Shape {
    /// A rectangle: its middle (x, z), half its size along its own x and z, and its turn
    /// about +Y in radians (as `Quat::from_rotation_y`).
    Box {
        center: [f64; 2],
        half: [f32; 2],
        yaw: f32,
    },
    /// A line through points (x, z), `width` m wide.
    Line { points: Vec<[f64; 2]>, width: f32 },
    /// A round thing at (x, z), `radius` m.
    Dot { at: [f64; 2], radius: f32 },
}

/// One thing on the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapFeature {
    pub kind: FeatureKind,
    pub shape: Shape,
    /// Written on the map in small italics (empty: nothing).
    #[serde(default)]
    pub label: String,
}

impl MapFeature {
    pub fn building(center: [f64; 2], half: [f32; 2], yaw: f32, label: &str) -> Self {
        Self {
            kind: FeatureKind::Building,
            shape: Shape::Box { center, half, yaw },
            label: label.into(),
        }
    }

    pub fn area(kind: FeatureKind, center: [f64; 2], half: [f32; 2], yaw: f32) -> Self {
        Self {
            kind,
            shape: Shape::Box { center, half, yaw },
            label: String::new(),
        }
    }

    pub fn line(kind: FeatureKind, points: Vec<[f64; 2]>, width: f32) -> Self {
        Self {
            kind,
            shape: Shape::Line { points, width },
            label: String::new(),
        }
    }

    pub fn dot(kind: FeatureKind, at: [f64; 2], radius: f32) -> Self {
        Self {
            kind,
            shape: Shape::Dot { at, radius },
            label: String::new(),
        }
    }
}

/// A named place (a farm, a well, a shrine): an icon and its name on the map, an icon on the
/// compass while it is in range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapPlace {
    pub name: String,
    /// A UI icon (`marker_city`, `marker_npc`, ...).
    pub icon: String,
    /// Where it is (x, z), m.
    pub at: [f64; 2],
    /// Only discovered places show.
    #[serde(default = "yes")]
    pub discovered: bool,
    /// Heard of but not yet found (a rumour): drawn faded, with a question mark.
    #[serde(default)]
    pub rumoured: bool,
}

fn yes() -> bool {
    true
}

/// Where the player is and which way they face (0 = north, clockwise).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MapPlayer {
    pub at: DVec3,
    pub heading_deg: f32,
}

/// The local map's contents (the game writes it; the painters read it).
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalMap {
    /// The map's name ("Ostrow Farm") and what lies round it ("The Valley").
    pub title: String,
    pub subtitle: String,
    pub features: Vec<MapFeature>,
    pub places: Vec<MapPlace>,
    pub player: Option<MapPlayer>,
}

// ------------------------------------------------------------------------------ components

/// A heading strip at walking scale (`paint: "world_compass"`), turned by the active camera.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldCompass {
    /// Degrees of heading across the strip.
    pub fov_deg: f32,
    /// Places farther than this (m) stay off the strip (markers always show).
    pub range_m: f32,
    /// Data path of the tracked quest's title: markers whose subtitle matches it are gold.
    pub tracked: String,
}

impl Default for WorldCompass {
    fn default() -> Self {
        Self {
            fov_deg: 170.0,
            range_m: 300.0,
            tracked: "quest.title".into(),
        }
    }
}

/// The map sheet (`paint: "local_map"`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalMapView {
    /// Metres across the sheet's shorter side.
    pub span_m: f32,
    /// Smallest and largest span the wheel zooms between.
    pub span_range: [f32; 2],
    /// The middle of the sheet (x, z); `None` follows the player. Dragging sets it.
    pub center: Option<[f64; 2]>,
    /// Data path of the tracked quest's title.
    pub tracked: String,
    /// A quest's title: the sheet centres on its markers (when `center` is `None`) and shows
    /// them as the tracked ones (the journal's banner). Empty: the tracked quest, round the
    /// player.
    pub focus: String,
    /// Draw the compass rose and the scale bar.
    pub furniture: bool,
    /// Easing toward `span_m` (what is drawn).
    #[serde(skip)]
    pub shown_span: f32,
    #[serde(skip)]
    pub drag: Option<(Vec2, [f64; 2])>,
}

impl Default for LocalMapView {
    fn default() -> Self {
        Self {
            span_m: 120.0,
            span_range: [40.0, 900.0],
            center: None,
            tracked: "quest.title".into(),
            focus: String::new(),
            furniture: true,
            shown_span: 0.0,
            drag: None,
        }
    }
}

pub fn add_painters(p: &mut Painters) {
    p.add("world_compass", paint_world_compass);
    p.add("local_map", paint_local_map);
}

// --------------------------------------------------------------------------------- helpers

/// A world marker's place and look, for the compass and the map.
#[derive(Debug, Clone)]
pub struct MarkPoint {
    pub at: DVec3,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub color: Color,
    /// It belongs to the tracked quest.
    pub tracked: bool,
}

/// Every world marker's world position (`tracked` is the tracked quest's title; with no
/// tracked quest every quest marker counts as tracked).
pub fn marker_points(world: &mut World, tracked: &str) -> Vec<MarkPoint> {
    let mut q = world.query::<(&Marker, &WorldAnchor)>();
    let found: Vec<(Marker, WorldAnchor)> =
        q.iter(world).map(|(m, a)| (m.clone(), a.clone())).collect();
    found
        .into_iter()
        .filter_map(|(m, a)| {
            let base = match a.entity {
                Some(t) => world.get::<GlobalTransform>(t)?.translation(),
                None => a.position,
            };
            let quest = m.icon == "marker_quest" || m.icon == "marker_waypoint";
            Some(MarkPoint {
                at: base + a.offset.as_dvec3(),
                tracked: quest && (tracked.is_empty() || m.subtitle == tracked),
                title: m.title,
                subtitle: m.subtitle,
                icon: m.icon,
                color: m.color,
            })
        })
        .collect()
}

/// The camera's heading in degrees (0 = north = +Z, 90 = east = -X) and its position.
pub fn camera_heading(world: &mut World) -> Option<(f32, DVec3)> {
    let (pos, rot, ..) = crate::layout::active_camera(world)?;
    let fwd = rot * Vec3::NEG_Z;
    if fwd.x.abs() + fwd.z.abs() < 1e-4 {
        return None;
    }
    Some(((-fwd.x).atan2(fwd.z).to_degrees().rem_euclid(360.0), pos))
}

/// The bearing from `from` to `to` (0 = north = +Z, 90 = east = -X), degrees.
pub fn bearing(from: DVec3, to: DVec3) -> f32 {
    let d = to - from;
    ((-d.x).atan2(d.z).to_degrees() as f32).rem_euclid(360.0)
}

pub(crate) fn tracked_title(world: &World, path: &str) -> String {
    world
        .get_resource::<UiData>()
        .and_then(|d| d.get_str(path))
        .unwrap_or("")
        .to_string()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn words(
    ctx: &mut DrawCtx,
    text: &str,
    size: f32,
    weight: u16,
    color: Color,
    family: Option<&str>,
    italic: bool,
    pos: Vec2,
    anchor: Vec2,
) -> Rect {
    let spec = TextSpec {
        text: text.to_string(),
        size: size * ctx.px,
        weight,
        italic,
        color,
        wrap: false,
        rich: false,
        family: family.map(str::to_string),
        ..Default::default()
    };
    ctx.text_spec(&spec, pos, anchor)
}

/// A filled circle.
fn disc(ctx: &mut DrawCtx, c: Vec2, r: f32, fill: Color, border: f32, border_color: Color) {
    ctx.rect(
        Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0),
        fill,
        r,
        border,
        border_color,
    );
}

/// A small filled triangle pointing along `dir` (built from lines narrowing to the tip).
pub(crate) fn chevron(ctx: &mut DrawCtx, tip: Vec2, dir: Vec2, size: f32, color: Color) {
    let d = dir.normalize_or_zero();
    let n = Vec2::new(-d.y, d.x);
    let base = tip - d * size;
    let steps = 6;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let half = size * 0.6 * (1.0 - t);
        let p = base + d * (size * t);
        ctx.line(
            p - n * half,
            p + n * half,
            size / steps as f32 + 1.0,
            color,
            0.0,
        );
    }
}

// --------------------------------------------------------------------------------- compass

/// The compass strip's colors and faces: brass and lacquer, or (in the meridian kit) smoke,
/// ivory hairlines and inscriptional capitals, north in the city's accent.
struct CompassLook {
    backing: Color,
    depth: f32,
    line: Color,
    line_alpha: f32,
    line_w: f32,
    tick: Color,
    cardinal: Color,
    cardinal_size: f32,
    north: Color,
    north_glow: bool,
    inter: Color,
    inter_size: f32,
    font: &'static str,
    readout_font: &'static str,
    readout_italic: bool,
    glow: Color,
    notch: Color,
}

impl CompassLook {
    fn of(world: &World) -> Self {
        if crate::kit::active(world) == crate::kit::Preset::Meridian {
            use crate::kit::meridian::Colors as M;
            return Self {
                backing: Color::hex(0x0b0c0e),
                depth: 0.55,
                line: M::text(),
                line_alpha: 0.38,
                line_w: 1.0,
                tick: M::text(),
                cardinal: M::text(),
                cardinal_size: 17.0,
                north: M::accent_light(),
                north_glow: false,
                inter: M::text_dim(),
                inter_size: 11.0,
                font: crate::text::TITLE_FONT,
                readout_font: crate::text::TITLE_FONT,
                readout_italic: false,
                glow: M::accent(),
                notch: M::accent_light(),
            };
        }
        Self {
            backing: Colors::lacquer_bottom(),
            depth: 0.82,
            line: Colors::brass(),
            line_alpha: 0.9,
            line_w: 1.3,
            tick: Colors::brass_light(),
            cardinal: Colors::brass_light(),
            cardinal_size: 21.0,
            north: Color::hex(0xff8a6a),
            north_glow: true,
            inter: Colors::cream_dim(),
            inter_size: 13.0,
            font: DISPLAY_CAPS_FONT,
            readout_font: DISPLAY_FONT,
            readout_italic: true,
            glow: Colors::brass(),
            notch: Colors::brass(),
        }
    }
}

fn paint_world_compass(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(c) = world.get::<WorldCompass>(e).cloned() else {
        return;
    };
    let tracked = tracked_title(world, &c.tracked);
    let marks = marker_points(world, &tracked);
    let (heading, cam) = camera_heading(world).unwrap_or((0.0, DVec3::ZERO));
    let (from, places): (DVec3, Vec<(String, String, DVec3)>) = {
        let map = world.get_resource::<LocalMap>();
        let from = map.and_then(|m| m.player).map_or(cam, |p| p.at);
        let places = map
            .map(|m| {
                m.places
                    .iter()
                    .filter(|p| p.discovered)
                    .map(|p| {
                        (
                            p.name.clone(),
                            p.icon.clone(),
                            DVec3::new(p.at[0], from.y, p.at[1]),
                        )
                    })
                    .filter(|(.., at)| {
                        let d = (*at - from).length();
                        d > 4.0 && d < c.range_m as f64
                    })
                    .collect()
            })
            .unwrap_or_default();
        (from, places)
    };

    let r = ctx.rect;
    let px = ctx.px;
    let cx = r.x + r.w * 0.5;
    let strip_h = 36.0 * px;
    let top = r.y + 4.0 * px;
    let mid_y = top + strip_h * 0.5;
    let fov = c.fov_deg.max(30.0);
    let offset = |deg: f32| {
        let mut d = (deg - heading).rem_euclid(360.0);
        if d > 180.0 {
            d -= 360.0;
        }
        d
    };
    let x_of = |deg: f32| cx + offset(deg) / fov * r.w;
    let fade = |x: f32| (1.0 - ((x - cx).abs() / (r.w * 0.5)).powf(2.6)).clamp(0.0, 1.0);

    // Lacquer backing, darkest in the middle, gone at the ends; brass hairlines above and
    // below that fade the same way.
    let look = CompassLook::of(world);
    let lacquer = look.backing;
    for (x0, from_c, to_c) in [
        (r.x, lacquer.with_alpha(0.0), lacquer.with_alpha(look.depth)),
        (cx, lacquer.with_alpha(look.depth), lacquer.with_alpha(0.0)),
    ] {
        ctx.rect_fill(
            Rect::new(x0, top, r.w * 0.5, strip_h),
            Fill::Linear {
                from: from_c,
                to: to_c,
                angle_deg: 0.0,
            },
            [0.0; 4],
            0.0,
            Color::TRANSPARENT,
        );
        for (y, k) in [(top, 1.0), (top + strip_h - 1.2 * px, 0.7)] {
            let brass = look.line;
            let (a, b) = if x0 < cx {
                (brass.with_alpha(0.0), brass.with_alpha(look.line_alpha * k))
            } else {
                (brass.with_alpha(look.line_alpha * k), brass.with_alpha(0.0))
            };
            ctx.rect_fill(
                Rect::new(x0, y, r.w * 0.5, look.line_w * px),
                Fill::Linear {
                    from: a,
                    to: b,
                    angle_deg: 0.0,
                },
                [0.0; 4],
                0.0,
                Color::TRANSPARENT,
            );
        }
    }

    let back = Rect::new(r.x, top, r.w, strip_h);
    ctx.with_clip(back, |ctx| {
        let start = ((heading - fov * 0.5) / 5.0).floor() as i32 * 5;
        let end = ((heading + fov * 0.5) / 5.0).ceil() as i32 * 5;
        for deg in (start..=end).step_by(5) {
            let d = deg.rem_euclid(360);
            let x = x_of(deg as f32);
            let a = fade(x);
            if a <= 0.01 {
                continue;
            }
            let (label, major): (Option<&str>, usize) = match d {
                0 => (Some("N"), 3),
                90 => (Some("E"), 3),
                180 => (Some("S"), 3),
                270 => (Some("W"), 3),
                45 => (Some("NE"), 2),
                135 => (Some("SE"), 2),
                225 => (Some("SW"), 2),
                315 => (Some("NW"), 2),
                _ if d % 15 == 0 => (None, 1),
                _ => (None, 0),
            };
            ctx.faded(a, |ctx| {
                if label.is_none() {
                    let len = [3.0, 6.0][major] * px;
                    let col = look.tick.with_alpha([0.28, 0.5][major]);
                    for (y0, s) in [(top + 2.0 * px, 1.0), (top + strip_h - 2.0 * px, -1.0)] {
                        ctx.line(
                            Vec2::new(x, y0),
                            Vec2::new(x, y0 + len * s),
                            1.2 * px,
                            col,
                            0.0,
                        );
                    }
                    return;
                }
                let l = label.unwrap_or("");
                if major == 3 {
                    let north = l == "N";
                    if north && look.north_glow {
                        ctx.glow(
                            Vec2::new(x, mid_y),
                            18.0 * px,
                            Color::hex(0xd6503a).with_alpha(0.35),
                            1.6,
                        );
                    }
                    words(
                        ctx,
                        l,
                        look.cardinal_size,
                        700,
                        if north { look.north } else { look.cardinal },
                        Some(look.font),
                        false,
                        Vec2::new(x, mid_y + 1.0 * px),
                        Vec2::splat(0.5),
                    );
                } else {
                    words(
                        ctx,
                        l,
                        look.inter_size,
                        700,
                        look.inter,
                        Some(look.font),
                        false,
                        Vec2::new(x, mid_y + 1.0 * px),
                        Vec2::splat(0.5),
                    );
                }
            });
        }
    });

    // Places in range, dim; the one nearest the middle is named under the strip.
    let mut named: Option<(f32, String, f32)> = None;
    for (name, icon, at) in &places {
        let b = bearing(from, *at);
        let d = offset(b);
        if d.abs() > fov * 0.5 {
            continue;
        }
        let x = x_of(b);
        let size = 18.0 * px;
        ctx.faded(0.8 * fade(x).max(0.25), |ctx| {
            ctx.icon(
                icon,
                Rect::new(x - size * 0.5, mid_y - size * 0.5, size, size),
                look.cardinal,
            );
        });
        if d.abs() < 7.0 && named.as_ref().is_none_or(|n| d.abs() < n.0) {
            named = Some((d.abs(), name.clone(), x));
        }
    }

    // Markers: the tracked quest's in gold and glowing, pinned to the strip's edge while it
    // is behind; the rest smaller and only while in view.
    let mut readout: Option<(f32, f64, f64)> = None;
    let mut sorted = marks;
    sorted.sort_by_key(|m| m.tracked);
    for m in &sorted {
        let b = bearing(from, m.at);
        let d = offset(b);
        let off = d.abs() > fov * 0.5;
        if off && !m.tracked {
            continue;
        }
        let edge = 16.0 * px;
        let x = x_of(b).clamp(r.x + edge, r.x + r.w - edge);
        let dist = (m.at - from).length();
        let rise = m.at.y - from.y;
        if m.tracked {
            let pulse = 0.75 + 0.25 * (ctx.time * 2.6).sin();
            ctx.glow(
                Vec2::new(x, mid_y),
                22.0 * px,
                look.glow.with_alpha(0.55 * pulse),
                1.4,
            );
            let size = 24.0 * px;
            ctx.icon(
                &m.icon,
                Rect::new(x - size * 0.5, mid_y - size * 0.5, size, size),
                Color::WHITE,
            );
            if off {
                let dir = if d < 0.0 { -1.0 } else { 1.0 };
                chevron(
                    ctx,
                    Vec2::new(x + dir * 19.0 * px, mid_y),
                    Vec2::new(dir, 0.0),
                    7.0 * px,
                    look.cardinal,
                );
            }
            if readout.as_ref().is_none_or(|r| dist < r.1) {
                readout = Some((x, dist, rise));
            }
        } else {
            let size = 17.0 * px;
            ctx.faded(0.75 * fade(x).max(0.3), |ctx| {
                ctx.icon(
                    &m.icon,
                    Rect::new(x - size * 0.5, mid_y - size * 0.5, size, size),
                    m.color.lerp(Color::WHITE, 0.3),
                );
            });
        }
    }

    // The middle: a brass notch pointing down into the strip.
    chevron(
        ctx,
        Vec2::new(cx, top + 5.0 * px),
        Vec2::new(0.0, 1.0),
        7.0 * px,
        look.notch,
    );
    ctx.line(
        Vec2::new(cx, top + 5.0 * px),
        Vec2::new(cx, top + strip_h - 3.0 * px),
        1.0 * px,
        look.notch.with_alpha(0.55),
        0.0,
    );

    // Under the strip: the tracked target's distance (and whether it is above or below), or
    // the name of the place ahead.
    let below = top + strip_h + 4.0 * px;
    if let Some((x, dist, rise)) = readout {
        let x = x.clamp(r.x + 40.0 * px, r.x + r.w - 40.0 * px);
        let t = words(
            ctx,
            &format_distance(dist),
            15.0,
            700,
            look.cardinal,
            Some(look.readout_font),
            false,
            Vec2::new(x, below),
            Vec2::new(0.5, 0.0),
        );
        if rise.abs() > 3.0 {
            let up = rise > 0.0;
            chevron(
                ctx,
                Vec2::new(
                    t.x + t.w + 9.0 * px,
                    t.y + t.h * 0.5 + if up { -4.0 } else { 4.0 } * px,
                ),
                Vec2::new(0.0, if up { -1.0 } else { 1.0 }),
                6.0 * px,
                look.cardinal,
            );
        }
    } else if let Some((_, name, x)) = named {
        words(
            ctx,
            &name,
            14.0,
            600,
            look.inter,
            Some(look.readout_font),
            look.readout_italic,
            Vec2::new(x, below),
            Vec2::new(0.5, 0.0),
        );
    }
}

// ------------------------------------------------------------------------------------- map

/// Ink colors of the map.
pub(crate) mod ink {
    use crate::color::Color;
    pub fn line() -> Color {
        Color::hex(0x3b2814)
    }
    pub fn roof() -> Color {
        Color::hex(0xa8754a)
    }
    pub fn roof_dark() -> Color {
        Color::hex(0x6d4526)
    }
    pub fn path() -> Color {
        Color::hex(0xc8a978)
    }
    pub fn road() -> Color {
        Color::hex(0xd8bd8a)
    }
    pub fn field() -> Color {
        Color::hex(0x9c8a4c)
    }
    pub fn furrow() -> Color {
        Color::hex(0x5e5228)
    }
    pub fn water() -> Color {
        Color::hex(0x7fa5b4)
    }
    pub fn water_light() -> Color {
        Color::hex(0xb3cfd6)
    }
    pub fn water_dark() -> Color {
        Color::hex(0x41708a)
    }
    pub fn tree() -> Color {
        Color::hex(0x6c8446)
    }
    pub fn tree_light() -> Color {
        Color::hex(0x9bb36a)
    }
    pub fn tree_dark() -> Color {
        Color::hex(0x34462a)
    }
    pub fn stone() -> Color {
        Color::hex(0x928b7c)
    }
}

struct Frame {
    center: [f64; 2],
    mid: Vec2,
    scale: f32,
}

impl Frame {
    /// North (+Z) up, east (-X) right.
    fn at(&self, x: f64, z: f64) -> Vec2 {
        self.mid
            + Vec2::new(
                ((self.center[0] - x) as f32) * self.scale,
                ((self.center[1] - z) as f32) * self.scale,
            )
    }

    fn world(&self, p: Vec2) -> [f64; 2] {
        let d = (p - self.mid) / self.scale;
        [self.center[0] - d.x as f64, self.center[1] - d.y as f64]
    }
}

/// A line through `pts`, its joins rounded (a dashed one keeps its corners).
fn stroke(ctx: &mut DrawCtx, pts: &[Vec2], w: f32, color: Color, dash: f32) {
    for pair in pts.windows(2) {
        ctx.line(pair[0], pair[1], w, color, dash);
    }
    if dash == 0.0 && pts.len() > 2 {
        for p in &pts[1..pts.len() - 1] {
            disc(ctx, *p, w * 0.5, color, 0.0, Color::TRANSPARENT);
        }
    }
}

/// The trees as one inked canopy: each drawn as clumps, every tree's shadow first, then
/// every outline, then every crown over them, so trees that touch merge into a wood with one
/// edge; a lit top to the north-west and hatching to the south-east.
fn draw_trees(ctx: &mut DrawCtx, trees: &[&MapFeature], fr: &Frame) {
    let px = ctx.px;
    let mut lobes: Vec<(Vec2, f32, f32)> = Vec::new();
    for f in trees {
        let Shape::Dot { at, radius } = &f.shape else {
            continue;
        };
        let c = fr.at(at[0], at[1]);
        let r = (radius * fr.scale).max(2.0 * px);
        let h = hash2(at[0], at[1]);
        let a = h * std::f32::consts::TAU;
        lobes.push((c, r, h));
        lobes.push((c + Vec2::new(a.cos(), a.sin()) * r * 0.45, r * 0.72, h));
        lobes.push((
            c + Vec2::new((a + 2.3).cos(), (a + 2.3).sin()) * r * 0.42,
            r * 0.66,
            h,
        ));
    }
    for (c, r, _) in &lobes {
        disc(
            ctx,
            *c + Vec2::new(r * 0.32, r * 0.38),
            *r,
            Color::BLACK.with_alpha(0.1),
            0.0,
            Color::TRANSPARENT,
        );
    }
    let edge = (1.3 * px).max(0.0);
    for (c, r, _) in &lobes {
        disc(ctx, *c, r + edge, ink::tree_dark(), 0.0, Color::TRANSPARENT);
    }
    for (c, r, _) in &lobes {
        disc(ctx, *c, *r, ink::tree(), 0.0, Color::TRANSPARENT);
    }
    for (c, r, h) in &lobes {
        // Hatching in the south-east of each clump.
        if *r > 6.0 * px {
            let n = 3 + (r / (9.0 * px)) as i32;
            for i in 0..n {
                let t = (i as f32 + 0.5) / n as f32;
                let mid = *c
                    + Vec2::new(0.62, 0.62) * r * (0.25 + 0.5 * t)
                    + Vec2::new(-0.62, 0.62) * r * (t - 0.5) * 0.6;
                let d = Vec2::new(1.0, -1.0).normalize() * r * (0.16 + 0.06 * h);
                ctx.line(
                    mid - d,
                    mid + d,
                    1.0 * px,
                    ink::tree_dark().with_alpha(0.45),
                    0.0,
                );
            }
        }
        disc(
            ctx,
            *c - Vec2::splat(r * 0.25),
            r * 0.5,
            ink::tree_light().with_alpha(0.5),
            0.0,
            Color::TRANSPARENT,
        );
    }
}

/// A turned rectangle as one wide line (its x axis along the line).
fn slab(ctx: &mut DrawCtx, c: Vec2, axis: Vec2, half: Vec2, color: Color) {
    if half.x <= 0.0 || half.y <= 0.0 {
        return;
    }
    ctx.line(
        c - axis * half.x,
        c + axis * half.x,
        half.y * 2.0,
        color,
        0.0,
    );
}

fn draw_feature(ctx: &mut DrawCtx, f: &MapFeature, fr: &Frame) {
    let px = ctx.px;
    let s = fr.scale;
    match &f.shape {
        Shape::Box { center, half, yaw } => {
            let c = fr.at(center[0], center[1]);
            let axis = Vec2::new(yaw.cos(), -yaw.sin());
            let normal = Vec2::new(-axis.y, axis.x);
            let h = Vec2::new(half[0], half[1]) * s;
            match f.kind {
                FeatureKind::Building => {
                    // Drop shadow, eaves in dark ink, the roof, the ridge along the longer side.
                    slab(
                        ctx,
                        c + Vec2::splat(3.0 * px),
                        axis,
                        h,
                        Color::BLACK.with_alpha(0.22),
                    );
                    slab(ctx, c, axis, h, ink::line());
                    let edge = (1.6 * px).min(h.x.min(h.y) * 0.3);
                    slab(ctx, c, axis, h - Vec2::splat(edge), ink::roof());
                    // The roof's shaded half.
                    let (long, short, half_long, half_short) = if h.x >= h.y {
                        (axis, normal, h.x, h.y)
                    } else {
                        (normal, axis, h.y, h.x)
                    };
                    let shade_half = Vec2::new(half_long - edge, (half_short - edge) * 0.5);
                    slab(
                        ctx,
                        c + short * shade_half.y,
                        long,
                        shade_half,
                        ink::roof_dark().with_alpha(0.55),
                    );
                    // A hipped roof: the ridge along the longer side, hips to the corners.
                    let ridge = (half_long - half_short).max(0.0);
                    let (hl, hs) = (half_long - edge, half_short - edge);
                    for sl in [-1.0f32, 1.0] {
                        for ss in [-1.0f32, 1.0] {
                            ctx.line(
                                c + long * ridge * sl,
                                c + long * hl * sl + short * hs * ss,
                                1.0 * px,
                                ink::line().with_alpha(0.6),
                                0.0,
                            );
                        }
                    }
                    if ridge > 0.5 * px {
                        ctx.line(
                            c - long * ridge,
                            c + long * ridge,
                            1.5 * px,
                            ink::line(),
                            0.0,
                        );
                    }
                }
                FeatureKind::Field => {
                    slab(ctx, c, axis, h, ink::field().with_alpha(0.45));
                    let (long, short, half_long, half_short) = if h.x >= h.y {
                        (axis, normal, h.x, h.y)
                    } else {
                        (normal, axis, h.y, h.x)
                    };
                    let gap = (0.9 * s).max(3.0 * px);
                    let n = (half_short / gap).floor() as i32;
                    for i in -n..=n {
                        let o = short * (i as f32 * gap);
                        ctx.line(
                            c + o - long * half_long,
                            c + o + long * half_long,
                            (0.22 * s).clamp(0.8 * px, 2.0 * px),
                            ink::furrow().with_alpha(0.55),
                            0.0,
                        );
                    }
                    outline(
                        ctx,
                        c,
                        axis,
                        normal,
                        h,
                        1.0 * px,
                        ink::line().with_alpha(0.5),
                    );
                }
                FeatureKind::Path | FeatureKind::Road => {
                    // Inked edges along its sides, as the drawn roads have.
                    let edge = Colors::paper_top().lerp(ink::line(), 0.5);
                    let (long, hl, hs) = if h.x >= h.y {
                        (axis, h.x, h.y)
                    } else {
                        (normal, h.y, h.x)
                    };
                    slab(ctx, c, long, Vec2::new(hl, hs + 0.9 * px), edge);
                    slab(ctx, c, long, Vec2::new(hl, hs), ink::path());
                }
                FeatureKind::Water => {
                    slab(ctx, c, axis, h, ink::water_dark());
                    slab(ctx, c, axis, h - Vec2::splat(1.5 * px), ink::water());
                }
                FeatureKind::Well => {
                    let r = h.x.max(h.y);
                    disc(ctx, c, r, ink::stone(), 1.4 * px, ink::line());
                    disc(ctx, c, r * 0.55, ink::water_dark(), 0.0, Color::TRANSPARENT);
                }
                _ => {
                    slab(ctx, c, axis, h, ink::stone());
                    outline(ctx, c, axis, normal, h, 1.0 * px, ink::line());
                }
            }
        }
        Shape::Line { points, width } => {
            let pts: Vec<Vec2> = points.iter().map(|p| fr.at(p[0], p[1])).collect();
            let w = width * s;
            // Inked edges under an opaque fill (so the joins, rounded, leave no darker knots).
            let edge = |k: f32| Colors::paper_top().lerp(ink::line(), k);
            let (under, over, dash) = match f.kind {
                FeatureKind::Road => (
                    Some((w.max(2.0 * px) + 3.4 * px, edge(0.85))),
                    (w.max(2.0 * px), ink::road()),
                    0.0,
                ),
                FeatureKind::Path => (
                    Some((w.max(1.5 * px) + 1.8 * px, edge(0.5))),
                    (w.max(1.5 * px), ink::path()),
                    0.0,
                ),
                FeatureKind::Water => (
                    Some((w.max(2.0 * px) + 2.6 * px, ink::water_dark())),
                    (w.max(2.0 * px), ink::water()),
                    0.0,
                ),
                FeatureKind::Fence => (None, ((2.2 * px).max(w), ink::line()), 7.0 * px),
                FeatureKind::Wall => (
                    Some(((2.4 * px).max(w) + 2.0 * px, ink::line())),
                    ((2.4 * px).max(w), ink::stone()),
                    0.0,
                ),
                _ => (None, (w.max(1.0 * px), ink::line()), 0.0),
            };
            if let Some((uw, uc)) = under {
                stroke(ctx, &pts, uw, uc, 0.0);
            }
            stroke(ctx, &pts, over.0, over.1, dash);
            match f.kind {
                // Wheel ruts down a road, a current's line down a stream.
                FeatureKind::Road if w > 5.0 * px => {
                    stroke(ctx, &pts, 1.0 * px, ink::line().with_alpha(0.22), 5.0 * px);
                }
                FeatureKind::Water if w > 4.0 * px => {
                    stroke(ctx, &pts, (w * 0.18).max(1.0 * px), ink::water_light(), 0.0);
                }
                _ => {}
            }
            if f.kind == FeatureKind::Fence {
                // Posts at the corners.
                for p in &pts {
                    disc(ctx, *p, 2.6 * px, ink::line(), 0.0, Color::TRANSPARENT);
                }
            }
        }
        Shape::Dot { at, radius } => {
            let c = fr.at(at[0], at[1]);
            let r = (radius * s).max(2.0 * px);
            match f.kind {
                FeatureKind::Tree => {
                    // A crown of three overlapping clumps (turned by where it stands), its
                    // shadow cast south-east, a lit top to the north-west.
                    let h = hash2(at[0], at[1]);
                    let a = h * std::f32::consts::TAU;
                    let lobes = [
                        (Vec2::ZERO, 1.0),
                        (Vec2::new(a.cos(), a.sin()) * r * 0.45, 0.72),
                        (Vec2::new((a + 2.3).cos(), (a + 2.3).sin()) * r * 0.42, 0.66),
                    ];
                    for (o, k) in lobes {
                        disc(
                            ctx,
                            c + o + Vec2::new(r * 0.3, r * 0.35),
                            r * k,
                            Color::BLACK.with_alpha(0.13),
                            0.0,
                            Color::TRANSPARENT,
                        );
                    }
                    for (o, k) in lobes {
                        disc(ctx, c + o, r * k, ink::tree(), 1.1 * px, ink::tree_dark());
                    }
                    for (o, k) in lobes {
                        disc(
                            ctx,
                            c + o - Vec2::splat(r * k * 0.25),
                            r * k * 0.5,
                            ink::tree_light().with_alpha(0.55),
                            0.0,
                            Color::TRANSPARENT,
                        );
                    }
                }
                FeatureKind::Well => {
                    disc(ctx, c, r, ink::stone(), 1.4 * px, ink::line());
                    disc(ctx, c, r * 0.55, ink::water_dark(), 0.0, Color::TRANSPARENT);
                }
                FeatureKind::Water => {
                    disc(ctx, c, r, ink::water(), 1.5 * px, ink::water_dark());
                }
                _ => disc(ctx, c, r, ink::stone(), 1.0 * px, ink::line()),
            }
        }
    }
}

/// A steady 0..1 number from a place.
pub(crate) fn hash2(x: f64, z: f64) -> f32 {
    let h = (x * 12.9898 + z * 78.233).sin() * 43_758.545_3;
    h.fract().abs() as f32
}

/// Open grass: a green wash and tufts on a world grid (so they stay put when panning),
/// thinned when zoomed out.
fn draw_meadow(ctx: &mut DrawCtx, f: &MapFeature, fr: &Frame, lo: [f64; 2], hi: [f64; 2]) {
    let Shape::Box { center, half, yaw } = &f.shape else {
        return;
    };
    let px = ctx.px;
    let c = fr.at(center[0], center[1]);
    let axis = Vec2::new(yaw.cos(), -yaw.sin());
    let h = Vec2::new(half[0], half[1]) * fr.scale;
    slab(ctx, c, axis, h, Color::hex(0x9fb06a).with_alpha(0.22));
    let step = (34.0 * px / fr.scale).max(3.0) as f64;
    let (s, co) = (yaw.sin() as f64, yaw.cos() as f64);
    let mut x = (lo[0] / step).floor() * step;
    while x <= hi[0] {
        let mut z = (lo[1] / step).floor() * step;
        while z <= hi[1] {
            let j = hash2(x, z);
            let k = hash2(z + 3.1, x - 7.7);
            let (px_, pz) = (x + (j as f64 - 0.5) * step, z + (k as f64 - 0.5) * step);
            let (dx, dz) = (px_ - center[0], pz - center[1]);
            let (lx, lz) = (dx * co - dz * s, dx * s + dz * co);
            if lx.abs() <= half[0] as f64 && lz.abs() <= half[1] as f64 && j > 0.25 {
                let p = fr.at(px_, pz);
                let t = 4.0 * px * (0.7 + 0.6 * k);
                let col = Color::hex(0x5f7034).with_alpha(0.45);
                ctx.line(p, p + Vec2::new(-t * 0.45, -t), 1.0 * px, col, 0.0);
                ctx.line(p, p + Vec2::new(0.0, -t * 1.2), 1.0 * px, col, 0.0);
                ctx.line(p, p + Vec2::new(t * 0.45, -t), 1.0 * px, col, 0.0);
            }
            z += step;
        }
        x += step;
    }
}

pub(crate) fn outline(
    ctx: &mut DrawCtx,
    c: Vec2,
    axis: Vec2,
    normal: Vec2,
    h: Vec2,
    w: f32,
    color: Color,
) {
    let corners = [
        c - axis * h.x - normal * h.y,
        c + axis * h.x - normal * h.y,
        c + axis * h.x + normal * h.y,
        c - axis * h.x + normal * h.y,
    ];
    for i in 0..4 {
        ctx.line(corners[i], corners[(i + 1) % 4], w, color, 0.0);
    }
}

/// The features' names. Grounds (a lane, a yard, a compound) are named on the ground in
/// upright ink; a roof large enough on the sheet carries its name in cream, a smaller one in
/// ink under its eaves. Names that would run into one already written are left off, the
/// grounds first and then the larger roofs, so zooming in brings the small houses' names.
fn feature_labels(
    ctx: &mut DrawCtx,
    features: &[MapFeature],
    fr: &Frame,
    sheet: Rect,
    avoid: &[Rect],
) {
    let px = ctx.px;
    let mut named: Vec<(&MapFeature, f32)> = features
        .iter()
        .filter(|f| !f.label.is_empty())
        .map(|f| {
            let size = match &f.shape {
                Shape::Box { half, .. } => half[0] * half[1],
                Shape::Dot { radius, .. } => radius * radius,
                Shape::Line { .. } => 0.0,
            };
            let ground = if f.kind == FeatureKind::Building {
                0.0
            } else {
                1e6
            };
            (f, ground + size)
        })
        .collect();
    named.sort_by(|a, b| b.1.total_cmp(&a.1));
    // The markers, places and the player are drawn over the names: a name moves off them.
    let mut taken: Vec<Rect> = Vec::new();
    let inner = sheet.inflate(-24.0 * px);
    for (f, _) in named {
        let Some(m) = feature_middle(f) else {
            continue;
        };
        let c = fr.at(m[0], m[1]);
        if !inner.contains(c) {
            continue;
        }
        let building = f.kind == FeatureKind::Building;
        // Roofs in a book italic, grounds in the display serif (both faces exist in these
        // weights, so neither falls back to a sans).
        let (size, weight, italic, family) = if building {
            (14.0, 400, true, BOOK_FONT)
        } else {
            (15.0, 700, false, DISPLAY_FONT)
        };
        let spec = TextSpec {
            text: f.label.clone(),
            size: size * px,
            weight,
            italic,
            wrap: false,
            rich: false,
            family: Some(family.to_string()),
            ..Default::default()
        };
        let wh = ctx.measure(&spec);
        // Where it goes: on the roof when it fits there, else under it.
        let (at, anchor, on_roof, others) = match (&f.shape, building) {
            (Shape::Box { half, yaw, .. }, true) => {
                let axis = Vec2::new(yaw.cos(), -yaw.sin());
                let normal = Vec2::new(-axis.y, axis.x);
                let h = Vec2::new(half[0], half[1]) * fr.scale;
                // The roof's upright box on the sheet, and the widest level band through it.
                let ext = Vec2::new(
                    axis.x.abs() * h.x + normal.x.abs() * h.y,
                    axis.y.abs() * h.x + normal.y.abs() * h.y,
                );
                if h.x.min(h.y) < 4.0 * px {
                    // A speck at this zoom: no name yet.
                    continue;
                }
                // Fits when the name's corners all lie on the roof, inside its eaves.
                let fits = [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                    .iter()
                    .all(|(sx, sy)| {
                        let d = Vec2::new(sx * (wh.x * 0.5 + 3.0 * px), sy * wh.y * 0.45);
                        d.dot(axis).abs() <= h.x - 2.0 * px && d.dot(normal).abs() <= h.y - 2.0 * px
                    });
                let under = (
                    Vec2::new(c.x, c.y + ext.y + 3.0 * px),
                    Vec2::new(0.5, 0.0),
                    false,
                );
                let over = (
                    Vec2::new(c.x, c.y - ext.y - 3.0 * px),
                    Vec2::new(0.5, 1.0),
                    false,
                );
                if fits {
                    (c, Vec2::splat(0.5), true, vec![under, over])
                } else {
                    (under.0, under.1, under.2, vec![over])
                }
            }
            // A ground's name steps above a marker in its middle (the marker's objective
            // hangs below it), else below.
            _ => (
                c,
                Vec2::splat(0.5),
                false,
                vec![
                    (Vec2::new(c.x, c.y - 20.0 * px), Vec2::new(0.5, 1.0), false),
                    (Vec2::new(c.x, c.y + 20.0 * px), Vec2::new(0.5, 0.0), false),
                ],
            ),
        };
        let free = |at: Vec2, anchor: Vec2, taken: &[Rect]| {
            let bx = Rect::new(at.x - wh.x * anchor.x, at.y - wh.y * anchor.y, wh.x, wh.y);
            (inner.contains(Vec2::new(bx.x, bx.y))
                && inner.contains(Vec2::new(bx.x + bx.w, bx.y + bx.h))
                && !taken.iter().any(|t| !t.intersect(&bx).is_empty())
                && !avoid.iter().any(|t| !t.intersect(&bx).is_empty()))
            .then_some(bx)
        };
        // Where it was meant to go, else (when a marker or a name sits there) the next place
        // beside the roof or the ground's middle that is free.
        let found = std::iter::once((at, anchor, on_roof))
            .chain(others)
            .find_map(|(a, n, r)| free(a, n, &taken).map(|bx| (a, n, r, bx)));
        let Some((at, anchor, on_roof, bx)) = found else {
            continue;
        };
        taken.push(bx.inflate(2.0 * px));
        let ink_color = if on_roof {
            Colors::cream()
        } else {
            // A paper halo keeps an ink name readable over roofs, furrows and trees.
            let halo = Colors::paper_top().with_alpha(0.78);
            for d in [
                Vec2::new(-1.0, -1.0),
                Vec2::new(1.0, -1.0),
                Vec2::new(-1.0, 1.0),
                Vec2::new(1.0, 1.0),
                Vec2::new(0.0, 1.6),
            ] {
                ctx.text_spec(
                    &TextSpec {
                        color: halo,
                        ..spec.clone()
                    },
                    at + d * 1.3 * px,
                    anchor,
                );
            }
            ink::line()
        };
        ctx.text_spec(
            &TextSpec {
                color: ink_color,
                ..spec
            },
            at,
            anchor,
        );
    }
}

fn feature_middle(f: &MapFeature) -> Option<[f64; 2]> {
    match &f.shape {
        Shape::Box { center, .. } => Some(*center),
        Shape::Dot { at, .. } => Some(*at),
        Shape::Line { points, .. } => points.get(points.len() / 2).copied(),
    }
}

/// A round "nice" length near `m`: 1, 2 or 5 times a power of ten.
pub(crate) fn nice_length(m: f32) -> f32 {
    let p = 10f32.powf(m.max(0.01).log10().floor());
    let f = m / p;
    p * if f < 1.5 {
        1.0
    } else if f < 3.5 {
        2.0
    } else if f < 7.5 {
        5.0
    } else {
        10.0
    }
}

fn paint_local_map(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(view) = world.get::<LocalMapView>(e).cloned() else {
        return;
    };
    let tracked = if view.focus.is_empty() {
        tracked_title(world, &view.tracked)
    } else {
        view.focus.clone()
    };
    let marks = marker_points(world, &tracked);
    let focus = (!view.focus.is_empty())
        .then(|| {
            marks
                .iter()
                .find(|m| m.subtitle == view.focus)
                .map(|m| [m.at.x, m.at.z])
        })
        .flatten();
    let Some(map) = world.get_resource::<LocalMap>() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let span = if view.shown_span > 0.0 {
        view.shown_span
    } else {
        view.span_m
    }
    .max(1.0);
    let center = view
        .center
        .or(focus)
        .or_else(|| map.player.map(|p| [p.at.x, p.at.z]))
        .unwrap_or([0.0, 0.0]);
    let fr = Frame {
        center,
        mid: Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5),
        scale: r.w.min(r.h) / span,
    };

    // The sheet: parchment, darker toward its edges, with a few old stains.
    ctx.rect_fill(
        r,
        Fill::Linear {
            from: Colors::paper_top(),
            to: Colors::paper_bottom(),
            angle_deg: 90.0,
        },
        [6.0 * px; 4],
        0.0,
        Color::TRANSPARENT,
    );
    for (u, v, k) in [(0.18, 0.27, 0.22), (0.81, 0.68, 0.3), (0.62, 0.15, 0.16)] {
        ctx.glow(
            Vec2::new(r.x + r.w * u, r.y + r.h * v),
            r.w.min(r.h) * k,
            Color::hex(0x8a6a3a).with_alpha(0.1),
            0.8,
        );
    }
    // The paper's grain: short fibres laid every way, and a few foxing spots.
    for i in 0..700u32 {
        let fi = f64::from(i);
        let (u, v) = (hash2(fi, 1.7), hash2(2.3, fi));
        let a = hash2(fi, fi * 0.37 + 9.1) * std::f32::consts::PI;
        let len = (3.0 + 7.0 * hash2(fi * 1.3, 4.4)) * px;
        let p = Vec2::new(r.x + r.w * u, r.y + r.h * v);
        let d = Vec2::new(a.cos(), a.sin()) * len * 0.5;
        let dark = i % 3 != 0;
        let col = if dark {
            Color::hex(0x7a5a30).with_alpha(0.12 + 0.08 * hash2(fi, 0.5))
        } else {
            Color::hex(0xfff8e4).with_alpha(0.28)
        };
        ctx.line(p - d, p + d, 0.9 * px, col, 0.0);
    }
    for i in 0..14u32 {
        let fi = f64::from(i) + 50.0;
        let p = Vec2::new(r.x + r.w * hash2(fi, 3.3), r.y + r.h * hash2(7.1, fi));
        let rad = (2.0 + 5.0 * hash2(fi, fi)) * px;
        ctx.glow(p, rad * 2.2, Color::hex(0x8a5a2a).with_alpha(0.12), 1.0);
    }

    ctx.rect_fill(
        r,
        Fill::Radial {
            inner: Color::hex(0x7a5230).with_alpha(0.0),
            outer: Color::hex(0x7a5230).with_alpha(0.32),
        },
        [6.0 * px; 4],
        0.0,
        Color::TRANSPARENT,
    );
    ctx.with_clip(r, |ctx| {
        // A survey grid every 10 m (50 m stronger), thinned when zoomed out.
        let step = if span > 400.0 { 50.0 } else { 10.0 };
        // The sheet's corners in the world (east is -X, so take each axis's least and most).
        let (a, b) = (
            fr.world(Vec2::new(r.x, r.y)),
            fr.world(Vec2::new(r.x + r.w, r.y + r.h)),
        );
        let lo = [a[0].min(b[0]), a[1].min(b[1])];
        let hi = [a[0].max(b[0]), a[1].max(b[1])];
        let mut gx = (lo[0] / step).floor() * step;
        while gx <= hi[0] {
            let strong = (gx / (step * 5.0)).round() * step * 5.0 == gx;
            let x = fr.at(gx, 0.0).x;
            ctx.line(
                Vec2::new(x, r.y),
                Vec2::new(x, r.y + r.h),
                if strong { 1.1 } else { 0.8 } * px,
                ink::line().with_alpha(if strong { 0.13 } else { 0.06 }),
                0.0,
            );
            gx += step;
        }
        let mut gz = (lo[1] / step).floor() * step;
        while gz <= hi[1] {
            let strong = (gz / (step * 5.0)).round() * step * 5.0 == gz;
            let y = fr.at(0.0, gz).y;
            ctx.line(
                Vec2::new(r.x, y),
                Vec2::new(r.x + r.w, y),
                if strong { 1.1 } else { 0.8 } * px,
                ink::line().with_alpha(if strong { 0.13 } else { 0.06 }),
                0.0,
            );
            gz += step;
        }

        for f in map
            .features
            .iter()
            .filter(|f| f.kind == FeatureKind::Meadow)
        {
            draw_meadow(ctx, f, &fr, lo, hi);
        }
        // Ground first, then what stands on it, trees last.
        let order = [
            FeatureKind::Field,
            FeatureKind::Water,
            FeatureKind::Road,
            FeatureKind::Path,
            FeatureKind::Fence,
            FeatureKind::Wall,
            FeatureKind::Rock,
            FeatureKind::Well,
            FeatureKind::Building,
            FeatureKind::Tree,
        ];
        for kind in order {
            if kind == FeatureKind::Tree {
                let trees: Vec<&MapFeature> = map
                    .features
                    .iter()
                    .filter(|f| f.kind == kind && matches!(f.shape, Shape::Dot { .. }))
                    .collect();
                draw_trees(ctx, &trees, &fr);
                for f in map
                    .features
                    .iter()
                    .filter(|f| f.kind == kind && !matches!(f.shape, Shape::Dot { .. }))
                {
                    draw_feature(ctx, f, &fr);
                }
                continue;
            }
            for f in map.features.iter().filter(|f| f.kind == kind) {
                draw_feature(ctx, f, &fr);
            }
        }
        let mut avoid: Vec<Rect> = Vec::new();
        for p in map.places.iter().filter(|p| p.discovered) {
            let c = fr.at(p.at[0], p.at[1]);
            let rad = 15.0 * px;
            avoid.push(Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0));
            let wh = ctx.measure(&TextSpec {
                text: p.name.clone(),
                size: 17.0 * px,
                weight: 700,
                wrap: false,
                rich: false,
                family: Some(DISPLAY_FONT.to_string()),
                ..Default::default()
            });
            avoid.push(Rect::new(
                c.x - wh.x * 0.5,
                c.y + rad + 3.0 * px,
                wh.x,
                wh.y,
            ));
        }
        for m in &marks {
            let c = fr.at(m.at.x, m.at.z);
            let h = if m.tracked { 17.0 } else { 12.0 } * px;
            avoid.push(Rect::new(c.x - h, c.y - h, h * 2.0, h * 2.0));
        }
        if let Some(pl) = map.player {
            let c = fr.at(pl.at.x, pl.at.z);
            avoid.push(Rect::new(
                c.x - 16.0 * px,
                c.y - 16.0 * px,
                32.0 * px,
                32.0 * px,
            ));
        }
        feature_labels(ctx, &map.features, &fr, r, &avoid);

        // Named places: badges first, then each name under its badge, pushed down below
        // any badge or name already set that it would run into (two keepers side by side).
        // Text lies under the pictures, so a name steps round the other badges too.
        let mut labels: Vec<Rect> = Vec::new();
        for p in map.places.iter().filter(|p| p.discovered) {
            let c = fr.at(p.at[0], p.at[1]);
            let rad = 15.0 * px;
            labels.push(Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0));
            // A trade or a board (a gilt picture) sits in the minimap's own gilt badge, its
            // keeper's name smaller under it; other places in an inked disc on the paper.
            if p.icon.starts_with("gilt_") {
                crate::gilt::place_badge_as(ctx, c, rad * 0.9, &p.icon, p.rumoured);
            } else {
                disc(ctx, c, rad, Colors::paper_top(), 1.6 * px, ink::line());
                let s = rad * 1.4;
                ctx.icon(
                    &p.icon,
                    Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
                    Color::WHITE,
                );
            }
        }
        for p in map.places.iter().filter(|p| p.discovered) {
            let c = fr.at(p.at[0], p.at[1]);
            let rad = 15.0 * px;
            let gilt = p.icon.starts_with("gilt_");
            let (size, weight) = if gilt { (14.0, 600) } else { (17.0, 700) };
            let wh = ctx.measure(&TextSpec {
                text: p.name.clone(),
                size: size * px,
                weight,
                wrap: false,
                rich: false,
                family: Some(DISPLAY_FONT.to_string()),
                ..Default::default()
            });
            let mut at = Rect::new(c.x - wh.x * 0.5, c.y + rad + 3.0 * px, wh.x, wh.y);
            for _ in 0..6 {
                let Some(hit) = labels.iter().find(|l| overlaps(l, &at)) else {
                    break;
                };
                at.y = hit.y + hit.h + 1.0 * px;
            }
            labels.push(at);
            words(
                ctx,
                &p.name,
                size,
                weight,
                if p.rumoured {
                    Colors::ink().with_alpha(0.62)
                } else {
                    Colors::ink()
                },
                Some(DISPLAY_FONT),
                p.rumoured,
                Vec2::new(c.x, at.y),
                Vec2::new(0.5, 0.0),
            );
        }

        // The quests' markers: a gold diamond with its objective, pinned to the sheet's
        // edge when it lies beyond it.
        let inner = Rect::new(
            r.x + 30.0 * px,
            r.y + 30.0 * px,
            r.w - 60.0 * px,
            r.h - 60.0 * px,
        );
        let mut sorted = marks.clone();
        sorted.sort_by_key(|m| m.tracked);
        for m in &sorted {
            let p = fr.at(m.at.x, m.at.z);
            let inside = inner.contains(p);
            let c = if inside {
                p
            } else {
                let mid = fr.mid;
                let d = p - mid;
                let k = (d.x.abs() / (inner.w * 0.5)).max(d.y.abs() / (inner.h * 0.5));
                mid + d / k.max(1e-4)
            };
            let size = if m.tracked { 30.0 } else { 22.0 } * px;
            if m.tracked {
                let pulse = (ctx.time * 1.4).fract();
                ctx.ring(
                    c,
                    Vec2::splat(size * (0.6 + pulse * 0.9)),
                    2.0 * px,
                    Colors::brass_dark().with_alpha(0.8 * (1.0 - pulse)),
                    0.0,
                    std::f32::consts::TAU,
                    0.0,
                );
                ctx.glow(c, size * 1.2, Colors::brass().with_alpha(0.5), 1.3);
            }
            ctx.icon(
                &m.icon,
                Rect::new(c.x - size * 0.5, c.y - size * 0.5, size, size),
                if m.tracked {
                    Color::WHITE
                } else {
                    Color::WHITE.with_alpha(0.75)
                },
            );
            if !inside {
                let d = (p - fr.mid).normalize_or_zero();
                chevron(
                    ctx,
                    c + d * (size * 0.5 + 12.0 * px),
                    d,
                    9.0 * px,
                    ink::line(),
                );
            }
            // A mark with its own gilt picture (your horse) is named under it.
            if inside && !m.tracked && m.icon.starts_with("gilt_") && !m.title.is_empty() {
                words(
                    ctx,
                    &m.title,
                    14.0,
                    700,
                    Colors::ink(),
                    Some(DISPLAY_FONT),
                    true,
                    Vec2::new(c.x, c.y + size * 0.5 + 2.0 * px),
                    Vec2::new(0.5, 0.0),
                );
            }
            if m.tracked && !m.title.is_empty() {
                let spec = TextSpec {
                    text: m.title.clone(),
                    size: 15.0 * px,
                    weight: 700,
                    color: Colors::cream(),
                    wrap: false,
                    rich: false,
                    family: Some(BOOK_FONT.to_string()),
                    ..Default::default()
                };
                let sz = ctx.measure(&spec);
                let pad = Vec2::new(8.0, 4.0) * px;
                let mut at = Vec2::new(c.x - sz.x * 0.5, c.y + size * 0.5 + 6.0 * px);
                at.x = at.x.clamp(r.x + 8.0 * px, r.x + r.w - sz.x - 8.0 * px);
                if at.y + sz.y + pad.y * 2.0 > r.y + r.h - 8.0 * px {
                    at.y = c.y - size * 0.5 - 6.0 * px - sz.y - pad.y * 2.0;
                }
                let pill = Rect::new(at.x - pad.x, at.y, sz.x + pad.x * 2.0, sz.y + pad.y * 2.0);
                ctx.rect(
                    pill,
                    Colors::lacquer_bottom().with_alpha(0.9),
                    pill.h * 0.5,
                    1.0 * px,
                    Colors::brass().with_alpha(0.8),
                );
                ctx.label(&spec, Vec2::new(at.x, at.y + pad.y));
            }
        }

        // The player: a red arrow, the way they face, over a soft halo.
        if let Some(pl) = map.player {
            let c = fr.at(pl.at.x, pl.at.z);
            ctx.glow(c, 26.0 * px, Color::hex(0xfff3cc).with_alpha(0.55), 1.2);
            let s = 30.0 * px;
            ctx.icon_rotated(
                "map_arrow",
                Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
                Color::WHITE,
                pl.heading_deg.to_radians(),
            );
        }
    });

    if view.furniture {
        // The compass rose (top right) and the scale bar (bottom left).
        let rose = 110.0 * px;
        ctx.faded(0.85, |ctx| {
            ctx.icon(
                "map_rose",
                Rect::new(r.x + r.w - rose - 30.0 * px, r.y + 48.0 * px, rose, rose),
                Color::WHITE,
            );
        });
        words(
            ctx,
            "N",
            20.0,
            700,
            Color::hex(0x9b2a1e),
            Some(DISPLAY_CAPS_FONT),
            false,
            Vec2::new(r.x + r.w - rose * 0.5 - 30.0 * px, r.y + 46.0 * px),
            Vec2::new(0.5, 1.0),
        );
        let want = 160.0 * px / fr.scale;
        let len_m = nice_length(want);
        let len = len_m * fr.scale;
        let base = Vec2::new(r.x + 34.0 * px, r.y + r.h - 34.0 * px);
        let h = 7.0 * px;
        ctx.rect(
            Rect::new(
                base.x - 1.0 * px,
                base.y - h - 1.0 * px,
                len + 2.0 * px,
                h + 2.0 * px,
            ),
            ink::line(),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
        for i in 0..4 {
            if i % 2 == 1 {
                ctx.rect(
                    Rect::new(base.x + len * i as f32 / 4.0, base.y - h, len / 4.0, h),
                    Colors::paper_top(),
                    0.0,
                    0.0,
                    Color::TRANSPARENT,
                );
            }
        }
        for (t, text) in [(0.0, "0".to_string()), (1.0, format_distance(len_m as f64))] {
            words(
                ctx,
                &text,
                13.0,
                600,
                Colors::ink(),
                None,
                false,
                Vec2::new(base.x + len * t, base.y - h - 4.0 * px),
                Vec2::new(0.5, 1.0),
            );
        }
    }
    // A cartographer's border inside the sheet's edge: a strong rule, a hairline inside it,
    // and at each corner a knot of ink between them.
    for (inset, w, a) in [(11.0, 1.8, 0.75), (17.0, 0.8, 0.55)] {
        let b = r.inflate(-inset * px);
        outline(
            ctx,
            b.center(),
            Vec2::X,
            Vec2::Y,
            Vec2::new(b.w * 0.5, b.h * 0.5),
            w * px,
            ink::line().with_alpha(a),
        );
    }
    for (sx, sy) in [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let corner = Vec2::new(r.x + r.w * sx, r.y + r.h * sy);
        let inward = Vec2::new(1.0 - 2.0 * sx, 1.0 - 2.0 * sy);
        let c = corner + inward * 14.0 * px;
        let ink_c = ink::line().with_alpha(0.75);
        // A small diamond and two strokes running along the rules.
        let d = 4.5 * px;
        for (a, b) in [
            (Vec2::new(0.0, -d), Vec2::new(d, 0.0)),
            (Vec2::new(d, 0.0), Vec2::new(0.0, d)),
            (Vec2::new(0.0, d), Vec2::new(-d, 0.0)),
            (Vec2::new(-d, 0.0), Vec2::new(0.0, -d)),
        ] {
            ctx.line(c + a, c + b, 1.4 * px, ink_c, 0.0);
        }
        disc(ctx, c, 1.6 * px, ink_c, 0.0, Color::TRANSPARENT);
        for along in [Vec2::new(inward.x, 0.0), Vec2::new(0.0, inward.y)] {
            ctx.line(
                c + along * (d + 2.0 * px),
                c + along * (d + 26.0 * px),
                1.0 * px,
                ink_c,
                0.0,
            );
            disc(
                ctx,
                c + along * (d + 30.0 * px),
                1.4 * px,
                ink_c,
                0.0,
                Color::TRANSPARENT,
            );
        }
    }
}

// ---------------------------------------------------------------------------------- system

/// Zooms the map sheets with the wheel (or the triggers), pans them by dragging (or the right
/// stick), eases the zoom, and `Home` (or the right stick's click) brings it back to the player.
pub fn localmap_system(world: &mut World) {
    let mut q = world.query::<(Entity, &LocalMapView, &ComputedNode)>();
    let views: Vec<(Entity, Rect)> = q.iter(world).map(|(e, _, c)| (e, c.rect)).collect();
    if views.is_empty() {
        return;
    }
    let mouse = world.get_resource::<Mouse>().cloned().unwrap_or_default();
    let buttons = world.get_resource::<ButtonInput<MouseButton>>().cloned();
    let keys = world.get_resource::<ButtonInput<KeyCode>>().cloned();
    let pads = world.get_resource::<Gamepads>().cloned();
    let pad_buttons = world.get_resource::<ButtonInput<GamepadButton>>().cloned();
    let hit = world.get_resource::<UiInputState>().and_then(|s| s.hit);
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let player = world
        .get_resource::<LocalMap>()
        .and_then(|m| m.player)
        .map(|p| [p.at.x, p.at.z])
        .unwrap_or([0.0, 0.0]);
    for (e, rect) in views {
        let over = hit == Some(e);
        let Some(mut v) = world.get_mut::<LocalMapView>(e) else {
            continue;
        };
        let scale = rect.w.min(rect.h) / v.shown_span.max(1.0);
        if over && mouse.scroll.y.abs() > 0.0 {
            v.span_m *= 0.85f32.powf(mouse.scroll.y.clamp(-4.0, 4.0));
        }
        if let Some(pads) = &pads {
            let zoom =
                pads.any_axis(GamepadAxis::LeftTrigger) - pads.any_axis(GamepadAxis::RightTrigger);
            if zoom.abs() > 0.1 {
                v.span_m *= 1.0 + zoom * dt * 1.6;
            }
            let rx = pads.any_axis(GamepadAxis::RightStickX);
            let ry = pads.any_axis(GamepadAxis::RightStickY);
            if rx.abs() > 0.15 || ry.abs() > 0.15 {
                let c = v.center.unwrap_or(player);
                let k = v.shown_span as f64 * 0.8 * dt as f64;
                v.center = Some([c[0] - rx as f64 * k, c[1] + ry as f64 * k]);
            }
        }
        if let Some(k) = &keys {
            if k.pressed(KeyCode::Equal) || k.pressed(KeyCode::NumpadAdd) {
                v.span_m *= 1.0 - dt * 1.5;
            }
            if k.pressed(KeyCode::Minus) || k.pressed(KeyCode::NumpadSubtract) {
                v.span_m *= 1.0 + dt * 1.5;
            }
            if k.just_pressed(KeyCode::Home) {
                v.center = None;
            }
        }
        if pad_buttons
            .as_ref()
            .is_some_and(|b| b.just_pressed(GamepadButton::RightStick))
        {
            v.center = None;
        }
        let [lo, hi] = v.span_range;
        v.span_m = v.span_m.clamp(lo.min(hi), hi.max(lo));
        if let Some(b) = &buttons {
            if b.just_pressed(MouseButton::Left)
                && over
                && let Some(p) = mouse.position
            {
                let c = v.center.unwrap_or(player);
                v.drag = Some((p, c));
            }
            if !b.pressed(MouseButton::Left) {
                v.drag = None;
            }
        }
        if let (Some((from, c)), Some(p)) = (v.drag, mouse.position)
            && scale > 0.0
        {
            let d = (p - from) / scale;
            if d.length() > 0.5 || v.center.is_some() {
                // The sheet's x runs west to east (-X), its y south (-Z).
                v.center = Some([c[0] + d.x as f64, c[1] + d.y as f64]);
            }
        }
        let target = v.span_m;
        v.shown_span = if v.shown_span <= 0.0 || (v.shown_span - target).abs() < 0.05 {
            target
        } else {
            v.shown_span + (target - v.shown_span) * (dt * 12.0).min(1.0)
        };
    }
}

/// Whether two boxes share any area.
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_run_clockwise_from_north() {
        let o = DVec3::ZERO;
        // The engine's compass: north +Z, east -X.
        assert!((bearing(o, DVec3::new(0.0, 0.0, 10.0)) - 0.0).abs() < 1e-3);
        assert!((bearing(o, DVec3::new(-10.0, 0.0, 0.0)) - 90.0).abs() < 1e-3);
        assert!((bearing(o, DVec3::new(0.0, 0.0, -10.0)) - 180.0).abs() < 1e-3);
        assert!((bearing(o, DVec3::new(10.0, 0.0, 0.0)) - 270.0).abs() < 1e-3);
    }

    #[test]
    fn scale_bars_have_round_lengths() {
        assert_eq!(nice_length(13.0), 10.0);
        assert_eq!(nice_length(23.0), 20.0);
        assert_eq!(nice_length(40.0), 50.0);
        assert_eq!(nice_length(80.0), 100.0);
    }

    #[test]
    fn features_read_from_json() {
        let f: MapFeature = serde_json::from_value(serde_json::json!({
            "kind": "building",
            "shape": {"shape": "box", "center": [1.0, 2.0], "half": [4.0, 3.0], "yaw": 0.0},
            "label": "Farmhouse"
        }))
        .unwrap();
        assert_eq!(f.kind, FeatureKind::Building);
        assert_eq!(f.label, "Farmhouse");
    }
}
