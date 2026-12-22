//! The first five minutes with the Build tool: a card at the top of its palette that says what
//! to do next and does it at a click. Make some land, put a village on it (or draw a house),
//! walk through it. It shows while nothing is built in the scene, goes when all three are done,
//! and can be put away.

use engine::prelude::*;

use crate::editor::{Editor, Mode, Tool};
use crate::theme;
use crate::town_settle::Kind;

/// How far somebody has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Start {
    /// Not looked at the scene yet.
    #[default]
    Unseen,
    Open,
    Done,
}

/// The step to take next: land, something on it, a walk through it.
pub fn next(land: bool, built: bool) -> usize {
    match (land, built) {
        // (Who builds in the courtyard needs no land.)
        (_, true) => 2,
        (true, false) => 1,
        (false, false) => 0,
    }
}

const STEPS: [(&str, &str, &str); 3] = [
    (
        "Make some land",
        "🌄 Make it",
        "Four kilometres of hills, woods and meadows, with a level spot in the middle. Sculpt \
         changes it afterwards",
    ),
    (
        "Put a village on it",
        "🏡 Pick a village",
        "Its outline follows the cursor over the land. R rolls the dice, a click builds it, \
         Ctrl+Z takes it back",
    ),
    (
        "Walk through it",
        "🏃 Walk",
        "Play, on foot, from where you look. People come out of the houses. Esc ends it and \
         puts everything back",
    ),
];

/// The card. Nothing once it is done with.
pub fn card(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    if editor.mode != Mode::Edit || editor.build.start == Start::Done {
        return;
    }
    let built = !crate::town::buildings(world).is_empty();
    if editor.build.start == Start::Unseen {
        // (A scene that has houses already was made by somebody who knows how.)
        editor.build.start = if built { Start::Done } else { Start::Open };
        if built {
            return;
        }
    }
    let land = crate::landscape::find(world).is_some();
    let step = next(land, built);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Start here").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("✖")
                    .on_hover_text("Put this card away")
                    .clicked()
                {
                    editor.build.start = Start::Done;
                }
            });
        });
        for (k, (what, button, tip)) in STEPS.iter().enumerate() {
            ui.horizontal(|ui| {
                let text = format!("{}  {what}", k + 1);
                if k < step {
                    ui.label(theme::dim(format!("✔  {what}")));
                } else if k > step {
                    ui.label(theme::dim(text));
                } else {
                    ui.label(egui::RichText::new(text).strong());
                    if ui.button(*button).on_hover_text(*tip).clicked() {
                        take(k, world, editor);
                    }
                    if k == 1
                        && ui
                            .button("✏ or draw a house")
                            .on_hover_text("Press on the ground and drag its floor out")
                            .clicked()
                    {
                        editor.build.settle.kind = None;
                        editor.build.put_brushes_away();
                        editor.build.sketch.on = true;
                    }
                }
            });
        }
    });
}

/// Takes a step.
pub fn take(step: usize, world: &mut World, editor: &mut Editor) {
    match step {
        0 => {
            // (The little courtyard a new scene opens with makes room, if nobody touched it.)
            if !editor.history.dirty && editor.scene_path.ends_with("untitled.scene.json") {
                crate::scene_ops::clear_scene(world);
                editor.history.clear();
            }
            crate::landscape::create(world, editor);
            editor.selection.clear();
            editor.tool = Tool::Build;
            look_over(world, editor);
            let t = crate::editor::now(world);
            editor.info(t, "Your land: hills and woods, level in the middle");
        }
        1 => {
            editor.build.put_brushes_away();
            editor.build.settle.kind = Some(Kind::Village);
        }
        _ => {
            editor.build.start = Start::Done;
            crate::town_run::run_from_view(world, editor);
        }
    }
}

/// Lifts the view to where one sees the land, so that there is somewhere to put things.
fn look_over(world: &mut World, editor: &mut Editor) {
    let Some(mut t) = world.get_mut::<Transform>(editor.camera) else {
        return;
    };
    *t = Transform::from_xyz(-70.0, 58.0, 118.0).looking_at(DVec3::new(0.0, 0.0, -14.0), Vec3::Y);
    let forward = t.forward();
    if let Some(mut c) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
        *c = crate::camera::EditorCamera::looking(forward);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_step_leads_to_the_next() {
        assert_eq!(next(false, false), 0);
        assert_eq!(next(true, false), 1);
        assert_eq!(next(true, true), 2);
        // A house in the courtyard, with no land made: there is something to walk through.
        assert_eq!(next(false, true), 2);
    }
}
