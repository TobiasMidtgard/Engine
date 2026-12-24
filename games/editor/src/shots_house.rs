//! Pictures of houses out of parts (`--script kit_house`): the parts a house is made of (970),
//! a house with its parts drawn apart (971) and merged (972), eight houses out of the same
//! parts (973), a street of them (974), at its doors (975), at dusk (976), its roofs
//! (977), and the house apart beside itself (978). `HOUSE_ONLY` "970,974", `HOUSE_LOOK`
//! ("oak"), `HOUSE_LIVED` "off" (bare walls and roofs), `HOUSE_WAIT` frames a view,
//! `HOUSE_HOUR`, `HOUSE_TRY` "x y z x y z hour; ..." trial
//! views from 980 on.

use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::house::{self, BALCONY, Look, PARTY_LEFT, PARTY_RIGHT, Ready, SHOP, merge};
use engine_kit::{KitPiece, Style};

use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where each stands. (All look to -Z, where the afternoon sun is.)
const LAID_OUT: DVec3 = DVec3::new(-70.0, 0.0, 0.0);
const APART: DVec3 = DVec3::new(-34.0, 0.0, 0.0);
const MERGED: DVec3 = DVec3::new(-18.0, 0.0, 0.0);
const EIGHT: DVec3 = DVec3::new(62.0, 0.0, 0.0);
const STREET: DVec3 = DVec3::new(10.0, 0.0, -60.0);

const SIZE: [f32; 3] = [6.0, 8.4, 8.0];

fn house(look: &str, size: [f32; 3], seed: u32, flags: u32) -> KitPiece {
    KitPiece::new("house", Style::Timber)
        .look(look)
        .sized(size)
        .seed(seed)
        .flags(flags)
}

/// The look's parts, once they are read.
fn parts_of(world: &World, look: &str) -> Option<std::sync::Arc<Look>> {
    let any = house(look, SIZE, 1, 0);
    match world.get_resource::<house::Looks>()?.of(&any) {
        Ready::Look(look) => Some(look.clone()),
        _ => None,
    }
}

fn show(world: &mut World, name: &str, mesh: Mesh, look: &Look, at: DVec3, yaw: f64) {
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    world.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw as f32)),
        MeshRenderer::new(MeshRef::Handle(mesh), MaterialRef::Asset(look.day.clone())),
    ));
}

/// Every part of the look by itself, laid on the ground on its back like the pieces of a model
/// before one builds it: the walls first, then what is smaller.
fn lay_out(world: &mut World, look: &Look) {
    const WIDE: f64 = 21.0;
    let mut parts: Vec<(&house::plan::Part, &std::sync::Arc<Mesh>)> = Vec::new();
    for (name, all) in &look.parts {
        if let Some(part) = house::plan::find(name).filter(|_| name != "boards") {
            parts.extend(all.iter().map(|(_, mesh)| (part, mesh)));
        }
    }
    parts.sort_by(|(a, _), (b, _)| b.size[1].total_cmp(&a.size[1]).then(a.name.cmp(b.name)));
    let mut rows: Vec<(f64, Vec<_>)> = Vec::new();
    for (part, mesh) in parts {
        let wide = part.size[0] as f64 + 0.35;
        if rows.last().is_none_or(|(full, _)| full + wide > WIDE) {
            rows.push((0.0, Vec::new()));
        }
        let (full, row) = rows.last_mut().unwrap();
        row.push((*full + wide * 0.5, part, mesh));
        *full += wide;
    }
    // Its right to the right of one who looks to +Z, its head away, its face up.
    let turn = Quat::from_mat3(&Mat3::from_cols(Vec3::NEG_X, Vec3::Z, Vec3::Y));
    let mut z = 11.0;
    for (full, row) in rows {
        z -= row.iter().map(|r| r.1.size[1] as f64).fold(0.0, f64::max) + 0.35;
        for (x, part, mesh) in row {
            // (On its back on the cobbles, whatever of it is behind the wall's face.)
            let back = mesh.vertices.iter().map(|v| v.position[2]);
            let up = -back.fold(0.0, f32::min) as f64;
            let at = LAID_OUT + DVec3::new(-(x + (WIDE - full) * 0.5), up + 0.16, z);
            let mesh = world.resource_mut::<Assets<Mesh>>().add((**mesh).clone());
            world.spawn((
                Name::new(part.name),
                Transform::from_translation(at).with_rotation(turn),
                MeshRenderer::new(MeshRef::Handle(mesh), MaterialRef::Asset(look.day.clone())),
            ));
        }
    }
}

