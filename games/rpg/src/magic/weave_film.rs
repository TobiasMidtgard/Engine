//! `--spells-weave <dir>`: a spell woven at the weaving stones, filmed (magic round 23). The
//! game plays itself, headless, on a fixed clock (`--headless --yard --origin <id>
//! --spells-weave <dir> [--spells-fps 12] [--spells-plain] [--spells-blind]`).
//!
//! One late afternoon at the ring beyond the sheepfold: the hero walks in to the table stone,
//! weaves frost into fire (steam), throws it as a flask that bursts, tries one part too many
//! (to make it linger) and is refused, learns the spell, puts it on key 6, steps back and
//! throws it at the straw man from their own hand. Every button is pressed as the mouse would press it
//! (`crafter::press`), so what is filmed is what a player does.
//!
//! `--spells-plain` is the same rise as the game was: no stones, and a hero who has only the
//! common spells. It writes `NNNNN.png` and `film.json` (each beat, what the Spellcrafter
//! said after each press, what the crystal and the hero cast and what it did).

use std::path::PathBuf;

use engine::core::app::AppExit;
use engine::core::time::TimeSource;
use engine::prelude::*;
use engine::world::MoveIntent;
use engine::world::interact::Interact;
use engine_magic::crafter::{self, Crafter};
use engine_magic::player::SpellBar;
use engine_magic::{Casting, MagicCaster, SpellCast, SpellHit};
use engine_movement::camera::PilotCamera;
use engine_rpg::Vitals;
use serde_json::{Value, json};

use super::dark::Walk;
use super::film::{self, Scripted};
use super::stones;
use crate::flow::{self, hero};
use crate::{Phase, stage};

/// One thing the hero does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Do {
    /// Walk to this point of the ring's frame (x, z).
    Walk([f32; 2]),
    /// Step back to this point with the view kept on what the hero looks at.
    Back([f32; 2]),
    /// Look at this point of the frame.
    Look([f32; 3]),
    /// E at the table stone.
    Use,
    /// A button of the Spellcrafter.
    Press(&'static str),
    /// The key (1-8) down for a tap, aimed at this point of the frame. In the plain film the
    /// key's place is taken by Spark, the spell this hero had.
    Cast(usize, [f32; 3]),
}

/// When a beat is played.
#[derive(Debug, Clone, Copy, PartialEq)]
enum When {
    /// This many seconds into the film.
    At(f32),
    /// This long after the beat before it.
    After(f32),
    /// Once the walk has arrived, and this long after it.
    Arrived(f32),
}

/// The film, in the ring's frame: the table stone at the middle, the way in toward +Z, the
/// straw man at `stones::STRAW_MAN`.
const BEATS: &[(When, Do)] = &[
    (When::At(0.8), Do::Walk([0.15, 1.75])),
    (When::Arrived(0.5), Do::Use),
    // The crystal's first throw is the spell the weaver starts from: a plain fire bolt.
    (When::After(3.2), Do::Press("effect:frost")),
    (When::After(2.4), Do::Press("step:cast")),
    (When::After(1.0), Do::Press("cast:lob")),
    (When::After(2.6), Do::Press("step:modifiers")),
    (When::After(1.0), Do::Press("mod:blast")),
    // One part too many for an Adept (a burst is three, to linger two more): refused, in
    // words and in red.
    (When::After(2.8), Do::Press("mod:linger")),
    (When::After(3.0), Do::Press("learn")),
    (When::After(1.4), Do::Press("key:6")),
    (When::After(1.8), Do::Press("close")),
    (When::After(0.7), Do::Look([0.0, 1.0, -6.0])),
    (When::After(0.4), Do::Back([1.6, 3.4])),
    (When::Arrived(0.7), Do::Cast(6, [0.0, 0.2, -6.0])),
    (When::After(2.6), Do::Cast(6, [0.6, 0.2, -5.4])),
];

/// The plain film: the same walk up the bare rise, and the spell there was.
const PLAIN_BEATS: &[(When, Do)] = &[
    (When::At(0.8), Do::Walk([0.15, 1.75])),
    (When::Arrived(0.8), Do::Look([0.0, 1.0, -6.0])),
    (When::After(1.2), Do::Cast(1, [0.0, 0.6, -6.0])),
    (When::After(2.0), Do::Cast(1, [0.6, 0.6, -5.4])),
];

