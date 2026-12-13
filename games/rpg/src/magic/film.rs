//! Casting by script, and `--spells <dir>`: an evening at the farm with the pack at the fold,
//! played by the game itself and filmed, headless (`--headless --yard --origin <id>
//! --spells <dir> [--spells-fps 30] [--spells-every 1] [--spells-plain]`).
//!
//! The player's spells go the same way the keys send them: [`press`] puts a key down on the
//! bar for a while with the crosshair on a point ([`Scripted`], `game.cast`), and
//! `engine_magic`'s bar does the rest (cooldowns, the pool, charges, channels, placing).
//!
//! The film is a list of casts on a fixed clock ([`beats`]) against the pack the game sends
//! at the fold: a wound mended, a ward held, bolts and a jet at the wolves, the view turning
//! to whichever is fought as a player's aim would, and a wall of ice drawn before the fold
//! once they have gone. `--spells-plain` plays the same evening
//! with no spells known (the game as it was before magic round 20), for the picture beside
//! it. It writes `NNNNN.png` and `film.json` (what was cast, what it hit, the pool, the
//! skills and the pack before and after). Where the hero stands, the view and the hour can
//! be given ([`Staging`]).

use std::path::PathBuf;

use engine::core::app::AppExit;
use engine::core::time::TimeSource;
use engine::prelude::*;
use engine_magic::player::{CastInput, SLOTS, ScriptedInput};
use engine_magic::{Casting, MagicCaster, MagicSet, SpellHit};
use engine_movement::camera::PilotCamera;
use engine_npc::Animal;
use engine_rpg::{Skills, Vitals};
use serde_json::{Value, json};

use crate::flow::{self, hero};
use crate::{Phase, sheepfold, stage};

/// A key held on the bar by a script: which slot, where the crosshair is, how long.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Scripted {
    pub slot: usize,
    /// Where it aims (world); `None`: straight ahead.
    pub at: Option<DVec3>,
    /// A body it follows instead (a wolf running).
    pub follow: Option<Entity>,
    /// Seconds the key stays down still.
    pub hold: f32,
    /// What is thrown flies this fast, m/s: the aim leads a runner by its flight (0: no lead,
    /// a beam or a touch).
    pub speed: f32,
    pressed: bool,
    /// Seconds since the key came up.
    up: f32,
    /// Where the followed body was last step, and how fast it goes.
    seen: Option<DVec3>,
    vel: Vec3,
}

/// Seconds after the key comes up before the keys are heard again (and not before the cast
/// has left the hand).
const AFTER_SECS: f32 = 0.3;
/// How fast a bolt flies, m/s (`engine_magic`'s bolt).
const BOLT_SPEED: f32 = 26.0;
/// The hero's feet are this far under their middle, m.
const FEET_M: f64 = 0.95;

/// Puts slot `slot`'s key down for `hold` seconds (0: a tap) with the crosshair on `at`.
pub fn press(world: &mut World, h: Entity, slot: usize, at: Option<DVec3>, hold: f32) {
    press_at(world, h, slot, at, None, hold, 0.0);
}

fn press_at(
    world: &mut World,
    h: Entity,
    slot: usize,
    at: Option<DVec3>,
    follow: Option<Entity>,
    hold: f32,
    speed: f32,
) {
    if slot >= SLOTS {
        return;
    }
    // Turn to what is aimed at, as the player would.
    let target = follow
        .and_then(|e| world.get::<GlobalTransform>(e))
        .map(|t| t.translation())
        .or(at);
    if let (Some(p), Some(t)) = (target, world.get::<GlobalTransform>(h)) {
        let dir = (p - t.translation()).as_vec3();
        if dir.with_y(0.0).length() > 0.3 {
            flow::face(world, h, dir);
        }
    }
    world.entity_mut(h).insert((
        ScriptedInput,
        Scripted {
            slot,
            at,
            follow,
            hold: hold.max(0.0),
            speed: speed.max(0.0),
            pressed: false,
            up: 0.0,
            seen: None,
            vel: Vec3::ZERO,
        },
    ));
}

