//! Pictures of a house being drawn (`--script kit_draw`), with the mouse and nothing else: its
//! floor dragged out (900 the ghost, 901 built), a wing dragged out of its front (902, 903 with
//! one more), a click on its roof (904 the outline, 905 a storey higher), a click on a wall
//! (906). Then the same house from its garden (907), and two more that took a few strokes each:
//! a stone hall with a tower (908), a farm round its yard (909), all of them (910), and the
//! first one's garden again at dusk (911); before that the first one kept in the palette and put
//! down twice more (912). `DRAW_ONLY` "900,907", `DRAW_WAIT` frames a view,
//! `DRAW_HOUR`.

use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::{Cover, Style};

use crate::editor::{Editor, Tool};
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, inject, mouse, screen, viewport_only};
use crate::town_settle::{Plan, Rect, meadow};
use crate::town_shape::Part;
use crate::town_sketch;

/// Where the first house's floor is pressed and where it is let go.
const PRESS: DVec3 = DVec3::new(-9.0, 0.0, 1.0);
const LET_GO: DVec3 = DVec3::new(3.0, 0.0, 7.0);
/// Its front wall, and how far a low wing is dragged from it.
const FRONT: DVec3 = DVec3::new(2.0, 1.5, -0.14);
const WING: DVec3 = DVec3::new(-2.0, 0.0, -7.0);
/// Its side wall, upstairs, and how far a wing of two storeys is dragged from there.
const SIDE: DVec3 = DVec3::new(4.14, 4.5, 6.0);
const TALL: DVec3 = DVec3::new(7.0, 0.0, 6.0);
/// On its roof, and on the front of the low wing.
const ROOF: DVec3 = DVec3::new(-8.0, 7.45, 1.5);
const PORCH: DVec3 = DVec3::new(2.0, 1.5, -8.14);

/// The meadow the houses are drawn on: short grass where they go, long grass round about.
fn ground(world: &mut World, editor: &mut Editor) {
    crate::shots::meadow(world, editor);
    for (_, mut t) in world
        .query::<(&MeshRenderer, &mut Transform)>()
        .iter_mut(world)
    {
        t.scale *= 6.0;
    }
    let lawn = |x: f64, z: f64, w: f64, d: f64| Rect {
        mid: DVec2::new(x, z),
        half: DVec2::new(w, d),
        yaw: 0.0,
    };
    let plan = Plan {
        middle: DVec2::new(4.0, 14.0),
        reach: 74.0,
        taken: vec![
            lawn(-2.0, 0.0, 12.5, 11.0),
            lawn(-30.0, 16.0, 14.0, 10.0),
            lawn(34.0, 8.0, 12.0, 12.0),
            lawn(2.0, 50.0, 38.0, 13.0),
        ],
        ..Plan::default()
    };
    let mid = DVec3::new(plan.middle.x, 0.0, plan.middle.y);
    let field = meadow(&plan, mid, &mut |_| Some(0.0));
    world.spawn((Name::new("Grass"), Transform::from_translation(mid), field));
}

/// The first house kept, two more like it put down along a lane, and a third about to be. (Its
/// file does not stay behind.)
fn keep_it(world: &mut World, editor: &mut Editor) {
    let Some((first, _)) = crate::town::buildings(world).into_iter().next() else {
        return;
    };
    match crate::town_keep::keep(world, editor, first) {
        Ok(path) => drop(std::fs::remove_file(path)),
        Err(e) => engine::core::log::warn!("kit_draw: {e}"),
    }
    editor.tool = Tool::Build;
    editor.build.keep.pick_last();
    editor.build.turns = 2;
    let ground = editor.build.keep.picked().map(|k| k.footprint);
    for x in [8.0, -12.0] {
        let at = DVec3::new(x, 0.0, 56.0);
        let root = ground.and_then(|g| crate::town::frame_at(world, 2, g, false, at, false));
        if let Some(root) = root {
            crate::town_keep::stamp(world, editor, root);
        }
    }
    editor.build.building = None;
}

/// Moves the mouse to a point of the world, its button as it is.
fn point(at: DVec3) -> Step {
    Step::Do(Box::new(move |world, editor| {
        let to = screen(editor, at);
        inject(world, vec![egui::Event::PointerMoved(to)]);
    }))
}

fn button(at: DVec3, down: bool) -> Step {
    Step::Do(Box::new(move |world, editor| {
        inject(world, mouse(screen(editor, at), down));
    }))
}

/// Press at `a`, drag to `b` and stay there.
fn drag(steps: &mut Vec<Step>, a: DVec3, b: DVec3) {
    steps.extend([point(a), Step::Wait(2), button(a, true), Step::Wait(2)]);
    for k in 1..=4 {
        steps.push(point(a.lerp(b, k as f64 / 4.0)));
        steps.push(Step::Wait(2));
    }
}

fn click(steps: &mut Vec<Step>, at: DVec3) {
    steps.extend([
        point(at),
        Step::Wait(2),
        button(at, true),
        Step::Wait(2),
        button(at, false),
        Step::Wait(3),
    ]);
}

fn part(x0: i32, z0: i32, x1: i32, z1: i32, n: i32) -> Part {
    Part { x0, z0, x1, z1, n }
}

