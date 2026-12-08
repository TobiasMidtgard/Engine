//! `rpg --film <dir>`: the Valley opening filmed as it is played, for people to watch. A new
//! game starts as the Valley hand (`--origin` picks another), and once the Valley stands and the
//! people near the player are built, the scripting module's director plays the film's quests
//! live one after another and picks the shots (`story.film`, `films/opening.film`; `--film-name`
//! picks another). Every frame of the film's camera is saved as `<dir>/NNNNN.png` (`--every N`:
//! every N-th), what the player hears as `<dir>/film.wav`, and at the end the shot list and the
//! cues (each part, stage and moment, for titles) as `<dir>/film.json`. Headless, at 2560x1440
//! (`--size WxH`), on a fixed clock of `--fps` (30) frames a second, so picture and sound line
//! up however slowly it renders; `--speed S` hurries the playing.
//!
//! ```sh
//! rpg --film film --fps 30
//! ffmpeg -framerate 30 -i film/%05d.png -i film/film.wav -c:v libx264 -pix_fmt yuv420p \
//!     -crf 18 -c:a aac -shortest opening.mp4
//! ```
//!
//! The run ends when the film does (exit 0), when it fails (the quest that stuck is in
//! `film.json`, exit 1), or after `--max-mins` (45) minutes of film.

use std::path::PathBuf;

use engine::core::app::AppExit;
use engine::core::time::TimeSource;
use engine::prelude::*;
use engine_movement::camera::PilotCamera;
use engine_script::film::FilmView;
use serde_json::{Value, json};

use crate::Phase;

/// Frames the world runs once everything is built before filming starts, so exposure, the
/// fires and the people's poses settle.
const SETTLE_FRAMES: u32 = 45;
/// How often (frames) the film's state is asked for and the progress logged.
const POLL_FRAMES: u32 = 15;
/// Frames kept after the film says it has ended (its own last shot is already held).
const TAIL_FRAMES: u32 = 15;

/// What the command line asked of the film.
#[derive(Resource, Debug, Clone)]
pub struct FilmRun {
    pub dir: PathBuf,
    /// The film file's name (`films/<name>.film`).
    pub name: String,
    pub fps: f32,
    /// Save every n-th frame (1: all).
    pub every: u32,
    /// How fast the quests are played (None: as the film says).
    pub speed: Option<f64>,
    /// Most film to make, frames.
    pub max_frames: u32,
    /// Frames in play while the people near the player are still being built.
    unbuilt: u32,
    /// Frames since the world was ready.
    ready: u32,
    /// Frames since the film began (None: not yet).
    filming: Option<u32>,
    saved: u32,
    /// Frames left after it ended.
    tail: Option<u32>,
    /// Over, waiting for the last frames to be written: why it failed, if it did.
    closing: Option<Option<String>>,
    done: bool,
}

impl FilmRun {
    pub fn new(
        dir: PathBuf,
        name: String,
        fps: f32,
        every: u32,
        speed: Option<f64>,
        mins: f32,
    ) -> Self {
        let fps = fps.clamp(1.0, 120.0);
        Self {
            dir,
            name,
            fps,
            every: every.max(1),
            speed,
            max_frames: (mins.max(0.1) * 60.0 * fps) as u32,
            unbuilt: 0,
            ready: 0,
            filming: None,
            saved: 0,
            tail: None,
            closing: None,
            done: false,
        }
    }

    /// The frame `n` frames into the film is saved.
    fn keeps(&self, n: u32) -> bool {
        n.is_multiple_of(self.every)
    }
}

/// Installs the film: fixed time steps of one frame, the run in `Last`.
pub fn install(app: &mut App, run: FilmRun) {
    let _ = std::fs::create_dir_all(&run.dir);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / f64::from(run.fps),
        });
    app.insert_resource(run).add_systems(Last, step);
}

fn call(world: &mut World, name: &str, args: Value) -> Result<Value, String> {
    engine::core::registry::call_api(world, name, args).map_err(|e| e.to_string())
}

/// Most frames to wait in play for the people near the player to be built.
const MAX_UNBUILT: u32 = 1200;

/// Whether the world is ready to film: the Valley built, the game playing, the player and the
/// people near them built at their detail (or waited for long enough).
fn ready(world: &mut World, run: &mut FilmRun) -> bool {
    if showcase::building(world)
        || world.get_resource::<Phase>() != Some(&Phase::Play)
        || crate::flow::hero(world).is_none()
    {
        return false;
    }
    if crate::tour::hero_built(world) {
        return true;
    }
    run.unbuilt += 1;
    if run.unbuilt == MAX_UNBUILT {
        tracing::warn!("film: filming without every body built");
    }
    run.unbuilt >= MAX_UNBUILT
}