/// The film's bar, slot 1 on: the common spells this hero has. Key 6 is free.
const BAR: [&str; 5] = ["spark", "rime", "jolt", "mend", "candle"];
/// Where the hero starts and what they face, in the ring's frame.
const START: [f32; 3] = [1.2, 0.0, 11.8];
const FACE: [f32; 3] = [0.0, 1.2, 0.0];
/// The view at the start: boom, shoulder, pitch.
const CAMERA: [f32; 3] = [3.6, 0.5, -0.1];
/// The hour: low gold light, long shadows, and spells glow against it.
const HOUR: f64 = 17.0;
/// It ends this long after its last beat, s, and at this many seconds whatever happens.
const TAIL: f32 = 3.2;
const MOST_SECS: f32 = 60.0;
const WALK_PACE: f32 = 0.36;
const SETTLE_FRAMES: u32 = 30;
const LEAD_FRAMES: u32 = 18;
const MAX_WAIT: u32 = 300;
const TURN_RATE: f32 = 3.0;
/// How fast a thrown flask flies, m/s (the aim does not lead: the straw man stands still).
const NO_LEAD: f32 = 0.0;

/// The film's run.
#[derive(Resource, Debug, Clone)]
pub struct WeaveFilm {
    pub dir: PathBuf,
    pub fps: u32,
    /// No stones and no weaving: the game as it was.
    pub plain: bool,
    /// No pictures: the film is played and only film.json written.
    pub blind: bool,
    waited: u32,
    prepared: bool,
    settled: u32,
    frame: Option<u32>,
    lead: u32,
    saved: u32,
    next_beat: usize,
    played_at: f32,
    /// When the last walk arrived (film seconds).
    arrived_at: Option<f32>,
    walking: bool,
    /// The view stays on `look_at` while the hero walks (a step back).
    hold_view: bool,
    look_at: Option<DVec3>,
    log: Vec<Value>,
    casts: Vec<Value>,
    hits: Vec<Value>,
    start: Value,
    done: bool,
}

/// `--spells-weave <dir>` on the command line.
pub fn asked() -> Option<PathBuf> {
    film::arg("--spells-weave").map(PathBuf::from)
}

pub fn install(app: &mut App, dir: PathBuf) {
    let _ = std::fs::create_dir_all(dir.join("lead"));
    let fps = film::arg("--spells-fps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(12u32)
        .max(1);
    let plain = std::env::args().any(|a| a == "--spells-plain");
    if plain {
        stones::leave_out(app);
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / f64::from(fps),
        });
    app.insert_resource(WeaveFilm {
        dir,
        fps,
        plain,
        blind: std::env::args().any(|a| a == "--spells-blind"),
        waited: 0,
        prepared: false,
        settled: 0,
        frame: None,
        lead: LEAD_FRAMES,
        saved: 0,
        next_beat: 0,
        played_at: 0.0,
        arrived_at: None,
        walking: false,
        hold_view: false,
        look_at: None,
        log: Vec::new(),
        casts: Vec::new(),
        hits: Vec::new(),
        start: Value::Null,
        done: false,
    })
    .add_systems(Last, step);
}

/// The ring's frame: where its table stands and how it is turned. Without stones (the plain
/// film) the place they would stand.
fn frame(world: &mut World) -> (DVec3, f32) {
    let site = world
        .get_resource::<stage::Site>()
        .copied()
        .unwrap_or_default();
    let first = site.at(stones::FIRST);
    match stones::nearest(world, first) {
        Some((_, s, _)) => (s.at, s.yaw),
        None => (first, 0.0),
    }
}

/// A point of the ring's frame in the world: on the ground there, `local[1]` above it.
fn point(world: &mut World, local: [f32; 3]) -> DVec3 {
    let (at, yaw) = frame(world);
    let p = at + (Quat::from_rotation_y(yaw) * Vec3::new(local[0], 0.0, local[2])).as_dvec3();
    let ground = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.height(DVec3::new(p.x, p.y + 1000.0, p.z)))
        .unwrap_or(at.y);
    DVec3::new(p.x, ground + f64::from(local[1]), p.z)
}