/// The house with every part moved out from its place, the roof lifted off.
fn apart(world: &mut World, look: &Look, piece: &KitPiece) {
    let mut plan = house::plan(piece, &house::traits(&piece.look));
    let eaves = plan.eaves;
    for p in &mut plan.parts {
        // (A bare wall may stand on its head.)
        let foot = p.at.y + p.axes.y_axis.y.min(0.0) * 3.0;
        let floor = (foot / 2.8 + 0.05).floor().clamp(0.0, 3.0);
        let out = p.axes.z_axis.with_y(0.0).normalize_or_zero();
        let mut shift = Vec3::Y * floor * 0.8;
        if foot > eaves - 0.8 {
            shift += Vec3::Y * 2.4;
        }
        shift += match p.part {
            "roof" | "ridge" | "chimney" => p.at.with_y(0.0) * 0.22,
            "post" => p.at.with_y(0.0) * 0.12,
            "band" | "foot" | "bracket" | "downpipe" | "eaves" | "verge" => out * 1.7,
            _ => out * 0.9 + p.axes.x_axis.normalize_or_zero() * p.at.dot(p.axes.x_axis) * 0.08,
        };
        p.at += shift;
        for cut in &mut p.cuts {
            cut.w += cut.truncate().dot(shift);
        }
    }
    (plan.lean, plan.sag) = ([0.0; 2], 0.0);
    let made = merge::merge(&plan, look);
    let turned = std::f64::consts::PI;
    for mesh in [made.body].into_iter().chain(made.lamps) {
        if !mesh.indices.is_empty() {
            show(world, "Apart", mesh, look, APART, turned);
        }
    }
}

