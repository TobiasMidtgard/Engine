//! The Part brush on the Build tool's Finish page: pick a window, a door, a shop's front, a
//! balcony or plain wall, and click where on a house it goes; click again and it is another one
//! of its kind. For houses put together from parts ("House", "A whole row", a city quarter):
//! only that bay changes, the rest of the house stays as it was. Shift+click does the whole
//! floor on that side. "As it was" gives a bay back to the dice.

use engine::core::math::DVec3;
use engine::core::prelude::*;
use engine_kit::KitPiece;
use engine_kit::house::{self, Bay, Fill, Looks, Plan, Ready, Spot, Swap};

use crate::editor::{self, Editor};
use crate::scene_ops::InScene;
use crate::town;
use crate::undo::Command;
use crate::view::ViewInfo;

/// What there is to put in, in words. `None` is what the dice had there.
pub const PARTS: [(&str, Option<Fill>, &str); 7] = [
    (
        "Window",
        Some(Fill::Window),
        "A window. Click again for another kind",
    ),
    (
        "Flowers",
        Some(Fill::Flowers),
        "A window with a box of flowers before it",
    ),
    (
        "Balcony",
        Some(Fill::Balcony),
        "A window with a balcony, from the first floor up",
    ),
    (
        "Door",
        Some(Fill::Door),
        "A door with a step and a lantern beside it",
    ),
    (
        "Shop",
        Some(Fill::Shop),
        "A shop's front with an awning, over two bays of the ground floor",
    ),
    ("Wall", Some(Fill::Wall), "Plain wall"),
    (
        "As it was",
        None,
        "What the house had there when it was built",
    ),
];

/// The brush, and what is on it.
#[derive(Debug)]
pub struct Parting {
    /// The tool is on: a click in the scene view changes the bay under the cursor.
    pub brush: bool,
    pub to: Option<Fill>,
}

impl Default for Parting {
    fn default() -> Self {
        Self {
            brush: false,
            to: PARTS[0].1,
        }
    }
}

/// What the brush does, for its button.
pub const TIP: &str = "Swap one part of a house: a window for a door, a shop's front, a balcony, \
                       another kind of window";

fn word(to: Fill) -> &'static str {
    let named = PARTS.iter().find(|p| p.1 == Some(to));
    named.map_or("Wall", |p| p.0)
}

/// The part of a look that `to` is made with on `floor`.
fn part(to: Fill, floor: u8) -> &'static str {
    match to {
        Fill::Wall => "wall",
        Fill::Door => "door",
        Fill::Shop if floor == 0 => "shop",
        _ if floor == 0 => "window_low",
        _ => "window",
    }
}

/// `piece` with `to` in `bay`. Where that is there already it is the next one of its kind out of
/// `choices` (the kinds of wall and numbers of what its look has).
fn put(
    piece: &KitPiece,
    plan: &Plan,
    bay: &Bay,
    to: Option<Fill>,
    choices: &[(u32, u32)],
) -> KitPiece {
    let mut piece = piece.clone();
    let before = piece.swaps.iter().rev().find(|s| s.at == bay.spot).copied();
    piece.swaps.retain(|s| s.at != bay.spot);
    let Some(to) = to else {
        return piece;
    };
    let alike = |c: &&(u32, u32)| c.0 == bay.kind;
    let first = choices.iter().find(alike).or(choices.first());
    let mut pick = first.copied().unwrap_or((bay.kind, 0));
    if plan.fill(bay.spot) == to {
        let main = part(to, bay.spot.floor);
        let stands = plan
            .parts
            .iter()
            .find(|p| p.of == Some(bay.spot) && p.part == main);
        let now = match (before, stands) {
            (Some(s), _) => (s.kind, s.variant),
            (_, Some(p)) => {
                let many = choices.iter().filter(|c| c.0 == p.skin).count().max(1);
                (p.skin, p.variant % many as u32)
            }
            _ => pick,
        };
        let at = choices.iter().position(|c| *c == now);
        if let Some(next) = at.and_then(|k| choices.get((k + 1) % choices.len())) {
            pick = *next;
        }
    }
    piece.swaps.push(Swap {
        at: bay.spot,
        to,
        kind: pick.0,
        variant: pick.1,
    });
    piece
}

