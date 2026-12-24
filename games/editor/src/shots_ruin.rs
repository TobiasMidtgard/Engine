//! Pictures of houses and castles fallen to ruin (`--script kit_ruin`): one row of the same
//! house from whole to foundations (840), each close up (839 the whole one,
//! 841 to 844), a stone chapel and a
//! timber barn in ruins (845), a castle wall with a tower and a gate before and after
//! (846, 847) and its round tower's door (849), and the brush in the palette (848). `RUIN_ONLY` "840,843", `RUIN_WAIT` frames
//! a view, `RUIN_TRY` "how green seed; ..." renders the close house at those (850 on).

use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::{Cover, KitPiece, Style};

use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, kit, viewport_only};
use crate::town_ruin::{STATES, ruin_with};

/// Where the castle stands.
const CASTLE: DVec3 = DVec3::new(14.0, 0.0, 60.0);
/// Where the chapel and the farmhouse stand.
const OLD: DVec3 = DVec3::new(-58.0, 0.0, 40.0);

/// A view: its number, its name, the eye and what it looks at.
type View = (usize, &'static str, DVec3, DVec3);

pub fn kit_ruin(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let wait: u32 = std::env::var("RUIN_WAIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(16);
    let only = std::env::var("RUIN_ONLY").unwrap_or_default();
    let wanted =
        move |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    let row = (0..=STATES.len()).any(|k| wanted(839 + k)) || wanted(848);
    let old = wanted(845);
    let castle = wanted(846) || wanted(847) || wanted(849);
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            for (_, mut t) in world
                .query::<(&MeshRenderer, &mut Transform)>()
                .iter_mut(world)
            {
                t.scale *= 6.0;
            }
            editor.grid = false;
            editor.icons = false;
            editor.tool = crate::editor::Tool::Select;
            if row {
                for (k, (_, how, green, _)) in STATES.into_iter().enumerate() {
                    let at = v(28.0 - 14.0 * k as f64, 0.0, 0.0);
                    let cover = Some(Cover::Clay);
                    let house = crate::shots_kit::stamp(
                        world,
                        editor,
                        "house",
                        [3, 2, 2],
                        Style::Stone,
                        cover,
                        at,
                        2,
                    );
                    if let Some(b) = house {
                        ruin_with(world, b, how, green, 3 + k as u32);
                    }
                }
            }
            if old {
                for (key, style, cover, x, how) in [
                    ("chapel", Style::Stone, Cover::Slate, -12.0, 0.5f32),
                    ("house", Style::Timber, Cover::Thatch, 12.0, 0.44),
                ] {
                    let at = OLD + v(-x, 0.0, 0.0);
                    let size = if key == "chapel" {
                        [2, 4, 2]
                    } else {
                        [4, 2, 1]
                    };
                    let house = crate::shots_kit::stamp(
                        world,
                        editor,
                        key,
                        size,
                        style,
                        Some(cover),
                        at,
                        2,
                    );
                    if let Some(b) = house {
                        ruin_with(world, b, how, 0.8, 5);
                    }
                }
            }
            if castle {
                stronghold(world);
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 16.4))),
    ];
    // (Everything faces -Z, where the afternoon sun is.)
    let close = |k: usize, n, name| {
        let x = 28.0 - 14.0 * k as f64;
        (n, name, v(x - 7.2, 2.4, -13.2), v(x + 0.4, 3.0, 0.0))
    };
    let views: Vec<View> = vec![
        (
            840,
            "from_whole_to_foundations",
            v(-2.0, 4.6, -30.0),
            v(-0.5, 3.3, 0.0),
        ),
        close(0, 839, "whole"),
        close(1, 841, "neglected"),
        close(2, 842, "abandoned"),
        close(3, 843, "a_ruin"),
        close(4, 844, "foundations"),
        (
            845,
            "a_chapel_and_a_farmhouse",
            OLD + v(-1.0, 3.4, -29.0),
            OLD + v(0.0, 4.4, 0.0),
        ),
        (
            846,
            "a_castle_wall",
            CASTLE + v(5.0, 2.6, -28.0),
            CASTLE + v(1.0, 5.2, 0.0),
        ),
        (
            849,
            "the_towers_door",
            CASTLE + v(14.6, 1.8, -11.5),
            CASTLE + v(15.4, 3.3, 0.0),
        ),
        (
            847,
            "the_castle_wall_in_ruins",
            CASTLE + v(5.0, 2.6, -28.0),
            CASTLE + v(1.0, 5.2, 0.0),
        ),
        (
            848,
            "the_ruin_brush",
            v(-2.0, 4.6, -30.0),
            v(-0.5, 3.3, 0.0),
        ),
    ];
    let mut first = true;
    for (n, name, eye, to) in views {
        if !wanted(n) {
            continue;
        }
        if n == 847 {
            steps.push(Step::Do(Box::new(|world, _| {
                let walls: Vec<Entity> = {
                    let mut q = world.query::<(Entity, &KitPiece, &Transform)>();
                    q.iter(world)
                        .filter(|(_, p, t)| {
                            crate::town_ruin::ruins(&p.piece)
                                && (t.translation - CASTLE).length() < 30.0
                        })
                        .map(|(e, _, _)| e)
                        .collect()
                };
                for (k, e) in walls.into_iter().enumerate() {
                    ruin_with(world, e, 0.5, 0.8, 9 + k as u32);
                }
            })));
        }
        if n == 849 {
            // Somebody is unloading at the tower's door.
            steps.push(Step::Do(Box::new(|world, _| {
                for (key, x, z, yaw, seed) in [
                    ("shop_goods", 15.7, -5.2, 3.0, 0),
                    ("cart", 11.6, -4.9, 2.7, 0),
                ] {
                    let piece = KitPiece::new(key, Style::Castle).seed(seed);
                    kit(world, piece, CASTLE + DVec3::new(x, 0.0, z), yaw);
                }
            })));
        }
        if n == 848 {
            steps.push(Step::Do(Box::new(|_, editor| {
                editor.tool = crate::editor::Tool::Build;
                editor.build.ruin.brush = true;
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

/// A gate between two towers with a stretch of wall on either side.
fn stronghold(world: &mut World) {
    let mut put = |key: &str, size: [f32; 3], x: f64, z: f64, seed: u32| {
        let piece = KitPiece::new(key, Style::Castle).sized(size).seed(seed);
        let at = CASTLE + DVec3::new(x, 0.0, z);
        kit(world, piece, at, std::f64::consts::PI);
    };
    put("gatehouse", [8.0, 9.0, 6.0], 0.0, 0.0, 0);
    put("curtain", [12.0, 7.0, 2.6], -10.0, 0.0, 150);
    put("curtain", [12.0, 7.0, 2.6], 10.0, 0.0, 50);
    put("tower", [7.0, 13.0, 7.0], -18.5, 0.0, 75);
    put("tower", [7.0, 13.0, 7.0], 18.5, 0.0, 100);
}