/// Scripted keys into the bar's input (`FixedUpdate`, before magic reads it).
pub fn drive(
    time: Res<Time>,
    mut bodies: Query<(
        Entity,
        &mut Scripted,
        &mut CastInput,
        &GlobalTransform,
        Has<Casting>,
    )>,
    targets: Query<&GlobalTransform>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (e, mut s, mut input, t, casting) in &mut bodies {
        let eye = t.translation() + DVec3::Y * 0.55;
        let followed = s
            .follow
            .and_then(|f| targets.get(f).ok())
            .map(|g| g.translation());
        let at = match followed {
            Some(p) => {
                // A runner is led by what is thrown at it, as a player leads a shot.
                if let Some(prev) = s.seen
                    && dt > 0.0
                {
                    let v = ((p - prev) / f64::from(dt)).as_vec3();
                    s.vel = s.vel.lerp(v, 0.25);
                }
                s.seen = Some(p);
                let flight = if s.speed > 0.0 {
                    (p.distance(eye) as f32 / s.speed).min(1.0)
                } else {
                    0.0
                };
                Some(p + DVec3::Y * 0.35 + (s.vel * flight).as_dvec3())
            }
            None => s.at,
        };
        let dir = at
            .map(|p| (p - eye).as_vec3())
            .and_then(|d| d.try_normalize())
            .unwrap_or_else(|| (t.rotation() * Vec3::NEG_Z).normalize());
        input.ray = Some((eye, dir));
        if !s.pressed {
            s.pressed = true;
            input.press(s.slot);
        }
        if s.hold > 0.0 {
            s.hold -= dt;
            input.down[s.slot] = true;
        } else {
            input.down[s.slot] = false;
            s.up += dt;
            // The crosshair stays on it until the spell has left the hand.
            if s.up >= AFTER_SECS && !casting {
                *input = CastInput::default();
                commands.entity(e).remove::<(Scripted, ScriptedInput)>();
            }
        }
    }
}

/// Which wolf a cast goes at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// The nearest.
    Near,
    /// The one the last cast went at (else the nearest).
    Same,
    /// The nearest still unhurt (else the nearest).
    Fresh,
    /// None of them: the ground before the fold, and the view turns back to the farm.
    Fold,
}

/// The film: (seconds in, the spell on the bar, seconds its key stays down, which wolf). The
/// pack is there as the film opens, between the hero and the fold; two of them hurt and it
/// breaks off for the woods (the animals' own rule). Frost goes first and at a wolf of its
/// own: fire on a rimed wolf or rime on burning grass is steam, and a yard full of steam
/// hides the rest. It closes on the farm it was all for, not on an empty field the pack has
/// left: the hero turns back and draws a wall of ice before the fold for the night.
fn beats() -> Vec<(f32, &'static str, f32, Pick)> {
    vec![
        (0.5, "mend", 0.0, Pick::Near),
        (2.0, "kitchen_ward", 1.6, Pick::Near),
        (4.3, "rime", 0.0, Pick::Near),
        (5.9, "spark", 0.0, Pick::Fresh),
        (7.6, "flame_jet", 2.0, Pick::Same),
        (10.8, "frost_wall", 0.5, Pick::Fold),
    ]
}

/// How far before the hero the closing wall is drawn, m.
const WALL_AHEAD_M: f64 = 12.0;

/// The hero opens the film this hurt (a share of full health): a bite from the night's
/// first try at the fold, for the mending to show on.
const HURT_AT_START: f32 = 0.62;
/// The pack.
const WOLVES: u32 = 3;

/// Where and when the film is staged, in the farm's frame: the defaults, or the command line's
/// (`--spells-at x,z`, `--spells-look x,z`, `--spells-from x,z`, `--spells-hour h`,
/// `--spells-secs s`, `--spells-camera boom,shoulder,pitch`), for trying a view without
/// building again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Staging {
    /// Where the hero stands (x, z).
    pub at: [f64; 2],
    /// The way the camera looks (x, z); the hero looks that way too until a cast turns them.
    pub look: [f32; 2],
    /// Where the pack comes from (x, z).
    pub from: [f64; 2],
    /// The clock's hour.
    pub hour: f64,
    /// Seconds the film runs.
    pub secs: f32,
    /// The camera: its boom (m), how far over the right shoulder (m) and its pitch (radians).
    pub camera: [f32; 3],
}

