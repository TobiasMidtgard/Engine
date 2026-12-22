//! "Draw a house" in the Build tool. Press on the ground and drag the floor out: the house
//! stands there as you draw it, furnished, its door toward you. Drag outward from any wall of
//! any house and a wing grows; click a roof and the part under it gets another storey, with
//! Ctrl it loses one; click a wall and it becomes a window, a door, a shop front, a balcony.
//!
//! What a change takes is worked out in [`crate::town_shape`]; here is what the mouse does.

use std::collections::{HashMap, HashSet};
use std::f64::consts::FRAC_PI_2;

use engine::core::math::{DQuat, DVec2, DVec3, Vec3};
use engine::core::prelude::*;
use engine::world::Room;
use engine_kit::{KitPiece, Style};

use crate::editor::{self, Editor};
use crate::kit::{self, CELL, LEVEL};
use crate::town;
use crate::town_settle::{self, Lot, Rect};
use crate::town_shape::{self as shape, Cell, Change, Part, Shape, Stands, TALLEST};
use crate::undo::Command;
use crate::view::ViewInfo;

/// The largest house drawn in one go, cells a side.
const MOST: i32 = 9;
/// Ground this uneven under a house is too steep to draw one on, meters.
const STEEP: f64 = 4.0;
/// Ground this far over a wing's floor would come in through its wall, meters.
const BURIED: f64 = 0.5;

/// The tool, and what is being drawn.
#[derive(Debug)]
pub struct Sketch {
    pub on: bool,
    /// The storeys of the next house.
    pub storeys: i32,
    drag: Option<Drag>,
    /// What the scene view shows see-through: its frame, its pieces, and a key that changes
    /// when they do.
    pub(crate) ghost: Option<(Transform, Vec<Stands>, String)>,
    /// The ground felt so far under what is being drawn.
    felt: HashMap<(i64, i64), Option<f64>>,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            on: false,
            storeys: 2,
            drag: None,
            ghost: None,
            felt: HashMap::new(),
        }
    }
}

impl Sketch {
    pub fn put_away(&mut self) {
        self.on = false;
        self.drag = None;
        self.ghost = None;
    }
}

/// A floor being dragged out.
#[derive(Debug, Clone)]
struct Drag {
    /// The house it is a wing of, and which way it goes; `None`: a house of its own.
    wing: Option<(Entity, Cell)>,
    /// Its grid: where that begins and how it is turned.
    frame: (DVec3, DQuat),
    from: Cell,
    to: Cell,
    n: i32,
    /// Where it is looked at from, for the side its door goes on, and the quarter turns the R
    /// key has added to that; `None`: the door is on its grid's front.
    seen: Option<(DVec2, u8)>,
}

/// What the cursor is on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Under {
    Ground(DVec3),
    /// A wall of a house: the piece, the cell outside it, the way out, and its storey.
    Wall {
        house: Entity,
        piece: Entity,
        outside: Cell,
        out: Cell,
        level: i32,
    },
    /// The roof of a part of a house.
    Roof {
        house: Entity,
        part: Part,
    },
}

/// A house's pieces as they stand in its frame, with their entities.
fn things(world: &mut World, house: Entity) -> (Vec<Entity>, Vec<Stands>) {
    town::pieces(world, Some(house))
        .into_iter()
        .filter_map(|p| {
            let piece = world.get::<KitPiece>(p.entity)?.clone();
            Some((p.entity, (piece, p.local)))
        })
        .unzip()
}