/// Sets the afternoon up before the frames that let the world settle.
fn prepare(world: &mut World, run: &mut WeaveFilm) {
    let Some(h) = hero(world) else { return };
    if let Some(mut c) = world.get_resource_mut::<engine::world::GameClock>() {
        c.set_hour(HOUR);
    }
    if let Some(mut p) = world.get_resource_mut::<engine_movement::TimePerception>() {
        p.enabled = false;
        p.cinematic.enabled = false;
    }
    // An Adept of Evocation with a little Vitalism, who has learnt five effects.
    for (skill, to) in [("evocation", 52), ("vitalism", 27), ("illusion", 12)] {
        film::call(
            world,
            "rpg.train_free",
            json!({"skills": [skill], "to": to, "who": h.to_bits()}),
        );
    }
    super::keep_caster(world);
    film::call(
        world,
        "magic.learn",
        json!({"caster": h.to_bits(), "effects": ["fire", "frost", "storm", "heal", "light"]}),
    );
    film::arrange_bar(world, h, &BAR);
    // The farm's dog brings the flock in at this hour, past the stones and through the steam.
    // The film is about the weaving: the dog is elsewhere this evening.
    let dogs: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| n.as_str() == "Farm dog")
        .map(|(e, _)| e)
        .collect();
    for e in dogs {
        world.despawn(e);
    }
    cut(world, run);
    run.prepared = true;
}

/// The hero is put at the start, and the view behind them.
fn cut(world: &mut World, run: &mut WeaveFilm) {
    let Some(h) = hero(world) else { return };
    let feet = point(world, START);
    let face = point(world, FACE);
    let dir = (face - feet)
        .as_vec3()
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    world.entity_mut(h).remove::<(Walk, Scripted)>();
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        *i = MoveIntent::default();
    }
    flow::place_hero(world, h, feet, dir);
    if let Some(mut v) = world.get_mut::<Vitals>(h) {
        v.health = v.max_health;
        v.mana = v.max_mana;
    }
    let yaw = (-dir.x).atan2(-dir.z);
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        c.distance = CAMERA[0];
        c.shoulder = CAMERA[1];
        c.pitch = CAMERA[2];
        c.yaw = yaw;
    }
    run.look_at = Some(face);
    run.next_beat = 0;
    run.played_at = 0.0;
    run.arrived_at = None;
    run.walking = false;
    run.lead = LEAD_FRAMES;
}

/// The view turns to what the hero looks at, eased, and the body with it unless it walks.
/// While the hero weaves, the weave screen has the view.
fn track(world: &mut World, run: &mut WeaveFilm) {
    let Some(h) = hero(world) else { return };
    if world.resource::<Crafter>().open {
        return;
    }
    let Some(here) = world.get::<GlobalTransform>(h).map(|t| t.translation()) else {
        return;
    };
    let walking = world.get::<Walk>(h).map(|w| w.to);
    let at = if run.hold_view {
        run.look_at.or(walking)
    } else {
        walking.or(run.look_at)
    };
    let Some(at) = at else { return };
    let to = (at - here).as_vec3().with_y(0.0);
    let dist = to.length();
    if dist < 0.6 {
        return;
    }
    let shoulder = CAMERA[1];
    let yaw = (-to.x).atan2(-to.z) + (shoulder / dist.max(shoulder + 0.1)).asin();
    let k = 1.0 - (-TURN_RATE / run.fps as f32).exp();
    let mut look = None;
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        use std::f32::consts::{PI, TAU};
        let turn = (yaw - c.yaw + PI).rem_euclid(TAU) - PI;
        c.yaw += turn * k;
        c.pitch += (CAMERA[2] - c.pitch) * k;
        look = Some(Vec3::new(-c.yaw.sin(), 0.0, -c.yaw.cos()));
    }
    if walking.is_none()
        && world.get::<Scripted>(h).is_none()
        && let Some(look) = look
    {
        flow::face(world, h, look);
    }
}

/// What the Spellcrafter shows now, for the log.
fn crafter_says(world: &World) -> Value {
    let c = world.resource::<Crafter>();
    let caster = c.weaver.and_then(|w| world.get::<MagicCaster>(w));
    let s = crafter::state(c, caster);
    json!({
        "open": s["open"], "name": s["name"], "complexity": s["complexity"],
        "budget": s["budget"], "note": s["note"], "learned": s["learned"],
        "previews": s["previews"], "error": s["error"],
    })
}

