//! `rpg --film <dir>`: the Valley opening filmed as it is played, for people to watch. A new
//! game starts as the Valley hand (`--origin` picks another), and once the Valley stands and the
//! people near the player are built, the scripting module's director plays the film's quests
//! live one after another and picks the shots (`story.film`, `films/opening.film`; `--film-name`
//! picks another). Every frame of the film's camera is saved as `<dir>/NNNNN.jpg` (`--every N`:
//! every N-th; `--png` keeps the renderer's PNGs, about 5 MB a frame at 1440p against under 1 MB),
//! what the player hears as `<dir>/film.wav`, and at the end the shot list and the cues (each
//! part, stage and moment, for titles) as `<dir>/film.json`. Headless, at 2560x1440 (`--size
//! WxH`), on a fixed clock of `--fps` (30) frames a second, so picture and sound line up however
//! slowly it renders; `--speed S` hurries the playing.
//!
//! ```sh
//! rpg --film film --fps 30
//! ffmpeg -framerate 30 -i film/%05d.jpg -i film/film.wav -c:v libx264 -pix_fmt yuv420p \
//!     -crf 18 -c:a aac -shortest opening.mp4
//! ```
//!
//! The run ends when the film does (exit 0), when it fails (the quest that stuck is in
//! `film.json`, exit 1), or after `--max-mins` (45) minutes of film. A part that fails files a
//! bug report (`story.report`: where everyone stood, the open talks, the run's log, a screenshot
//! and the game's save) into `<dir>/reports/`, named in `film.json`'s `report`, so a stuck film
//! can be loaded and its failed move played again (`story.report {load, times}`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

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
/// Frames the film's camera draws before the first one is kept, and the sound with it: its
/// first view is a cut, and auto exposure snaps once its meter has read the new view (the
/// first frame came out white).
const LEAD_FRAMES: u32 = 3;
/// Film seconds with no new shot and no one near the player moving before the film calls itself
/// stuck (files a bug report and fails), rather than filming a still room for hours.
const STALL_SECS: f32 = 45.0;
/// How often (frames) the film's state is asked for and the progress logged.
const POLL_FRAMES: u32 = 15;
/// Frames kept after the film says it has ended (its own last shot is already held).
const TAIL_FRAMES: u32 = 15;
/// Frames a failed film waits before it quits, for its bug report's save (written off the
/// frame) to land.
const REPORT_FRAMES: u32 = 10;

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
    /// The part to start from (`--film-from`, 0: the first).
    pub from: usize,
    /// Most film to make, frames.
    pub max_frames: u32,
    /// Frames are shrunk to JPEG at this quality (None: the PNGs are kept).
    pub jpeg: Option<u8>,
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
    /// Frames since it closed.
    closed: u32,
    /// How long nothing has happened.
    still: Still,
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
            from: 0,
            max_frames: (mins.max(0.1) * 60.0 * fps) as u32,
            jpeg: Some(JPEG_QUALITY),
            unbuilt: 0,
            ready: 0,
            filming: None,
            saved: 0,
            tail: None,
            closing: None,
            closed: 0,
            still: Still::default(),
            done: false,
        }
    }

    /// The frame `n` frames into the film is saved.
    fn keeps(&self, n: u32) -> bool {
        n >= LEAD_FRAMES && (n - LEAD_FRAMES).is_multiple_of(self.every)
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
    if let Some(q) = run.jpeg {
        app.insert_resource(Shrink::new(q));
    }
    app.insert_resource(run).add_systems(Last, step);
}

/// The JPEG quality frames are kept at (by eye the same as the PNG in a film).
const JPEG_QUALITY: u8 = 92;
/// Threads shrinking frames: reading a 1440p PNG and writing it as a JPEG takes about as long
/// as rendering and saving one.
const SHRINK_WORKERS: usize = 3;

/// Frames shrunk to JPEG while the film runs: each PNG the renderer has written is read, saved
/// beside it as `NNNNN.jpg` and removed, on worker threads.
#[derive(Resource)]
struct Shrink {
    tx: Option<mpsc::Sender<PathBuf>>,
    workers: Vec<std::thread::JoinHandle<()>>,
    /// Asked of the renderer, not yet known written.
    waiting: Vec<PathBuf>,
}

