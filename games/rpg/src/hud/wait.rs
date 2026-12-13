//! The wait and sleep screen (`rpg_wait`): a 24-hour brass dial with day and night on its rim,
//! noon at the top, the hand at now and a sweep to when you will get up; an hours stepper,
//! "until dawn / noon / dusk / midnight", and what the rest gives (vitals back, and in a bed,
//! rested for half a day). T opens it to wait; a bed opens it to sleep (a rented bed sleeps the
//! night it is paid for). Waiting sweeps the hand round before the clock jumps
//! (`rpg.rest`, which writes the clock's `WaitRequest`). Away from a bed, "Sleep rough" sleeps
//! where you stand: in a bedroll if you carry one, else on the bare ground, and out in the
//! wild the night can be cut short. Today's date, and a market day, rest day or festival, sit
//! over the hours.

use engine::prelude::*;
use engine::world::GameClock;
use engine_ui::color::Color;
use engine_ui::draw::{DrawCtx, Painters};
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::{Rect, Screen};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Fill, Pick};
use engine_ui::text::{BOOK_FONT, TITLE_FONT, TextSpec};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::Phase;
use crate::beds::Bed;

/// The screen's key.
pub const SCREEN: &str = "rpg_wait";
/// How long the hand takes to sweep round before the clock jumps (real seconds).
const SWEEP_S: f32 = 1.4;
/// Longest wait.
const MAX_HOURS: u32 = 24;
/// Hours a night's sleep in a rented bed takes (the room is paid for that).
const NIGHT_HOURS: u32 = 8;

/// What the screen is for.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Rest {
    /// Waiting where you stand.
    #[default]
    Wait,
    /// Sleeping in a bed (rented when its rent is above 0).
    Sleep(Bed),
    /// Sleeping where you stand: in a bedroll if you carry one, else on the ground.
    Rough,
}

/// The wait screen's state.
#[derive(Resource, Debug, Clone, Default)]
pub struct WaitState {
    pub rest: Rest,
    /// Hours chosen.
    pub hours: u32,
    /// The hand sweeping round: real seconds since the wait was asked for.
    pub sweep: Option<f32>,
    /// The player carries a bedroll (when the screen opened).
    pub bedroll: bool,
}

impl WaitState {
    /// A rented bed sleeps the night it is paid for.
    fn fixed(&self) -> bool {
        matches!(self.rest, Rest::Sleep(b) if b.rent > 0)
    }
}

/// Registers the screen, its dial and its systems (after the UI plugin).
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        SCREEN,
        "Wait or sleep: a 24-hour dial, hours, until dawn/noon/dusk/midnight. {\"sleep\": true, \"rent\": 10} for a bed.",
        "{}",
        build_screen,
    );
    app.world
        .resource_mut::<Painters>()
        .add("rpg_wait_dial", paint_dial);
    app.init_resource::<WaitState>();
}

/// Opens the screen to wait.
pub fn open_wait(world: &mut World) {
    open(world, Rest::Wait);
}

/// Opens the screen to sleep rough where you stand (in a bedroll if you carry one).
pub fn open_rough(world: &mut World) {
    open(world, Rest::Rough);
}

/// Opens the screen to sleep in `bed`.
pub fn open_sleep(world: &mut World, bed: Bed) {
    open(world, Rest::Sleep(bed));
}

fn open(world: &mut World, rest: Rest) {
    let hour = clock(world).hour();
    let hours = match rest {
        Rest::Wait => 1,
        Rest::Sleep(b) if b.rent > 0 => NIGHT_HOURS,
        Rest::Sleep(_) | Rest::Rough => night(hour),
    };
    let bedroll = has_bedroll(world);
    *world.resource_mut::<WaitState>() = WaitState {
        rest,
        hours,
        sweep: None,
        bedroll,
    };
    if let Err(e) = screens::show(world, SCREEN, &json!({})) {
        tracing::warn!("wait: {e}");
    }
}

fn clock(world: &World) -> GameClock {
    world
        .get_resource::<GameClock>()
        .copied()
        .unwrap_or_else(|| GameClock::at(0, 12.0))
}