impl Default for Staging {
    fn default() -> Self {
        // The pack's ring is about 23 m out from the fold's middle (the animals' raid). The
        // hero stands a few steps outside it on the west side, looking in over the pack at the
        // fold and the farm behind it, the evening sun at their back.
        let f = sheepfold::FOLD;
        let at = Vec2::from_angle(0.0) * 27.5;
        let from = Vec2::from_angle(-0.06) * 22.0;
        Self {
            at: [f.x + f64::from(at.x), f.z + f64::from(at.y)],
            look: [-1.0, 0.0],
            from: [f.x + f64::from(from.x), f.z + f64::from(from.y)],
            hour: 17.0,
            secs: 14.0,
            camera: [3.2, 0.8, -0.1],
        }
    }
}

impl Staging {
    fn asked() -> Self {
        let d = Self::default();
        let pair = |flag: &str| -> Option<[f64; 2]> {
            let v = arg(flag)?;
            let (x, z) = v.split_once(',')?;
            Some([x.trim().parse().ok()?, z.trim().parse().ok()?])
        };
        let num = |flag: &str| arg(flag).and_then(|v| v.parse::<f64>().ok());
        Self {
            at: pair("--spells-at").unwrap_or(d.at),
            look: pair("--spells-look").map_or(d.look, |l| [l[0] as f32, l[1] as f32]),
            from: pair("--spells-from").unwrap_or(d.from),
            hour: num("--spells-hour").unwrap_or(d.hour),
            secs: num("--spells-secs").map_or(d.secs, |s| s as f32),
            camera: arg("--spells-camera")
                .and_then(|v| {
                    let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    (p.len() == 3).then(|| [p[0], p[1], p[2]])
                })
                .unwrap_or(d.camera),
        }
    }

    fn look_dir(&self) -> Vec3 {
        Vec3::new(self.look[0], 0.0, self.look[1]).normalize_or(Vec3::X)
    }
}

/// Frames of play before the first one is kept (bodies built, the grass settled).
const SETTLE_FRAMES: u32 = 45;
/// The pack is put down this many frames before the first kept one (its bodies built).
const PACK_FRAMES: u32 = 8;
/// How fast the view turns to what is fought, a second (eased, as a hand on a mouse).
const TURN_RATE: f32 = 3.2;
/// Frames to wait for bodies before filming anyway.
const MAX_WAIT: u32 = 300;

/// The film's run.
#[derive(Resource, Debug, Clone)]
pub struct SpellFilm {
    pub dir: PathBuf,
    pub fps: u32,
    /// Keep every this-many-th frame.
    pub every: u32,
    /// No spells known: the game as it was.
    pub plain: bool,
    pub staging: Staging,
    waited: u32,
    prepared: bool,
    settled: u32,
    /// Frames filmed (`None`: not begun).
    frame: Option<u32>,
    saved: u32,
    next_beat: usize,
    wolves: Vec<Entity>,
    /// The wolf the view is on and the last cast went at.
    focus: Option<Entity>,
    /// A place the view is on instead (the fold, once the pack has gone).
    look_at: Option<DVec3>,
    log: Vec<Value>,
    start: Value,
    hits: Vec<Value>,
    done: bool,
}

fn arg(flag: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != flag).nth(1)
}

/// `--spells <dir>` on the command line.
pub fn asked() -> Option<PathBuf> {
    arg("--spells").map(PathBuf::from)
}

pub fn install(app: &mut App, dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let fps = arg("--spells-fps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(30u32)
        .max(1);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / f64::from(fps),
        });
    app.insert_resource(SpellFilm {
        dir,
        fps,
        every: arg("--spells-every")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1u32)
            .max(1),
        plain: std::env::args().any(|a| a == "--spells-plain"),
        staging: Staging::asked(),
        waited: 0,
        prepared: false,
        settled: 0,
        frame: None,
        saved: 0,
        next_beat: 0,
        wolves: Vec::new(),
        focus: None,
        look_at: None,
        log: Vec::new(),
        start: Value::Null,
        hits: Vec::new(),
        done: false,
    })
    .add_systems(Last, step);
}

fn call(world: &mut World, name: &str, args: Value) -> Value {
    match engine::core::registry::call_api(world, name, args) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("spell film: {name}: {e}");
            json!({"error": e.to_string()})
        }
    }
}

