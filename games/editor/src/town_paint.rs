//! "Paint houses" in the Build tool: pick a scheme, a little house in the palette that shows
//! its walls, door, timbers and roof, and click a house in the scene: all of it takes those
//! colours, one undo step. Shift+click paints the street, every house in colours of its own.
//! "Mix your own" has the pots one by one; Alt+click paints only the piece under the cursor.

use engine::core::math::DVec3;
use engine::core::prelude::*;
use engine_kit::catalog;
use engine_kit::paint::{Coat, LIMEWASH, PAINTS, SCHEMES, STAINS, Scheme};
use engine_kit::{Cover, KitPiece, Paint};

use crate::editor::{self, Editor};
use crate::town;
use crate::town_dress as dress;
use crate::undo::Command;
use crate::view::ViewInfo;

/// What a click paints: a number into the pots for each part (0 gives a part its house's own
/// colour back), `None` for a part it leaves as it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pick {
    pub walls: Option<u8>,
    pub doors: Option<u8>,
    pub beams: Option<u8>,
    pub cover: Option<Cover>,
}

impl Pick {
    /// The house's own colours back, whatever its roof.
    const OWN: Pick = Pick {
        walls: Some(0),
        doors: Some(0),
        beams: Some(0),
        cover: None,
    };

    pub fn of(s: &Scheme) -> Pick {
        Pick {
            walls: Some(s.paint.walls),
            doors: Some(s.paint.doors),
            beams: Some(s.paint.beams),
            cover: Some(s.cover),
        }
    }

    /// `p` with this paint on it.
    fn on(&self, p: &KitPiece) -> KitPiece {
        let mut p = p.clone();
        p.paint = Paint {
            walls: self.walls.unwrap_or(p.paint.walls),
            doors: self.doors.unwrap_or(p.paint.doors),
            beams: self.beams.unwrap_or(p.paint.beams),
        };
        if let Some(cover) = self.cover
            && covered(&p.piece)
        {
            p.cover = cover;
        }
        p
    }
}

/// The brush, and what is on it.
#[derive(Debug)]
pub struct Painting {
    /// The tool is on: a click in the scene view paints the house under the cursor.
    pub brush: bool,
    pub pick: Pick,
}

impl Default for Painting {
    fn default() -> Self {
        Self {
            brush: false,
            pick: Pick::of(&SCHEMES[8]),
        }
    }
}

/// Whether paint is for this piece: what a house is built of, not its furniture nor the
/// floor and the steps.
pub fn paints(key: &str) -> bool {
    catalog::find(key).is_some_and(|p| {
        matches!(p.group, catalog::WALLS | catalog::ROOFS | catalog::CASTLE)
            && !matches!(p.key, "floor" | "footing" | "door_steps" | "stairs")
    })
}

/// Whether it has a roof of its own to cover.
fn covered(key: &str) -> bool {
    matches!(key, "tower" | "porch" | "gatehouse")
        || catalog::find(key).is_some_and(|p| p.group == catalog::ROOFS)
}

/// Paints each house with its pick. The commands that take it back, for one undo step.
pub fn paint_with(world: &mut World, jobs: &[(Entity, Pick)]) -> Vec<Command> {
    let mut commands = Vec::new();
    for (b, pick) in jobs {
        let mut parts: Vec<Entity> = dress::family(world, *b).into_iter().collect();
        parts.sort();
        for e in parts {
            let Some(piece) = world.get::<KitPiece>(e).filter(|p| paints(&p.piece)) else {
                continue;
            };
            let after = pick.on(piece);
            if after != *piece
                && let Ok(value) = serde_json::to_value(&after)
            {
                commands.extend(town::set_component(world, e, "KitPiece", value));
            }
        }
    }
    commands
}

/// Colours for a whole street: the first house gets `pick`, the others a scheme each, unlike
/// their neighbours'.
fn colours(world: &World, houses: &[Entity], pick: Pick) -> Vec<(Entity, Pick)> {
    /// Houses this near each other are not painted alike, meters.
    const NEXT: f64 = 22.0;
    let mut out: Vec<(Entity, DVec3, Pick)> = Vec::new();
    for (k, &b) in houses.iter().enumerate() {
        let at = town::frame(world, b).0;
        if k == 0 {
            out.push((b, at, pick));
            continue;
        }
        let start = town::building_seed(world, Some(b)) as usize * 5 + k * 7;
        let free = (0..SCHEMES.len())
            .map(|n| Pick::of(&SCHEMES[(start + n) % SCHEMES.len()]))
            .find(|p| !out.iter().any(|(_, q, o)| o == p && q.distance(at) < NEXT));
        let scheme = free.unwrap_or(Pick::of(&SCHEMES[start % SCHEMES.len()]));
        out.push((b, at, scheme));
    }
    out.into_iter().map(|(b, _, p)| (b, p)).collect()
}