fn step(world: &mut World) {
    let mut run = world.resource::<FilmRun>().clone();
    if run.done {
        return;
    }
    if let Some(failure) = run.closing.clone() {
        if !world.resource::<Screenshots>().has_pending() {
            finish(world, &mut run, failure);
        }
        *world.resource_mut::<FilmRun>() = run;
        return;
    }
    let Some(n) = run.filming else {
        if ready(world, &mut run) {
            run.ready += 1;
            if run.ready >= SETTLE_FRAMES {
                begin(world, &mut run);
            }
        }
        *world.resource_mut::<FilmRun>() = run;
        return;
    };
    // Only the film's camera draws: the player's stays where it is, off.
    let mut q = world.query_filtered::<&mut Camera, (With<PilotCamera>, Without<FilmView>)>();
    for mut c in q.iter_mut(world) {
        if c.active {
            c.active = false;
        }
    }
    if run.keeps(n) {
        let path = run.dir.join(format!("{:05}.png", run.saved));
        world.resource_mut::<Screenshots>().request(path);
        run.saved += 1;
    }
    run.filming = Some(n + 1);
    if let Some(t) = run.tail {
        if t == 0 {
            run.closing = Some(None);
        } else {
            run.tail = Some(t - 1);
        }
    } else if n.is_multiple_of(POLL_FRAMES) {
        let state = call(world, "story.film", json!({})).unwrap_or(Value::Null);
        if let Some(why) = state["failure"].as_str() {
            run.closing = Some(Some(why.to_string()));
        } else if state["ended"] == json!(true) || n >= run.max_frames {
            run.tail = Some(TAIL_FRAMES);
        }
        if n.is_multiple_of(POLL_FRAMES * 20) {
            tracing::info!(
                "film: {:.0} s, part {} ({}), {} frames saved",
                n as f32 / run.fps,
                state["part"],
                state["quest"].as_str().unwrap_or("-"),
                run.saved
            );
        }
    }
    *world.resource_mut::<FilmRun>() = run;
}

/// Starts the film, the sound recording and a HUD-less screen.
fn begin(world: &mut World, run: &mut FilmRun) {
    let mut args = json!({"film": run.name});
    if let Some(s) = run.speed {
        args["speed"] = json!(s);
    }
    if let Err(e) = call(world, "story.film", args) {
        run.filming = Some(0);
        run.closing = Some(Some(e));
        return;
    }
    // The film is for people: subtitles stay, the HUD and its markers go.
    engine_ui::screens::hide(world, "rpg_hud", true);
    let wav = run.dir.join("film.wav");
    let secs = run.max_frames as f32 / run.fps;
    if let Err(e) = call(
        world,
        "audio.record",
        json!({"path": wav.to_string_lossy(), "seconds": secs}),
    ) {
        tracing::warn!("film: no sound ({e})");
    }
    tracing::info!("film: '{}' begins, into {}", run.name, run.dir.display());
    run.filming = Some(0);
}

/// Writes the shot list and cues, stops the sound, and quits (1 when the film failed).
fn finish(world: &mut World, run: &mut FilmRun, failure: Option<String>) {
    let mut state = call(world, "story.film", json!({})).unwrap_or(Value::Null);
    state["frames_saved"] = json!(run.saved);
    state["fps"] = json!(run.fps / run.every as f32);
    if let Some(f) = &failure {
        state["failure"] = json!(f);
    }
    let _ = std::fs::write(
        run.dir.join("film.json"),
        serde_json::to_string_pretty(&state).unwrap_or_default() + "\n",
    );
    let _ = call(world, "audio.record", json!({"stop": true}));
    match &failure {
        Some(f) => {
            tracing::error!("film: failed: {f}");
            world.write_message(AppExit::Error(1));
        }
        None => {
            tracing::info!("film: {} frames in {}", run.saved, run.dir.display());
            world.write_message(AppExit::Success);
        }
    }
    run.done = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_nth_frame_is_kept_and_the_length_is_capped() {
        let run = FilmRun::new("f".into(), "opening".into(), 30.0, 3, None, 45.0);
        assert!(run.keeps(0) && !run.keeps(1) && run.keeps(3));
        assert_eq!(run.max_frames, 45 * 60 * 30);
        let all = FilmRun::new("f".into(), "opening".into(), 500.0, 0, Some(2.0), 1.0);
        assert_eq!((all.fps, all.every), (120.0, 1));
    }
}