/// What is under the cursor's ray, and where.
fn under(
    world: &mut World,
    origin: DVec3,
    dir: Vec3,
    skip: &HashSet<Entity>,
) -> Option<(Under, DVec3)> {
    let skips = |e: Entity| skip.contains(&e);
    let ground = crate::picking::surface_and_normal(world, origin, dir, &skips)
        .map(|(p, _)| p)
        .or_else(|| (dir.y < -1e-3).then(|| origin + dir.as_dvec3() * (-origin.y / dir.y as f64)));
    let Some((hit, far)) = crate::picking::pick_mesh_except(world, origin, dir, &skips) else {
        return ground.map(|p| (Under::Ground(p), p));
    };
    let at = origin + dir.as_dvec3() * far;
    let on_house = town::piece_of(world, hit).and_then(|piece| {
        let house = world.get::<ChildOf>(piece)?.parent();
        world.get::<Room>(house)?;
        let key = world.get::<KitPiece>(piece)?.piece.clone();
        let local = *world.get::<Transform>(piece)?;
        let (ids, stands) = things(world, house);
        let shape = Shape::of(&stands)?;
        let p = town::to_local(town::frame(world, house), at);
        let part = |c: Cell| shape.part_at(c).map(|part| Under::Roof { house, part });
        let wall = |k: usize| {
            let at = &stands[k].1;
            let f = at.rotation * Vec3::Z;
            let yaw = (f.x as f64).atan2(f.z as f64);
            let level = kit::level_of(at.translation.y);
            let [a, b] = kit::edge_cells(at.translation, yaw);
            // (Whichever way it was put in, out is where nothing stands.)
            let (outside, inside) = if shape.storeys(a) <= level {
                (a, b)
            } else {
                (b, a)
            };
            let out = (outside.0 - inside.0, outside.1 - inside.1);
            (shape.storeys(outside) <= level && shape.storeys(inside) > level).then_some(
                Under::Wall {
                    house,
                    piece: ids[k],
                    outside,
                    out,
                    level,
                },
            )
        };
        match key.as_str() {
            k if shape::is_wall(k) => wall(ids.iter().position(|e| *e == piece)?),
            "roof" | "gable" | "battlement" | "dormer" | "spire" => {
                // (An eave stands out over the next cell.)
                part(kit::cell_of(p)).or_else(|| part(kit::cell_of(local.translation)))
            }
            // A chimney, a sign, a barrel: the wall it stands at; over the eaves the roof.
            _ => wall_by(&stands, p)
                .and_then(wall)
                .or_else(|| part(kit::cell_of(local.translation)).filter(|_| key == "chimney")),
        }
    });
    match on_house {
        Some(u) => Some((u, at)),
        None => ground.map(|p| (Under::Ground(p), p)),
    }
}