/// Paints `houses` as a click does, one undo step: the first with what is on the brush, any
/// others each in colours of its own.
pub fn paint(world: &mut World, editor: &mut Editor, houses: &[Entity]) {
    let jobs = colours(world, houses, editor.build.paint.pick);
    let commands = paint_with(world, &jobs);
    let t = editor::now(world);
    let name = match houses {
        [b] => crate::scene_ops::label(world, *b),
        _ => format!("{} houses", houses.len()),
    };
    if commands.is_empty() {
        let kit = houses.iter().any(|&b| {
            dress::family(world, b)
                .iter()
                .any(|&e| world.get::<KitPiece>(e).is_some())
        });
        editor.info(
            t,
            if kit {
                format!("{name} has these colours already")
            } else {
                format!("{name} is a ready-made model and keeps its own colours")
            },
        );
        return;
    }
    editor
        .history
        .record(world, Command::Group(format!("Paint {name}"), commands), t);
    editor.info(
        t,
        if houses.len() > 1 {
            format!("Painted {name}, each in colours of its own. Click one to paint it again")
        } else {
            format!("Painted {name}. Shift+click paints the whole street")
        },
    );
}

/// What a roof cover looks like from across the street (sRGB).
fn roof_rgb(cover: Cover) -> u32 {
    match cover {
        Cover::Clay => 0xa9553a,
        Cover::Slate => 0x596673,
        Cover::Shingle => 0x877c6d,
        Cover::Thatch => 0xb99a58,
        Cover::Copper => 0x5f9c89,
    }
}

fn colour(rgb: u32) -> egui::Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    egui::Color32::from_rgb(r, g, b)
}

/// A little house in a scheme's colours with its name under it.
fn house_tile(ui: &mut egui::Ui, s: &Scheme, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(58.0, 60.0), egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, on);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, visuals.weak_bg_fill);
    if on {
        let line = egui::Stroke::new(1.5, ui.visuals().selection.stroke.color);
        p.rect_stroke(rect, 4.0, line, egui::StrokeKind::Inside);
    }
    let at = |x: f32, y: f32| rect.left_top() + egui::vec2(x, y);
    let coat = |pots: &[Coat], n: u8| colour(pots[n as usize - 1].rgb);
    let (walls, doors, beams) = (
        coat(&LIMEWASH, s.paint.walls),
        coat(&PAINTS, s.paint.doors),
        coat(&STAINS, s.paint.beams),
    );
    let bar = |a: egui::Pos2, b: egui::Pos2, w: f32, c| p.line_segment([a, b], (w, c));
    p.rect_filled(
        egui::Rect::from_two_pos(at(13.0, 21.0), at(45.0, 42.0)),
        0.0,
        walls,
    );
    for x in [14.0, 29.0, 44.0] {
        bar(at(x, 21.0), at(x, 42.0), 2.0, beams);
    }
    bar(at(13.0, 31.0), at(45.0, 31.0), 2.0, beams);
    p.rect_filled(
        egui::Rect::from_two_pos(at(18.0, 32.0), at(25.0, 42.0)),
        0.0,
        doors,
    );
    // A window between its shutters.
    p.rect_filled(
        egui::Rect::from_two_pos(at(32.0, 23.5), at(42.0, 29.0)),
        0.0,
        doors,
    );
    let pane = egui::Color32::from_rgb(0x2a, 0x31, 0x38);
    p.rect_filled(
        egui::Rect::from_two_pos(at(34.5, 23.5), at(39.5, 29.0)),
        0.0,
        pane,
    );
    p.add(egui::Shape::convex_polygon(
        vec![at(9.0, 22.0), at(18.0, 6.0), at(40.0, 6.0), at(49.0, 22.0)],
        colour(roof_rgb(s.cover)),
        egui::Stroke::NONE,
    ));
    p.text(
        at(29.0, 52.0),
        egui::Align2::CENTER_CENTER,
        s.name,
        egui::FontId::proportional(10.5),
        visuals.text_color(),
    );
    response
}

/// A dab of paint to pick; the house's own colour is a slashed one.
fn swatch(ui: &mut egui::Ui, rgb: Option<u32>, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::click());
    let p = ui.painter_at(rect);
    let dab = rect.shrink(1.5);
    match rgb {
        Some(rgb) => {
            p.rect_filled(dab, 3.0, colour(rgb));
        }
        None => {
            let line = egui::Stroke::new(1.2, ui.visuals().weak_text_color());
            p.rect_stroke(dab, 3.0, line, egui::StrokeKind::Inside);
            p.line_segment([dab.left_bottom(), dab.right_top()], line);
        }
    }
    if on || response.hovered() {
        let c = if on {
            egui::Color32::WHITE
        } else {
            ui.visuals().weak_text_color()
        };
        p.rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.5, c),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// One part's pots: the picked one clicked again leaves the part as it is.
