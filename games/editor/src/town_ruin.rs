//! "Old and ruined" in the Build tool: pick how far gone, click a house, a tower or a castle
//! wall, and it falls to ruin; click it again and it falls another way, pick "Whole" and it
//! stands as it was built. Shift+click takes the street, every house its own share. The pieces
//! stay pieces ([`engine_kit::ruin`]): a ruin is moved, saved and undone like any house.

use engine::core::math::{DQuat, DVec2, DVec3};
use engine::core::prelude::*;
use engine::render::PointLight;
use engine_kit::{KitPiece, Ruin, catalog};

use crate::editor::{self, Editor};
use crate::town;
use crate::town_dress as dress;
use crate::undo::Command;
use crate::view::ViewInfo;

/// How far gone a building can be, in words.
pub const STATES: [(&str, f32, f32, &str); 5] = [
    ("Whole", 0.0, 0.0, "As it was built"),
    (
        "Neglected",
        0.16,
        0.4,
        "Slipped tiles, a sagging ridge, plaster coming off, moss and the first ivy",
    ),
    (
        "Abandoned",
        0.34,
        0.7,
        "Holes in the roof, the windows out, walls breaking from the top, ivy up the front",
    ),
    (
        "Ruin",
        0.58,
        0.85,
        "The roof is down, walls stand as high as they like, heaps of stone with grass on them",
    ),
    (
        "Foundations",
        0.88,
        1.0,
        "Stubs of wall and the corners, overgrown",
    ),
];

/// The brush, and how far gone it leaves a house.
#[derive(Debug)]
pub struct Ruining {
    /// The tool is on: a click in the scene view ruins the house under the cursor.
    pub brush: bool,
    pub how: f32,
    pub green: f32,
}

impl Default for Ruining {
    fn default() -> Self {
        Self {
            brush: false,
            how: STATES[3].1,
            green: STATES[3].2,
        }
    }
}

/// Whether a piece can fall to ruin: what buildings are made of, and what is left in them.
pub fn ruins(key: &str) -> bool {
    catalog::find(key).is_some_and(|p| {
        matches!(
            p.group,
            catalog::WALLS | catalog::ROOFS | catalog::CASTLE | catalog::FURNITURE
        )
    })
}

/// A building's pieces in its own frame, and the room they take.
struct Body {
    /// Each piece with its place and its turn about the upright.
    pieces: Vec<(Entity, KitPiece, DVec3, f32)>,
    /// The middle of its walls and half their extent.
    middle: DVec2,
    half: DVec2,
    /// The height of its walls.
    high: f64,
}

/// Takes the measure of `root`: its walls, or for a piece by itself the piece.
fn body(world: &World, root: Entity) -> Body {
    let mut pieces = Vec::new();
    let mut family: Vec<Entity> = dress::family(world, root).into_iter().collect();
    family.sort();
    for e in family {
        let Some(piece) = world.get::<KitPiece>(e).filter(|p| ruins(&p.piece)) else {
            continue;
        };
        // Its place in the building: its own, and that of whatever it hangs on, up to the root.
        let (mut at, mut rot, mut on) = (DVec3::ZERO, DQuat::IDENTITY, e);
        while on != root {
            let own = town::frame(world, on);
            (at, rot) = (own.0 + own.1 * at, own.1 * rot);
            let Some(up) = world.get::<ChildOf>(on) else {
                break;
            };
            on = up.parent();
        }
        let f = rot * DVec3::Z;
        let yaw = f.x.atan2(f.z);
        pieces.push((e, piece.clone(), at, yaw as f32));
    }
    let (mut low, mut top) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let mut high = 0.6f64;
    for (_, p, at, yaw) in &pieces {
        let group = catalog::find(&p.piece).map_or("", |c| c.group);
        let wall = group == catalog::CASTLE
            || group == catalog::WALLS
                && matches!(
                    p.piece.as_str(),
                    "wall" | "window" | "door" | "shop" | "arch" | "corner"
                );
        if !wall && pieces.len() > 1 {
            continue;
        }
        let s = p.size().as_dvec3();
        let (sin, cos) = (*yaw as f64).sin_cos();
        let thin = if group == catalog::CASTLE { s.z } else { 0.3 };
        let reach = DVec2::new(
            (s.x * cos).abs() + (thin * sin).abs(),
            (s.x * sin).abs() + (thin * cos).abs(),
        ) * 0.5;
        let c = DVec2::new(at.x, at.z);
        low = low.min(c - reach);
        top = top.max(c + reach);
        high = high.max(at.y + s.y);
    }
    if low.x > top.x {
        (low, top) = (DVec2::splat(-2.0), DVec2::splat(2.0));
    }
    Body {
        pieces,
        middle: (low + top) * 0.5,
        half: (top - low) * 0.5,
        high,
    }
}