fn play(world: &mut World, run: &mut WeaveFilm, what: Do, secs: f32) {
    let Some(h) = hero(world) else { return };
    match what {
        Do::Walk([x, z]) | Do::Back([x, z]) => {
            let to = point(world, [x, 0.0, z]);
            world.entity_mut(h).insert(Walk {
                to,
                pace: WALK_PACE,
            });
            run.walking = true;
            run.hold_view = matches!(what, Do::Back(_));
            run.arrived_at = None;
            run.log.push(json!({"at": secs, "walk": [x, z]}));
        }
        Do::Look(p) => {
            run.look_at = Some(point(world, p));
            run.log.push(json!({"at": secs, "look": p}));
        }
        Do::Use => {
            let (at, _) = frame(world);
            let table = stones::nearest(world, at).map(|n| n.0);
            let Some(table) = table else {
                run.log.push(json!({"at": secs, "use": "no stones here"}));
                return;
            };
            // Face the table, as someone who reads its prompt does.
            let here = world
                .get::<GlobalTransform>(h)
                .map_or(at, |t| t.translation());
            flow::face(world, h, (at - here).as_vec3());
            world.write_message(Interact {
                actor: h,
                target: table,
                from: here,
            });
            run.log.push(json!({"at": secs, "use": "Weave a spell"}));
        }
        Do::Press(action) => {
            crafter::press(world, action);
            run.log
                .push(json!({"at": secs, "press": action, "after": crafter_says(world)}));
        }
        Do::Cast(key, p) => {
            let at = point(world, p);
            world.entity_mut(h).remove::<Walk>();
            if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
                i.direction = Vec3::ZERO;
            }
            run.walking = false;
            run.look_at = Some(at);
            let slot = key.saturating_sub(1);
            let name = world.get::<SpellBar>(h).and_then(|b| {
                let g = b.slots.get(slot).copied().flatten()?;
                Some(
                    world
                        .get::<MagicCaster>(h)?
                        .grimoire
                        .get(g)?
                        .design
                        .name
                        .clone(),
                )
            });
            film::press_at(world, h, slot, Some(at), None, 0.0, NO_LEAD);
            let v = world.get::<Vitals>(h).cloned().unwrap_or_default();
            run.log.push(json!({
                "at": secs, "cast_key": key, "spell": name, "mana": v.mana.round(),
            }));
        }
    }
}

fn finish(world: &mut World, run: &mut WeaveFilm) {
    let h = hero(world);
    let end = h.map_or(Value::Null, |h| film::numbers(world, h));
    let grimoire: Vec<Value> =
        h.and_then(|h| world.get::<MagicCaster>(h))
            .map_or(Vec::new(), |c| {
                c.grimoire
                    .iter()
                    .map(|k| json!({"name": k.design.name, "woven": k.woven}))
                    .collect()
            });
    let keys: Vec<Option<usize>> = h
        .and_then(|h| world.get::<SpellBar>(h))
        .map_or(Vec::new(), |b| b.slots.clone());
    let out = json!({
        "frames_saved": run.saved, "fps": run.fps, "plain": run.plain,
        "start": run.start, "end": end, "beats": run.log,
        "casts": run.casts, "hits": run.hits, "grimoire": grimoire, "keys": keys,
    });
    let path = run.dir.join("film.json");
    if let Err(e) = std::fs::write(
        &path,
        serde_json::to_string_pretty(&out).unwrap_or_default(),
    ) {
        tracing::warn!("weave film: {}: {e}", path.display());
    }
    run.done = true;
    world.write_message(AppExit::Success);
}

fn clear_toasts(world: &mut World) {
    let mut toasts = world.query_filtered::<Entity, With<engine_ui::toast::Toast>>();
    let old: Vec<Entity> = toasts.iter(world).collect();
    for e in old {
        world.despawn(e);
    }
}

