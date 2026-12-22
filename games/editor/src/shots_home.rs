//! Pictures of what stands in a house and on a square, close up (`--script kit_home`): a
//! room open on two sides like a doll's house, a smithy, a tavern's counter, a market with a
//! stall of every trade, a fountain, an altar, a kitchen garden, and a lord's hall by
//! candlelight.

use std::f64::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::{KitPiece, Style};

use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the room, the trades and the square lie along x.
const ROOM: f64 = 0.0;
const TRADES: f64 = 26.0;
const SQUARE: f64 = 58.0;
const HALL: f64 = -32.0;

fn put(world: &mut World, key: &str, at: [f64; 3], yaw: f64, seed: u32) {
    let piece = KitPiece::new(key, Style::Timber).seed(seed);
    kit(world, piece, DVec3::from(at), yaw);
}

/// Cobbles, `nx` by `nz` cells about `x`.
fn cobbles(world: &mut World, x: f64, nx: i32, nz: i32) {
    for i in 0..nx {
        for k in 0..nz {
            let at = [
                x + (i as f64 - (nx - 1) as f64 * 0.5) * 4.0,
                0.0,
                (k as f64 - (nz - 1) as f64 * 0.5) * 4.0,
            ];
            put(world, "paving", at, 0.0, 0);
        }
    }
}

/// A room of three cells by two at `x`: its floor, its back wall and its left wall.
fn room(world: &mut World, x: f64) {
    for i in 0..3 {
        for k in 0..2 {
            let at = [x - 4.0 + 4.0 * i as f64, 0.0, -2.0 + 4.0 * k as f64];
            put(world, "floor", at, 0.0, 25 * (i + 3 * k) as u32);
        }
        let key = if i == 1 { "wall" } else { "window" };
        put(world, key, [x - 4.0 + 4.0 * i as f64, 0.0, -4.0], PI, 0);
    }
    for (k, key) in ["window", "wall"].into_iter().enumerate() {
        let at = [x - 6.0, 0.0, -2.0 + 4.0 * k as f64];
        put(world, key, at, -FRAC_PI_2, 0);
    }
    put(world, "corner", [x - 6.0, 0.0, -4.0], 0.0, 0);
}

