//! Light on you: how much light falls on the player's body where it stands, measured from what
//! actually lights the world: the sun and the moon (their lights' lux at the ground, unless
//! something stands between the body and them), the open sky (outdoors, or through a room's
//! open doors and windows), and every lamp, candle and fire near enough (its lumens over the
//! distance squared, a tenth of it round a corner). The lux becomes a visibility, 0 in the dark
//! to 1 in a lit room or by day ([`visibility`]), which the pockets read and the sneak eye
//! shows: crouched, an eye at the middle of the screen, shut in the dark, half open in shadow,
//! wide and gold in the light, a bar under it for the light itself. This is Thief's light gem,
//! measured as Splinter Cell measured it, at the body rather than painted on the map.
//!
//! The measure is written on the player's body as [`LightOnBody`], the engine's contract that
//! the guards' eyes read: seen sooner in the light, later in the dark. What is worn and what
//! grows round you go into it too ([`crate::seen`]: a dark coat hides, mail catches a lamp, tall
//! grass hides the crouched from the side), and the eye says which, on a line of its own.
//!
//! Under the light bar the eye has a sound bar: how far your footsteps carry now (the rules'
//! [`Loudness`]), bright for what is heard and faint for what the rain, a crowd or a mill wheel
//! covers, with the floor and the metres under it ("BOARDS · 6 M").

use engine::prelude::*;
use engine::render::{DirectionalLight, PointLight};
use engine::world::interior::Indoors;
use engine::world::physics::{PhysicsQueries, QueryFilter};
use engine::world::{LightOnBody, MoveIntent};
use engine_rpg::stealth::{Gait, Loudness};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::icons::IconLibrary;
use engine_ui::node::{Icon, Node, Screen};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Fill, Pick, Val};
use engine_ui::text::BOOK_FONT;
use engine_weather::{MoonLight, SunLight};
use serde_json::{Value, json};

use crate::flow::hero;

/// The eye's screen (not modal: it sits over play).
pub const EYE_SCREEN: &str = "rpg_eye";

/// The light on the player's body, measured each few frames.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct LightOnYou {
    /// Illuminance at the body, lux.
    pub lux: f32,
    /// 0 (dark) .. 1 (a lit room, day), from the light alone.
    pub visibility: f32,
    /// Of the lux: the sun and moon direct, the sky, the lamps.
    pub direct: f32,
    pub sky: f32,
    pub lamps: f32,
    /// How much the clothes scale the light, their shine by lamplight in it ([`crate::seen`]).
    pub look: f32,
    /// The light with the clothes in it, as visibility (what someone near sees by).
    pub lit: f32,
    /// How much of the body the ground's cover hides from the side, 0..1, and what grows there.
    pub cover: f32,
    pub cover_kind: engine::world::CoverKind,
    /// The light, the clothes and the cover from the side, as visibility: what the eye shows
    /// and the watch's eyes go by.
    pub seen: f32,
    /// What helps or gives the body away, in words, if anything does.
    pub words: Option<&'static str>,
    /// Seconds to the next measure.
    next: f32,
}

impl Default for LightOnYou {
    fn default() -> Self {
        Self {
            lux: 0.0,
            visibility: 0.0,
            direct: 0.0,
            sky: 0.0,
            lamps: 0.0,
            look: 1.0,
            lit: 0.0,
            cover: 0.0,
            cover_kind: engine::world::CoverKind::Bare,
            seen: 0.0,
            words: None,
            next: 0.0,
        }
    }
}

/// Lux as visibility, as the guards judge it (the [`LightOnBody`] contract): a moonless night
/// (0.1 lx) is nothing, a full moon (0.3) a little, a candle at arm's length (1 lx) a third, a
/// lantern a pace off (10 lx) two thirds, a lamp-lit room (100 lx) and anything brighter all of
/// it. Eyes see light by its logarithm.
pub fn visibility(lux: f32) -> f32 {
    LightOnBody { lux }.visibility()
}