fn pots(ui: &mut egui::Ui, part: &str, pots: &[Coat], pick: &mut Option<u8>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        ui.add_sized([62.0, 17.0], egui::Label::new(crate::theme::dim(part)));
        for n in 0..=pots.len() as u8 {
            let pot = (n as usize).checked_sub(1).map(|k| pots[k]);
            let on = *pick == Some(n);
            let name = pot.map_or("The house's own colour", |c| c.name);
            if swatch(ui, pot.map(|c| c.rgb), on)
                .on_hover_text(format!(
                    "{name}. Click it again to leave this part as it is"
                ))
                .clicked()
            {
                *pick = (!on).then_some(n);
            }
        }
    });
}

/// The palette's rows: the brush, the schemes, and the pots one by one.
pub fn rows(ui: &mut egui::Ui, tool: &mut Painting) {
    ui.toggle_value(&mut tool.brush, "🎨 Paint houses")
        .on_hover_text(
            "Pick a scheme and click a house: walls, doors, shutters, timbers and roof take its \
             colours. Shift+click paints the whole street, every house in colours of its own; \
             Alt+click only the piece under the cursor. Esc puts the brush away",
        );
    if !tool.brush {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for s in &SCHEMES {
            let pick = Pick::of(s);
            let [walls, doors, beams] = [
                LIMEWASH[s.paint.walls as usize - 1].name,
                PAINTS[s.paint.doors as usize - 1].name,
                STAINS[s.paint.beams as usize - 1].name,
            ];
            if house_tile(ui, s, tool.pick == pick)
                .on_hover_text(format!(
                    "{walls} walls, doors in {}, timbers in {}, {} roof",
                    doors.to_lowercase(),
                    beams.to_lowercase(),
                    s.cover.label().to_lowercase()
                ))
                .clicked()
            {
                tool.pick = pick;
            }
        }
    });
    egui::CollapsingHeader::new("Mix your own").show(ui, |ui| {
        pots(ui, "Walls", &LIMEWASH, &mut tool.pick.walls);
        pots(ui, "Doors", &PAINTS, &mut tool.pick.doors);
        pots(ui, "Timbers", &STAINS, &mut tool.pick.beams);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            ui.add_sized([62.0, 17.0], egui::Label::new(crate::theme::dim("Roof")));
            for cover in Cover::ALL {
                let on = tool.pick.cover == Some(cover);
                if swatch(ui, Some(roof_rgb(cover)), on)
                    .on_hover_text(cover.label())
                    .clicked()
                {
                    tool.pick.cover = (!on).then_some(cover);
                }
            }
        });
        if ui
            .button("Own colours back")
            .on_hover_text("The brush gives a house the colours it was built with")
            .clicked()
        {
            tool.pick = Pick::OWN;
        }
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
    if !editor.build.paint.brush || keys.command {
        return false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        editor.build.paint.brush = false;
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
    // (A wall that is no house's is painted by itself, and so is the one under Alt.)
    let Some(b) = house.or_else(|| piece_of(world, hit)) else {
        return true;
    };
    dress::outline(world, b);
    if response.clicked() {
        let street = keys.shift && house.is_some();
        let houses = if street {
            dress::street(world, b)
        } else {
            vec![b]
        };
        paint(world, editor, &houses);
    }
    true
}

/// The piece that `e` was drawn for, if paint is for it.
fn piece_of(world: &World, e: Entity) -> Option<Entity> {
    let mut up = Some(e);
    while let Some(x) = up {
        if let Some(p) = world.get::<KitPiece>(x) {
            return paints(&p.piece).then_some(x);
        }
        up = world.get::<ChildOf>(x).map(|c| c.parent());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_kit::Style;

    /// A scheme reaches the walls, the doors and the roof of a house, and not its bed.
    #[test]
    fn a_scheme_is_for_the_house_and_not_for_its_furniture() {
        for key in ["wall", "door", "window", "roof", "corner", "tower"] {
            assert!(paints(key), "{key}");
        }
        for key in ["floor", "bed", "bench", "raft", "stairs", "hay"] {
            assert!(!paints(key), "{key}");
        }
        let pick = Pick::of(&SCHEMES[6]);
        let wall = pick.on(&KitPiece::new("wall", Style::Timber));
        let roof = pick.on(&KitPiece::new("roof", Style::Timber));
        assert_eq!(wall.paint, SCHEMES[6].paint);
        assert_eq!(
            wall.cover,
            Style::Timber.cover(),
            "a wall has no roof to cover"
        );
        assert_eq!(roof.cover, SCHEMES[6].cover);
        // Its own colours back: what it was before, but for the roof that was laid.
        assert!(Pick::OWN.on(&roof).paint.is_none());
        // One pot alone leaves the rest.
        let door = Pick {
            doors: Some(3),
            ..Pick::OWN
        };
        let only = Pick {
            walls: None,
            beams: None,
            ..door
        };
        let after = only.on(&wall);
        assert_eq!(
            (after.paint.walls, after.paint.doors),
            (wall.paint.walls, 3)
        );
    }
}
