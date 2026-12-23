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
    /// Land was just made: the view goes to a good spot on it once its heights are known.
    Landing,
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
    let built = !crate::town::buildings(world).is_empty() || crate::town_part::any(world);
    if editor.build.start == Start::Unseen {
        // (A scene that has houses already was made by somebody who knows how.)
        editor.build.start = if built { Start::Done } else { Start::Open };
        if built {
            return;
        }
    }
    if editor.build.start == Start::Landing && look_over(world, editor) {
        editor.build.start = Start::Open;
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
                    let text = egui::RichText::new(*button).color(egui::Color32::WHITE);
                    let button = egui::Button::new(text).fill(theme::ACCENT_DIM);
                    if ui.add(button).on_hover_text(*tip).clicked() {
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
            // (A clear day to build on: haze lies over new land like milk.)
            if let Some(mut fog) = world.get_resource_mut::<FogSettings>() {
                fog.density = fog.density.min(CLEAR_AIR);
            }
            editor.build.start = Start::Landing;
            let t = crate::editor::now(world);
            editor.info(t, "Your land: four kilometres of hills, woods and meadows");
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

/// Haze of a clear day, 1/m.
const CLEAR_AIR: f32 = 40e-6;

/// Takes the view to a spot that asks to be built on. `false` while the land's heights are not
/// known yet.
fn look_over(world: &mut World, editor: &mut Editor) -> bool {
    let sun = world
        .get_resource::<engine::world::WeatherState>()
        .map_or(Vec3::new(-1.0, 0.4, 0.0), |w| w.sun_direction);
    let Some(ground) = world.get_resource::<engine::world::Ground>() else {
        return false;
    };
    let h = |x: f64, z: f64| ground.height(DVec3::new(x, 200.0, z));
    let Some((at, bearing)) = good_ground(&h, sun) else {
        return false;
    };
    let ahead = DVec3::new(bearing.sin(), 0.0, bearing.cos());
    let mut eye = at - ahead * 92.0;
    eye.y = (at.y + 36.0).max(h(eye.x, eye.z).unwrap_or(at.y) + 14.0);
    if let Some(mut t) = world.get_mut::<Transform>(editor.camera) {
        *t = Transform::from_translation(eye).looking_at(at + ahead * 26.0, Vec3::Y);
        let forward = t.forward();
        if let Some(mut c) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
            *c = crate::camera::EditorCamera::looking(forward);
        }
    }
    true
}

/// A good place for a first village, and the bearing to look at it along: ground that is
/// neither a slope nor dead flat, the sun on it, and open country behind it. `None` where
/// nothing is known about the ground.
fn good_ground(h: &dyn Fn(f64, f64) -> Option<f64>, sun: Vec3) -> Option<(DVec3, f64)> {
    use std::f64::consts::TAU;
    const BEARINGS: usize = 16;
    let toward = f64::from(sun.x).atan2(f64::from(sun.z));
    let rise = f64::from(sun.y) / f64::from(sun.x.hypot(sun.z)).max(0.05);
    // How steeply one looks up at the land's edge along a bearing.
    let skyline = |x: f64, z: f64, here: f64, a: f64| {
        (1..=18)
            .filter_map(|n| {
                let r = 40.0 + n as f64 * 95.0;
                Some((h(x + a.sin() * r, z + a.cos() * r)? - here) / r)
            })
            .fold(-0.2f64, f64::max)
    };
    let mut best: Option<(f64, DVec3, f64)> = None;
    for (i, j) in (-14..=14).flat_map(|i| (-14..=14).map(move |j| (i, j))) {
        let (x, z) = (i as f64 * 60.0, j as f64 * 60.0);
        let Some(here) = h(x, z) else {
            continue;
        };
        let around = (0..24).filter_map(|k| {
            let (a, r) = (k as f64 * TAU / 12.0, if k < 12 { 60.0 } else { 30.0 });
            h(x + a.sin() * r, z + a.cos() * r)
        });
        let (low, high) = around.fold((here, here), |(l, t), y| (l.min(y), t.max(y)));
        // (Most of the land is too steep: no need to look round from there.)
        let lie = ((high - low) - 4.0).abs();
        if best.is_some_and(|b| b.0 < lie) {
            continue;
        }
        let shade = skyline(x, z, here, toward) - rise * 0.45;
        let edge: Vec<f64> = (0..BEARINGS)
            .map(|k| skyline(x, z, here, k as f64 * TAU / BEARINGS as f64))
            .collect();
        let open = |k: usize| {
            let near = [k + BEARINGS - 1, k, k + 1].map(|k| edge[k % BEARINGS]);
            near.iter().sum::<f64>() / 3.0
        };
        // (Not into the sun.)
        let view = (0..BEARINGS)
            .filter(|&k| (k as f64 * TAU / BEARINGS as f64 - toward).cos() < 0.6)
            .min_by(|&a, &b| open(a).total_cmp(&open(b)))?;
        let score =
            lie + 60.0 * shade.max(0.0) + 50.0 * (open(view) - 0.02).max(0.0) + x.hypot(z) * 0.002;
        if best.is_none_or(|b| score < b.0) {
            let at = DVec3::new(x, here, z);
            best = Some((score, at, view as f64 * TAU / BEARINGS as f64));
        }
    }
    best.map(|(_, at, bearing)| (at, bearing))
}

#[cfg(test)]
mod tests {
    use engine::core::math::DVec2;

    use super::*;

    #[test]
    fn one_step_leads_to_the_next() {
        assert_eq!(next(false, false), 0);
        assert_eq!(next(true, false), 1);
        assert_eq!(next(true, true), 2);
        // A house in the courtyard, with no land made: there is something to walk through.
        assert_eq!(next(false, true), 2);
    }

    /// Out of a bowl and off a hillside, onto the one meadow with a view.
    #[test]
    fn the_first_look_is_at_ground_to_build_on() {
        let meadow = DVec2::new(420.0, -300.0);
        let land = move |x: f64, z: f64| {
            let p = DVec2::new(x, z);
            // Hills everywhere, a bowl in the middle, a shoulder of gentle ground out there.
            let hills = 400.0 + (x * 0.012).sin() * 60.0 + (z * 0.011).cos() * 60.0;
            let bowl = 360.0 * (-(p.length() / 250.0).powi(2)).exp();
            let near = (-(p.distance(meadow) / 170.0).powi(4)).exp();
            Some((hills - bowl) * (1.0 - near) + (520.0 + (x - meadow.x) * 0.03) * near)
        };
        let sun = Vec3::new(-0.7, 0.5, 0.3).normalize();
        let (at, bearing) = good_ground(&land, sun).expect("a spot");
        assert!(DVec2::new(at.x, at.z).distance(meadow) < 130.0, "{at}");
        // Not into the sun.
        let toward = f64::from(sun.x).atan2(f64::from(sun.z));
        assert!((bearing - toward).cos() < 0.6);
        assert!(good_ground(&|_, _| None, sun).is_none());
    }
}