/// The light on `who` as visibility, their clothes in it (the measure, or the sun's height
/// alone before one).
pub fn light_on(world: &World, _who: Entity) -> f32 {
    world.get_resource::<LightOnYou>().map_or(0.5, |l| l.lit)
}

/// Where light is measured on a body: its chest, lower when crouched.
fn body_point(world: &World, e: Entity) -> Option<DVec3> {
    let t = world
        .get::<GlobalTransform>(e)
        .map(|g| g.translation())
        .or_else(|| world.get::<Transform>(e).map(|t| t.translation))?;
    let crouch = world.get::<MoveIntent>(e).is_some_and(|m| m.crouch);
    Some(t + DVec3::Y * if crouch { 0.75 } else { 1.15 })
}

/// The share of open sky a point gets: all of it outdoors; indoors, what comes through the
/// room's open doors and windows, by their size and how far off they are.
fn sky_share(indoors: Option<&Indoors>, p: DVec3) -> f32 {
    let Some(indoors) = indoors else {
        return 1.0;
    };
    if !indoors.sheltered(p) {
        return 1.0;
    }
    let Some(room) = indoors.room_at(p) else {
        return 0.0;
    };
    let mut share = 0.0;
    for e in indoors.portals_of(&room.name) {
        let other = if e.portal.front == room.name {
            &e.portal.back
        } else {
            &e.portal.front
        };
        // Only openings onto the outside (or an outdoor room) let the sky in.
        let outside = other.is_empty() || indoors.room(other).is_some_and(|r| !r.indoor);
        if !outside {
            continue;
        }
        let area = 4.0 * e.axis_x.length() * e.axis_y.length();
        let d = (e.center.distance(p) as f32).max(0.6);
        // A window or door seen as a patch of sky: its solid angle over a hemisphere's.
        share += e.portal.light() * area / (std::f32::consts::TAU * d * d);
    }
    share.min(0.6)
}

/// Measures the light on the player (`Update`, a few times a second).
pub fn measure(world: &mut World) {
    let dt = world.resource::<Time>().real_delta_secs();
    let mut now = world
        .get_resource::<LightOnYou>()
        .copied()
        .unwrap_or_default();
    now.next -= dt;
    if now.next > 0.0 {
        world.insert_resource(now);
        return;
    }
    now.next = 0.1;
    let Some(h) = hero(world) else {
        world.insert_resource(now);
        return;
    };
    let Some(p) = body_point(world, h) else {
        return;
    };
    let (direct, sky, lamps) = lux_at(world, p, h);
    now.direct = direct;
    now.sky = sky;
    now.lamps = lamps;
    now.lux = direct + sky + lamps;
    now.visibility = visibility(now.lux);
    // The clothes (a lamp catching mail), and the ground's cover from the side (seen.rs).
    let look = crate::seen::look_of(world, h);
    let glint = crate::seen::glint(&look, lamps, now.lux);
    now.look = look.factor * (1.0 + glint);
    now.lit = visibility(now.lux * now.look);
    let (cover, kind) = crate::seen::feet_of(world, h)
        .map_or((0.0, engine::world::CoverKind::Bare), |feet| {
            crate::seen::cover_at(world, feet, crate::seen::eye_m(world, h))
        });
    now.cover = cover;
    now.cover_kind = kind;
    now.seen = now.lit * (1.0 - crate::seen::COVER_HIDES * cover);
    now.words = crate::seen::words(&look, glint, cover, kind);
    world.insert_resource(now);
    // For the guards' eyes: the light as it shows on what is worn, less what the cover hides.
    let worn = now.lux * now.look;
    let lit = LightOnBody {
        lux: if now.cover > 0.0 {
            crate::seen::lux_of(now.seen, worn)
        } else {
            worn
        },
    };
    if world.get::<LightOnBody>(h) != Some(&lit) {
        world.entity_mut(h).insert(lit);
    }
}

