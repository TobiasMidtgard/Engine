//! Filming a run of quests as it is played (scripting-research.md §37).
//!
//! A film file (`films/*.film`) names quests in order and the way through each, by the moves
//! `story.play` finds (`through: ["cellar ➡ barrel"]`), or by the n-th way. Each part is played
//! live ([`crate::live`]), one after the other, the way the quests chain (`start_when`): when a
//! part's quest is over, the next one is waited for until it starts by itself, and started by
//! hand if it doesn't. A part's `from_hour` moves the game's clock on to that hour first when
//! it is earlier, as a player waiting would (the tavern's people up and about).
//!
//! A film begun at a later part (`from`) first brings the earlier parts' quests through their
//! ways at once (research §44), as `story.play` plays them, and keeps what came of it: the
//! facts, who died, who stands where. The Bell Road is then filmed on its own, as the rat in
//! the cellar left the story (Kit's case handed over or not). Their hours count too: the time
//! the earlier parts would have taken, and the next part's `from_hour`, is one wait on the
//! game's clock. The later parts' quests aren't started meanwhile; they start live, in the
//! film, by themselves or by hand.
//!
//! A director picks the shots as it goes, the way the Virtual Cinematographer's idioms do (He,
//! Cohen and Salesin 1996):
//!
//! * a conversation opens on a two-shot, then cuts over the listener's shoulder onto whoever
//!   speaks, always from the same side of the line between the two (the 180° rule), the player
//!   while they pick what to say;
//! * a fight frames both, from the side;
//! * a new place gets an establishing shot, wide and high, with the player in it;
//! * people leaving are watched for a moment and then let go: the camera turns to the player,
//!   away from them, so that they can go unseen ([`crate::quest_sight`]);
//! * walking is followed from behind and above, and now and then led from in front;
//! * moments the film file names (a stage, something heard, a line said) get their own shot.
//!
//! Each shot is held at least `min_shot` seconds (a conversation's speaker changing back and
//! forth doesn't make a cut each line). Within a shot the camera follows smoothly; between shots
//! it cuts. A shot whose subject has been hidden for `activate_after` seconds is changed for a
//! clear one, as Cinemachine's ClearShot does: places round the subject are scored by rays to
//! their shin, chest and head, and the clearest, nearest the idiom's own place, wins.
//!
//! Every place a shot wants is first fitted ([`crate::camera_fit`], research §43): kept in the
//! roofed room its subject is in, in from the walls and under the ceiling, and in front of
//! anything solid between the camera and its subject, as Cinemachine's Confiner and Unreal's
//! spring arm do. A two-shot that wants to stand 5 m to the side in a room 4 m wide stands by
//! the wall instead; how far a place had to be moved counts against it, so the side of the room
//! with space wins. A camera easing within a shot is put straight where it fits when easing
//! would take it through a wall. A subject is "hidden" only when it shows less than when its
//! shot was cut to (talking over a bar hides the chest from every side).
//!
//! When a shot can't be had as asked, it is taken a simpler way ([`Take`], research §45), the
//! way Bares and Lester's camera planner relaxes its weakest constraint or splits a shot in
//! two: a conversation between two floors (the player in the cellar, the innkeeper calling down
//! the steps) is never a two-shot or over a shoulder through the floor, but each of the two
//! alone, in their own room, as they speak; a two-shot with no place for its camera is taken
//! over the shoulder, or of the one alone; someone standing with nowhere in front of them is
//! filmed from behind or from above. A camera moved in from where its shot wanted it takes a
//! wider lens (up to [`WIDEST_FOV`]), so its subject stays the size the shot wanted, as
//! Cinemachine's Group Framing does ("Dolly Then Zoom"). Every shot in the list says how it was
//! taken, its lens, whether its place fits, what it was kept in sight of, and where the
//! player's feet were.
//!
//! The film's camera ("Film view", order [`VIEW_ORDER`]) sits in front of the game's and under
//! cutscenes'. What the director did is kept as a shot list (an EDL: when, which idiom, on whom,
//! why), with cues (a part begins, a stage, a moment, the end) for a host's titles.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use bevy_ecs::prelude::*;
use engine_core::math::{DQuat, DVec3, Vec3};
use engine_core::prelude::{Name, Time, Transform};
use engine_render::{Camera, ExtraView, Projection};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::camera_fit::Fit;
use crate::live::LiveRun;
use crate::quest_sight::PICKS;
use crate::quest_world::{StoryWorld, player, pos_of};
use crate::story::{QuestBook, QuestState, StoryRuns, named};

/// Where film files are, under the scripts folder.
pub const FOLDER: &str = "films";
/// The film's camera: in front of the game's, under cutscenes' (100).
pub const VIEW_ORDER: i32 = 99;
/// Who `@player` is in a shot: the player's body.
const PLAYER: &str = "@player";
/// Seconds a part waits for its quest to start by itself before it is started.
const WAIT_START_SECS: f64 = 3.0;
/// Seconds a part waits after its `from_hour` moved the clock on, for the world to catch up.
const HOUR_SETTLE_SECS: f64 = 1.0;
/// A conversation's two-shot, before it goes over the shoulder.
const OPEN_SECS: f64 = 2.5;
/// People leaving are watched this long, then let go.
const LEAVE_WATCH_SECS: f64 = 3.5;
/// Leavers farther than this aren't filmed.
const LEAVE_NEAR_M: f64 = 40.0;
/// A follow shot this long swaps to a lead shot (and back).
const TRAVEL_SWAP_SECS: f64 = 9.0;
/// Faster than this the player walks (m/s); a jump faster than [`JUMP_MPS`] is a teleport.
const MOVING_MPS: f64 = 0.5;
const JUMP_MPS: f64 = 30.0;
/// A more wanted idiom cuts in after this many seconds of a shot.
pub const RISE_SECS: f64 = 1.0;
/// How often the shot is checked for being blocked, seconds.
const CHECK_EVERY: f64 = 0.2;
/// Over the shoulder only this close: farther apart, a medium shot of whoever speaks.
const OTS_M: f64 = 3.5;
/// A conversation farther than this from the player isn't filmed as one.
const TALK_NEAR_M: f64 = 14.0;
/// A fight farther than this isn't filmed as one.
const FIGHT_NEAR_M: f64 = 14.0;
/// How far round the player bodies count for a shot.
const BODIES_NEAR_M: f64 = 45.0;
/// Heights looked for on someone fought who isn't a stand-in (an animal, as low as a wolf).
const LOW_PICKS: [f64; 3] = [0.25, 0.6, 1.0];
/// Yaw offsets tried round the idiom's own place, degrees, best first.
const YAWS: [f64; 9] = [0.0, 20.0, -20.0, 40.0, -40.0, 70.0, -70.0, 110.0, -110.0];
/// What a camera pulled all the way in from where its idiom wanted it costs a place's score (out
/// of 10 for showing everything): a camera kept in a small room loses a little to one that
/// had the room.
const PULL_COST: f64 = 4.0;
/// What a place that doesn't fit at all costs (in someone's face, half in a beam): taken only
/// when no place fits.
const NO_FIT_COST: f64 = 100.0;
/// Two people whose feet are farther apart in height than this are on two floors (a cellar
/// under the other's feet, a gallery over them): their conversation is never filmed with both
/// in one shot, but each alone in their own room (scripting-research.md §45).
pub const FLOORS_M: f64 = 1.2;
/// The widest lens a camera moved in takes, to keep its subject the size its shot wanted
/// (degrees, vertical).
pub const WIDEST_FOV: f64 = 70.0;
/// How far a shot of someone alone on another floor than the one they talk to is lowered or
/// raised toward the other's eyes (scripting-research.md §45).
const EYELINE_M: f64 = 1.1;
/// How high over its usual place a shot from above is taken.
const HIGH_M: f64 = 3.0;
/// A camera nearer what it looks at than this has no way to look.
const MIN_LOOK_M: f64 = 0.3;
/// Where eyes and people go in the frame (scripting-research.md §46): its thirds, in a frame
/// that runs from -1 to 1 across and up.
pub const THIRD: f64 = 1.0 / 3.0;
/// Over the shoulder, how far out toward the frame's edge the listener's head is (the speaker
/// on the third on the other side).
const SHOULDER_X: f64 = 0.72;
/// How near the listener's eyes an over-the-shoulder camera stands, as a part of `talk_m`.
const SHOULDER_NEAR: f64 = 0.45;
/// The film's frame when the game says nothing of its window (16:9).
pub const ASPECT: f64 = 16.0 / 9.0;
/// What a shot whose people land half a frame from where they should costs (out of 10 for
/// showing everything): an over-the-shoulder shot that a small room squeezes until both are on
/// one side loses to a medium shot of the speaker alone (a take that costs 3).
const COMPOSE_COST: f64 = 10.0;
/// A cut to a shot of the same subject (anchors this near) is a jump cut unless the camera
/// moves round them at least [`JUMP_TURN_DEG`] or they change size by [`JUMP_SIZE`] (the 30°
/// rule); one costs [`JUMP_COST`].
const SAME_SUBJECT_M: f64 = 0.6;
pub const JUMP_TURN_DEG: f64 = 30.0;
pub const JUMP_SIZE: f64 = 1.4;
const JUMP_COST: f64 = 5.0;

// ------------------------------------------------------------------------------- the file

/// A film: the parts in order, how fast, the director's settings, the moments.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmFile {
    pub title: String,
    pub parts: Vec<PartDef>,
    /// The live runs' speed (reading, picking, walking when there is no movement module).
    pub speed: f64,
    pub director: DirectorDef,
    pub moments: Vec<MomentDef>,
    /// Who wrote what (the story's own, or stand-ins).
    pub stand_in: Option<String>,
}

impl Default for FilmFile {
    fn default() -> Self {
        Self {
            title: String::new(),
            parts: Vec::new(),
            speed: 1.0,
            director: DirectorDef::default(),
            moments: Vec::new(),
            stand_in: None,
        }
    }
}

/// One quest of a film and the way through it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PartDef {
    pub quest: String,
    pub title: String,
    /// Moves the way must make, by label (`"cellar ➡ barrel"`; a label's note in brackets
    /// may be left off): the first way `story.play` finds that makes them all, a completed one
    /// first.
    pub through: Vec<String>,
    /// Else the n-th way `story.play` finds (from 0).
    pub way: Option<usize>,
    /// This part's speed (else the film's).
    pub speed: Option<f64>,
    /// The hour of the day it begins at the earliest (9.5 is half past nine): earlier, the
    /// game's clock is moved on to it first, as a player waiting, so the people are where
    /// their day puts them then (the innkeeper up and in the hall, not still in bed). Only
    /// for up to 12 hours ahead; without a game clock, nothing.
    pub from_hour: Option<f64>,
}

/// How the director films.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectorDef {
    /// Seconds a shot is held at least.
    pub min_shot: f64,
    /// Seconds a shot's subject may be hidden before the shot is changed.
    pub activate_after: f64,
    /// Vertical field of view, degrees.
    pub fov: f32,
    /// How far behind the listener's shoulder a conversation is filmed, meters.
    pub talk_m: f64,
    /// How far behind the player walking is followed, meters.
    pub travel_m: f64,
    /// Seconds a new place's establishing shot lasts.
    pub establish_secs: f64,
    /// Seconds the last shot is held when the film ends.
    pub end_secs: f64,
}

impl Default for DirectorDef {
    fn default() -> Self {
        Self {
            min_shot: 2.5,
            activate_after: 0.4,
            fov: 45.0,
            talk_m: 2.0,
            travel_m: 5.5,
            establish_secs: 4.0,
            end_secs: 3.0,
        }
    }
}

/// A moment the film asks for: when it happens, a shot of its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MomentDef {
    pub name: String,
    pub on: MomentOn,
    pub shot: MomentShot,
    /// How long the shot lasts (3 s unless given).
    pub secs: f64,
}

/// When a moment happens: a stage begins (`"quest.stage"`), something is heard (an event's
/// kind, and `who` did it), or a line is said (its text, and `who` said it).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MomentOn {
    pub stage: Option<String>,
    pub heard: Option<String>,
    pub said: Option<String>,
    pub who: Option<String>,
}

/// A moment's shot: `"on"` someone or a place, close; `"wide"` round them, high.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MomentShot {
    pub kind: String,
    pub who: Option<String>,
    pub place: Option<String>,
}

/// Reads `films/<name>.film` (comment lines `//` allowed).
pub fn read(root: &Path, name: &str) -> Result<FilmFile, String> {
    let bare = name
        .trim_start_matches("films/")
        .trim_end_matches(".film")
        .replace('\\', "/");
    // The last layer's film, a mod's over the game's ([`crate::mods`]).
    let text = crate::mods::read(root, &format!("{FOLDER}/{bare}.film"))
        .map_err(|e| format!("can't read {FOLDER}/{bare}.film: {e}"))?;
    parse(&text).map_err(|e| format!("{FOLDER}/{bare}.film: {e}"))
}