/// A night's sleep from `hour`: until a little after dawn, at least six hours, at most twelve.
fn night(hour: f64) -> u32 {
    (hours_until(hour, 6.0).round() as u32).clamp(6, 12)
}

/// Whether the player carries a bedroll (a rough sleep in it rests a little).
fn has_bedroll(world: &mut World) -> bool {
    let Some(p) = crate::flow::hero(world) else {
        return false;
    };
    world
        .get::<engine_rpg::items::Belongings>(p)
        .is_some_and(|b| b.count(engine_rpg::survival::BEDROLL) > 0)
}

/// Today in words, and what the day is besides (a festival, market day, rest day).
pub fn today(world: &World) -> Option<(String, String)> {
    let d = engine_rpg::calendar::date_json(world);
    let words = d.get("words")?.as_str()?.to_string();
    let fest = d
        .get("festivals")
        .and_then(Value::as_array)
        .and_then(|f| f.first())
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str);
    let flag = |k: &str| d.get(k).and_then(Value::as_bool).unwrap_or(false);
    let note = match fest {
        Some(f) => f.to_string(),
        None if flag("market_day") => "Market day: stalls restocked at first bell".into(),
        None if flag("rest_day") => "Rest day: shops shut, temples open".into(),
        None if flag("quiet_day") => "A Quiet Day".into(),
        None => String::new(),
    };
    Some((words, note))
}

/// Hours from `hour` until `to` (0 < h <= 24).
fn hours_until(hour: f64, to: f64) -> f64 {
    let d = (to - hour).rem_euclid(24.0);
    if d < 0.05 { 24.0 } else { d }
}

/// "16:30".
fn hhmm(hour: f64) -> String {
    let m = (hour.rem_euclid(24.0) * 60.0).round() as u32 % (24 * 60);
    format!("{}:{:02}", m / 60, m % 60)
}

/// The part of the day an hour falls in.
fn part(hour: f64) -> &'static str {
    crate::mirror::day_part(hour.rem_euclid(24.0))
}

// ------------------------------------------------------------------------------- the screen

fn text(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.nowrap())
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

fn display(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

fn chip(label: &str, action: &str, on: bool) -> El {
    El::new()
        .class("chip")
        .selected(on)
        .on_click(action)
        .focusable(true)
        .with_style(|s| s.padding([6.0, 14.0]))
        .child(
            El::text(label)
                .text_style(|t| t.semibold().nowrap())
                .with_style(|s| s.font_size(15.0))
                .pick_ignore(),
        )
}

/// Today, over the hours: the date in a book hand between gilt rules, and what the day is
/// besides in small capitals.
fn date_block(words: &str, note: &str) -> El {
    let rule = || {
        El::new()
            .with_style(|s| s.size(56.0, 1.5).bg(Colors::accent().fade(0.75)))
            .pick_ignore()
    };
    let diamond = || {
        El::new()
            .with_style(|s| s.size(7.0, 7.0).rotate_deg(45.0).bg(Colors::accent_light()))
            .pick_ignore()
    };
    let mut col = El::new()
        .class("col")
        .with_style(|s| s.align_items(Align::Center).gap(3.0))
        .pick_ignore()
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).align_items(Align::Center))
                .child(rule())
                .child(diamond())
                .child(
                    El::text(words)
                        .text_style(|t| t.italic().nowrap().shadow())
                        .with_style(|s| {
                            s.font_size(22.0)
                                .font_family(BOOK_FONT)
                                .font_weight(600)
                                .color(Colors::accent_light())
                        }),
                )
                .child(diamond())
                .child(rule()),
        );
    if !note.is_empty() {
        col = col.child(
            El::text(note)
                .text_style(|t| t.nowrap().caps(0.12))
                .with_style(|s| s.font_size(12.0).font_weight(700).color(Colors::text_dim())),
        );
    }
    col
}

