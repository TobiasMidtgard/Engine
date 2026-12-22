//! Pictures of what turns (`--script kit_mills`): a timber and a stone windmill (860, close at
//! the sails 861, the same a moment later 862, on its stage 863), a watermill on its race (864,
//! close at the wheel 865), a smithy (866), a lighthouse by day (867), its lamp (868) and at
//! dusk (869), the smithy at dusk (870),
//! the lighthouse's beams from the side (871). `MILL_ONLY` "860,864", `MILL_WAIT` frames a view,
//! `MILL_HOUR`, `MILL_TRY` "x y z x y z hour; ..." trial views from 880 on.

use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::{Cover, Style};

use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, stamp, viewport_only};
use crate::town_settle::{Plan, Rect, meadow};

const TIMBER: DVec3 = DVec3::new(0.0, 0.0, 0.0);
const STONE: DVec3 = DVec3::new(-26.0, 0.0, 14.0);
const WATER: DVec3 = DVec3::new(34.0, 0.0, 6.0);
const SMITHY: DVec3 = DVec3::new(62.0, 0.0, 4.0);
const LIGHT: DVec3 = DVec3::new(-70.0, 0.0, 30.0);

/// Where the land ends, along z.
const SHORE: f64 = 41.0;

/// The sea past the shore, and grass about everything that gets built.
fn sea_and_grass(world: &mut World) {
    use engine_water::{WaterBody, WaveSettings};
    world.spawn((
        Name::new("Sea"),
        Transform::from_xyz(0.0, -0.9, 0.0),
        WaterBody::ocean().with_waves(WaveSettings::lake(900.0)),
    ));
    let box_at = |at: DVec3, x: f64, z: f64| Rect {
        mid: DVec2::new(at.x, at.z),
        half: DVec2::new(x, z),
        yaw: 0.0,
    };
    let taken = vec![
        box_at(TIMBER, 4.4, 4.4),
        box_at(STONE, 4.4, 4.4),
        box_at(WATER, 8.0, 7.0),
        box_at(SMITHY, 4.6, 4.6),
        box_at(LIGHT, 3.6, 3.6),
    ];
    for (middle, reach) in [
        (DVec2::new(18.0, 0.0), 62.0),
        (DVec2::new(-70.0, 12.0), 46.0),
    ] {
        let plan = Plan {
            middle,
            reach,
            taken: taken.clone(),
            ..Plan::default()
        };
        let mid = DVec3::new(middle.x, 0.0, middle.y);
        let field = meadow(&plan, mid, &mut |p| (p.y < SHORE - 0.6).then_some(0.0));
        world.spawn((Name::new("Grass"), Transform::from_translation(mid), field));
    }
}

/// A view: its number, its name, the hour, the eye and what it looks at.
type View = (usize, &'static str, f32, DVec3, DVec3);

pub fn kit_mills(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let number = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f32>().ok());
    let wait = number("MILL_WAIT").unwrap_or(16.0) as u32;
    let hour = number("MILL_HOUR").unwrap_or(16.2);
    let only = std::env::var("MILL_ONLY").unwrap_or_default();
    let wanted =
        move |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    // (Everything faces -Z, where the afternoon sun is.)
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            for (_, mut t) in world
                .query::<(&MeshRenderer, &mut Transform)>()
                .iter_mut(world)
            {
                t.scale *= 6.0;
                // (It ends at the shore behind the lighthouse.)
                t.translation = DVec3::new(0.0, 0.0, SHORE - 480.0);
            }
            sea_and_grass(world);
            editor.grid = false;
            editor.icons = false;
            editor.tool = crate::editor::Tool::Select;
            for (key, size, style, cover, at) in [
                ("windmill", [2, 2, 3], Style::Timber, Cover::Shingle, TIMBER),
                ("windmill", [2, 2, 3], Style::Stone, Cover::Thatch, STONE),
                ("watermill", [3, 2, 2], Style::Stone, Cover::Slate, WATER),
                ("smithy", [2, 2, 1], Style::Stone, Cover::Clay, SMITHY),
                ("lighthouse", [2, 2, 5], Style::Stone, Cover::Copper, LIGHT),
            ] {
                stamp(world, editor, key, size, style, Some(cover), at, 2);
            }
        })),
        Step::Wait(3),
    ];
    let mut views: Vec<View> = vec![
        (
            860,
            "two_windmills",
            hour,
            TIMBER + v(14.0, 2.4, -24.0),
            v(-9.0, 7.2, 4.0),
        ),
        (
            861,
            "the_sails",
            hour,
            TIMBER + v(6.0, 5.2, -13.0),
            TIMBER + v(0.0, 9.6, -3.0),
        ),
        (
            862,
            "the_sails_a_moment_later",
            hour,
            TIMBER + v(6.0, 5.2, -13.0),
            TIMBER + v(0.0, 9.6, -3.0),
        ),
        (
            863,
            "the_stage",
            hour,
            TIMBER + v(-9.5, 5.0, -8.0),
            TIMBER + v(0.0, 4.0, 0.0),
        ),
        (
            864,
            "a_watermill",
            9.6,
            WATER + v(-15.0, 3.0, -15.0),
            WATER + v(-3.0, 2.6, 0.0),
        ),
        (
            865,
            "the_wheel",
            9.6,
            WATER + v(-11.5, 2.3, -6.0),
            WATER + v(-7.0, 1.6, 0.4),
        ),
        (
            866,
            "a_smithy",
            hour,
            SMITHY + v(3.0, 1.9, -10.0),
            SMITHY + v(0.0, 1.6, 0.0),
        ),
        (
            867,
            "a_lighthouse",
            hour,
            LIGHT + v(12.0, 2.0, -26.0),
            LIGHT + v(0.0, 9.0, 0.0),
        ),
        (
            868,
            "the_lamp",
            hour,
            LIGHT + v(5.5, 17.6, -6.5),
            LIGHT + v(0.0, 16.4, 0.0),
        ),
        (
            869,
            "the_lighthouse_at_dusk",
            18.8,
            LIGHT + v(12.0, 2.0, -26.0),
            LIGHT + v(0.0, 9.0, 0.0),
        ),
        (
            870,
            "the_smithy_at_dusk",
            18.8,
            SMITHY + v(1.8, 1.8, -8.2),
            SMITHY + v(0.3, 1.5, 0.0),
        ),
        (
            871,
            "the_beams",
            18.8,
            LIGHT + v(-30.0, 2.6, -15.0),
            LIGHT + v(0.0, 11.0, 0.0),
        ),
    ];
    let tries = std::env::var("MILL_TRY").unwrap_or_default();
    for (k, t) in tries
        .split(';')
        .filter(|t| !t.trim().is_empty())
        .enumerate()
    {
        let n: Vec<f64> = t
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [a, b, c, d, e, f, ..] = n[..] {
            let hour = n.get(6).map_or(hour, |h| *h as f32);
            views.push((880 + k, "try", hour, v(a, b, c), v(d, e, f)));
        }
    }
    let mut first = true;
    for (n, name, hour, eye, to) in views {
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
    ShotScript::new(dir, steps)
}