impl Shrink {
    fn new(quality: u8) -> Self {
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let rx = Arc::new(Mutex::new(rx));
        let workers = (0..SHRINK_WORKERS)
            .map(|_| {
                let rx = Arc::clone(&rx);
                std::thread::spawn(move || {
                    loop {
                        let next = rx.lock().ok().and_then(|r| r.recv().ok());
                        let Some(png) = next else { break };
                        if let Err(e) = to_jpeg(&png, quality) {
                            tracing::warn!("film: {e}");
                        }
                    }
                })
            })
            .collect();
        Self {
            tx: Some(tx),
            workers,
            waiting: Vec::new(),
        }
    }

    /// The renderer has written every frame asked of it: hand them on.
    fn written(&mut self) {
        if let Some(tx) = &self.tx {
            for png in self.waiting.drain(..) {
                let _ = tx.send(png);
            }
        }
    }

    /// Hands on the last frames and waits for every one to be shrunk.
    fn close(&mut self) {
        self.written();
        self.tx = None;
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

/// `png` saved as a JPEG beside it (`.jpg`) at `quality`, the PNG removed. A file the renderer
/// is still finishing is tried again for a few seconds.
pub fn to_jpeg(png: &Path, quality: u8) -> Result<PathBuf, String> {
    let mut tries = 0;
    let img = loop {
        match image::open(png) {
            Ok(img) => break img.to_rgb8(),
            Err(e) if tries >= 30 => return Err(format!("{}: {e}", png.display())),
            Err(_) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    };
    let jpg = png.with_extension("jpg");
    let file = std::fs::File::create(&jpg).map_err(|e| format!("{}: {e}", jpg.display()))?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), quality)
        .encode_image(&img)
        .map_err(|e| format!("{}: {e}", jpg.display()))?;
    std::fs::remove_file(png).map_err(|e| format!("{}: {e}", png.display()))?;
    Ok(jpg)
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
    if !world.resource::<Screenshots>().has_pending()
        && let Some(mut shrink) = world.get_resource_mut::<Shrink>()
    {
        shrink.written();
    }
    if let Some(failure) = run.closing.clone() {
        run.closed += 1;
        let waited = failure.is_none() || run.closed > REPORT_FRAMES;
        if waited && !world.resource::<Screenshots>().has_pending() {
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
    // Nor do the game's toasts ("Autosaved", "Bandage"): the film has its own titles.
    let toasts: Vec<Entity> = world
        .query_filtered::<Entity, With<engine_ui::toast::Toast>>()
        .iter(world)
        .collect();
    for e in toasts {
        world.despawn(e);
    }
    // Markers go with the HUD, the quest's own too (it is shown always in play); speech
    // bubbles stay, as subtitles do.
    let mut q = world.query::<&mut engine_ui::hud::Marker>();
    for mut m in q.iter_mut(world) {
        if m.always && m.style != "speech" {
            m.always = false;
        }
    }
    if n == LEAD_FRAMES {
        record_sound(world, &run);
    }
    if run.keeps(n) {
        let path = run.dir.join(format!("{:05}.png", run.saved));
        world.resource_mut::<Screenshots>().request(path.clone());
        if let Some(mut shrink) = world.get_resource_mut::<Shrink>() {
            shrink.waiting.push(path);
        }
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
        } else if let Some(why) = stalled(world, &mut run, &state) {
            // Filed at the story's next frame, while the film waits for its save to land.
            let _ = call(world, "story.report", json!({"note": why, "by": "film"}));
            run.closing = Some(Some(why));
        }
        if n.is_multiple_of(POLL_FRAMES * 20) {
            // Kept up to date, so a run that is killed (out of memory) still says what it shot.
            write_film_json(world, &run, None, true);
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

/// What the film saw at its last look: its shots so far, where the people near the player stood,
/// and for how many film seconds that has not changed.
#[derive(Debug, Clone, Default)]
struct Still {
    shots: usize,
    spots: Vec<(String, [f64; 3])>,
    secs: f32,
}

/// Whether the film is stuck: no new shot and no one near the player (the player too) moved
/// over 5 cm for [`STALL_SECS`]. Says what it was playing.
fn stalled(world: &mut World, run: &mut FilmRun, state: &Value) -> Option<String> {
    let shots = state["shots"].as_array().map_or(0, Vec::len);
    let mut spots: Vec<(String, [f64; 3])> = match where_everyone(world) {
        Value::Object(m) => m
            .into_iter()
            .filter_map(|(k, v)| {
                let a = v.as_array()?;
                let p: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (p.len() == 3).then(|| (k, [p[0], p[1], p[2]]))
            })
            .collect(),
        _ => Vec::new(),
    };
    spots.sort_by(|a, b| a.0.cmp(&b.0));
    let moved = |a: &[f64; 3], b: &[f64; 3]| {
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() > 0.05 * 0.05
    };
    let same = shots == run.still.shots
        && spots.len() == run.still.spots.len()
        && spots
            .iter()
            .zip(&run.still.spots)
            .all(|(a, b)| a.0 == b.0 && !moved(&a.1, &b.1));
    if same {
        run.still.secs += POLL_FRAMES as f32 / run.fps;
    } else {
        run.still = Still {
            shots,
            spots,
            secs: 0.0,
        };
    }
    (run.still.secs >= STALL_SECS).then(|| {
        format!(
            "film stalled: no new shot and no one near the player moved for {STALL_SECS:.0} s \
             (part {}, {})",
            state["part"],
            state["quest"].as_str().unwrap_or("-")
        )
    })
}

/// Starts the film, the sound recording and a HUD-less screen.
fn begin(world: &mut World, run: &mut FilmRun) {
    let mut args = json!({"film": run.name});
    if let Some(s) = run.speed {
        args["speed"] = json!(s);
    }
    if run.from > 0 {
        args["from"] = json!(run.from);
    }
    // A part that sticks files a bug report by itself, beside the frames.
    let reports = run.dir.join("reports");
    if let Err(e) = call(
        world,
        "story.report",
        json!({"auto": true, "dir": reports.to_string_lossy()}),
    ) {
        tracing::warn!("film: no bug reports ({e})");
    }
    if let Err(e) = call(world, "story.film", args) {
        run.filming = Some(0);
        run.closing = Some(Some(e));
        return;
    }
    // The film is for people: subtitles stay, the HUD and its markers go.
    engine_ui::screens::hide(world, "rpg_hud", true);
    tracing::info!("film: '{}' begins, into {}", run.name, run.dir.display());
    run.filming = Some(0);
}

/// What the player hears, from the first frame kept on (`<dir>/film.wav`).
fn record_sound(world: &mut World, run: &FilmRun) {
    let wav = run.dir.join("film.wav");
    let secs = run.max_frames as f32 / run.fps;
    if let Err(e) = call(
        world,
        "audio.record",
        json!({"path": wav.to_string_lossy(), "seconds": secs}),
    ) {
        tracing::warn!("film: no sound ({e})");
    }
}

/// Where the film's camera and the people near the player are at the end (world, m), to tell
/// a shot that went wrong from a person standing in the wrong place.
fn where_everyone(world: &mut World) -> Value {
    let at = |g: &GlobalTransform| {
        let p = g.translation();
        json!([p.x, p.y, p.z])
    };
    let mut out = serde_json::Map::new();
    let hero = crate::flow::hero(world);
    let hero_at = hero.and_then(|h| world.get::<GlobalTransform>(h).map(|g| g.translation()));
    if let Some(h) = hero
        && let Some(g) = world.get::<GlobalTransform>(h)
    {
        out.insert("player".into(), at(g));
    }
    let mut q = world.query_filtered::<(&GlobalTransform, &Camera), With<FilmView>>();
    for (g, c) in q.iter(world) {
        let f = g.forward();
        out.insert(
            "film camera".into(),
            json!({"at": at(g), "looking": [f.x, f.y, f.z], "active": c.active}),
        );
    }
    let mut q = world.query::<(&Name, &GlobalTransform, &crate::people::Person)>();
    for (n, g, _) in q.iter(world) {
        let p = g.translation();
        if hero_at.is_none_or(|h| h.distance(p) < 40.0) {
            out.insert(n.as_str().to_string(), at(g));
        }
    }
    Value::Object(out)
}

/// `<dir>/film.json`: the director's state (shots with where each camera stood and looked, cues),
/// the frames saved and their rate, where everyone is now, and why it failed with its bug
/// report. `running` while the film goes on.
fn write_film_json(world: &mut World, run: &FilmRun, failure: Option<&str>, running: bool) {
    let mut state = call(world, "story.film", json!({})).unwrap_or(Value::Null);
    state["frames_saved"] = json!(run.saved);
    state["where"] = where_everyone(world);
    state["fps"] = json!(run.fps / run.every as f32);
    // The film's time (the shots' and cues' `t`) at the first frame kept and the sound's start.
    state["first_frame_t"] = json!(LEAD_FRAMES as f32 / run.fps);
    if running {
        state["running"] = json!(true);
    }
    if let Some(f) = failure {
        state["failure"] = json!(f);
        // The bug report the failed part filed (story.report's last).
        if let Ok(r) = call(world, "story.report", json!({}))
            && let Some(id) = r["last"].as_str()
        {
            state["report"] = json!(run.dir.join("reports").join(id).to_string_lossy());
        }
    }
    let _ = std::fs::write(
        run.dir.join("film.json"),
        serde_json::to_string_pretty(&state).unwrap_or_default() + "\n",
    );
}

/// Writes the shot list and cues, stops the sound, and quits (1 when the film failed).
fn finish(world: &mut World, run: &mut FilmRun, failure: Option<String>) {
    write_film_json(world, run, failure.as_deref(), false);
    let _ = call(world, "audio.record", json!({"stop": true}));
    if let Some(mut shrink) = world.get_resource_mut::<Shrink>() {
        shrink.close();
    }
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
        let n = LEAD_FRAMES;
        assert!(!run.keeps(0) && run.keeps(n) && !run.keeps(n + 1) && run.keeps(n + 3));
        assert_eq!(run.max_frames, 45 * 60 * 30);
        let all = FilmRun::new("f".into(), "opening".into(), 500.0, 0, Some(2.0), 1.0);
        assert_eq!((all.fps, all.every), (120.0, 1));
    }

    /// A film where nothing happens (no new shot, nobody moves) calls itself stuck after
    /// [`STALL_SECS`]; a new shot starts the count again.
    #[test]
    fn a_film_where_nothing_happens_is_stuck() {
        let mut world = World::new();
        let mut run = FilmRun::new("f".into(), "opening".into(), 30.0, 1, None, 45.0);
        let polls = (STALL_SECS * 30.0 / POLL_FRAMES as f32).ceil() as usize;
        let one = json!({"shots": [{"t": 0.0}], "part": 1, "quest": "a_rat_in_the_cellar"});
        for _ in 0..polls {
            assert_eq!(stalled(&mut world, &mut run, &one), None);
        }
        let two = json!({"shots": [{"t": 0.0}, {"t": 40.0}], "part": 1});
        assert_eq!(stalled(&mut world, &mut run, &two), None, "a new shot");
        for _ in 0..polls - 1 {
            assert_eq!(stalled(&mut world, &mut run, &two), None);
        }
        let why = stalled(&mut world, &mut run, &two).expect("stuck");
        assert!(why.contains("stalled"), "{why}");
    }

    /// A frame the renderer wrote as a PNG is kept as a JPEG a fraction of its size, the PNG
    /// gone, through the workers.
    #[test]
    fn frames_are_kept_as_jpegs() {
        let dir = std::env::temp_dir().join(format!("rpg_film_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (320u32, 180u32);
        let px: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                [(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255]
            })
            .collect();
        let mut shrink = Shrink::new(JPEG_QUALITY);
        for k in 0..4 {
            let png = dir.join(format!("{k:05}.png"));
            image::save_buffer(&png, &px, w, h, image::ExtendedColorType::Rgba8).unwrap();
            shrink.waiting.push(png);
        }
        shrink.close();
        for k in 0..4 {
            assert!(!dir.join(format!("{k:05}.png")).exists());
            let jpg = image::open(dir.join(format!("{k:05}.jpg"))).unwrap();
            assert_eq!((jpg.width(), jpg.height()), (w, h));
            let c = jpg.to_rgb8().get_pixel(w / 2, h / 2).0;
            assert!(
                (i32::from(c[0]) - 127).abs() < 8 && (i32::from(c[2]) - 90).abs() < 8,
                "{c:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