/// A film file's text (comment lines `//` blanked, so error lines still match).
pub fn parse(text: &str) -> Result<FilmFile, String> {
    let text: String = text
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("//") {
                ""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let film: FilmFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if film.parts.is_empty() {
        return Err("a film needs parts".into());
    }
    if let Some(p) = film.parts.iter().find(|p| p.quest.is_empty()) {
        return Err(format!("part '{}' names no quest", p.title));
    }
    Ok(film)
}

/// The film files there are (`films/opening.film` → "opening").
pub fn list(root: &Path) -> Vec<String> {
    crate::story::find_files(root, FOLDER, "film")
        .into_iter()
        .map(|f| {
            f.trim_start_matches(&format!("{FOLDER}/"))
                .trim_end_matches(".film")
                .to_string()
        })
        .collect()
}

// ------------------------------------------------------------------------------- the run

/// One shot the director took (a line of the film's EDL).
#[derive(Clone, Debug, Serialize)]
pub struct ShotLog {
    /// Seconds since the film began.
    pub t: f64,
    pub part: usize,
    /// talk, scene, fight, establish, leave, let_go, travel, still or moment.
    pub idiom: &'static str,
    /// On whom (`@player`, a name, a place).
    pub who: String,
    pub why: String,
    /// The conversation it films (0: none).
    pub run: u64,
    /// Which side of the line between the two it is on (talk and scene: kept per run).
    pub side: i8,
    pub from: [f64; 3],
    pub at: [f64; 3],
    /// The roofed room the camera was kept in ("": outdoors; [`crate::camera_fit`]).
    pub room: String,
    /// How far the camera was moved in from where its idiom wanted it, against the arm from
    /// its subject: 0 not at all, 1 all the way.
    pub pulled: f64,
    /// How it was taken ([`Take::name`]): asked, over, single, turned or high.
    pub take: &'static str,
    /// Its lens, vertical degrees: the director's, wider for a camera moved in.
    pub fov: f64,
    /// Its camera had a place that fits (else only the nearest place, the log says why).
    pub fits: bool,
    /// What the camera was kept in the room of and in sight of (whoever speaks, the middle of a
    /// two-shot, the player), and where the player's feet were.
    pub anchor: [f64; 3],
    pub feet: [f64; 3],
    /// Where its people were put in the frame, and where they landed (scripting-research.md
    /// §46).
    pub placed: Vec<Placed>,
    /// A cut to the same subject as the shot before: how far the camera moved round them
    /// (degrees) and how much bigger or smaller it shows them (×); a jump cut is under
    /// [`JUMP_TURN_DEG`] and [`JUMP_SIZE`] both (the 30° rule).
    pub recut: Option<[f64; 2]>,
}

/// Something a host may show a title for: a part begins, a stage, a moment, the end.
#[derive(Clone, Debug, Serialize)]
pub struct Cue {
    pub t: f64,
    /// part, stage, moment, time (the clock moved on for a part's `from_hour`) or end.
    pub kind: &'static str,
    pub name: String,
    pub quest: String,
}

/// The film being played.
#[derive(Resource, Default)]
pub struct Filming {
    /// The film file's name ("opening"), or "" for one given inline.
    pub name: String,
    pub film: FilmFile,
    /// The part playing.
    pub part: usize,
    pub playing: bool,
    /// Game seconds since it began.
    pub clock: f64,
    pub failure: Option<String>,
    /// Every part played.
    pub ended: bool,
    pub shots: Vec<ShotLog>,
    pub cues: Vec<Cue>,
    pub log: Vec<(f64, String)>,
    /// Changes whenever the log, the cues or the shots do.
    pub version: u64,
    /// The film has its own camera ("Film view"); a host that looks through
    /// [`Filming::shot_now`] itself (the editor's scene view) turns it off.
    pub own_view: bool,
    /// The film's frame, width over height, for composing its shots (else the game window's,
    /// else [`ASPECT`]): the editor's scene view, when it watches.
    pub aspect: Option<f64>,
    /// No parts of its own: the director films whatever is played live now (a sweep's ways,
    /// a tester's live run), until stopped.
    pub watching: bool,
    /// Since when the part waits for its quest to start (none once it plays).
    waiting: Option<f64>,
    /// The part whose `from_hour` the clock was moved on for, and when (the jump and the
    /// people catching up take a frame or two).
    hour_for: Option<(usize, f64)>,
    /// When it ended, to hold the last shot.
    ended_at: Option<f64>,
    /// The part it began at.
    pub began_at: usize,
    /// The parts before `began_at` were brought through at once first (else the story was
    /// filmed as it was).
    pub caught_up: bool,
    dir: Director,
    view: Option<Entity>,
}

/// The film's camera.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct FilmView;

/// What the director wants filmed now.
#[derive(Clone, Debug, Default)]
struct Want {
    idiom: &'static str,
    /// The subject: whoever speaks, the one fought, a place, `@player`.
    who: String,
    /// The other one: a conversation's partner, a moment's kind.
    with: String,
    /// The conversation (0: none).
    run: u64,
    why: String,
}

impl Want {
    fn same(&self, o: &Want) -> bool {
        self.idiom == o.idiom && self.who == o.who && self.with == o.with && self.run == o.run
    }
}

/// The shot being taken.
#[derive(Clone, Debug)]
struct Shot {
    want: Want,
    since: f64,
    side: f64,
    yaw: f64,
    /// A lead shot (from in front) instead of a follow.
    lead: bool,
    from: DVec3,
    at: DVec3,
    /// The room it is kept in and how far it was pulled in ([`crate::camera_fit::Fit`]).
    room: String,
    pulled: f64,
    /// How much of its subject it showed when it was cut to ([`clear_part`]): it is hidden
    /// only when it shows less than that (talking over a bar hides someone's chest from every
    /// side, which is no reason to cut again and again).
    clear: f64,
    /// Its subject went missing: change it at once.
    lost: bool,
    /// How it is taken, its lens (vertical degrees), and whether its camera had a place that
    /// fits or only the nearest one.
    take: Take,
    fov: f64,
    fits: bool,
    /// What it is kept in the room of and in sight of, and the player's feet, this frame.
    anchor: DVec3,
    feet: DVec3,
    /// Where its people are in the frame, this frame.
    placed: Vec<Placed>,
    /// Cut to from a shot of the same subject ([`ShotLog::recut`]).
    recut: Option<[f64; 2]>,
}

impl Shot {
    fn angle(&self) -> Angle {
        Angle {
            side: self.side,
            yaw: self.yaw,
            lead: self.lead,
            take: self.take,
        }
    }
}

/// Where a shot is taken from round its idiom's own place: the side of the line, degrees
/// round, (walking) from in front instead of behind, and how it is taken.
#[derive(Clone, Copy)]
struct Angle {
    side: f64,
    yaw: f64,
    lead: bool,
    take: Take,
}

/// How a shot is taken: as its idiom asks, or, when that can't be had, a simpler way, the way
/// Bares and Lester's camera planner relaxes the weakest of its constraints or splits a shot
/// into one per subject (scripting-research.md §45). A conversation between two floors is
/// never a two-shot; a two-shot with no place for its camera is taken over the shoulder, or of
/// the one alone; a camera with no place in front of someone (facing a wall) is turned round
/// or lifted over them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Take {
    /// As the idiom asks.
    #[default]
    Asked,
    /// Over the listener's shoulder onto the other one of a conversation (for a two-shot).
    Over,
    /// Whoever speaks alone, a medium shot from the listener's side of them.
    Single,
    /// From the other way round: from behind someone standing, led instead of followed.
    Turned,
    /// From high over its usual place, looking down past what is round them.
    High,
}

impl Take {
    pub const ALL: [Take; 5] = [
        Take::Asked,
        Take::Over,
        Take::Single,
        Take::Turned,
        Take::High,
    ];

    /// Its name in the shot list (`film.json`'s `take`).
    pub fn name(self) -> &'static str {
        match self {
            Take::Asked => "asked",
            Take::Over => "over",
            Take::Single => "single",
            Take::Turned => "turned",
            Take::High => "high",
        }
    }

    /// What taking it instead of the asked one costs a place's score (of 10 for showing
    /// everything): the asked shot is kept unless it shows its people a good deal worse.
    fn cost(self) -> f64 {
        match self {
            Take::Asked => 0.0,
            Take::Over => 2.0,
            Take::Single => 3.0,
            Take::Turned => 2.5,
            Take::High => 3.5,
        }
    }

    /// In words, for a shot's why.
    fn words(self) -> &'static str {
        match self {
            Take::Asked => "",
            Take::Over => "over the shoulder",
            Take::Single => "alone",
            Take::Turned => "from the other way round",
            Take::High => "from above",
        }
    }
}

/// The widest lens up to [`WIDEST_FOV`] that keeps a subject `want_m` away the size it would be
/// through `fov` when the camera is `got_m` away (Cinemachine's Group Framing "Dolly Then
/// Zoom": moved as far as it may, then the lens).
pub fn lens_for(fov: f64, want_m: f64, got_m: f64) -> f64 {
    if got_m >= want_m || got_m < 1e-3 {
        return fov;
    }
    let t = (fov.to_radians() * 0.5).tan() * want_m / got_m;
    (2.0 * t.atan())
        .to_degrees()
        .clamp(fov, WIDEST_FOV.max(fov))
}

/// How much of its framing a camera moved in to `got_m` keeps through `lens` (1: all of it,
/// its subject as big as wanted).
fn framing_kept(fov: f64, lens: f64, want_m: f64, got_m: f64) -> f64 {
    if want_m < 1e-6 {
        return 1.0;
    }
    let want = want_m * (fov.to_radians() * 0.5).tan();
    let got = got_m * (lens.to_radians() * 0.5).tan();
    (got / want).min(1.0)
}

/// Where `p` lands in the frame of a camera at `from` looking along `f` (no roll), `tx` and `ty`
/// the tangents of half its width and height: -1 to 1 across and up (far off past the edges
/// when it is behind the camera).
fn on_screen(from: DVec3, f: DVec3, tx: f64, ty: f64, p: DVec3) -> [f64; 2] {
    let r = f.cross(DVec3::Y).normalize_or(DVec3::X);
    let u = r.cross(f);
    let v = p - from;
    let z = v.dot(f).max(0.05);
    [v.dot(r) / (z * tx), v.dot(u) / (z * ty)]
}

/// The way to look from `from` that puts each mark where it wants to be in a frame `fov`
/// degrees high and `aspect` times as wide, by least squares over turning and tilting (no
/// roll), as Cinemachine's Rotation Composer turns a camera to put its target at a screen
/// position (scripting-research.md §46). With it: where each mark was wanted and landed, and
/// how far off they are (root mean square, in frames).
pub(crate) fn compose(
    from: DVec3,
    fov: f64,
    aspect: f64,
    marks: &[Mark],
) -> Option<(DVec3, Vec<Placed>, f64)> {
    let total: f64 = marks.iter().map(|m| m.weight).sum();
    if marks.is_empty() || total <= 0.0 {
        return None;
    }
    let ty = (fov.to_radians() * 0.5).tan();
    let tx = ty * aspect;
    let mid = marks.iter().map(|m| m.at * m.weight).sum::<DVec3>() / total;
    let f0 = (mid - from).normalize_or_zero();
    if f0 == DVec3::ZERO || f0.y.abs() > 0.999 {
        return None;
    }
    // Which side each is on, and which way they face, as seen looking at their middle.
    let r0 = f0.cross(DVec3::Y).normalize_or(DVec3::X);
    let wants: Vec<Option<f64>> = marks
        .iter()
        .map(|m| match m.x {
            Across::Free => None,
            Across::Spread(k) => Some(if (m.at - from).dot(r0) < 0.0 { -k } else { k }),
            Across::Facing(d, k) => {
                let side = d.dot(r0);
                Some(-side.signum() * k * (side.abs() / 0.5).min(1.0))
            }
        })
        .collect();
    let look = |yaw: f64, pitch: f64| {
        DVec3::new(
            pitch.cos() * yaw.sin(),
            pitch.sin(),
            -pitch.cos() * yaw.cos(),
        )
    };
    let misses = |yaw: f64, pitch: f64| -> Vec<f64> {
        let f = look(yaw, pitch);
        let mut out = Vec::with_capacity(marks.len() * 2);
        for (m, want) in marks.iter().zip(&wants) {
            let w = m.weight.sqrt();
            let [x, y] = on_screen(from, f, tx, ty, m.at);
            out.push(want.map_or(0.0, |k| (x - k) * w));
            out.push((y - m.y) * w);
        }
        out
    };
    let (mut yaw, mut pitch) = (f0.x.atan2(-f0.z), f0.y.asin());
    // Gauss-Newton on (yaw, pitch), its Jacobian by differences.
    for _ in 0..16 {
        let r = misses(yaw, pitch);
        let h = 1e-5;
        let ry = misses(yaw + h, pitch);
        let rp = misses(yaw, pitch + h);
        let (mut a, mut b, mut c, mut gy, mut gp) = (1e-6, 0.0, 1e-6, 0.0, 0.0);
        for i in 0..r.len() {
            let (jy, jp) = ((ry[i] - r[i]) / h, (rp[i] - r[i]) / h);
            a += jy * jy;
            b += jy * jp;
            c += jp * jp;
            gy += jy * r[i];
            gp += jp * r[i];
        }
        let det = a * c - b * b;
        if det.abs() < 1e-12 {
            break;
        }
        let dy = -(c * gy - b * gp) / det;
        let dp = -(a * gp - b * gy) / det;
        yaw += dy.clamp(-0.5, 0.5);
        pitch = (pitch + dp.clamp(-0.5, 0.5)).clamp(-1.4, 1.4);
        if dy.abs() + dp.abs() < 1e-7 {
            break;
        }
    }
    let f = look(yaw, pitch);
    let r = misses(yaw, pitch);
    let miss = (r.iter().map(|e| e * e).sum::<f64>() / total).sqrt();
    let placed = marks
        .iter()
        .zip(&wants)
        .map(|(m, want)| {
            let [x, y] = on_screen(from, f, tx, ty, m.at);
            Placed {
                what: m.what.clone(),
                want: [want.map(round2), Some(round2(m.y))],
                got: [round2(x), round2(y)],
            }
        })
        .collect();
    Some((f, placed, miss))
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A frame composed from where it now stands: where it looks (as far off as it looked before),
/// where its people landed, and how far off they are.
fn aim(fr: &Frame, fov: f64, aspect: f64) -> (DVec3, Vec<Placed>, f64) {
    let reach = fr.from.distance(fr.at).max(MIN_LOOK_M);
    match compose(fr.from, fov, aspect, &fr.marks) {
        Some((f, placed, miss)) => (fr.from + f * reach, placed, miss),
        None => (fr.at, Vec::new(), 0.0),
    }
}

/// Lino and Christie's toric space, flat (scripting-research.md §46): the place `near` from
/// `a` on `side` of the line from `a` to `b` where the two are `alpha` apart as seen (radians),
/// so that a camera there can put them that far apart in its frame. The places seeing two
/// points at one angle are a circle's arc through them (the inscribed angle); the one at the
/// given distance from `a` is where a circle round `a` crosses it, on the far side from `b`.
pub fn toric_flat(a: DVec3, b: DVec3, alpha: f64, near: f64, side: DVec3) -> Option<DVec3> {
    let ab = DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    let g = ab.length();
    if g < 1e-3 || !(0.01..3.1).contains(&alpha) {
        return None;
    }
    let e = ab / g;
    let mut n = DVec3::new(-e.z, 0.0, e.x);
    if n.dot(side) < 0.0 {
        n = -n;
    }
    // In the plane, with a at (-g/2, 0) and b at (g/2, 0): the arc's centre is at (0, h).
    let radius = g / (2.0 * alpha.sin());
    let h = radius * alpha.cos();
    let near = near.min(1.95 * radius);
    let k = near * near - g * g * 0.5;
    let qa = 4.0 * h * h + g * g;
    let qb = -(4.0 * k * h + 2.0 * h * g * g);
    let qc = k * k - g.powi(4) / 4.0;
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < 0.0 {
        return None;
    }
    let y = (-qb + disc.sqrt()) / (2.0 * qa);
    let x = (k - 2.0 * h * y) / g;
    let mid = DVec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5);
    Some(mid + e * x + n * y)
}