/// The light at `p`, lux from the sun and the moon (unless something stands in the way), the
/// open sky (by the share a room lets in) and the lamps near (a tenth round a corner):
/// (direct, sky, lamps). `but` is left out of the sight lines (the body measured).
pub fn lux_at(world: &mut World, p: DVec3, but: Entity) -> (f32, f32, f32) {
    let physics = world.get_resource::<PhysicsQueries>().map(|q| q.0.clone());
    let filter = QueryFilter::excluding(but);
    let blocked = |from: DVec3, dir: Vec3, dist: f32| -> bool {
        physics
            .as_ref()
            .is_some_and(|q| q.raycast(from, dir, dist, &filter).is_some())
    };
    // The sun and the moon: their light at the ground, if nothing stands in the way; the sky
    // round them lights the shade too (about an eighth of a clear sun).
    let mut direct = 0.0;
    let mut sky_lux = 0.0;
    let mut q = world.query::<(
        &DirectionalLight,
        &GlobalTransform,
        Has<SunLight>,
        Has<MoonLight>,
    )>();
    let lights: Vec<(f32, Vec3, bool)> = q
        .iter(world)
        .filter(|(_, _, sun, moon)| *sun || *moon)
        .map(|(l, g, sun, _)| {
            let toward = (g.rotation() * Vec3::Z).normalize_or_zero();
            (l.illuminance, toward, sun)
        })
        .collect();
    for (lux, toward, sun) in lights {
        if lux <= 0.0 || toward.y <= 0.0 {
            continue;
        }
        sky_lux += lux * if sun { 0.12 } else { 0.2 };
        if !blocked(p, toward, 400.0) {
            direct += lux * 0.75;
        }
    }
    let share = sky_share(world.get_resource::<Indoors>(), p);
    let sky = sky_lux * share;
    // The lamps: lumens over the sphere at that distance, fading out at their range; round a
    // corner a tenth (what the walls throw back).
    let mut q = world.query::<(&PointLight, &GlobalTransform)>();
    let mut near: Vec<(f32, DVec3, f32)> = q
        .iter(world)
        .filter(|(l, _)| l.intensity_lm > 0.0)
        .filter_map(|(l, g)| {
            let at = g.translation();
            let d = at.distance(p) as f32;
            (d < l.range.max(0.5)).then_some((d, at, l.intensity_lm * falloff(d, l.range)))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lamps = 0.0;
    for (d, at, lm) in near.into_iter().take(16) {
        let d = d.max(0.3);
        let lux = lm / (4.0 * std::f32::consts::PI * d * d);
        let dir = ((at - p) / f64::from(d)).as_vec3();
        let seen = !blocked(p, dir, (d - 0.3).max(0.0));
        lamps += lux * if seen { 1.0 } else { 0.1 };
    }
    (direct, sky, lamps)
}

/// A light's fade toward its range (the renderer's windowing, so the measure agrees with what
/// is drawn).
fn falloff(d: f32, range: f32) -> f32 {
    if range <= 0.0 {
        return 1.0;
    }
    let x = (d / range).clamp(0.0, 1.0);
    let w = (1.0 - x.powi(4)).max(0.0);
    w * w
}

// --------------------------------------------------------------------------------- the eye

/// The eye, open and shut: single-colour glyphs tinted by the light.
const EYE_OPEN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 36"><path d="M2 18 C14 3 50 3 62 18 C50 33 14 33 2 18 Z" fill="none" stroke="#fff" stroke-width="3.2" stroke-linejoin="round"/><circle cx="32" cy="18" r="10" fill="#fff"/><circle cx="32" cy="18" r="4.2" fill="#000" fill-opacity="0.75"/><path d="M10 7 L6 2 M20 3.5 L18 -1 M32 2.5 L32 -2 M44 3.5 L46 -1 M54 7 L58 2" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const EYE_HALF: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 36"><path d="M2 20 C14 12 50 12 62 20 C50 32 14 32 2 20 Z" fill="none" stroke="#fff" stroke-width="3.2" stroke-linejoin="round"/><path d="M23 15.5 C28 14.4 36 14.4 41 15.5 A10 10 0 0 1 23 15.5 Z" fill="#fff"/><path d="M2 20 C14 12 50 12 62 20" fill="none" stroke="#fff" stroke-width="4.5" stroke-linecap="round"/></svg>"##;
const EYE_SHUT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 36"><path d="M2 16 C14 30 50 30 62 16" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round"/><path d="M12 24 L8 30 M22 27.5 L20 33 M32 28.5 L32 34 M42 27.5 L44 33 M52 24 L56 30" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/></svg>"##;

fn eye_icon(v: f32) -> &'static str {
    if v < 0.3 {
        "ui_rpg_eye_shut"
    } else if v < 0.6 {
        "ui_rpg_eye_half"
    } else {
        "ui_rpg_eye_open"
    }
}

fn eye_color(v: f32) -> Color {
    Color::hex(0x575c69).lerp(Color::hex(0xf2d27a), v.clamp(0.0, 1.0))
}

/// How far the sound bar fills for a step heard `m` metres off: a square root, so the quiet end
/// (a creep at 1 m against a walk at 5) reads, full at [`SOUND_FULL_M`].
pub fn sound_fill(m: f32) -> f32 {
    (m.max(0.0) / SOUND_FULL_M).sqrt().min(1.0)
}

/// Footsteps heard this far fill the sound bar, m.
pub const SOUND_FULL_M: f32 = 24.0;

fn sound_color(f: f32) -> Color {
    Color::hex(0x8fb4d9).lerp(Color::hex(0xe0744a), f.clamp(0.0, 1.0))
}

/// What the sound bar's line says: the floor and how far a step is heard.
pub fn sound_words(l: &Loudness) -> String {
    if l.gait == Gait::Still {
        return format!("{}  \u{b7}  still", l.floor.label()).to_uppercase();
    }
    let m = l.reach_m;
    let heard = if m < 1.0 {
        "unheard".to_string()
    } else {
        format!("{:.0} m", m)
    };
    let covered = if l.cover >= 0.15 {
        "  \u{b7}  covered"
    } else {
        ""
    };
    format!("{}  \u{b7}  {heard}{covered}", l.floor.label()).to_uppercase()
}

/// `rpg_eye {}`: the sneak eye over play.
pub fn build_eye(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let v = world.get_resource::<LightOnYou>().map_or(0.0, |l| l.seen);
    let eye = El::new()
        .id("rpg_eye")
        .class("col")
        .with_style(|s| {
            s.align_items(Align::Center)
                .gap(5.0)
                .padding([8.0, 14.0, 9.0, 14.0])
                .radius(Corners::all(22.0))
                .background(Fill::Radial {
                    inner: Color::hexa(0x0a0806a0),
                    outer: Color::hexa(0x0a080600),
                })
                .opacity(0.0)
                .transition(0.25)
        })
        .child(
            El::icon(eye_icon(v))
                .id("rpg_eye_icon")
                .icon_tint(eye_color(v))
                .with_style(|s| s.size(66.0, 37.0))
                .pick_ignore(),
        )
        .child(
            El::new()
                .with_style(|s| {
                    s.size(70.0, 4.0)
                        .radius(Corners::all(2.0))
                        .background(Color::hexa(0xffffff1c))
                })
                .child(
                    El::new()
                        .id("rpg_eye_bar")
                        .with_style(move |s| {
                            s.size(70.0 * v.max(0.03), 4.0)
                                .radius(Corners::all(2.0))
                                .background(Fill::Linear {
                                    from: Color::hex(0x6b6f78),
                                    to: Color::hex(0xf2d27a),
                                    angle_deg: 0.0,
                                })
                        })
                        .pick_ignore(),
                )
                .pick_ignore(),
        )
        .child(
            El::new()
                .with_style(|s| {
                    s.size(70.0, 3.0)
                        .radius(Corners::all(1.5))
                        .background(Color::hexa(0xffffff14))
                })
                .child(
                    El::new()
                        .id("rpg_eye_covered")
                        .with_style(|s| {
                            s.position(engine_ui::style::Position::Absolute)
                                .left(0.0)
                                .top(0.0)
                                .size(0.0, 3.0)
                                .radius(Corners::all(1.5))
                                .background(Color::hexa(0x8fb4d940))
                        })
                        .pick_ignore(),
                )
                .child(
                    El::new()
                        .id("rpg_eye_sound")
                        .with_style(|s| {
                            s.position(engine_ui::style::Position::Absolute)
                                .left(0.0)
                                .top(0.0)
                                .size(0.0, 3.0)
                                .radius(Corners::all(1.5))
                                .background(sound_color(0.0))
                        })
                        .pick_ignore(),
                )
                .pick_ignore(),
        )
        .child(
            El::text("")
                .id("rpg_eye_words")
                .text_style(|t| t.nowrap().caps(0.18).shadow())
                .with_style(|s| {
                    s.font_size(11.0)
                        .font_family(BOOK_FONT)
                        .color(Color::hexa(0xd9ccaacc))
                })
                .pick_ignore(),
        )
        .child(
            El::text("")
                .id("rpg_eye_hid")
                .text_style(|t| t.nowrap().caps(0.18).shadow())
                .with_style(|s| {
                    s.font_size(11.0)
                        .font_family(BOOK_FONT)
                        .color(Color::hexa(0xf2d27acc))
                })
                .pick_ignore(),
        )
        .pick_ignore();
    let layer = El::new()
        .with_style(|s| {
            s.position(engine_ui::style::Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(Val::Percent(52.0))
                .row()
                .justify(engine_ui::style::Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(eye);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: EYE_SCREEN.into(),
            modal: false,
            layer: 4,
            closable: false,
            ..Default::default()
        },
        &El::new()
            .with_style(|s| s.fill_parent().pick(Pick::Ignore))
            .child(layer),
    )?;
    sp.root.ok_or_else(|| "the eye is empty".into())
}

/// Crouched in play, the eye shows the light on you (`Update`).
pub fn eye(world: &mut World) {
    let playing = *world.resource::<crate::Phase>() == crate::Phase::Play;
    let Some(h) = hero(world).filter(|_| playing) else {
        return;
    };
    if !world.contains_resource::<ScreenRegistry>() {
        return;
    }
    let root = match screens::find_screen(world, EYE_SCREEN) {
        Some(r) => r,
        None => match screens::show(world, EYE_SCREEN, &json!({})) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("eye: {e}");
                return;
            }
        },
    };
    let crouched = world.get::<MoveIntent>(h).is_some_and(|m| m.crouch);
    let shown = crouched && !crate::flow::menu_open(world);
    let (v, hid) = world
        .get_resource::<LightOnYou>()
        .map_or((0.0, None), |l| (l.seen, l.words));
    let find = |world: &World, id: &str| screens::find_in(world, root, id);
    if let Some(e) = find(world, "rpg_eye")
        && let Some(mut n) = world.get_mut::<Node>(e)
    {
        let want = if shown { 1.0 } else { 0.0 };
        if n.style.opacity != Some(want) {
            n.style.opacity = Some(want);
        }
    }
    if !shown {
        return;
    }
    if let Some(e) = find(world, "rpg_eye_icon")
        && let Some(mut i) = world.get_mut::<Icon>(e)
    {
        let name = eye_icon(v);
        if i.name != name {
            i.name = name.into();
        }
        let tint = Some(eye_color(v));
        if i.tint != tint {
            i.tint = tint;
        }
    }
    if let Some(e) = find(world, "rpg_eye_bar")
        && let Some(mut n) = world.get_mut::<Node>(e)
    {
        let w = Some(Val::Px(70.0 * v.max(0.03)));
        if n.style.width != w {
            n.style.width = w;
        }
    }
    let loud = world.get::<Loudness>(h).copied().unwrap_or_default();
    let heard = sound_fill(loud.reach_m);
    let raw = sound_fill(loud.raw_m);
    for (id, f, colour) in [
        ("rpg_eye_covered", raw, None),
        ("rpg_eye_sound", heard, Some(sound_color(heard))),
    ] {
        if let Some(e) = find(world, id)
            && let Some(mut n) = world.get_mut::<Node>(e)
        {
            let w = Some(Val::Px(70.0 * f));
            if n.style.width != w {
                n.style.width = w;
            }
            if let Some(c) = colour {
                let fill = Some(Fill::Solid(c));
                if n.style.background != fill {
                    n.style.background = fill;
                }
            }
        }
    }
    if let Some(e) = find(world, "rpg_eye_words")
        && let Some(mut t) = world.get_mut::<engine_ui::node::Text>(e)
    {
        let words = sound_words(&loud);
        if t.text != words {
            t.text = words;
        }
    }
    if let Some(e) = find(world, "rpg_eye_hid")
        && let Some(mut t) = world.get_mut::<engine_ui::node::Text>(e)
    {
        let words = hid.unwrap_or_default().to_uppercase();
        if t.text != words {
            t.text = words;
        }
    }
}

/// The measure, the eye and its glyphs.
pub fn register(app: &mut App) {
    if let Some(mut icons) = app.world.get_resource_mut::<IconLibrary>() {
        for (name, svg) in [
            ("ui_rpg_eye_open", EYE_OPEN),
            ("ui_rpg_eye_half", EYE_HALF),
            ("ui_rpg_eye_shut", EYE_SHUT),
        ] {
            if let Err(e) = icons.add(name, svg) {
                tracing::warn!("eye glyph {name}: {e}");
            }
        }
    }
    app.world.resource_mut::<ScreenRegistry>().add(
        EYE_SCREEN,
        "The sneak eye: the light on you while crouched.",
        "{}",
        build_eye,
    );
    app.init_resource::<LightOnYou>()
        .add_systems(Update, (measure, eye).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_reads_light_as_eyes_do() {
        assert_eq!(visibility(0.0), 0.0);
        assert!(visibility(0.3) < 0.3, "a full moon: {}", visibility(0.3));
        let candle = visibility(1.0);
        assert!(
            (0.3..0.4).contains(&candle),
            "a candle at arm's length: {candle}"
        );
        assert!(visibility(8.0) > 0.6, "a lantern a pace off: open");
        assert_eq!(visibility(100.0), 1.0, "a lamp-lit room");
        assert_eq!(eye_icon(visibility(0.15)), "ui_rpg_eye_shut");
        assert_eq!(eye_icon(visibility(2.0)), "ui_rpg_eye_half");
        assert_eq!(eye_icon(visibility(8.0)), "ui_rpg_eye_open");
        assert!(falloff(0.0, 10.0) == 1.0 && falloff(10.0, 10.0) == 0.0);
    }

    #[test]
    fn the_sound_bar_reads_the_quiet_end_and_names_the_floor() {
        use engine_rpg::stealth::Floor;
        assert_eq!(sound_fill(0.0), 0.0);
        assert_eq!(sound_fill(SOUND_FULL_M * 2.0), 1.0);
        // A creep at 1 m shows; a walk at 5 m is under half.
        assert!(sound_fill(1.0) > 0.15 && sound_fill(5.0) < 0.5);
        let l = Loudness {
            reach_m: 6.2,
            raw_m: 6.2,
            gait: Gait::Walking,
            floor: Floor::Boards,
            ..Default::default()
        };
        assert_eq!(sound_words(&l), "BOARDS  \u{b7}  6 M");
        let rain = Loudness { cover: 0.3, ..l };
        assert!(sound_words(&rain).ends_with("COVERED"));
        let still = Loudness {
            gait: Gait::Still,
            ..l
        };
        assert_eq!(sound_words(&still), "BOARDS  \u{b7}  STILL");
    }
}