/// A stone hall with a gabled wing, a tower in the angle and a low aisle; a farm round its yard.
/// (Once it stands, a house's own cells begin at its back corner, its front toward +z.)
fn more(world: &mut World, editor: &mut Editor) {
    let pi = std::f64::consts::PI;
    let v = DVec3::new;
    let front = (0, 1);
    let tool = &mut editor.build;
    tool.style = Style::Stone;
    tool.cover = Some(Cover::Slate);
    let at = v(-22.0, 0.0, 16.0);
    if let Some(hall) = town_sketch::draw_house(world, editor, at, pi, part(0, -2, 4, -1, 2)) {
        for (cells, n) in [
            (((3, 2), (4, 3)), 2),
            (((2, 2), (2, 2)), 4),
            (((1, 2), (0, 2)), 1),
        ] {
            if !town_sketch::draw_wing(world, editor, hall, front, cells, n) {
                engine::core::log::warn!("kit_draw: no wing at {cells:?} of the hall");
            }
        }
    }
    let tool = &mut editor.build;
    tool.style = Style::Timber;
    tool.cover = Some(Cover::Thatch);
    let at = v(44.0, 0.0, 10.0);
    if let Some(farm) = town_sketch::draw_house(world, editor, at, pi, part(0, -2, 3, -1, 1)) {
        for (out, cells) in [(front, ((0, 2), (1, 4))), ((1, 0), ((4, 0), (4, 1)))] {
            if !town_sketch::draw_wing(world, editor, farm, out, cells, 1) {
                engine::core::log::warn!("kit_draw: no wing at {cells:?} of the farm");
            }
        }
        if let Some(p) = town_sketch::part_over(world, farm, (2, 0)) {
            town_sketch::raise(world, editor, farm, &p, 1);
        }
    }
    editor.build.building = None;
}

pub fn kit_draw(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let number = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f32>().ok());
    let wait = number("DRAW_WAIT").unwrap_or(16.0) as u32;
    let hour = number("DRAW_HOUR").unwrap_or(16.2);
    let only = std::env::var("DRAW_ONLY").unwrap_or_default();
    let shot = move |steps: &mut Vec<Step>, name: &'static str, wait: u32| {
        let n = name.split('_').next().unwrap_or_default();
        if only.is_empty() || only.split(',').any(|s| s.trim() == n) {
            steps.push(Step::Wait(wait));
            steps.push(Step::Shot(name));
        }
    };
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            ground(world, editor);
            editor.grid = false;
            editor.icons = false;
            editor.build.building = None;
            editor.build.style = Style::Timber;
            editor.build.cover = Some(Cover::Clay);
            editor.build.sketch.on = true;
        })),
        Step::Wait(3),
        Step::Do(Box::new(move |world, _| hold_hour(world, hour))),
        Step::Tool(Tool::Build),
        Step::Camera(v(15.0, 9.5, -21.0), v(-1.0, 2.6, 2.0)),
        Step::Wait(12),
    ];
    drag(&mut steps, PRESS, LET_GO);
    shot(&mut steps, "900_a_floor_dragged_out", wait * 2);
    steps.extend([button(LET_GO, false), Step::Wait(3)]);
    // (No building's panel over the view.)
    let clear = || {
        Step::Do(Box::new(|_: &mut World, editor: &mut Editor| {
            editor.build.building = None
        }))
    };
    steps.push(clear());
    shot(&mut steps, "901_the_house_stands", wait);
    drag(&mut steps, FRONT, WING);
    shot(&mut steps, "902_a_wing_dragged_out", wait);
    steps.extend([button(WING, false), Step::Wait(3), clear()]);
    drag(&mut steps, SIDE, TALL);
    steps.extend([button(TALL, false), Step::Wait(3), clear()]);
    shot(&mut steps, "903_two_wings", wait);
    steps.extend([point(ROOF), Step::Wait(4)]);
    shot(&mut steps, "904_the_cursor_on_the_roof", wait);
    click(&mut steps, ROOF);
    steps.extend([point(v(9.0, 0.0, -9.0)), clear()]);
    shot(&mut steps, "905_a_storey_higher", wait);
    click(&mut steps, PORCH);
    steps.extend([point(v(9.0, 0.0, -9.0)), clear()]);
    shot(&mut steps, "906_a_door_in_the_wing", wait);
    steps.extend([
        Step::Do(Box::new(|world, editor| {
            inject(world, vec![egui::Event::PointerGone]);
            more(world, editor);
            editor.build.sketch.put_away();
            editor.tool = Tool::Select;
        })),
        Step::Camera(v(13.0, 1.8, -15.5), v(-1.0, 4.6, 1.0)),
    ]);
    shot(&mut steps, "907_the_house_from_the_garden", wait);
    steps.push(Step::Camera(v(-20.5, 2.0, -7.0), v(-31.5, 5.6, 16.0)));
    shot(&mut steps, "908_a_stone_hall_with_a_tower", wait);
    steps.push(Step::Camera(v(22.5, 2.2, -11.0), v(35.0, 3.8, 7.5)));
    shot(&mut steps, "909_a_farm", wait);
    steps.push(Step::Camera(v(3.0, 9.0, -33.0), v(1.0, 3.5, 10.0)));
    shot(&mut steps, "910_all_three", wait);
    // Kept, and put down again: the palette with it, two more, and the next one's ghost.
    steps.extend([
        Step::Do(Box::new(keep_it)),
        Step::Camera(v(8.0, 19.0, 0.0), v(3.0, 0.0, 50.0)),
        Step::Wait(3),
        point(v(-15.0, 0.0, 33.0)),
    ]);
    shot(&mut steps, "912_kept_and_put_down_again", wait * 2);
    steps.push(Step::Do(Box::new(|world, editor| {
        inject(world, vec![egui::Event::PointerGone]);
        editor.build.keep.pick = None;
        editor.tool = Tool::Select;
    })));
    // The same garden as it gets dark: candles behind the panes, smoke over the chimney.
    steps.extend([
        Step::Do(Box::new(|world, _| hold_hour(world, 18.65))),
        Step::Camera(v(13.0, 1.8, -15.5), v(-1.0, 4.6, 1.0)),
    ]);
    shot(&mut steps, "911_the_same_garden_at_dusk", wait * 2);
    ShotScript::new(dir, steps)
}