/// The wall that something at `p` in a house's frame stands or hangs at, by its place among
/// the house's pieces.
fn wall_by(stands: &[Stands], p: DVec3) -> Option<usize> {
    /// As far out as a chimney or a barrel reaches, meters.
    const REACH: f64 = 1.4;
    let level = (p.y / LEVEL).floor() as i32;
    let far = |at: &Transform| {
        let d = at.rotation.as_dquat().inverse() * (p - at.translation);
        (d.x.abs() < CELL * 0.5 + 0.2 && d.z.abs() < REACH).then_some(d.z.abs())
    };
    stands
        .iter()
        .enumerate()
        .filter(|(_, (w, at))| shape::is_wall(&w.piece) && kit::level_of(at.translation.y) == level)
        .filter_map(|(k, (_, at))| Some((k, far(at)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k)
}

/// Where a ray meets the level `y`.
fn on_level(origin: DVec3, dir: Vec3, y: f64) -> Option<DVec3> {
    let t = (y - origin.y) / dir.y as f64;
    (dir.y.abs() > 1e-3 && t > 0.0).then(|| origin + dir.as_dvec3() * t)
}

impl Drag {
    /// A house begun at `at`, looked at from `eye`: its grid the world's; `free`: turned to
    /// face the viewer whatever the grid.
    fn on_ground(at: DVec3, eye: DVec3, turns: u8, free: bool, n: i32) -> Drag {
        let toward = (eye.x - at.x).atan2(eye.z - at.z);
        let square = (toward / FRAC_PI_2).round();
        let yaw = if free { toward } else { square * FRAC_PI_2 };
        let start = if free {
            at
        } else {
            DVec3::new(
                (at.x / CELL).floor() * CELL,
                at.y,
                (at.z / CELL).floor() * CELL,
            )
        };
        let frame = (start, DQuat::from_rotation_y(yaw));
        let from = kit::cell_of(town::to_local(frame, at));
        Drag {
            wing: None,
            frame,
            from,
            to: from,
            n,
            seen: Some((DVec2::new(eye.x, eye.z), turns)),
        }
    }

    /// The ground a house of the part `p` stands on, its front the side with the door: of the
    /// sides the viewer sees the one that looks at them, and rather a long side than a gable.
    fn ground(&self, p: &Part) -> Rect {
        let rect = rect_of(self.frame, p);
        let Some((eye, turns)) = self.seen else {
            return rect;
        };
        let to = eye - rect.mid;
        let toward = to.x.atan2(to.y);
        let turned = |q: usize| Rect {
            yaw: rect.yaw + q as f64 * FRAC_PI_2,
            half: if q % 2 == 1 {
                DVec2::new(rect.half.y, rect.half.x)
            } else {
                rect.half
            },
            ..rect
        };
        let worth = |r: &Rect| {
            let long = if r.half.x > r.half.y * 1.2 { 0.45 } else { 0.0 };
            (r.yaw - toward).cos() + long
        };
        let best = (0..4).max_by(|a, b| worth(&turned(*a)).total_cmp(&worth(&turned(*b))));
        turned(best.unwrap_or(0) + turns as usize)
    }

    /// The cells it covers: a wing stays outside the wall it came from, clear of the rest.
    fn part(&self, shape: Option<&Shape>) -> Part {
        let near = |v: i32, from: i32| v.clamp(from - MOST + 1, from + MOST - 1);
        let mut to = (near(self.to.0, self.from.0), near(self.to.1, self.from.1));
        let (Some((_, out)), Some(shape)) = (self.wing, shape) else {
            return Part::between(self.from, to, self.n);
        };
        if out.0 != 0 {
            to.0 = self.from.0 + out.0 * ((to.0 - self.from.0) * out.0).max(0);
        } else {
            to.1 = self.from.1 + out.1 * ((to.1 - self.from.1) * out.1).max(0);
        }
        // Outward until something stands in the way, then to the side as far as it is free.
        let mut part = Part::between(self.from, self.from, self.n);
        for c in steps(self.from, to, out.0 != 0) {
            let more = Part::between(self.from, c, self.n);
            if more.cells().any(|c| shape.storeys(c) > 0) {
                break;
            }
            part = more;
        }
        part
    }
}

/// The far corners a box from `from` goes through as it grows to `to`, along x first or z.
fn steps(from: Cell, to: Cell, x_first: bool) -> Vec<Cell> {
    let run = |a: i32, b: i32| {
        let step = (b - a).signum();
        (0..=(b - a).abs()).map(move |k| a + k * step)
    };
    if x_first {
        let end = to.0;
        run(from.0, end)
            .map(|x| (x, from.1))
            .chain(run(from.1, to.1).skip(1).map(move |z| (end, z)))
            .collect()
    } else {
        let end = to.1;
        run(from.1, end)
            .map(|z| (from.0, z))
            .chain(run(from.0, to.0).skip(1).map(move |x| (x, end)))
            .collect()
    }
}

/// A box of cells of a grid on the ground.
fn rect_of(frame: (DVec3, DQuat), p: &Part) -> Rect {
    let half = DVec2::new(p.wide() as f64, p.deep() as f64) * CELL * 0.5;
    let mid = DVec3::new(
        p.x0 as f64 * CELL + half.x,
        0.0,
        p.z0 as f64 * CELL + half.y,
    );
    let at = frame.0 + frame.1 * mid;
    let front = frame.1 * DVec3::Z;
    Rect {
        mid: DVec2::new(at.x, at.z),
        half,
        yaw: front.x.atan2(front.z),
    }
}

/// The house a drag makes, on the ground there.
fn lot_of(world: &mut World, editor: &mut Editor, drag: &Drag) -> Result<Lot, &'static str> {
    let part = drag.part(None);
    let rect = drag.ground(&part);
    let cells = |half: f64| (half * 2.0 / CELL).round() as i32;
    let size = [cells(rect.half.x), cells(rect.half.y), part.n];
    let tool = &mut editor.build;
    let mut ground = town_settle::felt_ground(world, &mut tool.sketch.felt, drag.frame.0.y);
    let seat = town_settle::seat(&mut ground, "house", size, &rect)
        .ok_or("Something stands there already, or it is under water")?;
    if seat.high - seat.low > STEEP {
        return Err("Too steep for a house: draw it smaller, or along the slope");
    }
    let hip = tool.hip;
    Ok(seat.lot("house", size, (tool.style, tool.cover, hip), &rect))
}

/// What a wing changes, and what it needs under it.
fn wing_of(
    world: &mut World,
    editor: &mut Editor,
    drag: &Drag,
    house: Entity,
) -> Result<(Vec<Entity>, Change), &'static str> {
    let (ids, stands) = things(world, house);
    let old = Shape::of(&stands).ok_or("That house has no floor")?;
    let part = drag.part(Some(&old));
    if old.storeys(drag.from) > 0 {
        return Err("Something stands there already");
    }
    let rect = rect_of(drag.frame, &part);
    let floor = drag.frame.0.y;
    let mut ground = town_settle::felt_ground(world, &mut editor.build.sketch.felt, floor);
    // (Only its own ground: by its house's wall nothing can be felt.)
    let mut low = floor;
    for i in 0..=part.wide() * 2 {
        for j in 0..=part.deep() * 2 {
            let u = i as f64 / part.wide() as f64 - 1.0;
            let v = j as f64 / part.deep() as f64 - 1.0;
            let Some(y) = ground(rect.point(u, v)) else {
                continue;
            };
            if y > floor + BURIED {
                return Err("The ground is too high there");
            }
            low = low.min(y);
        }
    }
    drop(ground);
    if floor - low > STEEP {
        return Err("The ground falls away too far there");
    }
    let base = town::building_seed(world, Some(house));
    let mut change = shape::change(&stands, &old, &old.with(part), base);
    if floor - low > 0.3 {
        let (w, d) = (part.wide() as f64 * CELL, part.deep() as f64 * CELL);
        let under = KitPiece::new("footing", Style::Stone).sized([
            w as f32,
            (floor - low + 0.35) as f32,
            d as f32,
        ]);
        let at = DVec3::new(
            part.x0 as f64 * CELL + w * 0.5,
            -0.02,
            part.z0 as f64 * CELL + d * 0.5,
        );
        change.new.push((under, Transform::from_translation(at)));
    }
    Ok((ids, change))
}