/// The house of parts that `e` was drawn for, and its bay the ray hits.
fn under(world: &World, e: Entity, origin: DVec3, dir: Vec3) -> Option<(Entity, Plan, Bay)> {
    let root = town::piece_of(world, e)?;
    let piece = world.get::<KitPiece>(root).filter(|p| p.piece == "house")?;
    let at = world.get::<GlobalTransform>(root)?;
    let back = at.rotation().inverse();
    let from = back * (origin - at.translation()).as_vec3() / at.scale();
    let dir = back * dir / at.scale();
    let plan = house::plan(piece, &house::traits(&piece.look));
    let bay = *plan.bay_under(from, dir)?;
    Some((root, plan, bay))
}

/// Its frame, just off the wall, for this frame.
fn outline(world: &mut World, root: Entity, bay: &Bay) {
    let Some(at) = world.get::<GlobalTransform>(root).copied() else {
        return;
    };
    let low = bay.low + bay.out * 0.06;
    let up = Vec3::Y * bay.high;
    let corners = [low, low + bay.across, low + bay.across + up, low + up]
        .map(|p| at.translation() + (at.rotation() * (p * at.scale())).as_dvec3());
    let mut draw = world.resource_mut::<engine::debug::DebugDraw>();
    for k in 0..4 {
        draw.line(corners[k], corners[(k + 1) % 4], [1.0, 0.72, 0.3, 1.0])
            .on_top();
    }
}

/// Changes the bay `at` of the house `root`, or every bay of its floor on that side, as one
/// undo step.
pub fn change(world: &mut World, editor: &mut Editor, root: Entity, at: Spot, row: bool) {
    let Some(before) = world.get::<KitPiece>(root).cloned() else {
        return;
    };
    let to = editor.build.part.to;
    let traits = house::traits(&before.look);
    let plan = house::plan(&before, &traits);
    let choices = match world.get_resource::<Looks>().map(|l| l.of(&before)) {
        Some(Ready::Look(look)) => to.map_or(Vec::new(), |to| look.choices(part(to, at.floor))),
        _ => Vec::new(),
    };
    // (A shop takes two bays: a row of them would push each other out.)
    let row = row && to != Some(Fill::Shop);
    let mut after = before.clone();
    for bay in &plan.bays {
        let same = (bay.spot.side, bay.spot.floor) == (at.side, at.floor);
        if bay.spot == at || row && same {
            after = put(&after, &plan, bay, to, &choices);
        }
    }
    let t = editor::now(world);
    if after == before {
        editor.info(t, "That is how the house had it".to_string());
        return;
    }
    let Ok(value) = serde_json::to_value(&after) else {
        return;
    };
    if let Some(command) = town::set_component(world, root, "KitPiece", value) {
        let what = to.map_or("As it was", word);
        let mut commands = vec![command];
        commands.extend(crate::town_house::dress_again(world, root));
        editor.history.record(
            world,
            Command::Group(format!("{what} on a house"), commands),
            t,
        );
        editor.info(
            t,
            match to {
                None => "That part is back to what the house had".to_string(),
                Some(Fill::Balcony) if at.floor == 0 => {
                    "A window: a balcony goes from the first floor up".to_string()
                }
                Some(Fill::Shop) if at.floor > 0 => {
                    "A window: a shop goes on the ground floor".to_string()
                }
                Some(_) => format!("{what} put in. Click again for another kind"),
            },
        );
    }
}