fn step(
    world: &mut World,
    mut hits: Local<bevy_ecs::message::MessageCursor<SpellHit>>,
    mut casts: Local<bevy_ecs::message::MessageCursor<SpellCast>>,
) {
    let mut run = world.resource::<WeaveFilm>().clone();
    if run.done {
        return;
    }
    let h = hero(world);
    if run.frame.is_none() {
        let ready = *world.resource::<Phase>() == Phase::Play
            && h.is_some_and(|h| world.get::<Vitals>(h).is_some())
            && world.contains_resource::<stage::Site>();
        if ready {
            run.waited += 1;
            if !run.prepared {
                prepare(world, &mut run);
            }
            // (The stones stand once the ground has answered under them.)
            let stones_up = run.plain || {
                let (at, _) = frame(world);
                stones::nearest(world, at).is_some()
            };
            if (crate::tour::hero_built(world) && stones_up) || run.waited > MAX_WAIT {
                run.settled += 1;
            }
            if run.settled >= SETTLE_FRAMES {
                clear_toasts(world);
                // The film's story never fizzles: what is shown is what the spell does.
                if let Some(h) = h
                    && let Some(mut c) = world.get_mut::<MagicCaster>(h)
                {
                    c.steady = true;
                }
                run.start = h.map_or(Value::Null, |h| film::numbers(world, h));
                cut(world, &mut run);
                run.frame = Some(0);
            }
        }
        *world.resource_mut::<WeaveFilm>() = run;
        return;
    }
    if run.lead > 0 {
        // Drawn and thrown away: the picture's brightness settles over a new view.
        run.lead -= 1;
        if !run.blind {
            let path = run.dir.join("lead").join(format!("{:05}.png", run.lead));
            world.resource_mut::<Screenshots>().request(path);
        }
        if run.lead == 0 {
            clear_toasts(world);
        }
        track(world, &mut run);
        *world.resource_mut::<WeaveFilm>() = run;
        return;
    }
    let n = run.frame.unwrap_or(0);
    let secs = n as f32 / run.fps as f32;
    let beats = if run.plain { PLAIN_BEATS } else { BEATS };
    // What was cast (the crystal's previews and the hero's own) and what it did.
    let crystal = world.resource::<Crafter>().altar;
    if let Some(m) = world.get_resource::<bevy_ecs::message::Messages<SpellCast>>() {
        let new: Vec<SpellCast> = casts.read(m).cloned().collect();
        for c in new {
            let who = if Some(c.caster) == h {
                "hero"
            } else if Some(c.caster) == crystal {
                "crystal"
            } else {
                continue;
            };
            run.casts.push(json!({
                "at": secs, "by": who, "spell": c.spell.name,
                "outcome": format!("{:?}", c.outcome),
            }));
        }
    }
    if let Some(m) = world.get_resource::<bevy_ecs::message::Messages<SpellHit>>() {
        let new: Vec<SpellHit> = hits.read(m).cloned().collect();
        for hit in new {
            let who = if hit.caster == h && h.is_some() {
                "hero"
            } else if hit.caster == crystal && crystal.is_some() {
                "crystal"
            } else {
                continue;
            };
            let name = hit
                .target
                .and_then(|t| world.get::<Name>(t))
                .map(|n| n.as_str().to_string());
            run.hits.push(json!({
                "at": secs, "by": who, "spell": hit.spell.name, "target": name,
                "damage": (hit.damage * 10.0).round() / 10.0,
            }));
        }
    }
    // A walk that has arrived.
    if run.walking && h.is_some_and(|h| world.get::<Walk>(h).is_none()) {
        run.walking = false;
        run.arrived_at = Some(secs);
    }
    let played_out = run.next_beat >= beats.len() && secs >= run.played_at + TAIL;
    let stop = std::env::var("SPELLS_STOP")
        .ok()
        .and_then(|v| v.parse::<f32>().ok());
    if secs >= MOST_SECS || played_out || stop.is_some_and(|s| secs >= s) {
        if !world.resource::<Screenshots>().has_pending() {
            finish(world, &mut run);
        }
        *world.resource_mut::<WeaveFilm>() = run;
        return;
    }
    // No beat is asked for while a cast is still in the hands.
    let busy =
        h.is_some_and(|h| world.get::<Casting>(h).is_some() || world.get::<Scripted>(h).is_some());
    while let Some(&(when, what)) = beats.get(run.next_beat) {
        if busy && matches!(what, Do::Cast(..)) {
            break;
        }
        let due = match when {
            When::At(at) => secs >= at,
            When::After(after) => secs >= run.played_at + after,
            When::Arrived(after) => {
                !run.walking && run.arrived_at.is_some_and(|t| secs >= t + after)
            }
        };
        if !due {
            break;
        }
        play(world, &mut run, what, secs);
        run.played_at = secs;
        run.next_beat += 1;
        if matches!(what, Do::Cast(..)) {
            break;
        }
    }
    track(world, &mut run);
    if !run.blind {
        let path = run.dir.join(format!("{:05}.png", run.saved));
        world.resource_mut::<Screenshots>().request(path);
    }
    run.saved += 1;
    run.frame = Some(n + 1);
    *world.resource_mut::<WeaveFilm>() = run;
}