/// Carries a change of a house out, as one undo step.
fn apply(
    world: &mut World,
    editor: &mut Editor,
    house: Entity,
    ids: &[Entity],
    change: Change,
    label: &str,
) {
    let mut commands = Vec::new();
    for k in change.out {
        editor.selection.retain(|&s| s != ids[k]);
        commands.push(town::despawn_piece(world, ids[k]));
    }
    for (piece, at) in change.new {
        commands.push(town::spawn_kit(world, &piece, at, Some(house)).1);
    }
    commands.extend(town::sync(world, house));
    editor.build.building = Some(house);
    let t = editor::now(world);
    editor
        .history
        .record(world, Command::Group(label.to_string(), commands), t);
}

/// A storey more over a part of a house, or one less.
pub fn raise(world: &mut World, editor: &mut Editor, house: Entity, part: &Part, by: i32) {
    let (ids, stands) = things(world, house);
    let t = editor::now(world);
    let Some(old) = Shape::of(&stands) else {
        return;
    };
    if by > 0 && part.n >= TALLEST {
        editor.info(t, format!("{TALLEST} storeys is as high as a house goes"));
        return;
    }
    let new = old.raised(part, by);
    if new.tall.is_empty() {
        editor.selection.retain(|s| *s != house);
        let gone = town::despawn_piece(world, house);
        editor.build.building = None;
        editor.history.record(
            world,
            Command::Group("Take a house down".into(), vec![gone]),
            t,
        );
        editor.info(t, "Took the house down · Ctrl+Z puts it back");
        return;
    }
    let base = town::building_seed(world, Some(house));
    let change = shape::change(&stands, &old, &new, base);
    let label = if by > 0 {
        "Add a storey"
    } else {
        "Take a storey off"
    };
    apply(world, editor, house, &ids, change, label);
}