fn content(world: &World) -> El {
    let st = world.resource::<WaitState>().clone();
    let now = clock(world);
    let hour = now.hour();
    let until = hour + f64::from(st.hours);
    let next_day = now.day() + (until / 24.0).floor() as u64;
    let sleeping = st.rest != Rest::Wait;
    let title = match st.rest {
        Rest::Wait => "Wait".to_string(),
        Rest::Sleep(b) if b.rent > 0 => "A bed for the night".to_string(),
        Rest::Sleep(_) => "Sleep".to_string(),
        Rest::Rough => "Sleep rough".to_string(),
    };

    let dial = El::new()
        .id("rpg_wait_dial")
        .with_style(|s| s.size(400.0, 400.0))
        .paint("rpg_wait_dial");

    let when = El::new()
        .class("row")
        .with_style(|s| s.gap(14.0).align_items(Align::Center))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.align_items(Align::Center).gap(2.0))
                .child(text("NOW", 13.0, Colors::text_dim()))
                .child(display(hhmm(hour), 30.0, Colors::text()))
                .child(text(
                    format!("Day {} · {}", now.day() + 1, part(hour)),
                    15.0,
                    Colors::text_dim(),
                )),
        )
        .child(
            El::icon("ui_arrow_right")
                .with_style(|s| s.size(26.0, 26.0).color(Colors::accent()))
                .pick_ignore(),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.align_items(Align::Center).gap(2.0))
                .child(text(
                    if sleeping { "YOU WAKE" } else { "UNTIL" },
                    13.0,
                    Colors::accent_light(),
                ))
                .child(display(hhmm(until), 30.0, Colors::accent_light()))
                .child(text(
                    format!("Day {} · {}", next_day + 1, part(until)),
                    15.0,
                    Colors::text_dim(),
                )),
        );

    let fixed = st.fixed();
    let stepper = El::new()
        .class("row")
        .with_style(|s| s.gap(12.0).align_items(Align::Center))
        .child(
            meridian::medallion("ui_minus", 44.0, "rpg.wait.less").disabled(fixed || st.hours <= 1),
        )
        .child(
            El::new()
                .class("m_well")
                .with_style(|s| s.width(200.0).height(52.0).center())
                .child(display(
                    format!("{} hour{}", st.hours, if st.hours == 1 { "" } else { "s" }),
                    24.0,
                    Colors::text(),
                )),
        )
        .child(
            meridian::medallion("ui_plus", 44.0, "rpg.wait.more")
                .disabled(fixed || st.hours >= MAX_HOURS),
        );

    let mark = |label: &str, to: f64, key: &str| {
        let h = hours_until(hour, to).round() as u32;
        chip(label, &format!("rpg.wait.until:{key}"), h == st.hours)
    };
    let presets = El::new()
        .class("row")
        .with_style(|s| s.gap(8.0))
        .child(mark("Until dawn", 6.0, "dawn"))
        .child(mark("Until noon", 12.0, "noon"))
        .child(mark("Until dusk", 19.0, "dusk"))
        .child(mark("Until midnight", 0.0, "midnight"));

    let gives = match st.rest {
        Rest::Wait => "Health, stamina and mana come back as the hours pass.".to_string(),
        Rest::Sleep(b) if b.rent > 0 => format!(
            "The room costs {}. You sleep eight hours and wake rested: skills learn a tenth faster for half a day.",
            engine_rpg::items::money_text(u64::from(b.rent))
        ),
        Rest::Sleep(_) if st.hours >= 6 => {
            "You wake rested: skills learn a tenth faster for half a day.".to_string()
        }
        Rest::Sleep(_) => "Sleep six hours or more to wake rested.".to_string(),
        Rest::Rough if st.bedroll => {
            "In your bedroll: two hours or more and you wake a little rested, skills learning \
             a twentieth faster for eight hours. Out in the wild, wolves or bandits may cut the \
             night short; a fire and company keep them off."
                .to_string()
        }
        Rest::Rough => "On the bare ground: the weariness lifts, but you wake stiff, with no \
             rest to show for it. Out in the wild, wolves or bandits may cut the night short; a \
             fire and company keep them off."
            .to_string(),
    };
    let go_label = match st.rest {
        Rest::Wait => format!(
            "Wait {} hour{}",
            st.hours,
            if st.hours == 1 { "" } else { "s" }
        ),
        Rest::Sleep(b) if b.rent > 0 => format!(
            "Rent and sleep · {}",
            engine_rpg::items::money_text(u64::from(b.rent))
        ),
        Rest::Sleep(_) => "Sleep".to_string(),
        Rest::Rough if st.bedroll => "Sleep in your bedroll".to_string(),
        Rest::Rough => "Sleep on the ground".to_string(),
    };
    let busy = st.sweep.is_some();
    let go = El::new()
        .class("m_button")
        .on_click("rpg.wait.go")
        .focusable(true)
        .disabled(busy)
        .with_style(|s| s.width(300.0).height(54.0).center())
        .child(
            El::text(go_label)
                .text_style(|t| t.bold().nowrap())
                .with_style(|s| s.font_size(19.0))
                .pick_ignore(),
        );

    let mut side = El::new()
        .class("col")
        .with_style(|s| s.gap(22.0).align_items(Align::Center).width(560.0));
    if let Some((words, note)) = today(world) {
        side = side.child(date_block(&words, &note));
    }
    if matches!(st.rest, Rest::Wait | Rest::Rough) {
        side = side.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0))
                .child(chip("Wait", "rpg.wait.mode:wait", st.rest == Rest::Wait))
                .child(chip(
                    if st.bedroll {
                        "Sleep rough"
                    } else {
                        "Sleep on the ground"
                    },
                    "rpg.wait.mode:rough",
                    st.rest == Rest::Rough,
                )),
        );
    }
    side = side.child(when).child(meridian::divider(480.0));
    if !fixed {
        side = side.child(stepper).child(presets);
    }
    side = side
        .child(
            El::text(gives)
                .text_style(|t| t.center())
                .with_style(|s| s.font_size(16.0).color(Colors::text_dim()).max_width(480.0))
                .pick_ignore(),
        )
        .child(go);

    let plate = meridian::plate()
        .class("row")
        .with_style(|s| s.padding([34.0, 44.0]).gap(40.0).align_items(Align::Center))
        .child(dial)
        .child(side);

    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.72)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(16.0)
                        .align_items(Align::End)
                        .margin([0.0, 0.0, 14.0, 0.0])
                })
                .child(display(title, 38.0, Colors::text())),
        )
        .child(plate)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([18.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Wheel", "", "Hours"))
                .child(widgets::key_hint(
                    "Enter",
                    "",
                    if sleeping { "Sleep" } else { "Wait" },
                ))
                .child(widgets::key_hint("Esc", "", "Cancel")),
        )
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let el = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(el),
    )?;
    sp.root.ok_or_else(|| "the wait screen is empty".into())
}