fn numbers(world: &mut World, h: Entity) -> Value {
    let v = world.get::<Vitals>(h).cloned().unwrap_or_default();
    let skill = |world: &World, id: &str| {
        world.get::<Skills>(h).map_or(json!(null), |s| {
            let st = s.skills.get(id);
            json!({"level": st.map_or(0, |s| s.level), "xp": st.map_or(0.0, |s| s.xp)})
        })
    };
    json!({
        "health": v.health.round(), "health_max": v.max_health.round(),
        "mana": v.mana.round(), "mana_max": v.max_mana.round(),
        "evocation": skill(world, "evocation"), "vitalism": skill(world, "vitalism"),
        "caster": world.get::<MagicCaster>(h).map(|c| json!({
            "level": c.level, "power_scale": c.power_scale, "fizzle_add": c.fizzle_add,
            "spells": c.grimoire.iter().map(|k| k.design.name.clone()).collect::<Vec<_>>(),
        })),
    })
}

/// Sets the evening up, before the frames that let the world settle: the hour, where the hero
/// stands and looks, and (unless plain) a season of practice behind them.
fn prepare(world: &mut World, run: &mut SpellFilm) {
    let Some(h) = hero(world) else { return };
    let site = *world.resource::<stage::Site>();
    let stage = run.staging;
    // Late in the day: the fire shows, and so does the yard.
    if let Some(mut c) = world.get_resource_mut::<engine::world::GameClock>() {
        c.set_hour(stage.hour);
    }
    let look = stage.look_dir();
    flow::place_hero(
        world,
        h,
        site.at(DVec3::new(stage.at[0], 0.0, stage.at[1])),
        look,
    );
    // The view over the right shoulder (yaw 0 looks along -Z).
    let yaw = (-look.x).atan2(-look.z);
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        c.distance = stage.camera[0];
        c.shoulder = stage.camera[1];
        c.pitch = stage.camera[2];
        c.yaw = yaw;
    }
    if let Some(mut v) = world.get_mut::<Vitals>(h) {
        v.health = (v.max_health * HURT_AT_START).round();
    }
    if !run.plain {
        // A season of practice: an Apprentice of Evocation who can mend a cut.
        call(
            world,
            "rpg.train_free",
            json!({"skills": ["evocation"], "to": 27, "who": h.to_bits()}),
        );
        call(
            world,
            "rpg.train_free",
            json!({"skills": ["vitalism"], "to": 12, "who": h.to_bits()}),
        );
        super::keep_caster(world);
        call(
            world,
            "magic.learn",
            json!({"caster": h.to_bits(), "effects": ["fire", "frost", "heal", "ward"]}),
        );
    }
    run.prepared = true;
}

/// The first filmed frame: what the practice said on the screen is cleared away, so the
/// film's own news (a skill rising from a cast) is what shows.
fn begin(world: &mut World, run: &mut SpellFilm) {
    let Some(h) = hero(world) else { return };
    let mut toasts = world.query_filtered::<Entity, With<engine_ui::toast::Toast>>();
    let old: Vec<Entity> = toasts.iter(world).collect();
    for e in old {
        world.despawn(e);
    }
    // The fixed clock never fizzles the film's story: what is shown is what the spell does.
    if let Some(mut c) = world.get_mut::<MagicCaster>(h) {
        c.steady = true;
    }
    run.start = numbers(world, h);
    run.frame = Some(0);
}

/// Puts the pack down.
fn send_pack(world: &mut World, run: &mut SpellFilm) {
    let site = *world.resource::<stage::Site>();
    let from = site.at(DVec3::new(run.staging.from[0], 0.0, run.staging.from[1]));
    match sheepfold::send_wolves(world, WOLVES, Some(from)) {
        Ok(ids) => run.wolves = ids,
        Err(e) => tracing::warn!("spell film: wolves: {e}"),
    }
}