/// The camera's turn round the same subject from the last shot to this one, and how much
/// bigger or smaller it shows them (both ways, at least 1): `None` when this one is of
/// someone else.
pub(crate) fn recut(
    was_from: DVec3,
    was_anchor: DVec3,
    was_fov: f64,
    from: DVec3,
    anchor: DVec3,
    fov: f64,
) -> Option<[f64; 2]> {
    if was_anchor.distance(anchor) > SAME_SUBJECT_M {
        return None;
    }
    let (a, b) = (was_from - was_anchor, from - anchor);
    let turned = a.angle_between(b).to_degrees();
    let tall = |d: DVec3, fov: f64| d.length() * (fov.to_radians() * 0.5).tan();
    let (s0, s1) = (tall(a, was_fov), tall(b, fov));
    let size = if s0.min(s1) > 1e-6 {
        s0.max(s1) / s0.min(s1)
    } else {
        1.0
    };
    Some([round2(turned), round2(size)])
}

/// A cut that [`recut`] says is to the same subject from nearly the same place at nearly the
/// same size: a jump cut (the 30° rule).
pub(crate) fn jumps(recut: Option<[f64; 2]>) -> bool {
    recut.is_some_and(|[turned, size]| turned < JUMP_TURN_DEG && size < JUMP_SIZE)
}

/// A stand-in's body, which the camera keeps out of and can't see through: a capsule's axis
/// and radius (rays see only colliders, and the editor's stand-ins have none).
struct Body {
    e: Entity,
    a: DVec3,
    b: DVec3,
    r: f64,
}

/// Where a shot is from, where it looks, and what must be clear to see.
struct Frame {
    from: DVec3,
    at: DVec3,
    /// What the camera is kept in the room of and in sight of ([`crate::camera_fit`]): whoever
    /// speaks, the middle of a two-shot, the player.
    anchor: DVec3,
    targets: Vec<DVec3>,
    ignore: Vec<Entity>,
    /// Where its people go in the frame ([`compose`]); none: it looks at `at`.
    marks: Vec<Mark>,
}

/// Someone (or something) put somewhere in the frame, as a camera operator composes a shot
/// (scripting-research.md §46): eyes on the upper third, the speaker on the third away from
/// whoever they talk to, the room in front of a face or a walk.
#[derive(Clone, Debug)]
pub(crate) struct Mark {
    /// What it is, for the shot list ("Innkeeper's eyes").
    pub what: String,
    pub at: DVec3,
    pub x: Across,
    /// How high in the frame: -1 the bottom, 1 the top ([`THIRD`]: the upper third).
    pub y: f64,
    /// How much it counts against the others.
    pub weight: f64,
}

/// Where a [`Mark`] goes across the frame.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Across {
    /// Wherever it falls (only its height counts).
    Free,
    /// On whichever side of the frame it is on, this far out (two people, each on a third).
    Spread(f64),
    /// Facing (or walking) this flat way: this far out on the side away from it, so that the
    /// room is in front of them (look room, lead room); toward the middle as they turn to face
    /// the camera or away from it.
    Facing(DVec3, f64),
}

/// Where one of a shot's people landed in its frame.
#[derive(Clone, Debug, Serialize)]
pub struct Placed {
    /// "Innkeeper's eyes", "the player's eyes", "the place".
    pub what: String,
    /// Where they were wanted (`x` none: anywhere across) and where they are, from -1 to 1
    /// across (left to right) and up (bottom to top).
    pub want: [Option<f64>; 2],
    pub got: [f64; 2],
}

#[derive(Default)]
struct Director {
    shot: Option<Shot>,
    /// The side of the line kept per conversation (the 180° rule).
    sides: HashMap<u64, f64>,
    /// When each conversation was first filmed.
    talk_began: HashMap<u64, f64>,
    blocked_since: Option<f64>,
    next_check: f64,
    /// The top places the player was in, and the ones given an establishing shot.
    inside: Vec<String>,
    established: HashSet<String>,
    establishing: Option<(String, f64)>,
    /// The moment filmed (its index) and until when.
    moment: Option<(usize, f64)>,
    fired: HashSet<usize>,
    /// Since when each leave step's people have been filmed going (by the leave's name).
    watched: HashMap<String, f64>,
    last_me: Option<DVec3>,
    heading: DVec3,
    speed: f64,
    /// The player was put somewhere (a teleport): cut.
    jumped: bool,
    /// Each part's quest's stages, for stage cues.
    stages: HashMap<String, Vec<String>>,
    /// What had happened (StoryWorld's `happened`), for heard moments.
    happened: HashSet<String>,
    /// Conversation lines already looked at for said moments: (run, lines seen).
    said_seen: HashMap<u64, usize>,
    /// Conversations noted as between two floors.
    apart: HashSet<u64>,
}

impl Filming {
    fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        tracing::info!(target: "story.film", "{text}");
        self.log.push((self.clock, text));
        if self.log.len() > 300 {
            self.log.remove(0);
        }
        self.version += 1;
    }

    fn cue(&mut self, kind: &'static str, name: &str, quest: &str) {
        self.cues.push(Cue {
            t: self.clock,
            kind,
            name: name.into(),
            quest: quest.into(),
        });
        self.version += 1;
    }

    fn fail(&mut self, why: String) {
        self.note(format!("✖ {why}"));
        self.failure = Some(why);
        self.playing = false;
    }

    /// The part playing's quest ("" once over).
    pub fn quest(&self) -> &str {
        self.film
            .parts
            .get(self.part)
            .map_or("", |p| p.quest.as_str())
    }

    /// The shot being taken now, where the camera is this frame (`t`: when it began).
    pub fn shot_now(&self) -> Option<ShotLog> {
        let s = self.dir.shot.as_ref()?;
        Some(ShotLog {
            t: s.since,
            part: self.part,
            idiom: s.want.idiom,
            who: s.want.who.clone(),
            why: s.want.why.clone(),
            run: s.want.run,
            side: if s.side > 0.0 { 1 } else { -1 },
            from: s.from.to_array(),
            at: s.at.to_array(),
            room: s.room.clone(),
            pulled: s.pulled,
            take: s.take.name(),
            fov: s.fov,
            fits: s.fits,
            anchor: s.anchor.to_array(),
            feet: s.feet.to_array(),
            placed: s.placed.clone(),
            recut: s.recut,
        })
    }

    /// Whether the director is filming (playing, or holding the last shot).
    pub fn showing(&self) -> bool {
        self.playing || self.ended_at.is_some()
    }

    pub fn to_json(&self) -> Json {
        let shot = self.dir.shot.as_ref().map(|s| {
            json!({
                "idiom": s.want.idiom,
                "who": s.want.who,
                "why": s.want.why,
                "since": s.since,
                "side": s.side,
                "take": s.take.name(),
                "fov": s.fov,
                "fits": s.fits,
                "placed": s.placed,
                "recut": s.recut,
            })
        });
        json!({
            "film": self.name,
            "title": self.film.title,
            "watching": self.watching,
            "playing": self.playing,
            "ended": self.ended,
            "failure": self.failure,
            "part": self.part,
            "parts": self.film.parts.iter().map(|p| json!({"quest": p.quest, "title": p.title})).collect::<Vec<_>>(),
            "quest": self.quest(),
            "clock": self.clock,
            "waiting": self.waiting.is_some(),
            "shot": shot,
            "shots": self.shots,
            "cues": self.cues,
            "log": self.log.iter().map(|(t, l)| json!({"t": t, "text": l})).collect::<Vec<_>>(),
        })
    }
}

/// Begins filming `film` from part `from` (its quests started again first when `restart`; the
/// earlier parts' quests brought through their ways first when `catch_up`, [`bring_through`]).
pub fn start(
    world: &mut World,
    name: &str,
    film: FilmFile,
    from: usize,
    restart: bool,
    catch_up: bool,
) -> Result<(), String> {
    if from >= film.parts.len() {
        return Err(format!("the film has {} parts", film.parts.len()));
    }
    let root = crate::scripts_root(world);
    world
        .get_resource_or_insert_with(QuestBook::default)
        .reload(&root);
    for p in &film.parts {
        if world.resource::<QuestBook>().def(&p.quest).is_none() {
            return Err(format!("there is no quest '{}'", p.quest));
        }
    }
    stop(world);
    crate::live::stop(world);
    let caught = if catch_up && from > 0 {
        Some(bring_through(world, &film, from)?)
    } else {
        None
    };
    if restart {
        let mut b = world.resource_mut::<QuestBook>();
        for p in &film.parts[from..] {
            b.runs.remove(&p.quest);
            b.blocked.remove(&p.quest);
        }
    }
    let mut f = Filming {
        name: name.into(),
        part: from,
        began_at: from,
        playing: true,
        own_view: true,
        waiting: Some(0.0),
        ..Default::default()
    };
    // What is already so isn't news: stages already begun, things already heard.
    for p in &film.parts {
        let (_, active, _) = crate::quest_play::where_now(world, &p.quest);
        f.dir.stages.insert(p.quest.clone(), active);
    }
    if let Some(sw) = world.get_resource::<StoryWorld>() {
        f.dir.happened = sw.happened.iter().cloned().collect();
    }
    f.film = film;
    let parts: Vec<String> = f.film.parts[from..]
        .iter()
        .map(|p| p.quest.clone())
        .collect();
    f.note(format!(
        "filming {}: {}",
        if f.film.title.is_empty() {
            name
        } else {
            &f.film.title
        },
        parts.join(" ➡ ")
    ));
    f.caught_up = caught.is_some();
    if let Some(c) = caught {
        for l in c.notes {
            f.note(l);
        }
        // The wait lands on the game's clock next frame: the part's hour is already seen to.
        if c.waited > 0.0 || c.hour.is_some() {
            f.hour_for = Some((from, 0.0));
        }
        if let Some(h) = c.hour {
            let quest = f.film.parts[from].quest.clone();
            f.cue("time", &clock_text(h), &quest);
        }
    }
    world.insert_resource(f);
    Ok(())
}

/// What [`bring_through`] did.
struct CaughtUp {
    notes: Vec<String>,
    /// Hours waited on the game's clock for it.
    waited: f64,
    /// The hour part `from` was moved on to (its `from_hour`).
    hour: Option<f64>,
}