pub fn refresh(world: &mut World) {
    if let Some(root) = screens::find_screen(world, SCREEN) {
        let el = El::new().class("screen").child(content(world));
        let _ = engine_ui::el::replace_children(world, root, &[el]);
    }
}

// ------------------------------------------------------------------------------- the dial

/// Angle on the dial for an hour: noon at the top, clockwise (radians, 0 = up).
fn angle(hour: f64) -> f32 {
    ((hour - 12.0).rem_euclid(24.0) / 24.0 * std::f64::consts::TAU) as f32
}

/// Where on the dial an angle points, `r` px out.
fn at(c: Vec2, a: f32, r: f32) -> Vec2 {
    c + Vec2::new(a.sin(), -a.cos()) * r
}

/// The sky's colour at an hour: night blue, dawn rose, day pale gold, dusk amber.
fn sky(hour: f64) -> Color {
    let night = Color::hex(0x1b2a4a);
    let dawn = Color::hex(0xc9806a);
    let day = Color::hex(0xe8d49a);
    let dusk = Color::hex(0xd0843e);
    let h = hour.rem_euclid(24.0) as f32;
    let k = |a: f32, b: f32| ((h - a) / (b - a)).clamp(0.0, 1.0);
    match h {
        h if h < 4.5 => night,
        h if h < 6.0 => night.lerp(dawn, k(4.5, 6.0)),
        h if h < 8.0 => dawn.lerp(day, k(6.0, 8.0)),
        h if h < 17.5 => day,
        h if h < 19.5 => day.lerp(dusk, k(17.5, 19.5)),
        h if h < 21.5 => dusk.lerp(night, k(19.5, 21.5)),
        _ => night,
    }
}

