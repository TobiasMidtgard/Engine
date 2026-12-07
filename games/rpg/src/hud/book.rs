//! Books you can read (C10): the reader (`rpg_book`), an open book on the screen.
//!
//! The books are records (`assets/records/rpg/books.json`, made from the wiki's
//! `lore/books` by `crates/rpg/data/books_from_wiki.py`): a title page (what kind of book,
//! the title, who wrote it and when, and what reading it gives, pencilled in by an earlier
//! reader), then the text, set in a book face and justified, a drop initial at the start, the
//! chapters' names or a fleuron between them, a running head and the page numbers.
//! A/D, the arrows, Q/E or a click on a page turn the leaves; Esc closes. The pages open
//! whenever the rules read a book for the player (`RpgEvent::Read`: `rpg.read`, using a book,
//! one lying on a desk), and the inventory's Read reads through the rules.

use std::collections::BTreeSet;

use engine::prelude::*;
use engine_ui::color::Color;
use engine_ui::draw::{DrawCtx, Painters};
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::node::{Rect, Screen, TextAlign};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Fill, Pick};
use engine_ui::text::{BOOK_FONT, DISPLAY_CAPS_FONT, DISPLAY_FONT, HAND_FONT, TextSpec};
use engine_ui::widgets;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const BASE: &str = include_str!("../../../../assets/records/rpg/books.json");
/// The screen.
pub const SCREEN: &str = "rpg_book";
/// A leaf takes this long to turn (s).
const TURN_S: f32 = 0.42;
/// The open book on the screen (logical px): two pages and the boards round them.
const BOOK_W: f32 = 1480.0;
const BOOK_H: f32 = 900.0;

/// A book (a `book` record).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub id: String,
    pub title: String,
    /// Herbal, Manual, Journal, History...
    pub kind: String,
    pub author: String,
    pub written: String,
    /// What reading it gives (a skill, a secret).
    pub teaches: String,
    pub summary: String,
    pub chapters: Vec<Chapter>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chapter {
    /// "From the book" (a fleuron, no heading) or a heading.
    pub title: String,
    /// Paragraphs, with `[b]` and `[i]` markup.
    pub paragraphs: Vec<String>,
}

impl Chapter {
    fn headed(&self) -> bool {
        !self.title.is_empty() && !self.title.to_lowercase().starts_with("from the")
    }
}

/// Every book there is.
#[derive(Resource, Debug, Default)]
pub struct Books(pub Vec<Book>);

impl Books {
    pub fn get(&self, id: &str) -> Option<&Book> {
        self.0.iter().find(|b| b.id == id)
    }
}

/// The book open on the screen, the leaf being turned, and the books read.
#[derive(Resource, Debug, Default)]
pub struct BookState {
    pub id: String,
    /// The spread shown: pages `2 * spread` (left) and `2 * spread + 1` (right).
    pub spread: usize,
    /// A leaf turning: time so far (s), from which spread.
    turn: Option<(f32, usize)>,
    layout: Option<Layout>,
    /// Books opened at least once.
    pub read: BTreeSet<String>,
}

/// Pages set for one book at one size: page 0 is the title page.
#[derive(Debug, Clone)]
struct Layout {
    key: (String, u32, u32),
    pages: Vec<Vec<Piece>>,
    /// The chapter each page is in (running heads).
    chapter_of: Vec<String>,
}

/// One thing set on a page, `y` down from the text block's top (physical px).
#[derive(Debug, Clone)]
enum Piece {
    Heading {
        text: String,
        y: f32,
    },
    /// A paragraph (or the rest of one) across the block.
    Para {
        text: String,
        y: f32,
    },
    /// A paragraph opening on a drop initial: the initial, the lines beside it.
    Drop {
        initial: String,
        head: String,
        y: f32,
    },
    /// A fleuron between chapters, or at the end.
    Fleuron {
        y: f32,
        end: bool,
    },
}

pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        SCREEN,
        "A book, open: {\"book\": \"a_hedge_herbal\"}. A/D or the arrows turn the pages.",
        "{\"book\": \"a_hedge_herbal\"}",
        build_screen,
    );
    app.world
        .resource_mut::<Painters>()
        .add("rpg_book_spread", paint_book);
    let books = load();
    // The inventory offers Read for the items that are books.
    app.insert_resource(engine_ui::inventory::Readable(
        books.iter().map(|b| b.id.clone()).collect(),
    ));
    app.insert_resource(Books(books));
    app.init_resource::<BookState>();
}