/// Brings the quests of the parts before `from` through their ways at once ([`way`], then
/// [`crate::quest_play::play_through`]), keeping what came of it. A part already over is left
/// as it is; one under way is played from its beginning. Each part's `from_hour`, and part
/// `from`'s, moves the story's clock on first; the hours the story got ahead are then one wait
/// on the game's clock. The later parts' quests are held back meanwhile (they start live). Err
/// (a way that isn't there): the story is put back as it was.
fn bring_through(world: &mut World, film: &FilmFile, from: usize) -> Result<CaughtUp, String> {
    use crate::quest_play::{Planning, load_state, save_state};
    let before = save_state(world);
    let player_at = player(world).and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
    let ahead = world.resource::<QuestBook>().ahead;
    let held: Vec<String> = {
        let b = world.resource::<QuestBook>();
        film.parts[from..]
            .iter()
            .map(|p| p.quest.clone())
            .filter(|q| b.state(q) == QuestState::Inactive && !b.blocked.contains_key(q))
            .collect()
    };
    let nested = world.contains_resource::<Planning>();
    world.insert_resource(Planning);
    let mut out = CaughtUp {
        notes: Vec::new(),
        waited: 0.0,
        hour: None,
    };
    let done = parts_through(world, film, from, &held, &mut out);
    if !nested {
        world.remove_resource::<Planning>();
    }
    {
        let mut b = world.resource_mut::<QuestBook>();
        for q in &held {
            if b.blocked.get(q).is_some_and(|(t, _)| t.is_infinite()) {
                b.blocked.remove(q);
            }
        }
    }
    if let Err(e) = done {
        load_state(world, &before)?;
        if let Some(at) = player_at {
            crate::quest_play::teleport_player(world, at);
        }
        return Err(format!("the earlier parts can't be brought through: {e}"));
    }
    // The story's clock got ahead of the game's while the planner played: the game waits too.
    let gained = world.resource::<QuestBook>().ahead - ahead;
    if gained > 1e-6 {
        {
            let mut b = world.resource_mut::<QuestBook>();
            b.ahead = ahead;
            b.hours -= gained;
        }
        crate::quest_world::wait_hours(world, gained);
        out.waited = gained;
        out.notes.push(format!(
            "the clock moved on {gained:.1} h for the parts before"
        ));
    }
    Ok(out)
}

fn parts_through(
    world: &mut World,
    film: &FilmFile,
    from: usize,
    held: &[String],
    out: &mut CaughtUp,
) -> Result<(), String> {
    for (k, p) in film.parts[..from].iter().enumerate() {
        let state = world.resource::<QuestBook>().state(&p.quest);
        if matches!(state, QuestState::Completed | QuestState::Failed) {
            out.notes.push(format!(
                "part {}: {} was already over ({})",
                k + 1,
                p.quest,
                state.name()
            ));
            continue;
        }
        if let Some(h) = p.from_hour {
            to_hour(world, h);
        }
        let moves = way(world, p)?;
        // Held anew each time (finding the way puts the story back, holds and all).
        let mut b = world.resource_mut::<QuestBook>();
        for q in held {
            b.blocked
                .insert(q.clone(), (f64::INFINITY, "held for the film".into()));
        }
        crate::quest_play::play_through(world, &p.quest, &moves)?;
        let end = world.resource::<QuestBook>().state(&p.quest);
        out.notes.push(format!(
            "part {}: {} brought through at once ({}): {}",
            k + 1,
            p.quest,
            end.name(),
            moves.join(", ")
        ));
    }
    if let Some(h) = film.parts[from].from_hour {
        out.hour = to_hour(world, h);
    }
    Ok(())
}

/// Moves the clock on to hour `h` when it is earlier, by no more than 12 hours (as
/// [`hour_come`] does): `Some(h)` when it moved.
fn to_hour(world: &mut World, h: f64) -> Option<f64> {
    let now = crate::quest_world::game_hours(world).rem_euclid(24.0);
    let wait = (h - now).rem_euclid(24.0);
    if !(0.02..=12.0).contains(&wait) {
        return None;
    }
    crate::quest_world::wait_hours(world, wait);
    Some(h)
}

/// "10:30" for hour 10.5.
fn clock_text(h: f64) -> String {
    let (hh, mm) = (h.floor(), ((h - h.floor()) * 60.0).round());
    format!("{hh:02}:{mm:02}")
}

/// Films whatever is played live from now on, with no parts of its own (story.sweep's ways,
/// story.live): the director's idioms on its own camera, until [`stop`].
pub fn watch(world: &mut World, director: DirectorDef) {
    let f = Filming {
        name: "watching".into(),
        film: FilmFile {
            title: "Watching".into(),
            director,
            ..Default::default()
        },
        playing: true,
        own_view: true,
        watching: true,
        ..Default::default()
    };
    if let Some(mut old) = world.remove_resource::<Filming>() {
        drop_view(world, &mut old);
    }
    world.insert_resource(f);
}

/// Stops the film (and its live run); the camera goes back to the game's.
pub fn stop(world: &mut World) {
    let Some(mut f) = world.remove_resource::<Filming>() else {
        return;
    };
    if f.playing {
        f.playing = false;
        f.note("stopped");
        // A film's own live run stops with it; one only watched goes on.
        if !f.watching {
            crate::live::stop(world);
        }
    }
    f.ended_at = None;
    drop_view(world, &mut f);
    world.insert_resource(f);
}

/// The film, one frame (after the live run's).
pub(crate) fn step(world: &mut World) {
    let Some(mut f) = world.remove_resource::<Filming>() else {
        return;
    };
    if f.playing || f.ended_at.is_some() {
        let dt = world
            .get_resource::<Time>()
            .map(|t| t.delta_secs_f64())
            .unwrap_or(1.0 / 60.0)
            .clamp(1e-4, 0.5);
        f.clock += dt;
        if f.playing && !f.watching {
            parts(world, &mut f);
        }
        let holding = f
            .ended_at
            .is_some_and(|t| f.clock - t < f.film.director.end_secs);
        if f.playing || holding {
            direct(world, &mut f, dt);
        } else {
            f.ended_at = None;
            drop_view(world, &mut f);
        }
    }
    world.insert_resource(f);
}

fn drop_view(world: &mut World, f: &mut Filming) {
    if let Some(v) = f.view.take()
        && world.get_entity(v).is_ok()
    {
        world.despawn(v);
    }
}

// ------------------------------------------------------------------------------- the parts