fn paint_dial(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let st = world.resource::<WaitState>().clone();
    let now = clock(world).hour();
    let shown = match st.sweep {
        Some(t) => f64::from((t / SWEEP_S).clamp(0.0, 1.0)),
        None => 1.0,
    };
    let eased = 1.0 - (1.0 - shown).powi(3);
    let until = now + f64::from(st.hours) * eased;

    let r = ctx.rect;
    let px = ctx.px;
    let c = Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
    let rad = r.w.min(r.h) * 0.5 - 6.0 * px;

    // The bezel and the face.
    ctx.shadow(
        Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0),
        rad,
        18.0 * px,
        Color::hexa(0x00000090),
    );
    let face = Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0);
    ctx.rect_fill(
        face,
        Fill::Radial {
            inner: Color::hex(0x1e2024),
            outer: Color::hex(0x0a0b0d),
        },
        [rad; 4],
        3.0 * px,
        Colors::accent(),
    );
    ctx.ring(
        c,
        Vec2::splat(rad - 7.0 * px),
        1.2 * px,
        Colors::accent_dark(),
        0.0,
        0.0,
        0.0,
    );

    // The sky on the rim, hour by hour (blended in quarter hours).
    let rim = rad - 26.0 * px;
    let band = 22.0 * px;
    let steps = 96;
    for i in 0..steps {
        let h0 = i as f64 * 24.0 / steps as f64;
        let a0 = angle(h0);
        let sweep = std::f32::consts::TAU / steps as f32 + 0.004;
        ctx.ring(c, Vec2::splat(rim), band, sky(h0 + 0.125), a0, sweep, 0.0);
    }
    ctx.ring(
        c,
        Vec2::splat(rim + band * 0.5 + 1.0 * px),
        1.5 * px,
        Colors::accent_dark(),
        0.0,
        0.0,
        0.0,
    );
    ctx.ring(
        c,
        Vec2::splat(rim - band * 0.5 - 1.0 * px),
        1.5 * px,
        Colors::accent_dark(),
        0.0,
        0.0,
        0.0,
    );

    // The sun at noon and the moon at midnight, in the rim.
    let sun = at(c, angle(12.0), rim);
    ctx.glow(sun, 22.0 * px, Color::hexa(0xfff2c0c0), 1.6);
    ctx.ring(
        sun,
        Vec2::splat(6.0 * px),
        6.0 * px,
        Color::hex(0xfff4cf),
        0.0,
        0.0,
        0.0,
    );
    let moon = at(c, angle(0.0), rim);
    ctx.glow(moon, 16.0 * px, Color::hexa(0xbcd0ff70), 1.6);
    ctx.ring(
        moon,
        Vec2::splat(6.0 * px),
        4.5 * px,
        Color::hex(0xe4ecff),
        0.0,
        0.0,
        0.0,
    );
    ctx.ring(
        moon + Vec2::new(3.0 * px, -2.0 * px),
        Vec2::splat(5.0 * px),
        5.0 * px,
        sky(0.0),
        0.0,
        0.0,
        0.0,
    );

    // Hour ticks and the four numbers inside the rim.
    let inner = rim - band * 0.5 - 6.0 * px;
    for h in 0..24 {
        let a = angle(f64::from(h));
        let long = h % 6 == 0;
        let len = if long {
            14.0
        } else if h % 3 == 0 {
            9.0
        } else {
            5.0
        } * px;
        ctx.line(
            at(c, a, inner),
            at(c, a, inner - len),
            if long { 2.4 } else { 1.4 } * px,
            if long {
                Colors::accent_light()
            } else {
                Colors::accent().fade(0.8)
            },
            0.0,
        );
    }
    for (h, label) in [(12.0, "12"), (18.0, "18"), (0.0, "0"), (6.0, "6")] {
        let spec = TextSpec {
            text: label.into(),
            size: 17.0 * px,
            weight: 700,
            color: Colors::text_dim(),
            family: Some(TITLE_FONT.into()),
            ..Default::default()
        };
        ctx.text_spec(&spec, at(c, angle(h), inner - 30.0 * px), Vec2::splat(0.5));
    }

    // The wait: a brass sweep from now to then, inside the ticks.
    let hours = (until - now) as f32;
    if hours > 0.01 {
        let sweep_r = inner - 56.0 * px;
        ctx.ring(
            c,
            Vec2::splat(sweep_r),
            16.0 * px,
            Colors::accent().fade(0.38),
            angle(now),
            hours / 24.0 * std::f32::consts::TAU,
            0.0,
        );
        ctx.ring(
            c,
            Vec2::splat(sweep_r + 8.0 * px),
            1.5 * px,
            Colors::accent_light().fade(0.8),
            angle(now),
            hours / 24.0 * std::f32::consts::TAU,
            0.0,
        );
    }

    // The hands: now (cream, thin) and then (brass, with a diamond tip).
    let hand = |ctx: &mut DrawCtx, hour: f64, len: f32, w: f32, col: Color| {
        let a = angle(hour);
        ctx.line(
            at(c, a, -14.0 * px),
            at(c, a, len),
            w,
            Color::hexa(0x00000070),
            0.0,
        );
        ctx.line(
            at(c, a, -12.0 * px),
            at(c, a, len - 1.0 * px),
            w * 0.7,
            col,
            0.0,
        );
    };
    hand(ctx, now, inner - 18.0 * px, 4.0 * px, Colors::text_dim());
    if hours > 0.01 {
        hand(
            ctx,
            until,
            inner - 4.0 * px,
            6.0 * px,
            Colors::accent_light(),
        );
        let tip = at(c, angle(until), inner - 4.0 * px);
        ctx.glow(tip, 14.0 * px, Colors::accent_light().fade(0.6), 1.8);
    }
    ctx.rect_fill(
        Rect::new(c.x - 13.0 * px, c.y - 13.0 * px, 26.0 * px, 26.0 * px),
        Fill::Radial {
            inner: Colors::accent_light(),
            outer: Colors::accent_dark(),
        },
        [13.0 * px; 4],
        1.0 * px,
        Color::hexa(0x00000080),
    );

    // Then, in words, under the hub.
    let spec = TextSpec {
        text: hhmm(until),
        size: 34.0 * px,
        weight: 700,
        color: Colors::text(),
        family: Some(TITLE_FONT.into()),
        ..Default::default()
    };
    ctx.text_spec(&spec, c + Vec2::new(0.0, 62.0 * px), Vec2::splat(0.5));
    let spec = TextSpec {
        text: format!("+{} h", st.hours),
        size: 16.0 * px,
        weight: 600,
        color: Colors::accent_light(),
        ..Default::default()
    };
    ctx.text_spec(&spec, c + Vec2::new(0.0, 92.0 * px), Vec2::splat(0.5));
}