fn load() -> Vec<Book> {
    serde_json::from_str::<Value>(BASE)
        .ok()
        .and_then(|v| v.get("records").cloned())
        .and_then(|r| serde_json::from_value(r).ok())
        .unwrap_or_default()
}

/// Opens `id` at its title page. False when there is no such book.
pub fn open(world: &mut World, id: &str) -> bool {
    if world.resource::<Books>().get(id).is_none() {
        return false;
    }
    if let Some(e) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, e, false);
    }
    screens::show(world, SCREEN, &json!({"book": id})).is_ok()
}

/// Reads `id` through the rules (`rpg.read`: a book that teaches raises its skill the first
/// time), which open the pages ([`on_read`]); straight to the pages when the rules can't.
fn read(world: &mut World, id: &str) {
    let out = engine::core::registry::call_api(world, "rpg.read", json!({"item": id}));
    let opened = screens::find_screen(world, SCREEN).is_some();
    if !opened && !matches!(out, Ok(ref v) if v["ok"] != false) {
        open(world, id);
    }
}

/// The rules read a book (`rpg.read`, or using a book, or a book on a shelf): its pages open
/// when the player is the reader (`Update`).
pub fn on_read(
    world: &mut World,
    mut cursor: Local<bevy_ecs::message::MessageCursor<engine_rpg::RpgEvent>>,
) {
    let read: Vec<(Entity, String)> =
        match world.get_resource::<bevy_ecs::message::Messages<engine_rpg::RpgEvent>>() {
            Some(m) => cursor
                .read(m)
                .filter_map(|e| match e {
                    engine_rpg::RpgEvent::Read { who, item, .. } => Some((*who, item.clone())),
                    _ => None,
                })
                .collect(),
            None => return,
        };
    let hero = crate::flow::hero(world);
    if let Some((_, item)) = read.into_iter().rfind(|(who, _)| Some(*who) == hero) {
        open(world, &item);
    }
}

fn build_screen(world: &mut World, args: &Value) -> Result<Entity, String> {
    let id = args
        .get("book")
        .and_then(Value::as_str)
        .unwrap_or("a_hedge_herbal")
        .to_string();
    if world.resource::<Books>().get(&id).is_none() {
        return Err(format!("no book {id}"));
    }
    {
        let mut st = world.resource_mut::<BookState>();
        st.id = id.clone();
        st.spread = 0;
        st.turn = None;
        st.read.insert(id);
    }
    let leaves = El::new()
        .class("row")
        .with_style(|s| s.size(BOOK_W, BOOK_H))
        .paint("rpg_book_spread")
        .child(
            El::new()
                .on_click("rpg.book.prev")
                .with_style(|s| s.size(BOOK_W * 0.5, BOOK_H)),
        )
        .child(
            El::new()
                .on_click("rpg.book.next")
                .with_style(|s| s.size(BOOK_W * 0.5, BOOK_H)),
        );
    let el = El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(leaves)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([22.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint2(["A", "D"], ["", ""], "Turn the page"))
                .child(widgets::key_hint("Esc", "", "Close")),
        );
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
    sp.root.ok_or_else(|| "the book is empty".into())
}