/// The way through a part: the moves `story.play` finds that make all of `through` (a
/// completed way first), or its `way`, or the first completed way.
pub fn way(world: &mut World, part: &PartDef) -> Result<Vec<String>, String> {
    let ways = crate::quest_play::play(world, &part.quest, 256)?;
    let paths = ways["paths"].as_array().cloned().unwrap_or_default();
    let moves_of = |p: &Json| -> Vec<String> {
        p["moves"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    if let Some(n) = part.way {
        return paths
            .get(n)
            .map(moves_of)
            .ok_or_else(|| format!("{} has {} ways, not {}", part.quest, paths.len(), n + 1));
    }
    let makes = |m: &[String], t: &str| {
        m.iter()
            .any(|l| l == t || l.strip_prefix(t).is_some_and(|r| r.starts_with(" (")))
    };
    let fits = |p: &Json| {
        let m = moves_of(p);
        part.through.iter().all(|t| makes(&m, t))
    };
    paths
        .iter()
        .filter(|p| p["end"] == "completed")
        .chain(paths.iter())
        .find(|p| fits(p))
        .map(moves_of)
        .ok_or_else(|| {
            // The moves there are from the stages named, so the author can see what to write.
            let mut near: Vec<String> = paths
                .iter()
                .flat_map(moves_of)
                .filter(|l| {
                    part.through.iter().any(|t| {
                        let stage = t.split(' ').next().unwrap_or(t);
                        l.split(' ').next() == Some(stage)
                    })
                })
                .collect();
            near.sort();
            near.dedup();
            // And what the planner found, when it found little.
            let ends: Vec<String> = paths
                .iter()
                .take(4)
                .map(|p| {
                    format!(
                        "{} ({})",
                        moves_of(p).join(", "),
                        p["end"].as_str().unwrap_or("")
                    )
                })
                .collect();
            let problems: Vec<&str> = ways["problems"]
                .as_array()
                .map(|a| a.iter().take(4).filter_map(Json::as_str).collect())
                .unwrap_or_default();
            format!(
                "no way through {} makes {} (moves there are: {}; {} ways: {}; problems: {})",
                part.quest,
                part.through.join(", "),
                near.join("; "),
                paths.len(),
                ends.join(" | "),
                problems.join(" | ")
            )
        })
}

fn parts(world: &mut World, f: &mut Filming) {
    stage_cues(world, f);
    let Some(part) = f.film.parts.get(f.part).cloned() else {
        finish(f);
        return;
    };
    if let Some(since) = f.waiting {
        if !hour_come(world, f, &part) {
            return;
        }
        let state = world
            .get_resource::<QuestBook>()
            .map_or(QuestState::Inactive, |b| b.state(&part.quest));
        match state {
            QuestState::Completed | QuestState::Failed => {
                f.note(format!("{} is already over: skipped", part.quest));
                next_part(f);
            }
            QuestState::Active => begin(world, f, &part, "it began by itself"),
            QuestState::Inactive if f.clock - since >= WAIT_START_SECS || f.part == 0 => {
                begin(world, f, &part, "started for the film")
            }
            QuestState::Inactive => {}
        }
        return;
    }
    let Some(run) = world.get_resource::<LiveRun>() else {
        f.fail(format!("{}: the live run is gone", part.quest));
        return;
    };
    if run.quest != part.quest {
        let other = run.quest.clone();
        f.fail(format!("another live run ({other}) took over"));
        return;
    }
    if let Some((kind, why)) = run.failure.clone() {
        f.fail(format!("{}: {kind}: {why}", part.quest));
        return;
    }
    if !run.playing {
        match run.ended.clone() {
            Some(end) => {
                f.note(format!("{}: {end}", part.quest));
                next_part(f);
            }
            None => f.fail(format!("{}: the live run was stopped", part.quest)),
        }
    }
}

/// Whether the part's `from_hour` has come: earlier, the clock is moved on to it once (a cue
/// says so, for a title) and the part waits [`HOUR_SETTLE_SECS`] for the world to catch up.
fn hour_come(world: &mut World, f: &mut Filming, part: &PartDef) -> bool {
    let Some(from) = part.from_hour else {
        return true;
    };
    if let Some((p, at)) = f.hour_for
        && p == f.part
    {
        return f.clock - at >= HOUR_SETTLE_SECS;
    }
    let Some(ahead) = world
        .get_resource::<engine_world::GameClock>()
        .map(|c| c.hours_until(from))
    else {
        return true;
    };
    f.hour_for = Some((f.part, f.clock));
    if ahead < 0.02 || ahead > 12.0 {
        return true;
    }
    crate::quest_world::wait_hours(world, ahead);
    let at = clock_text(from);
    f.note(format!(
        "part {}: the clock moved on {ahead:.1} h to {at} (from_hour)",
        f.part + 1
    ));
    f.cue("time", &at, &part.quest);
    false
}

fn next_part(f: &mut Filming) {
    f.part += 1;
    f.waiting = Some(f.clock);
    if f.part >= f.film.parts.len() {
        finish(f);
    }
}

fn finish(f: &mut Filming) {
    if !f.playing {
        return;
    }
    f.playing = false;
    f.ended = true;
    f.ended_at = Some(f.clock);
    f.cue("end", "", "");
    let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
    for s in &f.shots {
        *by.entry(s.idiom).or_default() += 1;
    }
    let by: Vec<String> = by.iter().map(|(k, n)| format!("{k} {n}")).collect();
    let n = f.film.parts.len();
    let parts = if f.began_at > 0 {
        format!("parts {} to {n} of {n}", f.began_at + 1)
    } else {
        format!("{n} parts")
    };
    f.note(format!(
        "the end: {parts}, {} shots ({})",
        f.shots.len(),
        by.join(", ")
    ));
}

fn begin(world: &mut World, f: &mut Filming, part: &PartDef, how: &str) {
    let speed = part.speed.unwrap_or(f.film.speed);
    let moves = match way(world, part) {
        Ok(m) => m,
        Err(e) => {
            f.fail(e);
            return;
        }
    };
    if let Err(e) = crate::live::start(world, &part.quest, moves.clone(), speed, false) {
        f.fail(format!("{}: {e}", part.quest));
        return;
    }
    f.waiting = None;
    f.note(format!(
        "part {}: {} ({how}), {} moves: {}",
        f.part + 1,
        part.quest,
        moves.len(),
        moves.join(", ")
    ));
    let title = if part.title.is_empty() {
        part.quest.clone()
    } else {
        part.title.clone()
    };
    f.cue("part", &title, &part.quest);
}

/// Stages begun since the last frame: cues, and the moments they bring.
fn stage_cues(world: &mut World, f: &mut Filming) {
    let quests: Vec<String> = f.film.parts.iter().map(|p| p.quest.clone()).collect();
    for q in quests {
        let (_, active, _) = crate::quest_play::where_now(world, &q);
        let before = f.dir.stages.get(&q).cloned().unwrap_or_default();
        for s in active.iter().filter(|s| !before.contains(s)) {
            f.cue("stage", s, &q);
            let key = format!("{q}.{s}");
            let hit = f
                .film
                .moments
                .iter()
                .position(|m| m.on.stage.as_deref() == Some(key.as_str()));
            if let Some(i) = hit {
                fire(f, i);
            }
        }
        f.dir.stages.insert(q, active);
    }
}

fn fire(f: &mut Filming, i: usize) {
    if !f.dir.fired.insert(i) {
        return;
    }
    let m = f.film.moments[i].clone();
    let secs = if m.secs > 0.0 { m.secs } else { 3.0 };
    f.dir.moment = Some((i, f.clock + secs));
    f.cue("moment", &m.name, "");
    f.note(format!("moment: {}", m.name));
}

/// Moments heard or said since the last frame.
fn listen(world: &mut World, f: &mut Filming) {
    if let Some(sw) = world.get_resource::<StoryWorld>()
        && sw.happened.len() != f.dir.happened.len()
    {
        let new: Vec<String> = sw
            .happened
            .iter()
            .filter(|h| !f.dir.happened.contains(*h))
            .cloned()
            .collect();
        for h in new {
            let mut parts = h.split('\u{1}');
            let kind = parts.next().unwrap_or("");
            let rest: Vec<&str> = parts.collect();
            let hit = f.film.moments.iter().position(|m| {
                m.on.heard.as_deref() == Some(kind)
                    && m.on
                        .who
                        .as_ref()
                        .is_none_or(|w| rest.iter().any(|r| r == w))
            });
            f.dir.happened.insert(h);
            if let Some(i) = hit {
                fire(f, i);
            }
        }
    }
    let lines: Vec<(u64, Vec<(String, String)>)> = world
        .get_resource::<StoryRuns>()
        .map(|r| {
            r.runs
                .iter()
                .filter(|r| !r.done)
                .map(|r| {
                    (
                        r.id,
                        r.lines
                            .iter()
                            .map(|l| (l.speaker.clone(), l.text.clone()))
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    for (id, said) in lines {
        let seen = f
            .dir
            .said_seen
            .get(&id)
            .copied()
            .unwrap_or(0)
            .min(said.len());
        for (who, text) in &said[seen..] {
            let hit = f.film.moments.iter().position(|m| {
                m.on.said
                    .as_ref()
                    .is_some_and(|s| text.contains(s.as_str()))
                    && m.on.who.as_ref().is_none_or(|w| w == who)
            });
            if let Some(i) = hit {
                fire(f, i);
            }
        }
        f.dir.said_seen.insert(id, said.len());
    }
}

// ------------------------------------------------------------------------------- the director

fn direct(world: &mut World, f: &mut Filming, dt: f64) {
    let Some(me_e) = player(world) else {
        return;
    };
    let Some(me) = stand(world, me_e) else {
        return;
    };
    track(world, &mut f.dir, me_e, me, dt);
    if f.playing {
        listen(world, f);
    }
    let d = f.film.director.clone();
    let now = f.clock;
    let want = choose(world, f, me);
    let why = match &f.dir.shot {
        None => Some(want.why.clone()),
        Some(s) => {
            let held = now - s.since;
            if s.lost || f.dir.jumped {
                Some(if f.dir.jumped {
                    format!("{} (the player was put there)", want.why)
                } else if s.want.idiom == "let_go" {
                    format!("{} (they went unseen)", want.why)
                } else {
                    format!("{} ({} is gone)", want.why, s.want.who)
                })
            } else if !s.want.same(&want)
                && (held >= d.min_shot
                    || want.idiom == "moment"
                    || (rank(want.idiom) > rank(s.want.idiom) && held >= RISE_SECS))
            {
                Some(want.why.clone())
            } else if f
                .dir
                .blocked_since
                .is_some_and(|b| now - b >= d.activate_after)
                && held >= d.activate_after
            {
                let hidden = if s.want.who.is_empty() {
                    &s.want.with
                } else {
                    &s.want.who
                };
                Some(format!("{}: {hidden} was hidden", want.why))
            } else if s.want.idiom == "travel" && held >= TRAVEL_SWAP_SECS {
                Some("walking on: the other way round".into())
            } else {
                None
            }
        }
    };
    f.dir.jumped = false;
    match why {
        Some(why) => {
            let swap = f
                .dir
                .shot
                .as_ref()
                .is_some_and(|s| s.want.idiom == "travel" && want.idiom == "travel" && !s.lead);
            cut(world, f, Want { why, ..want }, swap, me_e, me);
        }
        None => follow(world, f, me_e, me, dt),
    }
    check_blocked(world, f, me_e);
    place_view(world, f);
}

/// How much an idiom matters: a more wanted one cuts in after [`RISE_SECS`] instead of
/// waiting out the shot (a conversation beginning while the player walks).
pub fn rank(idiom: &str) -> u8 {
    match idiom {
        "moment" => 5,
        "talk" | "scene" => 4,
        "fight" | "leave" | "let_go" => 3,
        "establish" => 2,
        _ => 1,
    }
}

/// The player's heading and pace, from how they move (else where they face).
fn track(world: &mut World, dir: &mut Director, me_e: Entity, me: DVec3, dt: f64) {
    if let Some(last) = dir.last_me {
        let v = (me - last).with_y(0.0);
        let mps = v.length() / dt;
        if mps > JUMP_MPS {
            dir.jumped = true;
            dir.speed = 0.0;
        } else {
            let k = 1.0 - (-dt / 0.4).exp();
            dir.speed += (mps - dir.speed) * k;
            if v.length() > 1e-4 {
                let h = (dir.heading + (v.normalize() - dir.heading) * (1.0 - (-dt / 0.6).exp()))
                    .with_y(0.0);
                dir.heading = h.normalize_or_zero();
            }
        }
    }
    if dir.heading.length_squared() < 0.5 {
        dir.heading = facing(world, me_e);
    }
    dir.last_me = Some(me);
}

/// Where someone faces, flat.
fn facing(world: &World, e: Entity) -> DVec3 {
    let rot = crate::cutscene::world_pose(world, e)
        .map_or(engine_core::math::Quat::IDENTITY, |t| t.rotation);
    let f = (rot * -Vec3::Z).as_dvec3().with_y(0.0);
    if f.length_squared() < 1e-6 {
        DVec3::NEG_Z
    } else {
        f.normalize()
    }
}

/// Where someone stands: their feet (a capsule stand-in, as the editor's are, and a body with
/// a character controller, as the game's player is, are centred on their position; anyone
/// else stands on theirs).
fn stand(world: &World, e: Entity) -> Option<DVec3> {
    crate::quest_world::feet_of(world, e)
}

/// A capsule stand-in's radius and height (between its caps).
fn capsule(world: &World, e: Entity) -> Option<(f64, f64)> {
    use engine_render::{MeshRef, MeshRenderer, Shape};
    match world.get::<MeshRenderer>(e) {
        Some(MeshRenderer {
            mesh: MeshRef::Shape(Shape::Capsule { radius, height, .. }),
            ..
        }) => Some((*radius as f64, *height as f64)),
        _ => None,
    }
}

fn ent(world: &mut World, who: &str, me_e: Entity) -> Option<Entity> {
    if who == PLAYER {
        Some(me_e)
    } else {
        named(world, who)
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (b - a).with_y(0.0).length()
}

fn flat_dir(from: DVec3, to: DVec3) -> Option<DVec3> {
    let d = (to - from).with_y(0.0);
    (d.length() > 0.05).then(|| d.normalize())
}

/// Left of a flat direction.
fn left(d: DVec3) -> DVec3 {
    DVec3::new(-d.z, 0.0, d.x)
}

fn rot_y(v: DVec3, deg: f64) -> DVec3 {
    DQuat::from_rotation_y(deg.to_radians()) * v
}

fn picks(at: DVec3) -> Vec<DVec3> {
    PICKS.iter().map(|h| at + DVec3::Y * *h).collect()
}

/// What to film now, most wanted first: a moment, a conversation, a fight, people leaving, a
/// new place, the player walking or standing.
fn choose(world: &mut World, f: &mut Filming, me: DVec3) -> Want {
    let now = f.clock;
    // A moment the film asks for.
    if let Some((i, until)) = f.dir.moment {
        if now < until {
            let m = &f.film.moments[i];
            let who = m
                .shot
                .who
                .clone()
                .or_else(|| m.shot.place.clone())
                .unwrap_or_else(|| PLAYER.into());
            return Want {
                idiom: "moment",
                who,
                with: if m.shot.kind == "wide" { "wide" } else { "on" }.into(),
                run: 0,
                why: format!("moment: {}", m.name),
            };
        }
        f.dir.moment = None;
    }
    // A conversation: its two-shot, then whoever speaks over the other's shoulder.
    let talk = world.get_resource::<StoryRuns>().and_then(|r| {
        r.current().map(|c| {
            (
                c.id,
                c.scene,
                c.owner.clone(),
                c.speaker.clone(),
                c.waiting.clone(),
            )
        })
    });
    if let Some((id, scene, owner, speaker, waiting)) = talk {
        let picking = waiting == "options" || waiting == "spots";
        let other = if owner.is_empty() {
            speaker.clone()
        } else {
            owner.clone()
        };
        let other_e = (!other.is_empty()).then(|| named(world, &other)).flatten();
        let near = other_e
            .and_then(|e| pos_of(world, e))
            .is_some_and(|o| flat(me, o) <= TALK_NEAR_M);
        if near {
            let began = *f.dir.talk_began.entry(id).or_insert(now);
            let idiom = if scene { "scene" } else { "talk" };
            if now - began < OPEN_SECS {
                return Want {
                    idiom,
                    who: String::new(),
                    with: other,
                    run: id,
                    why: format!("{idiom} with {owner}: both in the shot"),
                };
            }
            let who = if picking || speaker.is_empty() {
                PLAYER.to_string()
            } else {
                speaker.clone()
            };
            let why = if picking {
                "the player picks what to say".to_string()
            } else {
                format!("{speaker} speaks")
            };
            // Whoever speaks must be someone there (a line from off is the other's).
            let who = if who != PLAYER && named(world, &who).is_none() {
                other.clone()
            } else {
                who
            };
            return Want {
                idiom,
                who,
                with: other,
                run: id,
                why,
            };
        }
    }
    // A fight: the live run going for someone to kill.
    let fight = world
        .get_resource::<LiveRun>()
        .filter(|r| r.playing)
        .and_then(|r| r.doing_what(world));
    if let Some((what, whom)) = fight
        && matches!(what, "fight" | "kill" | "wait_dead")
        && let Some(e) = named(world, &whom)
        && pos_of(world, e).is_some_and(|p| flat(me, p) <= FIGHT_NEAR_M)
    {
        return Want {
            idiom: "fight",
            who: whom.clone(),
            with: PLAYER.into(),
            run: 0,
            why: format!("going for {whom}"),
        };
    }
    // People leaving (one leave step's people together): watched for a moment, then let go.
    let leavers: Vec<(String, String)> = world
        .get_resource::<StoryWorld>()
        .map(|w| {
            w.leaving
                .iter()
                .map(|l| (l.name.clone(), l.who.clone()))
                .collect()
        })
        .unwrap_or_default();
    f.dir
        .watched
        .retain(|k, _| leavers.iter().any(|(n, _)| n == k));
    let mut near = None;
    for (group, who) in leavers {
        if let Some(e) = named(world, &who)
            && pos_of(world, e).is_some_and(|p| flat(me, p) <= LEAVE_NEAR_M)
        {
            near = Some((group, who));
            break;
        }
    }
    if let Some((group, who)) = near {
        let watched = f
            .dir
            .watched
            .get(&group)
            .is_some_and(|t| now - t >= LEAVE_WATCH_SECS);
        return if watched {
            Want {
                idiom: "let_go",
                who: PLAYER.into(),
                with: group,
                run: 0,
                why: format!("letting {who} go unseen"),
            }
        } else {
            Want {
                idiom: "leave",
                who: who.clone(),
                with: group,
                run: 0,
                why: format!("{who} leaves"),
            }
        };
    }
    // A new place: wide, with the player in it.
    let inside: Vec<String> = world
        .get_resource::<StoryWorld>()
        .map(|w| {
            w.inside
                .iter()
                .filter(|p| !p.contains('.'))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    for p in &inside {
        if !f.dir.inside.contains(p) && f.dir.established.insert(p.clone()) {
            f.dir.establishing = Some((p.clone(), now + f.film.director.establish_secs));
        }
    }
    f.dir.inside = inside;
    if let Some((place, until)) = f.dir.establishing.clone() {
        if now < until {
            return Want {
                idiom: "establish",
                who: place.clone(),
                with: String::new(),
                run: 0,
                why: format!("arriving at {place}"),
            };
        }
        f.dir.establishing = None;
    }
    if f.dir.speed > MOVING_MPS {
        Want {
            idiom: "travel",
            who: PLAYER.into(),
            with: String::new(),
            run: 0,
            why: "walking".into(),
        }
    } else {
        Want {
            idiom: "still",
            who: PLAYER.into(),
            with: String::new(),
            run: 0,
            why: "standing".into(),
        }
    }
}

/// The idiom's shot at `side` of the line and `yaw` degrees round its own place, taken as
/// `angle.take` says ([`Take`]; `None` when it can't be taken that way).
fn framing(
    world: &mut World,
    f: &Filming,
    want: &Want,
    angle: Angle,
    me_e: Entity,
    me: DVec3,
) -> Option<Frame> {
    let talk = matches!(want.idiom, "talk" | "scene");
    match angle.take {
        Take::Asked => {}
        Take::Over | Take::Single if talk => {}
        Take::Turned if matches!(want.idiom, "travel" | "still") => {}
        Take::High if !talk => {}
        _ => return None,
    }
    let mut fr = frame_of(world, f, want, angle, me_e, me)?;
    if angle.take == Take::High {
        fr.from += DVec3::Y * HIGH_M;
    }
    Some(fr)
}

/// [`framing`]'s shot before it is lifted.
fn frame_of(
    world: &mut World,
    f: &Filming,
    want: &Want,
    angle: Angle,
    me_e: Entity,
    me: DVec3,
) -> Option<Frame> {
    let Angle {
        side,
        yaw,
        lead,
        take,
    } = angle;
    let d = &f.film.director;
    let heading = f.dir.heading;
    let up = DVec3::Y;
    // Half the frame's width, as a tangent (for where people go across it).
    let tx = (f64::from(d.fov).to_radians() * 0.5).tan() * frame_aspect(world, f);
    match want.idiom {
        "talk" | "scene" => {
            let other_e = ent(world, &want.with, me_e)?;
            let o = stand(world, other_e)?;
            // On two floors (the player in the cellar under her, up in a gallery over her):
            // never both in one shot, nor over a shoulder through the floor.
            let apart = (me.y - o.y).abs() > FLOORS_M;
            // The line runs from the player to the other one, whoever speaks: the side kept
            // per conversation keeps every shot of it on one side of the line.
            let axis = flat_dir(me, o).unwrap_or(heading);
            let side_v = left(axis) * side;
            if want.who.is_empty() && take == Take::Asked {
                if apart {
                    return None;
                }
                let mid = (me + o) * 0.5;
                let gap = flat(me, o);
                // As far off as puts the two on the frame's thirds (the toric space's middle,
                // Lino and Christie): each a third of the frame's half from its middle.
                let half = (tx * THIRD).atan();
                let reach = (gap * 0.5 / half.tan()).max(2.0);
                let off = rot_y(side_v * reach, yaw * 0.5);
                let mut targets = picks(me);
                targets.extend(picks(o));
                return Some(Frame {
                    from: mid + off + up * 1.7,
                    at: mid + up * 1.25,
                    anchor: mid + up * 1.25,
                    targets,
                    ignore: vec![me_e, other_e],
                    marks: vec![
                        eyes_mark(world, me_e, me_e, me, Across::Spread(THIRD), THIRD, 1.0),
                        eyes_mark(world, me_e, other_e, o, Across::Spread(THIRD), THIRD, 1.0),
                    ],
                });
            }
            // Whoever speaks (a two-shot taken another way: the other one).
            let who = if want.who.is_empty() {
                &want.with
            } else {
                &want.who
            };
            let s_e = ent(world, who, me_e)?;
            let s = stand(world, s_e)?;
            let (l_e, l) = if s_e == me_e {
                (other_e, o)
            } else {
                (me_e, me)
            };
            let toward = flat_dir(l, s).unwrap_or(axis);
            let gap = flat(l, s);
            let over = !apart && gap <= OTS_M;
            let alone = match take {
                // Over the shoulder is how a speaker is asked for (a two-shot's fallback).
                Take::Over if !want.who.is_empty() || !over => return None,
                Take::Over => false,
                Take::Single => true,
                _ if !over => return None,
                _ => false,
            };
            if alone {
                // Too far apart for over the shoulder (a scene across a room), on two floors,
                // or no place over it: a medium shot of whoever speaks from the listener's
                // side of them, still on the line's side.
                let near = (gap * 0.45).clamp(2.2, 3.4);
                let off = rot_y(-toward * near + side_v * 0.9, yaw * 0.5);
                // On two floors, seen the way the other one sees them: from low when the other
                // is below, from high when above, so that their eyelines meet across the cut
                // (as far as the room lets the camera go).
                let eye = if apart {
                    (l.y - s.y).clamp(-EYELINE_M, EYELINE_M)
                } else {
                    0.0
                };
                // Looking toward the other one: the room in front of their face.
                let look = flat_dir(s, l).unwrap_or(-toward);
                return Some(Frame {
                    from: s + off + up * (1.7 + eye),
                    at: s + up * 1.4,
                    anchor: s + up * 1.4,
                    targets: picks(s),
                    ignore: vec![s_e, l_e],
                    marks: vec![eyes_mark(
                        world,
                        me_e,
                        s_e,
                        s,
                        Across::Facing(look, THIRD),
                        THIRD,
                        1.0,
                    )],
                });
            }
            // Behind the listener and to the side, just over their shoulder: where the speaker
            // is on one third and the listener's head out toward the other edge, seen apart as
            // far as that (the toric space, scripting-research.md §46). Else (too near to fit
            // the angle) behind the listener as before.
            let eye_m = crate::quest_sight::EYE_M;
            let alpha = (tx * THIRD).atan() + (tx * SHOULDER_X).atan();
            // The farther round the listener a place is tried, the nearer them (in a small
            // room the place behind them is often against a wall).
            let near = d.talk_m * SHOULDER_NEAR * (1.0 - yaw.abs() / 200.0).max(0.6);
            let off = toric_flat(l, s, alpha, near, side_v)
                .map(|c| DVec3::new(c.x - l.x, 0.0, c.z - l.z))
                .unwrap_or(-toward * d.talk_m + side_v * 1.15);
            let off = rot_y(off, yaw * 0.4);
            Some(Frame {
                from: l + off + up * (eye_m + 0.08),
                at: s + up * 1.45,
                anchor: s + up * 1.45,
                targets: picks(s),
                ignore: vec![s_e, l_e],
                marks: vec![
                    eyes_mark(world, me_e, s_e, s, Across::Spread(THIRD), THIRD, 1.0),
                    Mark {
                        what: format!("{}'s head", who_of(world, l_e, me_e)),
                        at: l + up * (eye_m + 0.05),
                        x: Across::Spread(SHOULDER_X),
                        y: 0.2,
                        weight: 0.35,
                    },
                ],
            })
        }
        "fight" => {
            let t_e = named(world, &want.who)?;
            let t = stand(world, t_e)?;
            let axis = flat_dir(me, t).unwrap_or(heading);
            // From behind the player and to the side, high enough to see over a fold's wall
            // what they go for; an animal is looked for low down.
            let off = rot_y(-axis * 3.4 + left(axis) * side * 2.2, yaw * 0.5);
            let mut targets = picks(me);
            // Each on a third, the player's eyes high, the one they go for lower (an animal
            // low down).
            let mut marks = vec![eyes_mark(
                world,
                me_e,
                me_e,
                me,
                Across::Spread(0.3),
                0.25,
                1.0,
            )];
            if capsule(world, t_e).is_some() {
                targets.extend(picks(t));
                marks.push(eyes_mark(
                    world,
                    me_e,
                    t_e,
                    t,
                    Across::Spread(0.3),
                    0.15,
                    0.8,
                ));
            } else {
                targets.extend(LOW_PICKS.iter().map(|h| t + up * *h));
                marks.push(Mark {
                    what: who_of(world, t_e, me_e),
                    at: t + up * 0.5,
                    x: Across::Spread(0.3),
                    y: -0.2,
                    weight: 0.8,
                });
            }
            Some(Frame {
                from: me + off + up * 2.5,
                at: t.lerp(me, 0.3) + up * 0.7,
                anchor: me + up * 1.5,
                targets,
                ignore: vec![me_e, t_e],
                marks,
            })
        }
        "establish" => {
            let c = crate::quest_do::where_of(world, "", &json!(want.who))?;
            let u = flat_dir(c, me).unwrap_or(-heading);
            // Behind the player, looking past them into the place: the player stands in the
            // lower third with the place beyond.
            let off = rot_y(u * 12.0 + left(u) * side * 5.0, yaw);
            let mut targets = picks(me);
            targets.push(c + up * 2.0);
            Some(Frame {
                from: me + off + up * 4.0,
                at: c.lerp(me, 0.4) + up * 1.0,
                anchor: me + up * 1.5,
                targets,
                ignore: vec![me_e],
                // The player on a lower third, the place above and beyond.
                marks: vec![
                    Mark {
                        what: "the player".into(),
                        at: me + up * 1.2,
                        x: Across::Spread(THIRD),
                        y: -THIRD,
                        weight: 1.0,
                    },
                    Mark {
                        what: "the place".into(),
                        at: c + up * 1.0,
                        x: Across::Free,
                        y: 0.1,
                        weight: 0.5,
                    },
                ],
            })
        }
        "leave" | "let_go" => {
            // Whoever of the leave step's people is still there (the subject first).
            let group: Vec<String> = world
                .get_resource::<StoryWorld>()
                .map(|w| {
                    w.leaving
                        .iter()
                        .filter(|l| l.name == want.with)
                        .map(|l| l.who.clone())
                        .collect()
                })
                .unwrap_or_default();
            let mut ordered = vec![want.who.clone()];
            ordered.extend(group);
            let (g_e, g) = ordered.iter().filter(|n| *n != PLAYER).find_map(|n| {
                let e = named(world, n)?;
                Some((e, stand(world, e)?))
            })?;
            let v = flat_dir(me, g).unwrap_or(heading);
            if want.idiom == "leave" {
                let off = rot_y(-v * 3.0 + left(v) * side * 1.0, yaw * 0.5);
                // The room ahead of them as they go.
                let going = facing(world, g_e);
                Some(Frame {
                    from: me + off + up * 2.1,
                    at: g + up * 1.2,
                    anchor: me + up * 1.5,
                    targets: picks(g),
                    ignore: vec![me_e, g_e],
                    marks: vec![eyes_mark(
                        world,
                        me_e,
                        g_e,
                        g,
                        Across::Facing(going, THIRD),
                        0.2,
                        1.0,
                    )],
                })
            } else {
                // From between the player and them, looking back at the player: they are
                // behind the camera, so they can go unseen.
                let off = rot_y(v * 2.8 + left(v) * side * 0.8, yaw * 0.3);
                let looking = facing(world, me_e);
                Some(Frame {
                    from: me + off + up * 1.7,
                    at: me + up * 1.35,
                    anchor: me + up * 1.35,
                    targets: picks(me),
                    ignore: vec![me_e],
                    marks: vec![eyes_mark(
                        world,
                        me_e,
                        me_e,
                        me,
                        Across::Facing(looking, THIRD),
                        THIRD,
                        1.0,
                    )],
                })
            }
        }
        "travel" => {
            let h = heading;
            // Turned round: led instead of followed (and the other way).
            let lead = lead != (take == Take::Turned);
            let (from, at) = if lead {
                (
                    me + rot_y(h * 5.0 + left(h) * side * 1.4, yaw) + up * 1.9,
                    me + up * 1.3,
                )
            } else {
                (
                    me + rot_y(-h * d.travel_m + left(h) * side * 0.8, yaw) + up * 2.6,
                    me + h * 3.0 + up * 1.2,
                )
            };
            // Led: eyes on the upper third, the room ahead of the walk. Followed: lower, with
            // the way ahead over them.
            let y = if lead { THIRD } else { -0.2 };
            Some(Frame {
                from,
                at,
                anchor: me + up * 1.5,
                targets: picks(me),
                ignore: vec![me_e],
                marks: vec![eyes_mark(
                    world,
                    me_e,
                    me_e,
                    me,
                    Across::Facing(h, THIRD),
                    y,
                    1.0,
                )],
            })
        }
        "moment" => {
            let t_e = if want.who == PLAYER {
                Some(me_e)
            } else {
                named(world, &want.who)
            };
            let t = match t_e {
                Some(e) => stand(world, e)?,
                None => crate::quest_do::where_of(world, "", &json!(want.who))?,
            };
            let v = flat_dir(t, me).unwrap_or(-heading);
            let ignore: Vec<Entity> = t_e.into_iter().chain([me_e]).collect();
            if want.with == "wide" {
                let r = world
                    .get_resource::<StoryWorld>()
                    .and_then(|w| w.place(&want.who).map(|p| p.radius_m()))
                    .unwrap_or(8.0)
                    .min(30.0);
                let off = rot_y(v * (r * 0.9 + 8.0) + left(v) * side * 3.0, yaw);
                let high = up * (r * 0.35 + 5.0);
                Some(Frame {
                    from: t + off + high,
                    at: t + up * 1.5,
                    // Over the place, as high as the camera: a wide shot of a house is from
                    // outside it, not kept in the room at its middle.
                    anchor: t + high,
                    targets: vec![t + up * 1.5, t + up * 3.0],
                    ignore,
                    marks: Vec::new(),
                })
            } else {
                let off = rot_y(v * 4.0 + left(v) * side * 1.2, yaw);
                let marks = match t_e {
                    Some(e) => vec![eyes_mark(
                        world,
                        me_e,
                        e,
                        t,
                        Across::Facing(facing(world, e), THIRD),
                        THIRD,
                        1.0,
                    )],
                    None => Vec::new(),
                };
                Some(Frame {
                    from: t + off + up * 2.0,
                    at: t + up * 1.3,
                    anchor: t + up * 1.3,
                    targets: picks(t),
                    ignore,
                    marks,
                })
            }
        }
        // Standing: from in front, a little to the side (turned round: from behind).
        _ => {
            let looking = facing(world, me_e);
            let fwd = looking * if take == Take::Turned { -1.0 } else { 1.0 };
            let off = rot_y(fwd * 3.6 + left(fwd) * side * 1.3, yaw);
            Some(Frame {
                from: me + off + up * 1.8,
                at: me + up * 1.3,
                anchor: me + up * 1.3,
                targets: picks(me),
                ignore: vec![me_e],
                marks: vec![eyes_mark(
                    world,
                    me_e,
                    me_e,
                    me,
                    Across::Facing(looking, THIRD),
                    THIRD,
                    1.0,
                )],
            })
        }
    }
}

/// Someone's eyes (feet `feet`) put `x` across and `y` up the frame.
fn eyes_mark(
    world: &World,
    me_e: Entity,
    e: Entity,
    feet: DVec3,
    x: Across,
    y: f64,
    weight: f64,
) -> Mark {
    Mark {
        what: format!("{}'s eyes", who_of(world, e, me_e)),
        at: feet + DVec3::Y * crate::quest_sight::EYE_M,
        x,
        y,
        weight,
    }
}

/// Someone's name for the shot list ("the player" for the player).
fn who_of(world: &World, e: Entity, me_e: Entity) -> String {
    if e == me_e {
        return "the player".into();
    }
    world
        .get::<Name>(e)
        .map_or_else(|| "someone".into(), |n| n.as_str().to_string())
}

/// The film's frame, width over height: the host's, else the game window's, else 16:9.
fn frame_aspect(world: &World, f: &Filming) -> f64 {
    f.aspect
        .or_else(|| {
            world
                .get_resource::<engine_core::prelude::Window>()
                .map(|w| f64::from(w.aspect()))
        })
        .filter(|a| a.is_finite() && *a > 0.2)
        .unwrap_or(ASPECT)
}

/// How much of what a shot must show it shows: targets in the frame, with rays to them past
/// walls and anyone else's body, and a ray from the subject back to the camera, so that the
/// camera isn't inside a wall.
fn clear_part(world: &World, fr: &Frame, bodies: &[Body], fov_deg: f64) -> f64 {
    if fr.targets.is_empty() {
        return 1.0;
    }
    let rot = Transform::from_translation(fr.from)
        .looking_at(fr.at, Vec3::Y)
        .rotation;
    let cam = (fr.from, rot, fov_deg.to_radians());
    let seen = fr
        .targets
        .iter()
        .filter(|t| {
            crate::quest_sight::in_view(cam, **t)
                && crate::quest_sight::clear(world, fr.from, **t, &fr.ignore)
                && !bodies.iter().any(|b| {
                    !fr.ignore.contains(&b.e) && seg_dist(fr.from, **t, b.a, b.b) < b.r * 0.9
                })
        })
        .count();
    let back =
        crate::quest_sight::clear(world, fr.targets[fr.targets.len() / 2], fr.from, &fr.ignore);
    seen as f64 / fr.targets.len() as f64 * if back { 1.0 } else { 0.3 }
}

/// Whether a camera at `from` would be inside or against someone in the shot (within 0.7 m of
/// their body, feet to head): the listener a medium shot looks past, the player.
fn inside_someone(world: &World, from: DVec3, people: &[Entity], bodies: &[Body]) -> bool {
    let body = bodies
        .iter()
        .any(|b| seg_dist(from, from, b.a, b.b) < b.r + 0.4);
    body || people.iter().filter_map(|e| stand(world, *e)).any(|feet| {
        let y = from.y.clamp(feet.y, feet.y + 1.9);
        from.distance(DVec3::new(feet.x, y, feet.z)) < 0.7
    })
}

/// The capsule bodies within [`BODIES_NEAR_M`] of `near` (anyone else in a shot, as well as
/// its people: a camera mustn't stand in a crowd's bodies or look through them).
fn bodies(world: &mut World, near: DVec3) -> Vec<Body> {
    use engine_render::{MeshRef, MeshRenderer, Shape};
    let caps: Vec<(Entity, f64, f64)> = world
        .query::<(Entity, &MeshRenderer)>()
        .iter(world)
        .filter_map(|(e, m)| match &m.mesh {
            MeshRef::Shape(Shape::Capsule { radius, height, .. }) => {
                Some((e, *radius as f64, *height as f64))
            }
            _ => None,
        })
        .collect();
    let mut out: Vec<Body> = caps
        .into_iter()
        .filter_map(|(e, r, h)| {
            let pose = crate::cutscene::world_pose(world, e)?;
            if pose.translation.distance(near) > BODIES_NEAR_M {
                return None;
            }
            let s = pose.scale.y as f64;
            let half = (pose.rotation * Vec3::Y).as_dvec3() * (h * 0.5 * s);
            Some(Body {
                e,
                a: pose.translation - half,
                b: pose.translation + half,
                r: r * s,
            })
        })
        .collect();
    // People whose body is made of parts (NPC AI's fighters and animals, generated models):
    // as tall and as wide as their parts reach, standing on their position.
    let people: Vec<Entity> = world
        .query_filtered::<(Entity, Option<&crate::quest_do::QuestSpawned>), (
            With<Children>,
            Or<(
                With<crate::quest_world::Talk>,
                With<crate::quest_do::QuestSpawned>,
            )>,
        )>()
        .iter(world)
        .filter(|(_, q)| !q.is_some_and(|q| q.prop))
        .map(|(e, _)| e)
        .collect();
    for e in people {
        if capsule(world, e).is_some() {
            continue;
        }
        let Some(feet) = pos_of(world, e) else {
            continue;
        };
        if feet.distance(near) > BODIES_NEAR_M {
            continue;
        }
        if let Some((h, r)) = parts_size(world, e, feet) {
            out.push(Body {
                e,
                a: feet + DVec3::Y * r.min(h * 0.5),
                b: feet + DVec3::Y * (h - r).max(h * 0.5),
                r,
            });
        }
    }
    out
}

/// How tall and how wide (from the middle) a body made of parts is: the highest and the
/// farthest of its parts (two levels down) from where it stands, with a hand's margin.
pub(crate) fn parts_size(world: &World, e: Entity, feet: DVec3) -> Option<(f64, f64)> {
    use engine_core::prelude::GlobalTransform;
    let (mut top, mut wide, mut any) = (0.0_f64, 0.0_f64, false);
    let mut stack: Vec<(Entity, u32)> = vec![(e, 0)];
    while let Some((x, depth)) = stack.pop() {
        if x != e
            && let Some(g) = world.get::<GlobalTransform>(x)
        {
            let p = g.0.translation;
            top = top.max(p.y - feet.y);
            wide = wide.max(flat(feet, p));
            any = true;
        }
        if depth < 2
            && let Some(c) = world.get::<Children>(x)
        {
            stack.extend(c.iter().map(|c| (c, depth + 1)));
        }
    }
    (any && top > 0.1).then(|| ((top + 0.2).clamp(0.4, 2.4), (wide + 0.12).clamp(0.25, 0.55)))
}

/// The least distance between segments `p1`-`q1` and `p2`-`q2` (Ericson, Real-Time Collision
/// Detection, 5.1.9).
fn seg_dist(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> f64 {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.length_squared();
    let e = d2.length_squared();
    let f = d2.dot(r);
    const TINY: f64 = 1e-9;
    let (s, t) = if a <= TINY && e <= TINY {
        (0.0, 0.0)
    } else if a <= TINY {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= TINY {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let s = if denom > TINY {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let t = (b * s + f) / e;
            if t < 0.0 {
                ((-c / a).clamp(0.0, 1.0), 0.0)
            } else if t > 1.0 {
                (((b - c) / a).clamp(0.0, 1.0), 1.0)
            } else {
                (s, t)
            }
        }
    };
    ((p1 + d1 * s) - (p2 + d2 * t)).length()
}

/// A cut: the clearest place for the wanted shot, nearest its own.
fn cut(world: &mut World, f: &mut Filming, want: Want, swap: bool, me_e: Entity, me: DVec3) {
    let talk = matches!(want.idiom, "talk" | "scene");
    let line = talk.then(|| f.dir.sides.get(&want.run).copied()).flatten();
    let last_side = f.dir.shot.as_ref().map_or(1.0, |s| s.side);
    let bodies = bodies(world, me);
    let fov = f64::from(f.film.director.fov);
    let aspect = frame_aspect(world, f);
    let mut best: Option<Candidate> = None;
    // Whether the shot as asked could be framed at all (people too far apart for over the
    // shoulder, or on two floors, can't), and had a place that fits.
    let (mut asked_framed, mut asked_fits) = (false, false);
    for take in Take::ALL {
        for side in [1.0, -1.0] {
            for yaw in YAWS {
                let angle = Angle {
                    side,
                    yaw,
                    lead: swap,
                    take,
                };
                let Some(mut fr) = framing(world, f, &want, angle, me_e, me) else {
                    continue;
                };
                // In the subject's room and in front of the walls (scripting-research.md §43).
                let fit = crate::camera_fit::fit(world, fr.anchor, fr.from, &fr.ignore);
                // Moved in: a wider lens keeps the subject the size it was wanted (§45).
                let want_m = fr.from.distance(fr.at);
                let got_m = fit.from.distance(fr.at);
                let lens = lens_for(fov, want_m, got_m);
                let kept = framing_kept(fov, lens, want_m, got_m);
                fr.from = fit.from;
                // Turned (and tilted) to put its people where they go in the frame (§46).
                let (at, placed, miss) = aim(&fr, lens, aspect);
                fr.at = at;
                let clear = clear_part(world, &fr, &bodies, lens);
                let mut score = clear * 10.0
                    - yaw.abs() / 90.0
                    - PULL_COST * 0.5 * (fit.pulled + (1.0 - kept))
                    - take.cost()
                    - COMPOSE_COST * miss.min(1.0);
                // The same subject from nearly the same place and size again: a jump cut.
                let again = f
                    .dir
                    .shot
                    .as_ref()
                    .and_then(|p| recut(p.from, p.anchor, p.fov, fr.from, fr.anchor, lens));
                if jumps(again) {
                    score -= JUMP_COST;
                }
                if !fit.fits {
                    score -= NO_FIT_COST;
                }
                if take == Take::Asked {
                    asked_framed = true;
                    asked_fits |= fit.fits;
                }
                if inside_someone(world, fr.from, &fr.ignore, &bodies) {
                    score -= 8.0;
                }
                match line {
                    // Crossing the line only when nothing on this side shows them.
                    Some(k) if k != side => score -= 6.0,
                    Some(_) => {}
                    // A new conversation: the side nearest where the camera was.
                    None if talk => {
                        if let Some(s) = &f.dir.shot {
                            score -= s.from.distance(fr.from) * 0.02;
                        }
                    }
                    None if side != last_side => score -= 0.5,
                    None => {}
                }
                if best.as_ref().is_none_or(|b| score > b.score) {
                    best = Some(Candidate {
                        score,
                        side,
                        yaw,
                        take,
                        lens,
                        fr,
                        fit,
                        clear,
                        placed,
                        again,
                    });
                }
            }
        }
    }
    let Some(Candidate {
        side,
        yaw,
        take,
        lens,
        mut fr,
        fit,
        clear,
        placed,
        again,
        ..
    }) = best
    else {
        // Nobody to film: the player standing.
        if want.idiom != "still" {
            let still = Want {
                idiom: "still",
                who: PLAYER.into(),
                why: format!("{} (not there)", want.why),
                ..Default::default()
            };
            cut(world, f, still, false, me_e, me);
        }
        return;
    };
    if talk {
        if let Some(k) = line
            && k != side
        {
            f.note(format!(
                "crossed the line in conversation {}: nothing on its side was clear",
                want.run
            ));
        }
        f.dir.sides.insert(want.run, side);
    }
    if !fit.fits {
        let p = fr.from;
        f.note(format!(
            "no place fits the camera for the {} shot{}: the nearest one taken, {} at \
             [{:.1}, {:.1}, {:.1}]",
            want.idiom,
            if want.who.is_empty() {
                String::new()
            } else {
                format!(" of {}", want.who)
            },
            fit.why,
            p.x,
            p.y,
            p.z
        ));
    }
    // Taken another way than asked: why, in the shot's why and (once a conversation, for
    // two floors) the log.
    let mut want = want;
    if take != Take::Asked {
        let apart = talk && floors_apart(world, &want, me_e, me);
        let because = if apart {
            "on two floors"
        } else if !asked_framed {
            "too far apart for over the shoulder"
        } else if !asked_fits {
            "no place for the shot asked"
        } else {
            "it shows more"
        };
        if apart && f.dir.apart.insert(want.run) {
            f.note(format!(
                "{} and the player are on two floors: each filmed alone, in their own room",
                want.with
            ));
        } else if !apart && asked_framed && !asked_fits {
            f.note(format!(
                "no place for the {} shot{} as asked: taken {} instead",
                want.idiom,
                if want.who.is_empty() {
                    String::new()
                } else {
                    format!(" of {}", want.who)
                },
                take.words()
            ));
        }
        want.why = format!("{} ({}: {because})", want.why, take.words());
    }
    // A camera that would stand where it looks has no way to look: back from there toward
    // where it was wanted.
    if fr.from.distance(fr.at) < MIN_LOOK_M {
        let away = (fr.from - fr.anchor).normalize_or(DVec3::Y);
        fr.from = fr.at + away * MIN_LOOK_M;
    }
    f.shots.push(ShotLog {
        t: f.clock,
        part: f.part,
        idiom: want.idiom,
        who: want.who.clone(),
        why: want.why.clone(),
        run: want.run,
        side: if side > 0.0 { 1 } else { -1 },
        from: fr.from.to_array(),
        at: fr.at.to_array(),
        room: fit.room.clone(),
        pulled: (fit.pulled * 100.0).round() / 100.0,
        take: take.name(),
        fov: (lens * 10.0).round() / 10.0,
        fits: fit.fits,
        anchor: fr.anchor.to_array(),
        feet: me.to_array(),
        placed: placed.clone(),
        recut: again,
    });
    if jumps(again) {
        f.note(format!(
            "a jump cut to the {} shot{}: nothing else showed them (turned {:.0}°, {:.2}× the size)",
            want.idiom,
            if want.who.is_empty() {
                String::new()
            } else {
                format!(" of {}", want.who)
            },
            again.map_or(0.0, |a| a[0]),
            again.map_or(1.0, |a| a[1]),
        ));
    }
    if f.shots.len() > 2000 {
        f.shots.remove(0);
    }
    f.version += 1;
    f.dir.blocked_since = None;
    if want.idiom == "leave" {
        f.dir.watched.entry(want.with.clone()).or_insert(f.clock);
    }
    f.dir.shot = Some(Shot {
        want,
        since: f.clock,
        side,
        yaw,
        lead: swap,
        from: fr.from,
        at: fr.at,
        room: fit.room,
        pulled: fit.pulled,
        clear,
        lost: false,
        take,
        fov: lens,
        fits: fit.fits,
        anchor: fr.anchor,
        feet: me,
        placed,
        recut: again,
    });
}

/// One place a shot may be taken from, as [`cut`] scores it.
struct Candidate {
    score: f64,
    side: f64,
    yaw: f64,
    take: Take,
    lens: f64,
    fr: Frame,
    fit: Fit,
    clear: f64,
    placed: Vec<Placed>,
    again: Option<[f64; 2]>,
}

/// The player and the other one of a conversation `want` stand on two floors ([`FLOORS_M`]).
fn floors_apart(world: &mut World, want: &Want, me_e: Entity, me: DVec3) -> bool {
    ent(world, &want.with, me_e)
        .and_then(|e| stand(world, e))
        .is_some_and(|o| (me.y - o.y).abs() > FLOORS_M)
}

/// Within a shot: the camera follows its subject smoothly.
fn follow(world: &mut World, f: &mut Filming, me_e: Entity, me: DVec3, dt: f64) {
    let Some(s) = f.dir.shot.clone() else {
        return;
    };
    match framing(world, f, &s.want, s.angle(), me_e, me) {
        Some(fr) => {
            let tau = match s.want.idiom {
                "travel" => 0.7,
                "talk" | "scene" => 0.35,
                _ => 0.5,
            };
            let k = 1.0 - (-dt / tau).exp();
            let fit = crate::camera_fit::fit(world, fr.anchor, fr.from, &fr.ignore);
            let mut from = s.from + (fit.from - s.from) * k;
            // Easing over mustn't take it through a wall or out of the room: then straight to
            // where it fits.
            if !crate::camera_fit::still_fits(world, fr.anchor, from, &fit.room, &fr.ignore) {
                from = fit.from;
            }
            // Turned to keep its people where they go, from where it now is.
            let aspect = frame_aspect(world, f);
            // (As far off as the idiom's own point is from where the camera now stands, as a
            // cut aims, so that the lens below is worked out alike.)
            let composed = Frame {
                from,
                at: fr.at,
                anchor: fr.anchor,
                targets: Vec::new(),
                ignore: Vec::new(),
                marks: fr.marks.clone(),
            };
            let (aimed, mut placed, _) = aim(&composed, s.fov, aspect);
            let at = s.at + (aimed - s.at) * k;
            if from.distance(at) < MIN_LOOK_M {
                from = at + (from - fr.anchor).normalize_or(DVec3::Y) * MIN_LOOK_M;
            }
            // Where they are as the camera now looks (it eases toward where they go).
            let ty = (s.fov.to_radians() * 0.5).tan();
            let look = (at - from).normalize_or(DVec3::NEG_Z);
            for (p, m) in placed.iter_mut().zip(&fr.marks) {
                let [x, y] = on_screen(from, look, ty * aspect, ty, m.at);
                p.got = [round2(x), round2(y)];
            }
            // The lens as wide as where it stands now needs (moved in as it follows).
            let lens = lens_for(
                f64::from(f.film.director.fov),
                fr.from.distance(fr.at),
                from.distance(at),
            );
            if let Some(shot) = f.dir.shot.as_mut() {
                shot.from = from;
                shot.at = at;
                shot.room = fit.room;
                shot.pulled = fit.pulled;
                shot.fits = fit.fits;
                shot.fov += (lens - shot.fov) * k;
                shot.anchor = fr.anchor;
                shot.feet = me;
                shot.placed = placed;
            }
        }
        None => {
            if let Some(shot) = f.dir.shot.as_mut() {
                shot.lost = true;
            }
        }
    }
}

/// Whether the shot still shows its subject (checked a few times a second).
fn check_blocked(world: &mut World, f: &mut Filming, me_e: Entity) {
    if f.clock < f.dir.next_check {
        return;
    }
    f.dir.next_check = f.clock + CHECK_EVERY;
    let Some(s) = f.dir.shot.clone() else {
        return;
    };
    let Some(me) = stand(world, me_e) else {
        return;
    };
    let Some(mut fr) = framing(world, f, &s.want, s.angle(), me_e, me) else {
        return;
    };
    fr.from = s.from;
    fr.at = s.at;
    let bodies = bodies(world, me);
    let clear = clear_part(world, &fr, &bodies, s.fov);
    if (clear < 0.5 && clear < s.clear - 0.01)
        || inside_someone(world, fr.from, &fr.ignore, &bodies)
    {
        f.dir.blocked_since.get_or_insert(f.clock);
    } else {
        f.dir.blocked_since = None;
    }
}

/// Puts the film's camera where the shot is (spawning it the first time).
fn place_view(world: &mut World, f: &mut Filming) {
    if !f.own_view {
        drop_view(world, f);
        return;
    }
    let Some(s) = &f.dir.shot else {
        return;
    };
    if s.from.distance(s.at) < 1e-6 {
        return;
    }
    let pose = Transform::from_translation(s.from).looking_at(s.at, Vec3::Y);
    let projection = Projection::Perspective {
        fov_y_deg: s.fov as f32,
        near: 0.05,
    };
    match f.view.filter(|v| world.get_entity(*v).is_ok()) {
        Some(v) => {
            if let Some(mut t) = world.get_mut::<Transform>(v) {
                *t = pose;
            }
            if let Some(mut c) = world.get_mut::<Camera>(v) {
                c.projection = projection;
                c.active = true;
            }
        }
        None => {
            // The game camera's exposure, so the film looks as the game does.
            let mut q = world.query_filtered::<&Camera, (Without<FilmView>, Without<ExtraView>)>();
            let exposure = q
                .iter(world)
                .filter(|c| c.active && c.order < VIEW_ORDER)
                .max_by_key(|c| c.order)
                .map(|c| c.exposure)
                .unwrap_or_default();
            let v = world
                .spawn((
                    Name::new("Film view"),
                    FilmView,
                    pose,
                    Camera {
                        projection,
                        exposure,
                        active: true,
                        order: VIEW_ORDER,
                    },
                ))
                .id();
            f.view = Some(v);
        }
    }
}

// ------------------------------------------------------------------------------- api

/// The film as text (the console's `film`).
pub fn text(s: &Json) -> String {
    let watching = s["watching"] == json!(true);
    if s["parts"].as_array().is_none_or(Vec::is_empty) && !watching {
        return "not filming (film <name> [speed]; films are in films/*.film)".into();
    }
    let parts = s["parts"].as_array().map_or(0, Vec::len);
    let mut out = if watching {
        format!(
            "watching what plays live: {}, {} shots",
            if s["playing"] == json!(true) {
                "filming"
            } else {
                "stopped"
            },
            s["shots"].as_array().map_or(0, Vec::len)
        )
    } else {
        format!(
            "{}: {}, part {} of {} ({}), {} shots",
            s["title"]
                .as_str()
                .filter(|t| !t.is_empty())
                .unwrap_or(s["film"].as_str().unwrap_or("")),
            if s["playing"] == json!(true) {
                "filming"
            } else if s["ended"] == json!(true) {
                "ended"
            } else {
                "stopped"
            },
            (s["part"].as_u64().unwrap_or(0) + 1).min(parts as u64),
            parts,
            s["quest"].as_str().unwrap_or(""),
            s["shots"].as_array().map_or(0, Vec::len)
        )
    };
    if let Some(sh) = s["shot"].as_object() {
        out += &format!(
            "\n  shot: {} on {} ({})",
            sh["idiom"].as_str().unwrap_or(""),
            sh["who"].as_str().unwrap_or(""),
            sh["why"].as_str().unwrap_or("")
        );
    }
    if let Some(w) = s["failure"].as_str() {
        out += &format!("\n  ✖ {w}");
    }
    let log = s["log"].as_array().cloned().unwrap_or_default();
    for l in log.iter().skip(log.len().saturating_sub(10)) {
        out += &format!("\n  {}", l["text"].as_str().unwrap_or(""));
    }
    out
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.register_api(
        "story.film",
        "Films a run of quests as it is played (scripting-research.md §37): {film: \"opening\" \
         (films/opening.film) or inline: {title, parts: [{quest, through: [move labels] or \
         way: n, speed}], speed, director: {min_shot, activate_after, fov, talk_m, travel_m, \
         establish_secs, end_secs}, moments: [{name, on: {stage: \"quest.stage\" | heard: \
         kind | said: text, who}, shot: {kind: on|wide, who | place}, secs}]}, from: part, \
         speed, restart: false, catch_up: true}. Each part is played live (story.live), one \
         after the other as the quests chain; a director picks the shots (two-shots and over the shoulder on \
         one side of the line, fights, establishing shots, people leaving let go unseen, \
         following) through a \"Film view\" camera (order 99). Begun at a later part (from: n), \
         the earlier parts' quests are first brought through their ways at once, the outcome \
         kept (catch_up: false films the story as it is). {} says how it goes (the shot \
         list, cues, log); {stop: true} stops it; {list: true} lists the films; {watch: true, \
         director} films whatever is played live (a sweep's ways) until stopped.",
        r#"{"film": "opening"}"#,
        |world, args| {
            if args.get("stop").and_then(Json::as_bool) == Some(true) {
                stop(world);
                return Ok(json!({"stopped": true}));
            }
            if args.get("list").and_then(Json::as_bool) == Some(true) {
                let root = crate::scripts_root(world);
                return Ok(json!({"films": list(&root)}));
            }
            if args.get("watch").and_then(Json::as_bool) == Some(true) {
                let director = match args.get("director") {
                    Some(d) => serde_json::from_value(d.clone()).map_err(|e| e.to_string())?,
                    None => DirectorDef::default(),
                };
                watch(world, director);
                return Ok(json!({"watching": true}));
            }
            let (name, mut film) = if let Some(n) = args.get("film").and_then(Json::as_str) {
                let root = crate::scripts_root(world);
                (n.to_string(), read(&root, n)?)
            } else if let Some(inline) = args.get("inline") {
                let film: FilmFile =
                    serde_json::from_value(inline.clone()).map_err(|e| e.to_string())?;
                if film.parts.is_empty() {
                    return Err("a film needs parts".into());
                }
                (String::new(), film)
            } else {
                return Ok(world
                    .get_resource::<Filming>()
                    .map(Filming::to_json)
                    .unwrap_or_else(|| json!({"playing": false, "parts": []})));
            };
            if let Some(s) = args.get("speed").and_then(Json::as_f64) {
                film.speed = s;
                for p in &mut film.parts {
                    p.speed = None;
                }
            }
            let from = args.get("from").and_then(Json::as_u64).unwrap_or(0) as usize;
            let restart = args.get("restart").and_then(Json::as_bool).unwrap_or(false);
            let catch_up = args.get("catch_up").and_then(Json::as_bool).unwrap_or(true);
            let parts: Vec<String> = film.parts.iter().map(|p| p.quest.clone()).collect();
            start(world, &name, film, from, restart, catch_up)?;
            Ok(json!({"playing": true, "parts": parts}))
        },
    );
}