// ------------------------------------------------------------------------------ the systems

/// T opens the wait screen in play; the screen's buttons, the wheel and Enter; the hand's
/// sweep and then the rest itself (`Update`).
pub fn update(world: &mut World, mut seen: Local<bevy_ecs::message::MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    let open = screens::find_screen(world, SCREEN).is_some();
    let playing = *world.resource::<Phase>() == Phase::Play;
    let keys = world.get_resource::<ButtonInput<KeyCode>>().cloned();
    let pressed = |k: KeyCode| keys.as_ref().is_some_and(|i| i.just_pressed(k));

    if playing && !open && pressed(KeyCode::T) && !crate::flow::menu_open(world) {
        open_wait(world);
        return;
    }
    if !open {
        world.resource_mut::<WaitState>().sweep = None;
        return;
    }

    let mut changed = false;
    let mut go = pressed(KeyCode::Enter);
    let hour = clock(world).hour();
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        let mut st = world.resource_mut::<WaitState>();
        match action.as_str() {
            "rpg.wait.less" => st.hours = st.hours.saturating_sub(1).max(1),
            "rpg.wait.more" => st.hours = (st.hours + 1).min(MAX_HOURS),
            "rpg.wait.go" => go = true,
            "rpg.wait.mode:wait" if st.rest == Rest::Rough => {
                st.rest = Rest::Wait;
                st.hours = 1;
            }
            "rpg.wait.mode:rough" if st.rest == Rest::Wait => {
                st.rest = Rest::Rough;
                st.hours = night(hour);
            }
            a => {
                if let Some(to) = a.strip_prefix("rpg.wait.until:") {
                    let target = match to {
                        "dawn" => 6.0,
                        "noon" => 12.0,
                        "dusk" => 19.0,
                        _ => 0.0,
                    };
                    st.hours = (hours_until(hour, target).round() as u32).clamp(1, MAX_HOURS);
                } else {
                    continue;
                }
            }
        }
        changed = true;
    }
    let wheel = world
        .get_resource::<engine::input::Mouse>()
        .map_or(0.0, |m| m.scroll.y);
    if wheel.abs() > 0.0 && !world.resource::<WaitState>().fixed() {
        let mut st = world.resource_mut::<WaitState>();
        let n = if wheel > 0.0 {
            st.hours + 1
        } else {
            st.hours.saturating_sub(1)
        };
        st.hours = n.clamp(1, MAX_HOURS);
        changed = true;
    }

    if go && world.resource::<WaitState>().sweep.is_none() {
        world.resource_mut::<WaitState>().sweep = Some(0.0);
        changed = true;
    }
    if let Some(t) = world.resource::<WaitState>().sweep {
        let t = t + world.resource::<Time>().real_delta_secs();
        world.resource_mut::<WaitState>().sweep = Some(t);
        if t >= SWEEP_S {
            finish(world);
            return;
        }
    }
    if changed {
        refresh(world);
    }
}