/// Turns the leaves (keys, clicks) and runs the turn (`Update`).
pub fn update(world: &mut World, mut seen: Local<bevy_ecs::message::MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    if screens::find_screen(world, SCREEN).is_none() {
        for ev in events {
            if let UiEvent::Action { action, .. } = ev
                && let Some(id) = action.strip_prefix("inventory.read:")
            {
                read(world, id);
                return;
            }
        }
        return;
    }
    let keys = world.get_resource::<ButtonInput<KeyCode>>().cloned();
    let pressed = |k: &[KeyCode]| {
        keys.as_ref()
            .is_some_and(|i| k.iter().any(|k| i.just_pressed(*k)))
    };
    let mut step = 0i32;
    if pressed(&[KeyCode::D, KeyCode::ArrowRight, KeyCode::E]) {
        step = 1;
    }
    if pressed(&[KeyCode::A, KeyCode::ArrowLeft, KeyCode::Q]) {
        step = -1;
    }
    for ev in events {
        if let UiEvent::Action { action, .. } = ev {
            match action.as_str() {
                "rpg.book.next" => step = 1,
                "rpg.book.prev" => step = -1,
                a => {
                    if let Some(id) = a.strip_prefix("inventory.read:") {
                        read(world, id);
                        return;
                    }
                }
            }
        }
    }
    let dt = world.resource::<Time>().real_delta_secs();
    let mut st = world.resource_mut::<BookState>();
    if let Some((t, from)) = st.turn {
        let t = t + dt;
        st.turn = (t < TURN_S).then_some((t, from));
    }
    if step != 0 && st.turn.is_none() {
        let spreads = st
            .layout
            .as_ref()
            .map_or(1, |l| l.pages.len().div_ceil(2).max(1));
        let to = (st.spread as i32 + step).clamp(0, spreads as i32 - 1) as usize;
        if to != st.spread {
            st.turn = Some((0.0, st.spread));
            st.spread = to;
        }
    }
}

// ---------------------------------------------------------------------------- the setting

const INK: u32 = 0x2b1d12;
const RUBRIC: u32 = 0x8c2a1c;
const PENCIL: u32 = 0x4d4a47;

/// The body text's spec at the sheet's scale.
fn body(px: f32, text: &str) -> TextSpec {
    TextSpec {
        text: text.into(),
        size: 21.0 * px,
        weight: 400,
        color: Color::hex(INK),
        align: TextAlign::Justify,
        line_height: 1.42,
        family: Some(BOOK_FONT.into()),
        ..Default::default()
    }
}

fn line_h(px: f32) -> f32 {
    21.0 * px * 1.42
}

fn heading(px: f32, text: &str) -> TextSpec {
    TextSpec {
        text: text.into(),
        size: 25.0 * px,
        weight: 700,
        color: Color::hex(INK),
        align: TextAlign::Center,
        line_height: 1.2,
        family: Some(DISPLAY_FONT.into()),
        ..Default::default()
    }
}

/// The first `k` words and the rest, with `[b]`/`[i]` spans closed at the cut and opened
/// again after it.
fn split_words(text: &str, k: usize) -> (String, String) {
    let words: Vec<&str> = text.split(' ').collect();
    let k = k.min(words.len());
    let mut head = words[..k].join(" ");
    let mut tail = words[k..].join(" ");
    for tag in ["b", "i"] {
        let open = head.matches(&format!("[{tag}]")).count();
        let close = head.matches(&format!("[/{tag}]")).count();
        if open > close && !tail.is_empty() {
            head.push_str(&format!("[/{tag}]"));
            tail = format!("[{tag}]{tail}");
        }
    }
    (head, tail)
}