/// Rounds to the millimetre, so that town files stay short.
fn mm(v: f64) -> f32 {
    ((v * 1000.0).round() / 1000.0) as f32
}

/// Lets the building `root` fall to ruin (`how` 0 makes it whole). The commands that take it
/// back, for one undo step.
pub fn ruin_with(world: &mut World, root: Entity, how: f32, green: f32, seed: u32) -> Vec<Command> {
    let body = body(world, root);
    let mut commands = Vec::new();
    for (e, piece, at, yaw) in body.pieces {
        let castle = catalog::find(&piece.piece).is_some_and(|c| c.group == catalog::CASTLE);
        // (A castle's towers and walls each break in their own height, a house's as one.)
        let high = if castle {
            at.y + piece.size().y as f64
        } else {
            body.high
        };
        let ruin = if how <= 0.0 && green <= 0.0 {
            Ruin::default()
        } else {
            Ruin {
                how,
                green,
                seed,
                at: [mm(at.x - body.middle.x), mm(at.y), mm(at.z - body.middle.y)],
                turn: mm(yaw as f64),
                of: [mm(body.half.x), mm(high), mm(body.half.y)],
            }
        };
        if piece.ruin != ruin {
            let after = KitPiece { ruin, ..piece };
            if let Ok(value) = serde_json::to_value(&after) {
                commands.extend(town::set_component(world, e, "KitPiece", value));
            }
        }
        commands.extend(lights(world, e, how));
    }
    commands
}

/// The lamps and the fire of a piece: out in a ruin, lit again in a house made whole.
fn lights(world: &mut World, piece: Entity, how: f32) -> Vec<Command> {
    let key = world
        .get::<KitPiece>(piece)
        .map_or(String::new(), |p| p.piece.clone());
    let own = crate::kit::light(&key).map(|(_, light, _)| light.intensity_lm);
    let mut commands = Vec::new();
    for e in dress::family(world, piece) {
        let Some(light) = world.get::<PointLight>(e) else {
            continue;
        };
        let lit = if how > 0.25 {
            0.0
        } else {
            match own {
                Some(lm) if light.intensity_lm == 0.0 => lm,
                _ => continue,
            }
        };
        let after = PointLight {
            intensity_lm: lit,
            ..*light
        };
        if let Ok(value) = serde_json::to_value(after) {
            commands.extend(town::set_component(world, e, "PointLight", value));
        }
    }
    commands
}

/// How a building is now: the ruin on the first of its pieces that has one.
fn now(world: &World, root: Entity) -> Ruin {
    let mut family: Vec<Entity> = dress::family(world, root).into_iter().collect();
    family.sort();
    family
        .into_iter()
        .filter_map(|e| world.get::<KitPiece>(e))
        .map(|p| p.ruin)
        .find(|r| !r.is_none())
        .unwrap_or_default()
}

/// What a click does to `houses`, one undo step: the first gets what is on the brush (and
/// falls another way when it has that already), any others a little more or less of it.
pub fn ruin(world: &mut World, editor: &mut Editor, houses: &[Entity]) {
    let (how, green) = (editor.build.ruin.how, editor.build.ruin.green);
    let mut commands = Vec::new();
    for (k, &b) in houses.iter().enumerate() {
        let before = now(world, b);
        let own = town::building_seed(world, Some(b)).wrapping_mul(7) + k as u32;
        let share = if k == 0 || how <= 0.0 {
            0.0
        } else {
            // (Neighbours do not fall in step.)
            ((own * 37 % 100) as f32 / 100.0 - 0.5) * 0.3
        };
        let how = mm((how + share).clamp(0.0, 1.0) as f64);
        let seed = if before.how == how {
            before.seed.wrapping_add(1)
        } else {
            before.seed.max(own + 1)
        };
        commands.extend(ruin_with(world, b, how, green, seed));
    }
    let t = editor::now(world);
    let name = match houses {
        [b] => crate::scene_ops::label(world, *b),
        _ => format!("{} houses", houses.len()),
    };
    if commands.is_empty() {
        editor.info(
            t,
            if how <= 0.0 {
                format!("{name} is whole already")
            } else {
                format!("{name} is a ready-made model and cannot fall to ruin")
            },
        );
        return;
    }
    let what = if how <= 0.0 { "Make whole" } else { "Ruin" };
    editor
        .history
        .record(world, Command::Group(format!("{what} {name}"), commands), t);
    editor.info(
        t,
        if how <= 0.0 {
            format!("{name} stands as it was built")
        } else {
            format!("{name} has fallen. Click again for another way to fall, or pick Whole")
        },
    );
}