/// A piece of wall with the part in it, its name under it.
fn tile(ui: &mut egui::Ui, name: &str, to: Option<Fill>, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(58.0, 62.0), egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, on);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, visuals.weak_bg_fill);
    if on {
        let line = egui::Stroke::new(1.5, ui.visuals().selection.stroke.color);
        p.rect_stroke(rect, 4.0, line, egui::StrokeKind::Inside);
    }
    let rgb = egui::Color32::from_rgb;
    let (boards, seam, frame) = (
        rgb(0x7d, 0x66, 0x4c),
        rgb(0x5e, 0x4b, 0x37),
        rgb(0x3f, 0x30, 0x22),
    );
    let (glass, green, red) = (
        rgb(0xf0, 0xc4, 0x74),
        rgb(0x4f, 0x78, 0x38),
        rgb(0xb0, 0x3a, 0x34),
    );
    let at = |x: f32, y: f32| rect.left_top() + egui::vec2(x, y);
    let fill = |x0: f32, y0: f32, x1: f32, y1: f32, c: egui::Color32| {
        p.rect_filled(egui::Rect::from_two_pos(at(x0, y0), at(x1, y1)), 1.0, c);
    };
    fill(9.0, 5.0, 49.0, 47.0, boards);
    for x in [17.0, 25.0, 33.0, 41.0] {
        p.line_segment([at(x, 5.0), at(x, 47.0)], (1.0, seam));
    }
    let pane = |x0: f32, y0: f32, x1: f32, y1: f32| {
        fill(x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0, frame);
        fill(x0, y0, x1, y1, glass);
        let (x, y) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        p.line_segment([at(x, y0), at(x, y1)], (1.2, frame));
        p.line_segment([at(x0, y), at(x1, y)], (1.2, frame));
    };
    match to {
        Some(Fill::Window) => pane(20.0, 13.0, 38.0, 35.0),
        Some(Fill::Flowers) => {
            pane(20.0, 10.0, 38.0, 30.0);
            fill(16.0, 34.0, 42.0, 39.0, frame);
            for (k, x) in [18.0, 23.0, 28.0, 33.0, 38.0].into_iter().enumerate() {
                p.circle_filled(at(x + 1.0, 33.0), 2.8, if k % 2 == 0 { green } else { red });
            }
        }
        Some(Fill::Balcony) => {
            pane(21.0, 9.0, 37.0, 32.0);
            fill(12.0, 37.0, 46.0, 40.0, frame);
            fill(12.0, 26.0, 46.0, 28.0, frame);
            for x in [13.0, 19.0, 25.0, 31.0, 37.0, 43.0] {
                p.line_segment([at(x + 1.0, 27.0), at(x + 1.0, 38.0)], (1.4, frame));
            }
        }
        Some(Fill::Door) => {
            fill(20.0, 13.0, 38.0, 47.0, frame);
            fill(22.0, 15.0, 36.0, 47.0, green);
            p.circle_filled(at(33.5, 32.0), 1.3, glass);
        }
        Some(Fill::Shop) => {
            pane(13.0, 20.0, 45.0, 38.0);
            for (k, x) in [11.0, 17.0, 23.0, 29.0, 35.0, 41.0].into_iter().enumerate() {
                let c = if k % 2 == 0 {
                    red
                } else {
                    egui::Color32::from_gray(222)
                };
                fill(x, 11.0, x + 6.0, 18.0, c);
            }
        }
        Some(Fill::Wall) => {}
        None => {
            let c = egui::Color32::from_gray(235);
            p.text(
                at(29.0, 26.0),
                egui::Align2::CENTER_CENTER,
                "↺",
                egui::FontId::proportional(26.0),
                c,
            );
        }
    }
    p.text(
        at(29.0, 54.5),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(10.5),
        if on {
            ui.visuals().strong_text_color()
        } else {
            visuals.text_color()
        },
    );
    response
}

/// Is there a house made of parts in the scene?
pub fn any(world: &mut World) -> bool {
    let mut q = world.query_filtered::<&KitPiece, With<InScene>>();
    q.iter(world).any(|p| p.piece == "house")
}