fn build(world: &mut World) {
    let f = 0.12;
    cobbles(world, ROOM, 6, 5);
    room(world, ROOM);
    let x = ROOM;
    put(world, "hearth", [x, f, -3.3], 0.0, 0);
    put(world, "table", [x - 0.4, f, 0.7], 0.06, 25);
    put(world, "chair", [x - 0.9, f, -0.15], 0.1, 0);
    put(world, "chair", [x + 0.3, f, -0.2], -0.25, 25);
    put(world, "chair", [x + 1.05, f, 0.75], -FRAC_PI_2 - 0.2, 50);
    put(world, "bench", [x - 0.4, f, 1.55], PI, 25);
    put(world, "bed", [x + 4.7, f, -2.6], 0.0, 1);
    put(world, "bed", [x + 3.2, f, -2.6], 0.0, 29);
    put(world, "barrel", [x - 5.2, f, -3.2], 0.0, 0);
    put(world, "crate", [x - 5.3, f, -2.2], 0.2, 25);
    put(world, "stoop", [x - 5.4, f, 1.6], FRAC_PI_2, 25);

    cobbles(world, TRADES, 7, 4);
    let x = TRADES;
    put(world, "workbench", [x - 8.0, 0.08, 0.0], 0.0, 0);
    put(world, "timber_stack", [x - 8.2, 0.08, -2.6], 0.0, 0);
    put(world, "anvil", [x - 3.4, 0.08, 0.2], 0.3, 0);
    put(world, "brazier", [x - 1.6, 0.08, -1.0], 0.0, 0);
    put(world, "barrel", [x - 4.6, 0.08, -1.8], 0.0, 25);
    put(world, "barrel", [x - 3.9, 0.08, -2.2], 0.0, 50);
    put(world, "crate", [x - 2.9, 0.08, -2.4], 0.4, 0);
    put(world, "counter", [x + 4.0, 0.08, 0.0], 0.0, 0);
    put(world, "bench", [x + 3.4, 0.08, 1.6], 0.1, 0);
    put(world, "barrel", [x + 3.2, 0.08, -1.7], 0.0, 0);
    put(world, "barrel", [x + 4.0, 0.08, -1.8], 0.0, 75);
    put(world, "altar", [x + 9.6, 0.08, -0.6], 0.0, 1);

    cobbles(world, SQUARE, 10, 7);
    let x = SQUARE;
    for (k, (dx, z, yaw)) in [
        (-8.0, -4.6, 0.12),
        (-4.2, -5.2, 0.05),
        (0.0, -5.4, 0.0),
        (4.2, -5.2, -0.05),
        (8.0, -4.6, -0.12),
    ]
    .into_iter()
    .enumerate()
    {
        put(world, "stall", [x + dx, 0.08, z], yaw, k as u32);
    }
    put(world, "fountain", [x, 0.08, 2.6], 0.0, 0);
    put(world, "lamp", [x - 6.2, 0.08, -1.6], 0.4, 0);
    put(world, "lamp", [x + 6.2, 0.08, -1.6], PI - 0.4, 0);
    put(world, "signpost", [x - 7.0, 0.08, 4.4], 0.4, 1);
    put(world, "bench", [x - 3.4, 0.08, 2.4], FRAC_PI_2, 0);
    put(world, "barrel", [x + 6.6, 0.08, -4.2], 0.0, 25);
    put(world, "crate", [x + 6.0, 0.08, -5.4], 0.3, 0);
    put(world, "crate", [x + 6.05, 0.78, -5.4], 0.6, 25);
    put(world, "plot", [x + 8.0, 0.08, 6.0], 0.0, 0);
    put(world, "plot", [x + 12.2, 0.08, 6.0], 0.0, 25);
}

/// A lord's hall of four cells by three at [`HALL`], open to the south: the high seat between
/// banners, the long table under a wheel of candles, books and plate along the left wall, arms
/// on the right.
fn hall(world: &mut World) {
    let (x, f) = (HALL, 0.12);
    let castle = |world: &mut World, key: &str, at: [f64; 3], yaw: f64, seed: u32| {
        let piece = KitPiece::new(key, Style::Castle).seed(seed);
        kit(world, piece, DVec3::from(at), yaw);
    };
    cobbles(world, x, 7, 6);
    for i in 0..4 {
        for k in 0..3 {
            let at = [x - 6.0 + 4.0 * i as f64, 0.0, -4.0 + 4.0 * k as f64];
            castle(world, "floor", at, 0.0, 25 * (i + 3 * k) as u32);
            // The storey above, over the back of the hall.
            if k < 2 {
                let up = KitPiece::new("floor", Style::Timber).level(1);
                kit(world, up, DVec3::new(at[0], 3.0, at[2]), 0.0);
            }
        }
        castle(world, "wall", [x - 6.0 + 4.0 * i as f64, 0.0, -6.0], PI, 0);
    }
    for (k, key) in ["wall", "window", "wall"].into_iter().enumerate() {
        let z = -4.0 + 4.0 * k as f64;
        castle(world, key, [x - 8.0, 0.0, z], -FRAC_PI_2, 0);
        castle(world, key, [x + 8.0, 0.0, z], FRAC_PI_2, 0);
    }
    // (Seeds 1, 26, 51: the blue house with the white tower.)
    let back = -5.55;
    put(world, "throne", [x, f, back + 1.0], 0.0, 1);
    for s in [-1.0, 1.0] {
        put(world, "banner", [x + s * 2.0, f, back], 0.0, 1);
        put(world, "candle_stand", [x + s * 1.6, f, -3.7], 0.0, 1);
    }
    let left = x - 7.55;
    put(world, "dresser", [left + 0.27, f, -3.6], FRAC_PI_2, 1);
    put(world, "bookcase", [x - 5.4, f, back + 0.2], 0.0, 1);
    put(world, "bookcase", [x - 4.1, f, back + 0.2], 0.0, 26);
    put(world, "chest", [left + 0.32, f, -1.4], FRAC_PI_2, 26);
    put(world, "shelf", [left, f, 3.4], FRAC_PI_2, 1);
    let right = x + 7.55;
    put(world, "arms_rack", [right - 0.3, f, -3.2], -FRAC_PI_2, 1);
    put(world, "banner", [right, f, -5.0], -FRAC_PI_2, 2);
    put(world, "hearth", [x + 4.8, f, back + 0.5], 0.0, 0);
    put(world, "rug", [x - 4.6, f, -2.6], 0.0, 3);
    put(world, "chair", [x - 4.9, f, -2.9], 0.6, 0);
    let table = KitPiece::new("table", Style::Timber)
        .sized([2.6, 0.0, 0.95])
        .seed(25);
    kit(world, table, DVec3::new(x + 0.2, f, 0.4), 0.0);
    for s in [-1.0, 1.0] {
        let bench = KitPiece::new("bench", Style::Timber).sized([2.2, 0.0, 0.0]);
        let yaw = if s < 0.0 { 0.0 } else { PI };
        kit(world, bench, DVec3::new(x + 0.2, f, 0.4 + 0.85 * s), yaw);
    }
    put(world, "chandelier", [x + 0.2, f, 0.4], 0.3, 1);
    put(world, "rug", [x + 0.2, f, 0.4], 0.0, 1);
}