/// A little house as far gone as the state it stands for, its name under it.
fn state_tile(ui: &mut egui::Ui, name: &str, how: f32, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(62.0, 58.0), egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, on);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, visuals.weak_bg_fill);
    if on {
        let line = egui::Stroke::new(1.5, ui.visuals().selection.stroke.color);
        p.rect_stroke(rect, 4.0, line, egui::StrokeKind::Inside);
    }
    let at = |x: f32, y: f32| rect.left_top() + egui::vec2(x, y);
    let rgb = |r, g, b| egui::Color32::from_rgb(r, g, b);
    let (stone, dark, roof, moss) = (
        rgb(0x8d, 0x88, 0x7c),
        rgb(0x33, 0x31, 0x2e),
        rgb(0x8a, 0x4a, 0x35),
        rgb(0x5a, 0x7a, 0x34),
    );
    // Its walls in strips, each as high as it still stands; the corners stand longest.
    const LEFT: f32 = 14.0;
    const FOOT: f32 = 42.0;
    let rough = [0.05f32, 0.32, 0.6, 0.42, 0.78, 0.55, 0.2, 0.0];
    for (i, r) in rough.iter().enumerate() {
        let high = 20.0 * (1.0 - (how * (0.75 + r)).min(0.93));
        let x = LEFT + 4.2 * i as f32;
        p.rect_filled(
            egui::Rect::from_two_pos(at(x, FOOT - high), at(x + 4.3, FOOT)),
            0.0,
            stone,
        );
        if how > 0.1 && i % 3 == 1 {
            p.rect_filled(
                egui::Rect::from_two_pos(at(x, FOOT - high), at(x + 4.2, FOOT - high + 1.6)),
                0.0,
                moss,
            );
        }
    }
    if how < 0.75 {
        p.rect_filled(
            egui::Rect::from_two_pos(at(27.0, 31.0), at(34.0, FOOT)),
            0.0,
            dark,
        );
    }
    // The roof, then its rafters, then nothing.
    if how < 0.5 {
        p.add(egui::Shape::convex_polygon(
            vec![at(10.0, 23.0), at(20.0, 7.0), at(42.0, 7.0), at(52.0, 23.0)],
            roof,
            egui::Stroke::NONE,
        ));
        let holes: &[(f32, f32, f32)] = if how > 0.3 {
            &[(20.0, 15.0, 5.5), (36.0, 12.0, 4.5), (43.0, 20.0, 3.5)]
        } else if how > 0.1 {
            &[(35.0, 13.0, 2.6)]
        } else {
            &[]
        };
        for (x, y, r) in holes {
            p.circle_filled(at(*x, *y), *r, dark);
        }
    } else if how < 0.75 {
        for x in [17.0f32, 26.0, 44.0] {
            let top = at(31.0 + (x - 31.0) * 0.45, 9.0);
            p.line_segment([at(x, 25.0), top], (1.6, rgb(0x5b, 0x45, 0x30)));
        }
    }
    // What fell.
    if how > 0.3 {
        for (x, r) in [
            (10.0f32, 2.2f32),
            (15.0, 3.0),
            (38.0, 2.6),
            (49.0, 3.0),
            (54.0, 1.8),
        ] {
            p.circle_filled(at(x, FOOT - 0.5), r, stone);
        }
    }
    p.text(
        at(31.0, 51.0),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(10.5),
        visuals.text_color(),
    );
    response
}