/// What a click makes of a wall: the next of these.
fn next_of(key: &str, level: i32) -> &'static str {
    let round: &[&str] = if level == 0 {
        &["window", "door", "shop", "arch", "wall"]
    } else {
        &["window", "balcony", "wall"]
    };
    let k = round.iter().position(|r| *r == key);
    round[k.map_or(0, |k| (k + 1) % round.len())]
}

/// Makes the next thing of a wall, in its own style and paint.
pub fn turn_wall(world: &mut World, editor: &mut Editor, piece: Entity) {
    let Some(house) = world.get::<ChildOf>(piece).map(|c| c.parent()) else {
        return;
    };
    let (Some(old), Some(at)) = (
        world.get::<KitPiece>(piece).cloned(),
        world.get::<Transform>(piece).copied(),
    ) else {
        return;
    };
    let mut new = old.clone();
    new.piece = next_of(&old.piece, kit::level_of(at.translation.y)).into();
    let (ids, _) = things(world, house);
    let k = ids.iter().position(|e| *e == piece);
    let change = Change {
        out: k.into_iter().collect(),
        new: vec![(new.clone(), at)],
    };
    let label = format!(
        "Make a {}",
        kit::find(&new.piece).map_or("wall", |p| p.label)
    );
    apply(world, editor, house, &ids, change, &label);
}

/// Puts the house of a drag up.
fn put_up(world: &mut World, editor: &mut Editor, lot: &Lot) {
    let plan = crate::town_blueprints::plan(lot.key, lot.size, lot.style, lot.cover, lot.hip);
    let mut commands = Vec::new();
    let house = town_settle::put_up(world, &editor.build, lot, plan, false, &mut commands);
    editor.build.building = house;
    let t = editor::now(world);
    editor
        .history
        .record(world, Command::Group("Draw a house".into(), commands), t);
    editor.info(
        t,
        "Drag outward from a wall for a wing · click its roof for another storey, Ctrl+click \
         for one less · click a wall for a door or a window",
    );
}

/// A line of help by the cursor.
fn told(ui: &egui::Ui, view: egui::Rect, pos: egui::Pos2, text: &str, bad: bool) {
    let painter = ui.painter_at(view);
    let color = if bad {
        crate::theme::WARN
    } else {
        egui::Color32::from_gray(235)
    };
    let galley = painter.layout_no_wrap(text.into(), egui::FontId::proportional(13.0), color);
    let size = galley.size() + egui::vec2(14.0, 8.0);
    let at = egui::pos2(
        (pos.x + 18.0).min(view.right() - size.x - 6.0),
        (pos.y + 20.0).min(view.bottom() - size.y - 6.0),
    );
    let back = egui::Color32::from_rgba_unmultiplied(16, 18, 22, 225);
    painter.rect_filled(egui::Rect::from_min_size(at, size), 5.0, back);
    painter.galley(at + egui::vec2(7.0, 4.0), galley, color);
}

/// Lines round a box of a house's grid, from the level `y0` to `y1`.
fn outline(world: &mut World, frame: (DVec3, DQuat), p: &Part, y0: f64, y1: f64, bad: bool) {
    let color = if bad {
        [1.0, 0.35, 0.3, 1.0]
    } else {
        [0.56, 0.83, 1.0, 1.0]
    };
    let (x0, x1) = (p.x0 as f64 * CELL, (p.x1 + 1) as f64 * CELL);
    let (z0, z1) = (p.z0 as f64 * CELL, (p.z1 + 1) as f64 * CELL);
    let corner = |k: usize, y: f64| {
        let (x, z) = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)][k % 4];
        frame.0 + frame.1 * DVec3::new(x, y, z)
    };
    let mut draw = world.resource_mut::<engine::debug::DebugDraw>();
    for k in 0..4 {
        draw.line(corner(k, y0), corner(k + 1, y0), color).on_top();
        if y1 > y0 {
            draw.line(corner(k, y1), corner(k + 1, y1), color).on_top();
            draw.line(corner(k, y0), corner(k, y1), color).on_top();
        }
    }
}

/// Shows a house's change see-through: what it gets, but for its floors.
fn ghost_of(world: &World, house: Entity, change: &Change, key: String) -> Ghosted {
    let seen = change
        .new
        .iter()
        .filter(|(p, _)| !matches!(p.piece.as_str(), "floor" | "stairs"))
        .cloned()
        .collect();
    let f = town::frame(world, house);
    let root = Transform::from_translation(f.0).with_rotation(f.1.as_quat());
    Some((root, seen, key))
}