/// The hand has gone round: the hours pass (a bed's night, paid for first) and the screen
/// closes.
fn finish(world: &mut World) {
    let st = world.resource::<WaitState>().clone();
    world.resource_mut::<WaitState>().sweep = None;
    if let Some(e) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, e, false);
    }
    match st.rest {
        Rest::Sleep(bed) if bed.rent > 0 => crate::beds::sleep(world, bed),
        Rest::Sleep(_) => {
            let out = engine::core::registry::call_api(
                world,
                "rpg.rest",
                json!({"hours": st.hours, "bed": true}),
            );
            // A refusal is told by the mirror ("Can't rest").
            if out.is_ok() {
                let (title, kind) = if st.hours >= 6 {
                    ("You wake rested".to_string(), "good")
                } else {
                    (format!("You sleep {} hours", st.hours), "info")
                };
                notify(world, &title, kind);
            }
        }
        Rest::Rough => {
            let args = if st.bedroll {
                json!({"hours": st.hours, "sleep": true})
            } else {
                json!({"hours": st.hours, "ground": true})
            };
            // Woken in the night, or refused: the mirror tells it.
            if let Ok(v) = engine::core::registry::call_api(world, "rpg.rest", args)
                && v.get("woken").is_none_or(Value::is_null)
            {
                let slept = v.get("hours").and_then(Value::as_f64).unwrap_or(0.0);
                let rested = st.bedroll && slept >= engine_rpg::survival::ROUGH_REST_MIN_H;
                let (title, kind) = if rested {
                    ("You wake a little rested".to_string(), "good")
                } else {
                    (
                        format!("You sleep {} hours on the ground", slept.round()),
                        "info",
                    )
                };
                notify(world, &title, kind);
            }
        }
        Rest::Wait => {
            if let Err(e) =
                engine::core::registry::call_api(world, "rpg.rest", json!({"hours": st.hours}))
            {
                tracing::warn!("wait: {e}");
            }
        }
    }
}

fn notify(world: &mut World, title: &str, kind: &str) {
    let _ =
        engine::core::registry::call_api(world, "ui.notify", json!({"title": title, "kind": kind}));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dial_puts_noon_up_and_midnight_down() {
        assert!(angle(12.0).abs() < 1e-6);
        assert!((angle(0.0) - std::f32::consts::PI).abs() < 1e-5);
        assert!((angle(18.0) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!(hhmm(16.5), "16:30");
        assert_eq!(hhmm(24.25), "0:15");
        assert!((hours_until(20.0, 6.0) - 10.0).abs() < 1e-9);
        assert!((hours_until(6.0, 6.0) - 24.0).abs() < 1e-9);
    }
}