/// The palette's rows: the brush and how far gone.
pub fn rows(ui: &mut egui::Ui, tool: &mut Ruining) {
    ui.toggle_value(&mut tool.brush, "🍂 Old and ruined")
        .on_hover_text(
            "Pick how far gone and click a house, a tower or a castle wall: it falls to ruin. \
             Click it again and it falls another way; Whole stands it up again. Shift+click \
             takes the whole street, Alt+click only the piece under the cursor. Esc puts the \
             brush away",
        );
    if !tool.brush {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for (name, how, green, tip) in STATES {
            let on = (tool.how - how).abs() < 0.005;
            if state_tile(ui, name, how, on).on_hover_text(tip).clicked() {
                (tool.how, tool.green) = (how, green);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::Slider::new(&mut tool.how, 0.0..=1.0)
                .show_value(false)
                .text("How far gone"),
        )
        .on_hover_text("From whole on the left to its foundations on the right");
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::Slider::new(&mut tool.green, 0.0..=1.0)
                .show_value(false)
                .text("Overgrown"),
        )
        .on_hover_text("Moss, grass and ivy, from none to all over it");
    });
}

/// The tool in the scene view. `true` while it has the clicks.
pub fn brush(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    view: &ViewInfo,
    response: &egui::Response,
) -> bool {
    let keys = ui.input(|i| i.modifiers);
    // (Ctrl+click takes a thing out, as with every tool.)
    if !editor.build.ruin.brush || keys.command {
        return false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        editor.build.ruin.brush = false;
        return true;
    }
    let Some(pos) = response.hover_pos() else {
        return true;
    };
    let (origin, dir) = view.ray(pos);
    let Some((hit, _)) = crate::picking::pick_mesh(world, origin, dir) else {
        return true;
    };
    let house = dress::house_of(world, hit).filter(|_| !keys.alt);
    let Some(b) = house.or_else(|| piece_of(world, hit)) else {
        return true;
    };
    dress::outline(world, b);
    if response.clicked() {
        let houses = if keys.shift && house.is_some() {
            dress::street(world, b)
        } else {
            vec![b]
        };
        ruin(world, editor, &houses);
    }
    true
}

/// The piece that `e` was drawn for, if it can fall to ruin.
fn piece_of(world: &World, e: Entity) -> Option<Entity> {
    let mut up = Some(e);
    while let Some(x) = up {
        if let Some(p) = world.get::<KitPiece>(x) {
            return ruins(&p.piece).then_some(x);
        }
        up = world.get::<ChildOf>(x).map(|c| c.parent());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_and_furniture_fall_to_ruin_and_rafts_and_roads_do_not() {
        for key in [
            "wall", "roof", "tower", "curtain", "chimney", "bed", "floor",
        ] {
            assert!(ruins(key), "{key}");
        }
        for key in ["raft", "bridge", "fountain", "pond"] {
            assert!(!ruins(key), "{key}");
        }
    }

    /// A house falls the same way on a hill and turned as it does on level ground.
    #[test]
    fn a_house_falls_the_same_wherever_it_stands() {
        let fall = |at: Transform| -> Vec<Ruin> {
            let mut world = World::new();
            let root = world.spawn(at).id();
            for (x, z, yaw) in [(0.0, 4.0, 0.0), (4.0, 0.0, 1.5), (0.0, -4.0, 3.0)] {
                let own = Transform::from_translation(DVec3::new(x, 0.0, z))
                    .with_rotation(Quat::from_rotation_y(yaw));
                world.spawn((
                    KitPiece::new("wall", engine_kit::Style::Stone),
                    own,
                    ChildOf(root),
                ));
            }
            let body = body(&world, root);
            body.pieces
                .iter()
                .map(|(_, _, at, yaw)| Ruin {
                    at: [mm(at.x - body.middle.x), mm(at.y), mm(at.z - body.middle.y)],
                    turn: mm(*yaw as f64),
                    of: [mm(body.half.x), mm(body.high), mm(body.half.y)],
                    ..Ruin::default()
                })
                .collect()
        };
        let level = fall(Transform::IDENTITY);
        let hill = fall(
            Transform::from_translation(DVec3::new(130.0, 46.5, -71.0))
                .with_rotation(Quat::from_rotation_y(2.2)),
        );
        assert_eq!(level.len(), 3);
        assert_eq!(level, hill);
        assert!(
            level.iter().all(|r| r.at[1] == 0.0 && r.of[0] > 2.0),
            "{level:?}"
        );
    }
}