type Ghosted = Option<(Transform, Vec<Stands>, String)>;

fn part_key(p: &Part) -> String {
    format!("{}:{}:{}:{}:{}", p.x0, p.z0, p.x1, p.z1, p.n)
}

/// The tool in the scene view; false when something else has the click.
pub fn brush(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    view: &ViewInfo,
    response: &egui::Response,
) -> bool {
    if !editor.build.sketch.on {
        return false;
    }
    let skip = town::ghost_parts(world, &editor.build);
    editor.build.sketch.ghost = None;
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        // (Esc drops what is being drawn, and a second one the tool.)
        if editor.build.sketch.drag.take().is_none() {
            editor.build.sketch.put_away();
        }
        return true;
    }
    let keys = ui.input(|i| i.modifiers);
    if ui.input(|i| i.key_pressed(egui::Key::R)) && response.hovered() {
        editor.build.turns = (editor.build.turns + 1) % 4;
    }
    let number = ui.input(|i| {
        use egui::Key::{Num1, Num2, Num3, Num4, Num5, Num6};
        [Num1, Num2, Num3, Num4, Num5, Num6]
            .iter()
            .position(|k| i.key_pressed(*k))
    });
    if let Some(k) = number {
        let n = k as i32 + 1;
        match &mut editor.build.sketch.drag {
            Some(d) => d.n = n,
            None => editor.build.sketch.storeys = n,
        }
    }
    let Some(pos) = response.interact_pointer_pos().or(response.hover_pos()) else {
        return true;
    };
    let (origin, dir) = view.ray(pos);
    if let Some(mut drag) = editor.build.sketch.drag.take() {
        if let Some(p) = on_level(origin, dir, drag.frame.0.y) {
            drag.to = kit::cell_of(town::to_local(drag.frame, p));
        }
        let done = response.drag_stopped();
        draw(ui, world, editor, response.rect, pos, &drag, done);
        if !done {
            editor.build.sketch.drag = Some(drag);
        }
        return true;
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        editor.build.sketch.felt.clear();
        // (From where it was pressed, not where it was first seen to move.)
        let press = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
        let (origin, dir) = view.ray(press);
        let n = editor.build.sketch.storeys;
        let turns = editor.build.turns;
        editor.build.sketch.drag = match under(world, origin, dir, &skip) {
            Some((Under::Ground(at), _)) => Some(Drag::on_ground(at, origin, turns, keys.shift, n)),
            Some((
                Under::Wall {
                    house,
                    outside,
                    out,
                    level,
                    ..
                },
                _,
            )) => Some(Drag {
                wing: Some((house, out)),
                frame: town::frame(world, house),
                from: outside,
                to: outside,
                n: level + 1,
                seen: None,
            }),
            _ => None,
        };
        return true;
    }
    let Some((what, _)) = under(world, origin, dir, &skip) else {
        return true;
    };
    match what {
        Under::Ground(at) => {
            let drag = Drag::on_ground(at, origin, 0, keys.shift, 1);
            outline(world, drag.frame, &drag.part(None), 0.05, 0.05, false);
            told(ui, response.rect, pos, "Press and drag a floor out", false);
            if response.clicked() {
                let t = editor::now(world);
                editor.info(t, "Hold the button down and drag: the house grows with it");
            }
        }
        Under::Wall { piece, level, .. } => {
            town::outline_piece(world, piece, [0.56, 0.83, 1.0, 1.0]);
            let key = world
                .get::<KitPiece>(piece)
                .map_or_else(String::new, |p| p.piece.clone());
            let next = kit::find(next_of(&key, level)).map_or("wall", |p| p.label);
            let text = format!("Drag outward: a wing · click: {}", next.to_lowercase());
            told(ui, response.rect, pos, &text, false);
            if response.clicked() {
                turn_wall(world, editor, piece);
            }
        }
        Under::Roof { house, part } => {
            let frame = town::frame(world, house);
            let top = part.n as f64 * LEVEL;
            let by = if keys.command { -1 } else { 1 };
            let (low, high) = if by < 0 {
                (top - LEVEL, top)
            } else {
                (top, top + LEVEL)
            };
            outline(world, frame, &part, low, high, by < 0);
            let text = match (by, part.n) {
                (-1, 1) => "Click: take this part down",
                (-1, _) => "Click: a storey lower",
                _ => "Click: a storey higher · Ctrl: lower",
            };
            told(ui, response.rect, pos, text, by < 0);
            if response.clicked() {
                raise(world, editor, house, &part, by);
            }
        }
    }
    true
}