/// Hay in the yard, a flight of stairs, and a pond with its jetty and a footbridge, clear of the rest.
fn yard(world: &mut World) {
    let s = SQUARE;
    put(world, "hay", [s - 5.0, 0.0, 13.6], 0.4, 1);
    put(world, "hay", [s - 7.4, 0.0, 12.2], 2.1, 2);
    put(world, "stairs", [s + 1.6, 0.0, 14.0], PI, 0);
    put(world, "pond", [s - 2.0, 0.0, 27.0], 0.0, 0);
    if let Some((up, body)) = crate::kit::water("pond") {
        let at = DVec3::new(s - 2.0, 0.0, 27.0) + up.as_dvec3();
        world.spawn((Transform::from_translation(at), body));
    }
    put(world, "jetty", [s - 2.0, 0.0, 22.9], 0.0, 0);
    put(world, "bridge", [s + 9.0, 0.0, 26.0], 0.5, 0);
}

/// Views 760 on, the palette's from 790: `HOME_ONLY` ("760,763") takes those; `HOME_WAIT` is the frames before each.
pub fn kit_home(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let wait = std::env::var("HOME_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let only = std::env::var("HOME_ONLY").unwrap_or_default();
    let wanted = |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    let (r, t, s) = (ROOM, TRADES, SQUARE);
    let h = HALL;
    let views: [(&'static str, f32, DVec3, DVec3); 25] = [
        ("a_home", 11.0, v(r + 5.6, 3.9, 6.6), v(r - 0.4, 0.8, -1.4)),
        (
            "the_hearth",
            18.4,
            v(r + 0.7, 1.7, 0.4),
            v(r - 0.1, 1.15, -3.3),
        ),
        (
            "the_table",
            11.0,
            v(r + 1.3, 1.75, 2.5),
            v(r - 0.4, 0.75, 0.5),
        ),
        (
            "the_beds",
            11.0,
            v(r + 2.2, 1.95, 0.4),
            v(r + 4.2, 0.5, -2.7),
        ),
        (
            "the_workbench",
            11.0,
            v(t - 6.7, 1.75, 2.1),
            v(t - 8.0, 0.75, 0.0),
        ),
        (
            "the_anvil",
            11.0,
            v(t - 2.3, 1.55, 2.0),
            v(t - 3.2, 0.6, 0.0),
        ),
        (
            "the_counter",
            11.0,
            v(t + 5.7, 1.85, 2.7),
            v(t + 3.9, 0.85, -0.2),
        ),
        (
            "the_altar",
            11.0,
            v(t + 10.7, 1.8, 1.8),
            v(t + 9.55, 0.85, -0.6),
        ),
        (
            "the_market",
            10.4,
            v(s + 5.4, 3.6, 11.2),
            v(s - 1.4, 1.0, -3.0),
        ),
        (
            "the_greengrocer",
            10.4,
            v(s - 6.7, 1.75, -1.7),
            v(s - 8.1, 1.25, -4.7),
        ),
        (
            "the_baker_and_the_cheeses",
            10.4,
            v(s - 2.0, 1.8, -1.5),
            v(s - 2.3, 1.25, -5.2),
        ),
        (
            "the_fishmonger",
            10.4,
            v(s + 3.6, 1.8, -2.4),
            v(s + 4.3, 1.2, -5.2),
        ),
        (
            "the_potter",
            10.4,
            v(s + 7.0, 1.75, -1.8),
            v(s + 8.1, 1.25, -4.7),
        ),
        ("the_fountain", 10.4, v(s + 3.2, 2.5, 7.4), v(s, 1.0, 2.6)),
        (
            "the_kitchen_garden",
            10.4,
            v(s + 6.2, 2.2, 10.4),
            v(s + 8.8, 0.5, 5.8),
        ),
        (
            "the_signpost",
            10.4,
            v(s - 5.4, 1.8, 7.6),
            v(s - 6.6, 1.6, 4.4),
        ),
        (
            "the_hall",
            18.4,
            v(h + 4.4, 2.1, 5.4),
            v(h - 0.9, 1.2, -4.0),
        ),
        (
            "the_high_seat",
            18.4,
            v(h + 1.5, 1.7, -0.7),
            v(h - 0.1, 1.45, -5.0),
        ),
        (
            "the_books",
            18.4,
            v(h - 3.0, 1.7, -0.6),
            v(h - 5.5, 1.1, -4.8),
        ),
        (
            "the_arms",
            18.4,
            v(h + 4.3, 1.7, -0.9),
            v(h + 7.2, 1.2, -4.0),
        ),
        (
            "the_dresser",
            11.0,
            v(h - 5.0, 1.65, -1.6),
            v(h - 7.4, 1.05, -3.4),
        ),
        // (Behind the square: 781 to 784.)
        (
            "the_hay",
            10.4,
            v(s - 3.4, 1.75, 17.2),
            v(s - 5.0, 0.6, 13.6),
        ),
        (
            "the_stairs",
            10.4,
            v(s - 1.4, 2.2, 10.2),
            v(s + 1.7, 1.45, 15.4),
        ),
        (
            "the_pond",
            10.4,
            v(s + 3.4, 2.3, 21.4),
            v(s - 1.8, 0.1, 26.6),
        ),
        (
            "the_footbridge",
            10.4,
            v(s + 5.8, 2.2, 20.4),
            v(s + 9.2, 0.6, 26.2),
        ),
    ];
    let mut steps = vec![
        Step::Do(Box::new(|world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            editor.tool = crate::editor::Tool::Select;
            build(world);
            hall(world);
            yard(world);
        })),
        Step::Wait(3),
    ];
    let mut first = true;
    for (k, (name, hour, eye, to)) in views.into_iter().enumerate() {
        let n = 760 + k;
        if !wanted(n) {
            continue;
        }
        steps.push(Step::Do(Box::new(move |world, _| hold_hour(world, hour))));
        steps.push(Step::Camera(eye, to));
        steps.push(Step::Wait(if first { wait * 2 } else { wait }));
        first = false;
        steps.push(Step::Shot(Box::leak(
            format!("{n}_{name}").into_boxed_str(),
        )));
    }
    // The Build tool's palette, a tab at a time, over the market.
    for (k, (name, blueprint, piece)) in [
        ("blueprints", Some("house"), "wall"),
        ("walls_and_roofs", None, "window"),
        ("castle", None, "tower"),
        ("furnish", None, "table"),
    ]
    .into_iter()
    .enumerate()
    {
        let n = 790 + k;
        if !wanted(n) {
            continue;
        }
        steps.push(Step::Do(Box::new(move |world, editor| {
            hold_hour(world, 10.4);
            editor.tool = crate::editor::Tool::Build;
            editor.build.blueprint = blueprint;
            editor.build.piece = piece;
        })));
        steps.push(Step::Camera(v(s - 5.4, 3.0, 12.6), v(s - 2.4, 1.6, -3.0)));
        steps.push(Step::Wait(wait * 2));
        steps.push(Step::Shot(Box::leak(
            format!("{n}_the_palette_{name}").into_boxed_str(),
        )));
    }
    ShotScript::new(dir, steps)
}

/// "Paint houses" (`--script kit_paint`): a street of ten houses as the blueprints stamp them
/// (800), the same street after one Shift+click (801), a house of it close up before and
/// after (802, 803), and the brush in the palette over the street (804). `HOME_ONLY` and
/// `HOME_WAIT` as for [`kit_home`].
pub fn kit_paint(dir: impl Into<PathBuf>) -> ShotScript {
    use engine_kit::Cover;
    let v = DVec3::new;
    let wait = std::env::var("HOME_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let only = std::env::var("HOME_ONLY").unwrap_or_default();
    let wanted =
        move |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    let street = (v(-1.6, 3.3, 25.0), v(0.3, 2.6, -10.0));
    let near = (v(3.2, 1.9, 2.4), v(-7.2, 2.3, -5.4));
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            editor.tool = crate::editor::Tool::Select;
            if let Some(kind) = crate::town_lines::find("street") {
                let way: Vec<DVec3> = (0..8)
                    .map(|k| v(0.0, 0.0, 30.0 - 12.0 * k as f64))
                    .collect();
                crate::town_lines::lay(world, kind, &way);
            }
            let (t, s) = (Style::Timber, Style::Stone);
            for (k, (key, size, style, cover)) in [
                ("townhouse", [2, 3, 3], t, Cover::Clay),
                ("house", [3, 2, 2], t, Cover::Clay),
                ("house", [3, 2, 2], s, Cover::Slate),
                ("townhouse", [2, 3, 3], t, Cover::Slate),
                ("house", [3, 2, 2], t, Cover::Shingle),
            ]
            .into_iter()
            .enumerate()
            {
                let z = 7.0 - 13.0 * k as f64;
                // (Fronts to the street: a quarter turn one way, the other across it.)
                crate::shots_kit::stamp(
                    world,
                    editor,
                    key,
                    size,
                    style,
                    Some(cover),
                    v(-10.0, 0.0, z),
                    1,
                );
                let across = [("house", [3, 2, 2], t), ("townhouse", [2, 3, 3], t)][k % 2];
                crate::shots_kit::stamp(
                    world,
                    editor,
                    across.0,
                    across.1,
                    if k == 3 { s } else { across.2 },
                    Some(cover),
                    v(10.0, 0.0, z - 3.0),
                    3,
                );
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.6))),
    ];
    let (mut first, mut plain) = (true, true);
    for (n, name, (eye, to), painted) in [
        (800, "a_street_as_built", street, false),
        (802, "a_house_as_built", near, false),
        (801, "the_street_painted", street, true),
        (803, "the_house_painted", near, true),
        (804, "the_paint_brush", street, true),
    ] {
        if !wanted(n) {
            continue;
        }
        if painted && plain {
            plain = false;
            steps.push(Step::Do(Box::new(|world, editor| {
                let houses: Vec<Entity> = crate::town::buildings(world)
                    .into_iter()
                    .map(|(b, _)| b)
                    .collect();
                crate::town_paint::paint(world, editor, &houses);
                editor.selection.clear();
            })));
        }
        if n == 804 {
            steps.push(Step::Do(Box::new(|_, editor| {
                editor.tool = crate::editor::Tool::Build;
                editor.build.paint.brush = true;
            })));
        }
        steps.push(Step::Camera(eye, to));
        steps.push(Step::Wait(if first { wait * 2 } else { wait }));
        first = false;
        steps.push(Step::Shot(Box::leak(
            format!("{n}_{name}").into_boxed_str(),
        )));
    }
    ShotScript::new(dir, steps)
}