/// A view: its number, its name, the hour, the eye and what it looks at.
type View = (usize, &'static str, f32, DVec3, DVec3);

pub fn kit_house(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let number = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f32>().ok());
    let wait = number("HOUSE_WAIT").unwrap_or(14.0) as u32;
    let hour = number("HOUSE_HOUR").unwrap_or(16.0);
    let only = std::env::var("HOUSE_ONLY").unwrap_or_default();
    let wanted =
        move |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    let look = std::env::var("HOUSE_LOOK").unwrap_or_else(|_| "oak".into());
    let (first_look, then_look) = (look.clone(), look);
    let turned = std::f64::consts::PI;
    let lived = std::env::var("HOUSE_LIVED").as_deref() != Ok("off");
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
            let look = first_look.as_str();
            let mut homes = vec![kit(world, house(look, SIZE, 1, 0), MERGED, turned)];
            for k in 0..8 {
                // (In a shallow bow round who looks at them.)
                let from_middle = k as f64 - 3.5;
                let at = EIGHT + v(-(k as f64) * 7.7, 0.0, -0.32 * from_middle * from_middle);
                let yaw = turned + from_middle * 0.05;
                let (w, h) = [
                    (6.0, 3),
                    (5.0, 2),
                    (6.5, 4),
                    (4.2, 3),
                    (7.0, 2),
                    (5.2, 3),
                    (6.0, 4),
                    (6.8, 2),
                ][k as usize];
                let size = [w, h as f32 * 2.8, 8.0];
                let flags = [0, SHOP, BALCONY, 0, SHOP, BALCONY, 0, 0][k as usize];
                homes.push(kit(world, house(look, size, 11 + k, flags), at, yaw));
            }
            // A street: two rows wall to wall, no two houses of one size or height.
            let widths = [6.0f32, 4.0, 5.8, 7.8, 4.0, 6.0, 4.0, 5.8];
            let floors = [3.0f32, 2.0, 3.0, 2.0, 4.0, 2.0, 3.0, 2.0];
            for (side, z, yaw) in [(0u32, 7.6, turned), (1, -7.6, 0.0)] {
                let mut x = -21.0;
                for k in 0..widths.len() {
                    let n = (k * 3 + side as usize * 5) % widths.len();
                    let (w, h) = (widths[n], floors[(n + k + side as usize) % 8] * 2.8);
                    let mut flags = 0;
                    let (first, last) = (k == 0, k + 1 == widths.len());
                    // (Its left is at the other end of the street from the other side.)
                    let (low, high) = if side == 0 {
                        (PARTY_RIGHT, PARTY_LEFT)
                    } else {
                        (PARTY_LEFT, PARTY_RIGHT)
                    };
                    flags |= if first { 0 } else { low } | if last { 0 } else { high };
                    if w > 5.0 && k % 2 == 0 {
                        flags |= SHOP;
                    } else if k % 3 == 1 {
                        flags |= BALCONY;
                    }
                    let at = STREET + v(x + w as f64 * 0.5, 0.0, z);
                    let piece = house(look, [w, h, 8.0], 30 + k as u32 + side * 10, flags);
                    homes.push(kit(world, piece, at, yaw));
                    x += w as f64;
                }
            }
            if lived {
                for e in homes {
                    crate::town_house::dress(world, e);
                }
            }
            // Cobbles between them, under the parts and before the houses that stand alone.
            let mut cobbles = |from: DVec3, along: i32, deep: i32| {
                for i in 0..along {
                    for j in 0..deep {
                        // (Its stones just over the grass: what stands at the walls stands on them.)
                        let at = from + v(i as f64 * 4.0, -0.05, j as f64 * 4.0);
                        let paving = KitPiece::new("paving", Style::Stone);
                        kit(
                            world,
                            paving.seed(((i * 7 + j * 3) % 4) as u32 * 25),
                            at,
                            0.0,
                        );
                    }
                }
            };
            cobbles(STREET + v(-26.0, 0.0, -2.0), 14, 2);
            cobbles(LAID_OUT + v(-26.0, 0.0, -14.0), 9, 7);
            cobbles(APART + v(-10.0, 0.0, -14.0), 11, 6);
            cobbles(EIGHT + v(-62.0, 0.0, -20.0), 18, 6);
        })),
        Step::Wait(60),
        Step::Do(Box::new(move |world, _| {
            let Some(look) = parts_of(world, &then_look) else {
                engine::core::log::warn!("kit_house: no parts of the look {then_look} here");
                return;
            };
            lay_out(world, &look);
            apart(world, &look, &house(&then_look, SIZE, 1, 0));
        })),
        Step::Wait(4),
    ];
    let mut views: Vec<View> = vec![
        (
            970,
            "the_parts",
            hour,
            LAID_OUT + v(-10.5, 10.0, 2.0),
            LAID_OUT + v(-10.5, 0.0, 5.6),
        ),
        (
            971,
            "a_house_apart",
            hour,
            APART + v(9.0, 4.0, -21.0),
            APART + v(0.0, 6.8, 0.0),
        ),
        (
            972,
            "the_same_house",
            hour,
            MERGED + v(7.0, 2.6, -16.0),
            MERGED + v(0.0, 5.6, 0.0),
        ),
        (
            973,
            "eight_houses_of_the_same_parts",
            hour,
            EIGHT + v(-27.0, 5.5, -27.0),
            EIGHT + v(-27.0, 6.2, 0.0),
        ),
        (
            974,
            "a_street_of_them",
            hour,
            STREET + v(-24.0, 1.8, -0.8),
            STREET + v(0.0, 4.6, 0.6),
        ),
        (
            975,
            "at_the_doors",
            hour,
            STREET + v(-8.0, 1.7, -1.6),
            STREET + v(-1.5, 2.6, 3.6),
        ),
        (
            976,
            "the_street_at_dusk",
            18.45,
            STREET + v(-24.0, 1.8, -0.8),
            STREET + v(0.0, 4.6, 0.6),
        ),
        (
            977,
            "the_roofs",
            hour,
            STREET + v(-20.0, 15.0, -16.0),
            STREET + v(0.0, 8.0, 3.0),
        ),
        (
            978,
            "apart_and_merged",
            hour,
            (APART + MERGED) * 0.5 + v(-1.2, 3.8, -21.0),
            (APART + MERGED) * 0.5 + v(-1.2, 6.6, 0.0),
        ),
    ];
    let tries = std::env::var("HOUSE_TRY").unwrap_or_default();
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
            views.push((980 + k, "try", hour, v(a, b, c), v(d, e, f)));
        }
    }
    let mut first = true;
    for (n, name, hour, eye, to) in views {
        if n < 980 && !wanted(n) {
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