/// Shows what a drag would build, and builds it once it is `done`.
fn draw(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    rect: egui::Rect,
    pos: egui::Pos2,
    drag: &Drag,
    done: bool,
) {
    let size = |p: &Part| {
        format!(
            "{} × {} m, {} storey{}",
            p.wide().max(p.deep()) * CELL as i32,
            p.wide().min(p.deep()) * CELL as i32,
            p.n,
            if p.n == 1 { "" } else { "s" }
        )
    };
    let failed = |world: &mut World, editor: &mut Editor, part: &Part, why: &str| {
        outline(world, drag.frame, part, 0.05, LEVEL, true);
        told(ui, rect, pos, why, true);
        if done {
            let t = editor::now(world);
            editor.error(t, why);
        }
    };
    let Some((house, _)) = drag.wing else {
        let part = drag.part(None);
        match lot_of(world, editor, drag) {
            Err(why) => failed(world, editor, &part, why),
            Ok(lot) if done => put_up(world, editor, &lot),
            Ok(lot) => {
                let key = format!(
                    "sketch:{:?}:{:?}:{:?}:{}:{:.2}:{:.2}",
                    lot.size, lot.style, lot.cover, lot.hip, lot.footing, lot.steps
                );
                let plan =
                    crate::town_blueprints::plan(lot.key, lot.size, lot.style, lot.cover, lot.hip);
                let mut seen: Vec<Stands> = plan
                    .items
                    .into_iter()
                    .filter(|i| {
                        let p = i.piece.piece.as_str();
                        shape::is_wall(p) || matches!(p, "roof" | "battlement" | "chimney")
                    })
                    .map(|i| (i.piece, i.at))
                    .collect();
                seen.extend(town_settle::under(&lot));
                editor.build.sketch.ghost = Some((lot.at, seen, key));
                told(
                    ui,
                    rect,
                    pos,
                    &format!("{} · 1 to {TALLEST}: storeys", size(&part)),
                    false,
                );
            }
        }
        return;
    };
    let (_, stands) = things(world, house);
    let Some(old) = Shape::of(&stands) else {
        return;
    };
    let part = drag.part(Some(&old));
    match wing_of(world, editor, drag, house) {
        Err(why) => failed(world, editor, &part, why),
        Ok((ids, change)) if done => {
            apply(world, editor, house, &ids, change, "Add a wing");
        }
        Ok((_, change)) => {
            let key = format!("wing:{house:?}:{}", part_key(&part));
            editor.build.sketch.ghost = ghost_of(world, house, &change, key);
            told(ui, rect, pos, &format!("A wing: {}", size(&part)), false);
        }
    }
}

/// The page of the panel: what to do, and how many storeys a new house gets.
pub fn rows(ui: &mut egui::Ui, tool: &mut Sketch) {
    ui.label(crate::theme::dim(
        "Press on the ground and drag the floor out: a whole house stands there. Drag outward \
         from a wall of any house for a wing. Click a roof for another storey. Click a wall for \
         a window, a door or a shop front.",
    ));
    ui.horizontal(|ui| {
        ui.label(crate::theme::dim("Storeys"));
        for n in 1..=4 {
            ui.selectable_value(&mut tool.storeys, n, n.to_string());
        }
    });
}

