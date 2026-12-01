//! Headless picture sheets: every preset (or `--only` some, `--design` a saved one) from a
//! three-quarter view, the side and from above, at the window size (`--size 2560x1440`).
//! `--select <part id>` selects the first part of that kind, for shots of the panel.

use std::path::PathBuf;

use engine::prelude::*;
use engine_vehicles::craft::{CraftDesign, presets};

use crate::editor::Editor;
use crate::hangar::Orbit;

/// Frames rendered after a change before a shot (temporal anti-aliasing and screen-space
/// lighting settle).
const SETTLE_FRAMES: u32 = 24;

#[derive(Debug, Clone)]
struct Shot {
    file: String,
    design: CraftDesign,
    orbit: Orbit,
}

#[derive(Resource, Debug)]
pub struct ShotPlan {
    dir: PathBuf,
    shots: Vec<Shot>,
    next: usize,
    settled: u32,
    requested: bool,
    completed_before: u64,
}

fn view(name: &str, vertical: bool) -> Option<Orbit> {
    let o = Orbit::default();
    Some(match name {
        "34" => Orbit {
            yaw: if vertical { 0.6 } else { 2.35 },
            pitch: if vertical { 0.12 } else { 0.28 },
            zoom: 0.92,
            ..o
        },
        "rear34" => Orbit {
            yaw: -0.75,
            pitch: 0.2,
            zoom: 0.92,
            ..o
        },
        "side" => Orbit {
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.05,
            zoom: 0.85,
            ..o
        },
        "top" => Orbit {
            yaw: 0.6,
            pitch: 1.2,
            zoom: 0.9,
            ..o
        },
        // Close on the bottom of a rocket (its engines) or the front of anything else.
        "detail" => Orbit {
            yaw: if vertical { 0.5 } else { -0.6 },
            pitch: if vertical { -0.05 } else { 0.15 },
            zoom: if vertical { 0.3 } else { 0.55 },
            pan: Vec3::ZERO,
            ..o
        },
        _ => return None,
    })
}

fn arg(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

impl ShotPlan {
    pub fn from_args() -> Option<Self> {
        let dir = PathBuf::from(arg("--shots")?);
        let only: Option<Vec<String>> =
            arg("--only").map(|s| s.split(',').map(String::from).collect());
        let views: Vec<String> = arg("--views")
            .unwrap_or_else(|| "34,rear34,side,detail".into())
            .split(',')
            .map(String::from)
            .collect();
        let mut designs: Vec<(String, CraftDesign)> = presets::all()
            .into_iter()
            .filter(|(n, _)| only.as_ref().is_none_or(|o| o.iter().any(|x| x == n)))
            .map(|(n, d)| (n.to_string(), d))
            .collect();
        if let Some(path) = arg("--design") {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| CraftDesign::from_json(&t))
            {
                Ok(d) => designs.push(("design".into(), d)),
                Err(e) => tracing::warn!("--design {path}: {e}"),
            }
        }
        let mut shots = Vec::new();
        for (name, d) in designs {
            for v in &views {
                if let Some(orbit) = view(v, d.kind.vertical()) {
                    shots.push(Shot {
                        file: format!("{name}_{v}.png"),
                        design: d.clone(),
                        orbit,
                    });
                }
            }
        }
        Some(Self {
            dir,
            shots,
            next: 0,
            settled: 0,
            requested: false,
            completed_before: 0,
        })
    }
}

pub fn run_shots(
    mut plan: ResMut<ShotPlan>,
    mut editor: ResMut<Editor>,
    mut shots: ResMut<Screenshots>,
    mut cams: Query<&mut Orbit>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(shot) = plan.shots.get(plan.next).cloned() else {
        if !shots.has_pending() {
            exit.write(AppExit::Success);
        }
        return;
    };
    if plan.requested {
        if shots.completed > plan.completed_before {
            tracing::info!("shot {}", shot.file);
            plan.next += 1;
            plan.requested = false;
            plan.settled = 0;
        }
        return;
    }
    if editor.design != shot.design {
        editor.replace(shot.design.clone());
        plan.settled = 0;
        return;
    }
    // `--select rocket_engine` selects the first part of that kind (for panel shots).
    if let Some(k) = arg("--select")
        && let Some(id) = shot
            .design
            .parts
            .iter()
            .find(|p| p.part.def().id == k)
            .map(|p| p.id)
        && editor.selected != Some(id)
    {
        editor.selected = Some(id);
        plan.settled = 0;
        return;
    }
    for mut o in &mut cams {
        // The detail view aims low on rockets (the engines) and at the nose of others.
        let mut want = shot.orbit;
        if shot.file.ends_with("_detail.png") {
            let (lo, hi) = editor.world_bounds();
            let c = (lo + hi) * 0.5;
            want.pan = if shot.design.kind.vertical() {
                Vec3::new(0.0, lo.y + (hi.y - lo.y) * 0.1 - c.y, 0.0)
            } else {
                Vec3::new(0.0, 0.0, lo.z + (hi.z - lo.z) * 0.22 - c.z)
            };
        }
        if *o != want {
            *o = want;
            plan.settled = 0;
        }
    }
    plan.settled += 1;
    if plan.settled >= SETTLE_FRAMES {
        let _ = std::fs::create_dir_all(&plan.dir);
        let path = plan.dir.join(&shot.file);
        plan.completed_before = shots.completed;
        shots.request(path);
        plan.requested = true;
    }
}