/// What the mouse and the keys do with a part in hand.
pub fn help(ui: &mut egui::Ui, tool: &Parting) {
    let (title, puts) = match tool.to {
        Some(to) => (word(to), "puts it there"),
        None => ("As it was", "gives a part back as it was"),
    };
    let mut rows = vec![("Click", puts)];
    if tool.to.is_some() {
        rows.push(("Click again", "another kind of it"));
    }
    rows.extend([
        ("Shift+Click", "that whole floor"),
        ("Ctrl+Z", "takes it back"),
        ("Esc", "done"),
    ]);
    crate::town_sketch::card(ui, title, &rows);
}

/// What there is to put in.
pub fn rows(ui: &mut egui::Ui, tool: &mut Parting) {
    ui.label(crate::theme::dim(
        "Pick a part and click where on a house it goes · again: another kind of it · \
         Shift+click: that whole floor · for houses made of parts (House, A whole row, City \
         quarter)",
    ));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for (name, to, tip) in PARTS {
            if tile(ui, name, to, tool.to == to)
                .on_hover_text(tip)
                .clicked()
            {
                tool.to = to;
            }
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
    if !editor.build.part.brush || keys.command {
        return false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        editor.build.part.brush = false;
        return true;
    }
    let Some(pos) = response.hover_pos() else {
        return true;
    };
    let (origin, dir) = view.ray(pos);
    let Some((hit, _)) = crate::picking::pick_mesh(world, origin, dir) else {
        return true;
    };
    let Some((root, _, bay)) = under(world, hit, origin, dir) else {
        if response.clicked() {
            let t = editor::now(world);
            editor.info(
                t,
                "Click the wall of a house made of parts: House, A whole row or City quarter"
                    .to_string(),
            );
        }
        return true;
    };
    outline(world, root, &bay);
    if response.clicked() {
        change(world, editor, root, bay.spot, keys.shift);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house(seed: u32) -> KitPiece {
        KitPiece::new("house", engine_kit::Style::Timber)
            .look("oak")
            .sized([8.0, 9.0, 8.0])
            .seed(seed)
    }

    /// A click on a wall finds the bay under it, wherever the house stands and looks.
    #[test]
    fn a_click_finds_the_bay_under_it() {
        let mut world = World::new();
        let at = Transform::from_translation(DVec3::new(130.0, 12.0, -40.0))
            .with_rotation(Quat::from_rotation_y(0.7));
        let name = Name::new(crate::kit::find("house").unwrap().label);
        let root = world
            .spawn((name, InScene, house(3), at, GlobalTransform::from(at)))
            .id();
        let plan = house::plan(&house(3), &house::traits("oak"));
        for bay in &plan.bays {
            let mid = bay.low + bay.across * 0.5 + Vec3::Y * (bay.high * 0.5);
            let far = mid + bay.out * 9.0;
            let to = |p: Vec3| at.translation + (at.rotation * p).as_dvec3();
            let dir = (to(mid) - to(far)).as_vec3().normalize();
            let (found, _, hit) = under(&world, root, to(far), dir).unwrap();
            assert_eq!((found, hit.spot), (root, bay.spot));
        }
    }

    /// The same part put in again is the next of its kind, and all come round.
    #[test]
    fn clicking_again_goes_through_all_there_are() {
        let choices = [(0, 0), (0, 1), (1, 0), (2, 0)];
        let mut piece = house(5);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..5 {
            let plan = house::plan(&piece, &house::traits("oak"));
            let bay = plan.bays.iter().find(|b| b.spot.floor == 1).unwrap();
            piece = put(&piece, &plan, bay, Some(Fill::Window), &choices);
            assert_eq!(piece.swaps.len(), 1);
            let s = piece.swaps[0];
            seen.insert((s.kind, s.variant));
        }
        assert_eq!(seen.len(), choices.len());
        let plan = house::plan(&piece, &house::traits("oak"));
        let bay = plan.bays.iter().find(|b| b.spot.floor == 1).unwrap();
        assert_eq!(put(&piece, &plan, bay, None, &[]), house(5));
    }
}
