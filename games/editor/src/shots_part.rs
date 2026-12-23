//! Pictures of a house changed part by part with the mouse (`--script kit_part`): the Part brush
//! over a window of a house as the dice made it (960), the same after a few clicks (961), and
//! the changed house beside its unchanged twin (962), then both at dusk (963). `PART_LOOK`
//! ("oak"), `PART_WAIT` frames a view.

use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::house::{self, Fill, Spot};
use engine_kit::{KitPiece, Style};

use crate::editor::Tool;
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, inject, kit, mouse, screen, viewport_only};
use crate::town::Page;

/// Where the house that is changed stands, and its twin. (Both look to -Z.)
const HOUSE: DVec3 = DVec3::ZERO;
const TWIN: DVec3 = DVec3::new(10.5, 0.0, 0.0);

/// Moves the mouse to a point of the world.
fn point(at: DVec3) -> Step {
    Step::Do(Box::new(move |world, editor| {
        let to = screen(editor, at);
        inject(world, vec![egui::Event::PointerMoved(to)]);
    }))
}

fn click(steps: &mut Vec<Step>, at: DVec3) {
    let button = |down: bool| {
        Step::Do(Box::new(move |world: &mut World, editor: &mut _| {
            inject(world, mouse(screen(editor, at), down));
        }))
    };
    steps.extend([point(at), Step::Wait(2), button(true), Step::Wait(2)]);
    steps.extend([button(false), Step::Wait(3)]);
}

pub fn kit_part(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let turned = std::f64::consts::PI;
    let number = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f32>().ok());
    let wait = number("PART_WAIT").unwrap_or(14.0) as u32;
    let look = std::env::var("PART_LOOK").unwrap_or_else(|_| "oak".into());
    let piece = KitPiece::new("house", Style::Timber)
        .look(&look)
        .sized([8.0, 8.4, 8.0])
        .seed(4);
    let plan = house::plan(&piece, &house::traits(&look));
    // The middle of a bay of its front, in the world.
    let bay = |floor: u8, bay: u8| {
        let spot = Spot {
            side: 0,
            floor,
            bay,
        };
        let found = plan.bays.iter().find(|b| b.spot == spot);
        found.map_or(HOUSE, |b| {
            let mid = b.low + b.across * 0.5 + Vec3::Y * (b.high * 0.55);
            HOUSE + (Quat::from_rotation_y(turned as f32) * mid).as_dvec3()
        })
    };
    // Its door stays; the shop goes beside it.
    let front = |p: &&house::plan::Placed| p.part == "door" && p.of.is_some_and(|o| o.side == 0);
    let door = plan.parts.iter().find(front).and_then(|p| p.of);
    let shop = if door.is_some_and(|d| d.bay < 2) {
        2
    } else {
        0
    };
    let clicks = [
        (Fill::Shop, 0, shop),
        (Fill::Balcony, 1, 1),
        (Fill::Window, 1, 3),
        (Fill::Flowers, 2, 0),
        (Fill::Flowers, 2, 3),
        (Fill::Window, 2, 1),
        (Fill::Window, 2, 1),
        (Fill::Wall, 2, 2),
    ];
    let two = [piece.clone(), piece];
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
            (editor.grid, editor.icons) = (false, false);
            for (piece, at) in two.iter().zip([HOUSE, TWIN]) {
                kit(world, piece.clone(), at, turned);
            }
            for i in 0..9 {
                for j in 0..3 {
                    let at = v(-14.0 + i as f64 * 4.0, 0.03, -14.6 + j as f64 * 4.0);
                    let paving = KitPiece::new("paving", Style::Stone);
                    kit(world, paving.sized([4.0, 0.2, 4.0]), at, 0.0);
                }
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(|world, _| hold_hour(world, 15.0))),
        Step::Tool(Tool::Build),
        Step::Do(Box::new(|_, editor| {
            editor.build.open(Page::Finish);
            editor.build.put_brushes_away();
            editor.build.part.brush = true;
            editor.build.part.to = Some(Fill::Balcony);
        })),
        Step::Camera(v(3.4, 4.6, -15.0), v(1.6, 4.4, 0.0)),
        Step::Wait(60),
        point(bay(1, 1)),
        Step::Wait(wait),
        Step::Shot("960_a_part_in_hand"),
    ];
    for (to, floor, n) in clicks {
        steps.push(Step::Do(Box::new(move |_, editor| {
            editor.build.part.to = Some(to);
        })));
        click(&mut steps, bay(floor, n));
    }
    steps.extend([
        Step::Wait(wait),
        Step::Shot("961_after_a_few_clicks"),
        Step::Do(Box::new(|_, editor| editor.build.put_brushes_away())),
        Step::Tool(Tool::Select),
        Step::Camera(v(6.6, 3.4, -17.5), v(5.0, 5.4, 0.0)),
        Step::Wait(wait),
        Step::Shot("962_the_same_house_twice"),
        Step::Do(Box::new(|world, _| hold_hour(world, 18.45))),
        Step::Wait(wait * 2),
        Step::Shot("963_and_at_dusk"),
    ]);
    ShotScript::new(dir, steps)
}