/// What the mouse does while one draws, in the corner where a building's rooms are else.
pub fn help(ui: &mut egui::Ui) {
    let rows = [
        ("Drag on the ground", "a house of that floor"),
        ("Drag outward from a wall", "a wing"),
        ("Click a roof", "a storey higher"),
        ("Ctrl+click a roof", "a storey lower, or gone"),
        ("Click a wall", "a window, a door, a shop front"),
        ("1 to 6", "how many storeys"),
        ("R", "the door on another side"),
        ("Shift+drag", "turned toward you, off the grid"),
        ("Esc", "done"),
    ];
    card(ui, "✏ Drawing houses", &rows);
}

/// A card of what the hands do: the keys and clicks, and what comes of each.
pub fn card(ui: &mut egui::Ui, title: &str, rows: &[(&str, &str)]) {
    ui.label(egui::RichText::new(title).strong());
    egui::Grid::new(("how to", title))
        .num_columns(2)
        .spacing([12.0, 3.0])
        .show(ui, |ui| {
            for (hand, what) in rows {
                ui.label(*hand);
                ui.label(crate::theme::dim(*what));
                ui.end_row();
            }
        });
}

/// Draws a house for a picture script or a test: `part` of the grid at `at`, turned `yaw`.
pub fn draw_house(
    world: &mut World,
    editor: &mut Editor,
    at: DVec3,
    yaw: f64,
    part: Part,
) -> Option<Entity> {
    let drag = Drag {
        wing: None,
        frame: (at, DQuat::from_rotation_y(yaw)),
        from: (part.x0, part.z0),
        to: (part.x1, part.z1),
        n: part.n,
        seen: None,
    };
    editor.build.sketch.felt.clear();
    let lot = lot_of(world, editor, &drag).ok()?;
    put_up(world, editor, &lot);
    editor.build.building
}

/// Adds a wing for a picture script: out of the wall by the cell `from`, going `out`, to the
/// cell `to`, `n` storeys high.
pub fn draw_wing(
    world: &mut World,
    editor: &mut Editor,
    house: Entity,
    out: Cell,
    part: (Cell, Cell),
    n: i32,
) -> bool {
    let drag = Drag {
        wing: Some((house, out)),
        frame: town::frame(world, house),
        from: part.0,
        to: part.1,
        n,
        seen: None,
    };
    editor.build.sketch.felt.clear();
    let Ok((ids, change)) = wing_of(world, editor, &drag, house) else {
        return false;
    };
    apply(world, editor, house, &ids, change, "Add a wing");
    true
}

/// The part of a house over the cell `c` (picture scripts and tests).
pub fn part_over(world: &mut World, house: Entity, c: Cell) -> Option<Part> {
    Shape::of(&things(world, house).1)?.part_at(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long house drawn from its corner has its door on the long side one sees, a square one
    /// on the side that looks at the viewer most, and R turns either on by a quarter.
    #[test]
    fn the_door_is_on_a_side_one_sees() {
        let door = |eye: (f64, f64), wide: i32, deep: i32, turns: u8| {
            let eye = DVec3::new(eye.0, 6.0, eye.1);
            let mut drag = Drag::on_ground(DVec3::new(1.0, 0.0, 1.0), eye, turns, false, 2);
            // (The far corner in the world, whichever way the grid lies.)
            let far = DVec3::new((wide as f64 - 0.5) * CELL, 0.0, (deep as f64 - 0.5) * CELL);
            drag.to = kit::cell_of(town::to_local(drag.frame, far));
            let part = drag.part(None);
            let rect = drag.ground(&part);
            let across = [rect.half.x, rect.half.y].map(|h| (h * 2.0 / CELL).round() as i32);
            let out = (rect.yaw.sin().round() as i32, rect.yaw.cos().round() as i32);
            (out, across)
        };
        // From the south-east corner, a little more east than south.
        assert_eq!(door((40.0, -30.0), 5, 2, 0), ((0, -1), [5, 2]));
        assert_eq!(door((40.0, -30.0), 2, 2, 0), ((1, 0), [2, 2]));
        assert_eq!(door((40.0, -30.0), 5, 2, 1).1, [2, 5]);
        // Straight at a gable, the gable it is.
        assert_eq!(door((60.0, 4.0), 5, 2, 0), ((1, 0), [2, 5]));
        assert_eq!(door((10.0, 50.0), 5, 2, 0), ((0, 1), [5, 2]));
    }
}