/// The view follows what is fought, as a player's aim does: it turns to put the crosshair on
/// the wolf, eased, and the body turns with it.
fn track(world: &mut World, run: &mut SpellFilm) {
    let Some(h) = hero(world) else { return };
    let Some(here) = world.get::<GlobalTransform>(h).map(|t| t.translation()) else {
        return;
    };
    if run.look_at.is_none() && run.focus.is_none_or(|w| wolf_state(world, w).is_none()) {
        run.focus = pick_wolf(world, run, here, Pick::Near);
    }
    let Some(at) = run.look_at.or_else(|| {
        run.focus
            .and_then(|w| world.get::<GlobalTransform>(w))
            .map(|t| t.translation())
    }) else {
        return;
    };
    let to = (at - here).as_vec3().with_y(0.0);
    let dist = to.length();
    if dist < 0.8 {
        return;
    }
    let [boom, shoulder, _] = run.staging.camera;
    // The view sits over the right shoulder: turned a little left of the line from the hero,
    // its middle is on the wolf.
    let yaw = (-to.x).atan2(-to.z) + (shoulder / dist.max(shoulder + 0.1)).asin();
    let pitch = (-(1.3 / (dist + boom)).atan()).clamp(-0.3, -0.03);
    let k = 1.0 - (-TURN_RATE / run.fps as f32).exp();
    let mut look = None;
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        use std::f32::consts::{PI, TAU};
        let turn = (yaw - c.yaw + PI).rem_euclid(TAU) - PI;
        c.yaw += turn * k;
        c.pitch += (pitch - c.pitch) * k;
        look = Some(Vec3::new(-c.yaw.sin(), 0.0, -c.yaw.cos()));
    }
    if let Some(look) = look {
        flow::face(world, h, look);
    }
}

/// Whether a wolf of the pack still stands, and whether it is unhurt.
fn wolf_state(world: &World, w: Entity) -> Option<bool> {
    world.get::<Animal>(w)?;
    if world.get::<engine_rpg::Gatherable>(w).is_some() {
        return None;
    }
    let v = world.get::<engine_npc::NpcVitals>(w)?;
    (!v.downed && v.health > 0.0).then_some(v.health >= v.max_health * 0.95)
}

/// The wolf a cast goes at.
fn pick_wolf(world: &World, run: &SpellFilm, from: DVec3, pick: Pick) -> Option<Entity> {
    if pick == Pick::Same
        && let Some(w) = run.focus.filter(|&w| wolf_state(world, w).is_some())
    {
        return Some(w);
    }
    let mut best: Option<(bool, f64, Entity)> = None;
    for &w in &run.wolves {
        let Some(unhurt) = wolf_state(world, w) else {
            continue;
        };
        let Some(t) = world.get::<GlobalTransform>(w) else {
            continue;
        };
        // Only a fresh pick cares who is hurt.
        let fresh = unhurt && pick == Pick::Fresh;
        let d = t.translation().distance(from);
        if best.is_none_or(|b| (fresh && !b.0) || (fresh == b.0 && d < b.1)) {
            best = Some((fresh, d, w));
        }
    }
    best.map(|b| b.2)
}

fn play(world: &mut World, run: &mut SpellFilm, spell: &str, hold: f32, pick: Pick, at_secs: f32) {
    let Some(h) = hero(world) else { return };
    if run.plain {
        return;
    }
    let here = world
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |t| t.translation());
    let Some(slot) = super::slot_of(world, h, spell) else {
        run.log
            .push(json!({"at": at_secs, "cast": spell, "error": "not on the bar"}));
        return;
    };
    let (wolf, at) = if pick == Pick::Fold {
        // The ground a few steps toward the fold: the view goes back to the farm with it.
        let site = *world.resource::<stage::Site>();
        let f = sheepfold::FOLD;
        let to = (site.at(DVec3::new(f.x, 0.0, f.z)) - here).with_y(0.0);
        let spot = here + to.normalize_or(DVec3::NEG_X) * WALL_AHEAD_M - DVec3::Y * FEET_M;
        run.look_at = Some(spot);
        (None, spot)
    } else {
        let wolf = pick_wolf(world, run, here, pick);
        if wolf.is_some() {
            run.focus = wolf;
        }
        run.look_at = None;
        let ahead = here
            + world
                .get::<Transform>(h)
                .map_or(DVec3::X, |t| (t.rotation * Vec3::NEG_Z).as_dvec3())
                * 12.0;
        (wolf, ahead)
    };
    // A bolt leads a runner; a jet, a ward and a mend are simply on it.
    let speed = if hold > 0.0 || spell == "mend" {
        0.0
    } else {
        BOLT_SPEED
    };
    press_at(world, h, slot, Some(at), wolf, hold, speed);
    let v = world.get::<Vitals>(h).cloned().unwrap_or_default();
    let away = wolf
        .and_then(|w| world.get::<GlobalTransform>(w))
        .map(|t| (t.translation().distance(here) * 10.0).round() / 10.0);
    run.log.push(json!({
        "at": at_secs, "cast": spell, "slot": slot + 1,
        "at_wolf": wolf.and_then(|w| world.get::<Name>(w)).map(|n| n.as_str().to_string()),
        "wolf_m": away, "mana": v.mana.round(), "health": v.health.round(),
    }));
}