/// The most words of `text` (at least none) that set at `width` stay within `max_h`.
fn fit_words(ctx: &mut DrawCtx, text: &str, width: f32, max_h: f32, px: f32) -> usize {
    let n = text.split(' ').count();
    let (mut lo, mut hi) = (0usize, n);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let (head, _) = split_words(text, mid);
        if ctx.measure_paragraph(&body(px, &head), width).y <= max_h + line_h(px) * 0.3 {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// The initial and the paragraph without it (markup kept round it).
fn initial(text: &str) -> Option<(String, String)> {
    let mut prefix = String::new();
    let mut rest = text;
    while let Some(r) = rest
        .strip_prefix("[b]")
        .or_else(|| rest.strip_prefix("[i]"))
    {
        prefix.push_str(&rest[..3]);
        rest = r;
    }
    let c = rest.chars().next().filter(|c| c.is_alphabetic())?;
    Some((c.to_string(), format!("{prefix}{}", &rest[c.len_utf8()..])))
}

/// The drop initial's spec: three lines deep.
fn initial_spec(px: f32, c: &str) -> TextSpec {
    TextSpec {
        text: c.into(),
        size: 98.0 * px,
        weight: 700,
        color: Color::hex(RUBRIC),
        line_height: 1.0,
        wrap: false,
        rich: false,
        family: Some(DISPLAY_FONT.into()),
        ..Default::default()
    }
}

/// Sets `book` on pages `w` x `h` (the text block, physical px).
fn layout(ctx: &mut DrawCtx, book: &Book, w: f32, h: f32) -> Layout {
    let px = ctx.px;
    let gap = 21.0 * px * 0.6;
    let mut pages: Vec<Vec<Piece>> = vec![Vec::new()];
    let mut chapter_of = vec![String::new()];
    let mut cur: Vec<Piece> = Vec::new();
    let mut y = 0.0f32;
    let mut chapter = String::new();
    macro_rules! turn {
        () => {{
            pages.push(std::mem::take(&mut cur));
            chapter_of.push(chapter.clone());
            y = 0.0;
        }};
    }
    for (ci, ch) in book.chapters.iter().enumerate() {
        chapter = if ch.headed() {
            ch.title.clone()
        } else {
            book.title.clone()
        };
        if ch.headed() {
            let hh = ctx.measure_paragraph(&heading(px, &ch.title), w).y + 30.0 * px;
            if y > 0.0 && y + hh + line_h(px) * 3.0 > h {
                turn!();
            }
            let top = if y > 0.0 { y + 14.0 * px } else { y };
            cur.push(Piece::Heading {
                text: ch.title.clone(),
                y: top,
            });
            y = top + hh;
        } else if ci > 0 {
            if y + 40.0 * px + line_h(px) * 3.0 > h {
                turn!();
            } else {
                cur.push(Piece::Fleuron { y, end: false });
                y += 40.0 * px;
            }
        }
        for (pi, para) in ch.paragraphs.iter().enumerate() {
            let mut text = para.clone();
            // The book's first paragraph opens on a drop initial.
            if ci == 0
                && pi == 0
                && let Some((cap, rest)) = initial(&text)
            {
                let cap_w = ctx.measure(&initial_spec(px, &cap)).x + 12.0 * px;
                let beside = w - cap_w;
                let k = fit_words(ctx, &rest, beside, line_h(px) * 3.0, px);
                let (head, tail) = split_words(&rest, k);
                cur.push(Piece::Drop {
                    initial: cap,
                    head,
                    y,
                });
                y += line_h(px) * 3.0;
                if tail.is_empty() {
                    y += gap;
                    continue;
                }
                text = tail;
            }
            loop {
                let ph = ctx.measure_paragraph(&body(px, &text), w).y;
                if y + ph <= h {
                    cur.push(Piece::Para { text, y });
                    y += ph + gap;
                    break;
                }
                // Split across the page: at least two lines here, else all of it over.
                let room = h - y;
                let k = if room >= line_h(px) * 2.0 {
                    fit_words(ctx, &text, w, room, px)
                } else {
                    0
                };
                if k > 0 {
                    let (head, tail) = split_words(&text, k);
                    cur.push(Piece::Para { text: head, y });
                    text = tail;
                }
                turn!();
                if text.is_empty() {
                    break;
                }
            }
        }
    }
    if y + 50.0 * px > h {
        turn!();
    }
    cur.push(Piece::Fleuron { y, end: true });
    pages.push(cur);
    chapter_of.push(chapter);
    Layout {
        key: (book.id.clone(), 0, 0),
        pages,
        chapter_of,
    }
}

// -------------------------------------------------------------------------- the painting

fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 65535.0
}

/// A small engraved ornament: a lozenge between two tapering rules.
fn ornament(ctx: &mut DrawCtx, c: Vec2, half: f32, color: Color) {
    let px = ctx.px;
    for s in [-1.0f32, 1.0] {
        for (i, w) in [(0.0, 1.6), (0.35, 1.1), (0.7, 0.6)] {
            let a = c + Vec2::new(s * (10.0 * px + half * i), 0.0);
            let b = c + Vec2::new(s * (10.0 * px + half * (i + 0.3)), 0.0);
            ctx.line(a, b, w * px, color, 0.0);
        }
        ctx.rect(
            Rect::new(
                c.x + s * 14.0 * px - 2.0 * px,
                c.y - 2.0 * px,
                4.0 * px,
                4.0 * px,
            ),
            color,
            2.0 * px,
            0.0,
            Color::TRANSPARENT,
        );
    }
    // The lozenge: a turned square from short strokes.
    let d = 6.0 * px;
    for k in 0..7 {
        let t = (k as f32 / 6.0 - 0.5) * 2.0;
        let w = (1.0 - t.abs()) * d;
        ctx.line(
            c + Vec2::new(-w, t * d),
            c + Vec2::new(w, t * d),
            2.2 * px,
            color,
            0.0,
        );
    }
}

/// A page's paper: warm, darker toward its edges, foxed, shaded into the gutter.
fn paper(ctx: &mut DrawCtx, r: Rect, left: bool, seed: u32) {
    let px = ctx.px;
    ctx.rect_fill(
        r,
        Fill::Radial {
            inner: Color::hex(0xf3e9d0),
            outer: Color::hex(0xe2d0aa),
        },
        [0.0; 4],
        0.0,
        Color::TRANSPARENT,
    );
    // Foxing.
    for i in 0..14 {
        let (u, v, s) = (hash(seed, i), hash(seed, i + 100), hash(seed, i + 200));
        let rad = (3.0 + 16.0 * s * s) * px;
        let c = Vec2::new(r.x + r.w * (0.06 + 0.88 * u), r.y + r.h * (0.05 + 0.9 * v));
        ctx.rect(
            Rect::new(c.x - rad, c.y - rad, rad * 2.0, rad * 2.0),
            Color::hex(0x9a6a32).with_alpha(0.035 + 0.05 * s),
            rad,
            0.0,
            Color::TRANSPARENT,
        );
    }
    // The outer edges browned, the gutter in shadow.
    let n = 18;
    for i in 0..n {
        let k = i as f32 / n as f32;
        let fade = (1.0 - k).powi(2);
        let sw = 4.0 * px;
        let (gx, ox) = if left {
            (r.x + r.w - (i as f32 + 1.0) * sw, r.x + i as f32 * sw * 0.5)
        } else {
            (r.x + i as f32 * sw, r.x + r.w - (i as f32 + 1.0) * sw * 0.5)
        };
        ctx.rect(
            Rect::new(gx, r.y, sw, r.h),
            Color::hex(0x3a2410).with_alpha(0.30 * fade),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.rect(
            Rect::new(ox, r.y, sw * 0.5, r.h),
            Color::hex(0x7a5028).with_alpha(0.10 * fade),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.rect(
            Rect::new(r.x, r.y + i as f32 * sw * 0.4, r.w, sw * 0.4),
            Color::hex(0x7a5028).with_alpha(0.07 * fade),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
        ctx.rect(
            Rect::new(r.x, r.y + r.h - (i as f32 + 1.0) * sw * 0.4, r.w, sw * 0.4),
            Color::hex(0x7a5028).with_alpha(0.08 * fade),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
    }
}

fn paint_book(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let st = world.resource::<BookState>();
    let Some(book) = world.resource::<Books>().get(&st.id).cloned() else {
        return;
    };
    let (spread, turn) = (st.spread, st.turn);
    let px = ctx.px;
    let r = ctx.rect;

    // The boards, the page block's edges, the two pages.
    let board = r;
    let pages = Rect::new(
        r.x + 22.0 * px,
        r.y + 16.0 * px,
        r.w - 44.0 * px,
        r.h - 34.0 * px,
    );
    let half = pages.w * 0.5;
    let gutter = pages.x + half;
    let left = Rect::new(pages.x, pages.y, half, pages.h);
    let right = Rect::new(gutter, pages.y, half, pages.h);

    ctx.shadow(board, 14.0 * px, 46.0 * px, Color::BLACK.with_alpha(0.7));
    ctx.rect_fill(
        board,
        Fill::Radial {
            inner: Color::hex(0x5c2620),
            outer: Color::hex(0x2c0f0c),
        },
        [14.0 * px; 4],
        2.0 * px,
        Color::hex(0x1a0806),
    );
    // Tooling round the boards' edge.
    let tool = board.inflate(-7.0 * px);
    ctx.rect(
        tool,
        Color::TRANSPARENT,
        10.0 * px,
        1.4 * px,
        Color::hex(0xc9a25a).with_alpha(0.45),
    );

    // The block of leaves under the pages: more on the side already read.
    let read = {
        let layout = world.resource::<BookState>().layout.clone();
        let spreads = layout.map_or(1, |l| l.pages.len().div_ceil(2).max(1));
        if spreads <= 1 {
            0.5
        } else {
            spread as f32 / (spreads - 1) as f32
        }
    };
    for (side, n) in [(-1.0f32, 3.0 + 5.0 * read), (1.0, 3.0 + 5.0 * (1.0 - read))] {
        let n = n.round() as i32;
        for i in (1..=n).rev() {
            let o = i as f32 * 1.6 * px;
            let page = if side < 0.0 { left } else { right };
            let r = Rect::new(
                page.x + if side < 0.0 { -o } else { 0.0 },
                page.y + o * 0.6,
                page.w + o,
                page.h,
            );
            let shade = if i % 2 == 0 { 0xd9c59c } else { 0xc8b083 };
            ctx.rect(r, Color::hex(shade), 0.0, 0.0, Color::TRANSPARENT);
        }
    }

    // The text block on a page.
    let margin_out = 76.0 * px;
    let margin_in = 84.0 * px;
    let top = 92.0 * px;
    let bottom = 86.0 * px;
    let block_w = half - margin_out - margin_in;
    let block_h = pages.h - top - bottom;
    let key = (book.id.clone(), block_w.to_bits(), block_h.to_bits());
    let fresh = world
        .resource::<BookState>()
        .layout
        .as_ref()
        .is_some_and(|l| l.key == key);
    if !fresh {
        let mut l = layout(ctx, &book, block_w, block_h);
        l.key = key;
        world.resource_mut::<BookState>().layout = Some(l);
    }
    let layout = world.resource::<BookState>().layout.clone().unwrap();

    // While a leaf turns, the pages it uncovers show beneath it.
    let (show_left, show_right) = match turn {
        Some((_, from)) if from < spread => (from * 2, spread * 2 + 1),
        Some((_, from)) => (spread * 2, from * 2 + 1),
        None => (spread * 2, spread * 2 + 1),
    };
    paper(ctx, left, true, 7 + show_left as u32);
    paper(ctx, right, false, 7 + show_right as u32);
    for (page, area, is_left) in [(show_left, left, true), (show_right, right, false)] {
        let block = Rect::new(
            if is_left {
                area.x + margin_out
            } else {
                area.x + margin_in
            },
            area.y + top,
            block_w,
            block_h,
        );
        if page == 0 {
            title_page(ctx, &book, area);
        } else if page < layout.pages.len() {
            text_page(ctx, &book, &layout, page, area, block, is_left);
        }
    }

    // The ribbon, from the head of the gutter over the right page's foot.
    let rx = gutter + 34.0 * px;
    let rw = 15.0 * px;
    let tail = pages.y + pages.h + 54.0 * px;
    ctx.shadow(
        Rect::new(rx + 3.0 * px, pages.y, rw, tail - pages.y),
        2.0 * px,
        6.0 * px,
        Color::BLACK.with_alpha(0.35),
    );
    ctx.rect_fill(
        Rect::new(rx, pages.y - 6.0 * px, rw, tail - pages.y - 8.0 * px),
        Fill::Linear {
            from: Color::hex(0x8e1d27),
            to: Color::hex(0x5d0f17),
            angle_deg: 0.0,
        },
        [0.0; 4],
        0.0,
        Color::TRANSPARENT,
    );
    // The swallow-tail.
    for (x, w) in [(rx, rw * 0.42), (rx + rw * 0.58, rw * 0.42)] {
        ctx.rect(
            Rect::new(x, tail - 14.0 * px, w, 14.0 * px),
            Color::hex(0x741722),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
    }

    // The turning leaf: it lifts off one page, narrows toward the gutter and lies down on
    // the other.
    if let Some((t, from)) = turn {
        let k = (t / TURN_S).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let forward = from < spread;
        let a = k * std::f32::consts::PI;
        let wide = half * a.cos().abs();
        let on_right = (k < 0.5) == forward;
        let leaf = if on_right {
            Rect::new(gutter, pages.y - 6.0 * px * a.sin(), wide, pages.h)
        } else {
            Rect::new(gutter - wide, pages.y - 6.0 * px * a.sin(), wide, pages.h)
        };
        ctx.shadow(
            leaf,
            0.0,
            24.0 * px,
            Color::BLACK.with_alpha(0.35 * a.sin()),
        );
        paper(ctx, leaf, !on_right, 99);
        ctx.rect(
            leaf,
            Color::hex(0x3a2410).with_alpha(0.25 * (1.0 - a.cos().abs())),
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
    }
}

fn spec(text: &str, size: f32, family: &str, color: u32) -> TextSpec {
    TextSpec {
        text: text.into(),
        size,
        weight: 400,
        color: Color::hex(color),
        align: TextAlign::Center,
        line_height: 1.25,
        family: Some(family.into()),
        ..Default::default()
    }
}

/// The title page: the kind, the title, the author and when, and an earlier reader's
/// pencilled note of what the book gives.
fn title_page(ctx: &mut DrawCtx, book: &Book, area: Rect) {
    let px = ctx.px;
    let w = area.w - 190.0 * px;
    let x = area.x + 95.0 * px;
    let cx = area.x + area.w * 0.5;
    let mut y = area.y + 118.0 * px;

    let kind = TextSpec {
        uppercase: true,
        letter_spacing: 0.25,
        weight: 700,
        ..spec(&book.kind, 16.0 * px, DISPLAY_CAPS_FONT, RUBRIC)
    };
    y += ctx.paragraph(&kind, Vec2::new(x, y), w).y + 22.0 * px;
    ornament(
        ctx,
        Vec2::new(cx, y),
        70.0 * px,
        Color::hex(INK).with_alpha(0.75),
    );
    y += 30.0 * px;
    let title = TextSpec {
        weight: 900,
        line_height: 1.08,
        ..spec(&book.title, 54.0 * px, DISPLAY_FONT, INK)
    };
    y += ctx.paragraph(&title, Vec2::new(x, y), w).y + 26.0 * px;
    ornament(
        ctx,
        Vec2::new(cx, y),
        70.0 * px,
        Color::hex(INK).with_alpha(0.75),
    );
    y += 40.0 * px;
    if !book.author.is_empty() {
        let by = TextSpec {
            italic: true,
            ..spec("by", 19.0 * px, BOOK_FONT, 0x5a4530)
        };
        y += ctx.paragraph(&by, Vec2::new(x, y), w).y + 6.0 * px;
        let author = spec(&book.author, 24.0 * px, BOOK_FONT, INK);
        y += ctx.paragraph(&author, Vec2::new(x, y), w).y + 16.0 * px;
    }
    if !book.written.is_empty() {
        let when = TextSpec {
            italic: true,
            ..spec(&book.written, 18.0 * px, BOOK_FONT, 0x6a5238)
        };
        ctx.paragraph(&when, Vec2::new(x, y), w);
    }

    // A printer's mark low on the page.
    let mark = Vec2::new(cx, area.y + area.h - 250.0 * px);
    let rad = 30.0 * px;
    ctx.rect(
        Rect::new(mark.x - rad, mark.y - rad, rad * 2.0, rad * 2.0),
        Color::TRANSPARENT,
        rad,
        1.6 * px,
        Color::hex(INK).with_alpha(0.6),
    );
    ctx.rect(
        Rect::new(
            mark.x - rad + 5.0 * px,
            mark.y - rad + 5.0 * px,
            (rad - 5.0 * px) * 2.0,
            (rad - 5.0 * px) * 2.0,
        ),
        Color::TRANSPARENT,
        rad,
        0.8 * px,
        Color::hex(INK).with_alpha(0.5),
    );
    let letter = book
        .title
        .trim_start_matches("The ")
        .trim_start_matches("A ")
        .chars()
        .next()
        .unwrap_or('B')
        .to_string();
    let l = TextSpec {
        weight: 900,
        wrap: false,
        rich: false,
        ..spec(&letter, 30.0 * px, DISPLAY_FONT, RUBRIC)
    };
    ctx.text_spec(&l, mark, Vec2::splat(0.5));

    // The pencilled note.
    if !book.teaches.is_empty() {
        // Caveat has one weight (500); asking for another sends the text to a fallback face.
        let note = TextSpec {
            weight: 500,
            align: TextAlign::Left,
            line_height: 1.05,
            ..spec(&book.teaches, 27.0 * px, HAND_FONT, PENCIL)
        };
        let nw = area.w - 230.0 * px;
        let at = Vec2::new(area.x + 120.0 * px, area.y + area.h - 172.0 * px);
        ctx.paragraph(
            &TextSpec {
                color: Color::hex(PENCIL).with_alpha(0.85),
                ..note
            },
            at,
            nw,
        );
    }
}

/// A page of text with its running head and number.
fn text_page(
    ctx: &mut DrawCtx,
    book: &Book,
    layout: &Layout,
    page: usize,
    area: Rect,
    block: Rect,
    is_left: bool,
) {
    let px = ctx.px;
    let dim = 0x6a5238;
    // The running head: the book on the left page, the chapter on the right.
    let head_text = if is_left {
        book.title.clone()
    } else {
        layout.chapter_of[page].clone()
    };
    let head = TextSpec {
        uppercase: is_left,
        letter_spacing: if is_left { 0.22 } else { 0.0 },
        italic: !is_left,
        weight: if is_left { 700 } else { 400 },
        ..spec(
            &head_text,
            if is_left { 13.0 } else { 17.0 } * px,
            if is_left {
                DISPLAY_CAPS_FONT
            } else {
                BOOK_FONT
            },
            dim,
        )
    };
    let hy = area.y + 48.0 * px;
    ctx.paragraph(&head, Vec2::new(block.x, hy), block.w);
    ctx.line(
        Vec2::new(block.x, hy + 30.0 * px),
        Vec2::new(block.x + block.w, hy + 30.0 * px),
        0.8 * px,
        Color::hex(dim).with_alpha(0.55),
        0.0,
    );
    // The folio.
    let folio = spec(&page.to_string(), 17.0 * px, BOOK_FONT, dim);
    ctx.paragraph(
        &folio,
        Vec2::new(block.x, area.y + area.h - 58.0 * px),
        block.w,
    );

    for piece in &layout.pages[page] {
        match piece {
            Piece::Heading { text, y } => {
                let s = heading(px, text);
                let h = ctx
                    .paragraph(&s, Vec2::new(block.x, block.y + y), block.w)
                    .y;
                ornament(
                    ctx,
                    Vec2::new(block.x + block.w * 0.5, block.y + y + h + 12.0 * px),
                    50.0 * px,
                    Color::hex(RUBRIC).with_alpha(0.8),
                );
            }
            Piece::Para { text, y } => {
                ctx.paragraph(&body(px, text), Vec2::new(block.x, block.y + y), block.w);
            }
            Piece::Drop { initial, head, y } => {
                let cap = initial_spec(px, initial);
                let size = ctx.measure(&cap);
                // Its cap height on the first line's cap height, its foot on the third
                // line's baseline.
                let at = Vec2::new(block.x - 2.0 * px, block.y + y - size.y * 0.14);
                ctx.label(&cap, at);
                let beside = size.x + 12.0 * px;
                ctx.paragraph(
                    &body(px, head),
                    Vec2::new(block.x + beside, block.y + y),
                    block.w - beside,
                );
            }
            Piece::Fleuron { y, end } => {
                let c = Vec2::new(
                    block.x + block.w * 0.5,
                    block.y + y + if *end { 26.0 } else { 18.0 } * px,
                );
                ornament(ctx, c, 60.0 * px, Color::hex(RUBRIC).with_alpha(0.8));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_books_load_with_their_words() {
        let books = load();
        assert!(books.len() >= 10, "{} books", books.len());
        let herbal = books.iter().find(|b| b.id == "a_hedge_herbal").unwrap();
        assert_eq!(herbal.kind, "Herbal");
        assert!(herbal.chapters[0].paragraphs[0].starts_with("[b]Woundwort.[/b]"));
        assert!(!herbal.chapters[0].headed());
    }

    #[test]
    fn a_cut_closes_and_reopens_its_spans() {
        let (head, tail) = split_words("[b]The first rule.[/b] In the first minute", 2);
        assert_eq!(head, "[b]The first[/b]");
        assert_eq!(tail, "[b]rule.[/b] In the first minute");
        let (c, rest) = initial("[b]Woundwort.[/b] Grows").unwrap();
        assert_eq!(c, "W");
        assert_eq!(rest, "[b]oundwort.[/b] Grows");
    }
}