fn finish(world: &mut World, run: &mut SpellFilm) {
    let h = hero(world);
    let end = h.map_or(Value::Null, |h| numbers(world, h));
    let wolves: Vec<Value> = run
        .wolves
        .iter()
        .map(|&w| {
            json!({
                "id": w.to_bits(),
                "alive": world.get::<Animal>(w).is_some()
                    && world.get::<engine_rpg::Gatherable>(w).is_none(),
                "health": world.get::<engine_npc::NpcVitals>(w).map(|v| v.health),
            })
        })
        .collect();
    let out = json!({
        "frames_saved": run.saved, "fps": run.fps / run.every.max(1), "plain": run.plain,
        "start": run.start, "end": end, "beats": run.log, "hits": run.hits, "wolves": wolves,
    });
    let path = run.dir.join("film.json");
    if let Err(e) = std::fs::write(
        &path,
        serde_json::to_string_pretty(&out).unwrap_or_default(),
    ) {
        tracing::warn!("spell film: {}: {e}", path.display());
    }
    run.done = true;
    world.write_message(AppExit::Success);
}

fn step(world: &mut World, mut hits: Local<bevy_ecs::message::MessageCursor<SpellHit>>) {
    let mut run = world.resource::<SpellFilm>().clone();
    if run.done {
        return;
    }
    let Some(n) = run.frame else {
        let ready = *world.resource::<Phase>() == Phase::Play
            && hero(world).is_some_and(|h| world.get::<Vitals>(h).is_some());
        if ready {
            run.waited += 1;
            if !run.prepared {
                prepare(world, &mut run);
            }
            if crate::tour::hero_built(world) || run.waited > MAX_WAIT {
                run.settled += 1;
                if run.settled + PACK_FRAMES == SETTLE_FRAMES {
                    send_pack(world, &mut run);
                }
            }
            if run.settled >= SETTLE_FRAMES {
                begin(world, &mut run);
            }
        }
        *world.resource_mut::<SpellFilm>() = run;
        return;
    };
    let secs = n as f32 / run.fps as f32;
    // What the hero's spells did, for film.json.
    let h = hero(world);
    if let Some(m) = world.get_resource::<bevy_ecs::message::Messages<SpellHit>>() {
        let new: Vec<SpellHit> = hits.read(m).cloned().collect();
        for hit in new {
            if hit.caster != h || h.is_none() {
                continue;
            }
            let name = hit
                .target
                .and_then(|t| world.get::<Name>(t))
                .map(|n| n.as_str().to_string());
            run.hits.push(json!({
                "at": secs, "spell": hit.spell.name, "target": name,
                "damage": (hit.damage * 10.0).round() / 10.0, "killed": hit.killed,
            }));
        }
    }
    if secs >= run.staging.secs {
        // The last frames asked of the renderer are written before the game closes.
        if !world.resource::<Screenshots>().has_pending() {
            finish(world, &mut run);
        }
        *world.resource_mut::<SpellFilm>() = run;
        return;
    }
    let list = beats();
    while let Some(&(at, spell, hold, pick)) = list.get(run.next_beat) {
        if at > secs {
            break;
        }
        play(world, &mut run, spell, hold, pick, secs);
        run.next_beat += 1;
    }
    track(world, &mut run);
    if n.is_multiple_of(run.every) {
        let path = run.dir.join(format!("{:05}.png", run.saved));
        world.resource_mut::<Screenshots>().request(path);
        run.saved += 1;
    }
    run.frame = Some(n + 1);
    *world.resource_mut::<SpellFilm>() = run;
}

pub fn register(app: &mut App) {
    app.add_systems(FixedUpdate, drive.before(MagicSet::Cast));
}
