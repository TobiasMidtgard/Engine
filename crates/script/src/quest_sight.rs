//! Who sees whom, and people who leave out of sight (scripting-research.md §36).
//!
//! The wiki's door flow ends with the grey coats leaving ("They thank you and leave. One of
//! them looks back.") or with the player gone out the back before they notice. Skyrim lets a
//! quest ask for line-of-sight events (`RegisterForLOS`): the player's check is three picks,
//! low, middle and high, clipped to the camera; anyone else's is their detection. Open worlds
//! take people out only where the player can't see it happen. Here:
//!
//! ```json
//! {"leave": "Grey coat*", "to": "river_road", "name": "wardens.leave",
//!  "look_back": {"who": "Grey coat 2", "after": 4, "secs": 2.5}}
//! {"remove": "Grey coat*", "unseen": true}
//! {"watch": "Grey coat*", "name": "wardens.watch", "range": 18}
//! ```
//!
//! * `leave`: they walk to `to` (NPC AI's go_to errand, else the scenes' stand-in glide) and
//!   are taken out once the player hasn't seen them for a second and stands 8 m off, or once
//!   they are 60 m away; until then they wait where they are. `look_back`: that one stops on
//!   the way after `after` seconds, turns to the player for `secs`, then walks on (story event
//!   `looked_back`). Each one gone says `left` (they are its actor); the last also carries the
//!   leave's name as its item, so a quest waits with `happened("left", "wardens.leave")`.
//!   People the quests didn't bring in walk there and stay. A leave lasts until it is done,
//!   whatever stage the quest is in: saved with the story and walked again after a load.
//!   `remove` with `unseen: true` is a leave on the spot.
//! * `watch`: while the quest is in the stage (`keep`, `until` as errands), the first time one
//!   of them sees the player the story hears `spotted` (actor: who saw, item: the watch's name).
//! * Sight: the player sees someone inside the active camera's view when one of three picks
//!   (shin, chest, head) is clear of colliders (engine_world's `PhysicsQueries`); someone sees
//!   the player within their range, ahead of them (or within 2 m), when one pick from their eyes
//!   is clear. Checked five times a second. A world with no physics has nothing in the way; a
//!   world with no camera has nobody looking.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Quat, Vec3};
use engine_world::physics::{PhysicsQueries, QueryFilter, RayQuery};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_do::{QuestSpawned, Standing, resolve_name, where_of};
use crate::quest_world::{StoryEvent, StoryWorld, glob, player, pos_of, push_event};
use crate::story::named;

/// How often sight is checked (seconds): Skyrim throttles its picks the same way.
pub const CHECK_EVERY: f64 = 0.2;
/// Heights over someone's feet the sight lines go to (m): shin, chest, head.
pub const PICKS: [f64; 3] = [0.35, 1.0, 1.55];
/// Eye height (m).
pub const EYE_M: f64 = 1.6;
/// How far someone on a watch sees the player by default (m).
pub const WATCH_M: f64 = 18.0;
/// Within this (m) they know the player is there whichever way they face.
pub const SENSE_M: f64 = 2.0;
/// Ahead of someone: the flat direction within about 75° of where they face.
pub const AHEAD_DOT: f64 = 0.25;
/// Beyond this (m) the player can't make anyone out.
pub const PLAYER_SEES_M: f64 = 150.0;
/// Someone leaving goes once unseen this long (s)...
pub const GONE_UNSEEN_S: f64 = 1.0;
/// ...and at least this far from the player (m),
pub const GONE_NEAR_M: f64 = 8.0;
/// or at once this far (m), seen or not.
pub const GONE_FAR_M: f64 = 60.0;
/// There (m).
const ARRIVE_M: f64 = 2.0;
/// The screen's width over its height, for the camera's side edges.
const ASPECT: f64 = 16.0 / 9.0;

/// One person on their way out (`leave`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leaving {
    pub quest: String,
    /// Their name.
    pub who: String,
    /// The leave's name (the item of the last `left`).
    pub name: String,
    /// Where they walk; none: they stay where they are.
    pub to: Option<[f64; 3]>,
    pub run: bool,
    pub look_back: Option<LookBack>,
    /// Seconds since they set off.
    pub walked: f64,
    #[serde(skip)]
    pub unseen: f64,
    #[serde(skip)]
    pub sent: bool,
}

/// Stopping on the way to look back at the player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookBack {
    /// Seconds on the way before it.
    pub after: f64,
    /// How long they look (s).
    pub secs: f64,
    pub done: bool,
    /// While looking: `walked` when they walk on.
    #[serde(skip)]
    pub until: Option<f64>,
}

fn s<'a>(a: &'a Json, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Json::as_str)
}

fn note(world: &mut World, line: String) {
    crate::quest_do::note_line(world, line);
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    (d.x * d.x + d.z * d.z).sqrt()
}

fn now(world: &World) -> f64 {
    world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0)
}

// ------------------------------------------------------------------------------------ sight

/// The camera the player looks through: the active one with the highest order that isn't an
/// inset view. Where it is, which way it turns, its vertical field of view (radians).
pub fn main_camera(world: &mut World) -> Option<(DVec3, Quat, f64)> {
    let mut q = world
        .query_filtered::<(Entity, &engine_render::Camera), Without<engine_render::ExtraView>>();
    let (e, fov) = q
        .iter(world)
        .filter(|(_, c)| c.active)
        .max_by_key(|(_, c)| c.order)
        .map(|(e, c)| {
            let fov = match c.projection {
                engine_render::Projection::Perspective { fov_y_deg, .. } => {
                    (fov_y_deg as f64).to_radians()
                }
                // A map or a side view: say it sees a wide view.
                engine_render::Projection::Orthographic { .. } => 90f64.to_radians(),
            };
            (e, fov)
        })?;
    let t = crate::cutscene::world_pose(world, e)?;
    Some((t.translation, t.rotation, fov))
}

/// Whether nothing solid stands between `from` and `to` (the last 0.4 m, where the one looked
/// at stands, doesn't count).
pub(crate) fn clear(world: &World, from: DVec3, to: DVec3, ignore: &[Entity]) -> bool {
    let Some(q) = world.get_resource::<PhysicsQueries>() else {
        return true;
    };
    let Some(ray) = RayQuery::between(from, to, 0.4, 0) else {
        return true;
    };
    let filter = QueryFilter {
        exclude: ignore.to_vec(),
        ..Default::default()
    };
    q.raycast(ray.origin, ray.dir, ray.max_distance, &filter)
        .is_none()
}

/// Whether a point is inside a camera's view (a little margin round the edges).
pub fn in_view(cam: (DVec3, Quat, f64), p: DVec3) -> bool {
    let (at, rot, fov) = cam;
    let local = rot.inverse().as_dquat() * (p - at);
    // Forward is -Z.
    let ahead = -local.z;
    if ahead <= 0.05 {
        return false;
    }
    let up = (fov * 0.5).tan() * 1.05;
    (local.y / ahead).abs() <= up && (local.x / ahead).abs() <= up * ASPECT
}

/// Whether the player sees `e` (standing at `at`) through camera `cam`: one of the picks in
/// view and clear.
pub fn player_sees(world: &mut World, cam: (DVec3, Quat, f64), e: Entity, at: DVec3) -> bool {
    let me = player(world);
    if cam.0.distance(at) > PLAYER_SEES_M {
        return false;
    }
    let mut ignore = vec![e];
    ignore.extend(me);
    PICKS.iter().any(|h| {
        let p = at + DVec3::Y * *h;
        in_view(cam, p) && clear(world, cam.0, p, &ignore)
    })
}

/// Whether `e` sees the player within `range` m: ahead of them (or close), one pick clear.
pub fn sees_player(world: &mut World, e: Entity, range: f64) -> bool {
    let Some(me) = player(world) else {
        return false;
    };
    let (Some(eye), Some(them)) = (pos_of(world, e), pos_of(world, me)) else {
        return false;
    };
    let rot = crate::cutscene::world_pose(world, e).map_or(Quat::IDENTITY, |t| t.rotation);
    let facing = (rot * -Vec3::Z).as_dvec3().with_y(0.0).normalize_or_zero();
    let eye = eye + DVec3::Y * EYE_M;
    PICKS.iter().any(|h| {
        let p = them + DVec3::Y * *h;
        let to = p - eye;
        let d = to.length();
        if d > range {
            return false;
        }
        let ahead = to.with_y(0.0).normalize_or_zero().dot(facing) > AHEAD_DOT;
        (ahead || d <= SENSE_M) && clear(world, eye, p, &[e, me])
    })
}

/// Whether the player sees someone by name now (any camera clipping, any pick).
pub fn player_sees_named(world: &mut World, who: &str) -> bool {
    let (Some(cam), Some(e)) = (main_camera(world), named(world, who)) else {
        return false;
    };
    pos_of(world, e).is_some_and(|at| player_sees(world, cam, e, at))
}

// ------------------------------------------------------------------------------------ leave

/// A stage's `leave` step (or a `remove` with `unseen`: `to` none). Planning: they go at once.
pub(crate) fn leave(
    world: &mut World,
    quest: &str,
    a: &Json,
    who: &str,
    planning: bool,
) -> Result<String, String> {
    let name = s(a, "name")
        .map(str::to_string)
        .unwrap_or_else(|| format!("{quest}.leave"));
    let to = match a.get("to") {
        None | Some(Json::Null) => None,
        Some(v) => Some(
            where_of(world, quest, v)
                .ok_or_else(|| format!("leave {who}: there is no place {v}"))?,
        ),
    };
    let list = crate::quest_errands::people(world, quest, who);
    if planning {
        for (_, n) in &list {
            crate::quest_do::remove(world, n);
        }
        return Ok(format!(
            "{who} gone (the planner doesn't wait for them to walk)"
        ));
    }
    if list.is_empty() {
        // Nobody to wait for: what waits for them going goes on.
        let mut ev = StoryEvent::new("left");
        ev.item = name.clone();
        push_event(world, ev);
        return Ok(format!("nobody called {who} to leave"));
    }
    let look = a.get("look_back").map(|l| {
        (
            resolve_name(world, quest, s(l, "who").unwrap_or_default()),
            LookBack {
                after: l.get("after").and_then(Json::as_f64).unwrap_or(4.0),
                secs: l.get("secs").and_then(Json::as_f64).unwrap_or(2.5),
                ..Default::default()
            },
        )
    });
    let run = a.get("run").and_then(Json::as_bool).unwrap_or(false);
    let mut names = Vec::new();
    for (_, person) in list {
        let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
        // Already on their way: they keep that way.
        if sw.leaving.iter().any(|l| l.who == person) {
            continue;
        }
        // Leaving ends what the stages had them doing (their walk replaces the errand, and it
        // isn't taken off them later when its stage passes).
        sw.errands.retain(|x| x.name != person);
        sw.leaving.push(Leaving {
            quest: quest.to_string(),
            who: person.clone(),
            name: name.clone(),
            to: to.map(|p| [p.x, p.y, p.z]),
            run,
            look_back: look
                .as_ref()
                .filter(|(w, _)| glob(w, &person))
                .map(|(_, l)| l.clone()),
            ..Default::default()
        });
        sw.version += 1;
        names.push(person);
    }
    Ok(match to {
        Some(p) => format!(
            "{} leave for [{:.0}, {:.0}, {:.0}], gone once out of sight ({name})",
            names.join(", "),
            p.x,
            p.y,
            p.z
        ),
        None => format!("{} go once out of sight ({name})", names.join(", ")),
    })
}

/// Starts (or restarts) someone walking to `to`.
fn send(world: &mut World, e: Entity, l: &Leaving) {
    let Some(to) = l.to else {
        return;
    };
    let step = json!({
        "errand": "go_to", "errand_name": l.name, "at": to, "run": l.run, "whom": "player",
    });
    let how = crate::quest_errands::apply(world, e, &step);
    if matches!(&how, Ok(h) if !h.starts_with("stand-in")) {
        return;
    }
    // Nobody walks people here: the scenes' glide.
    let to = DVec3::from_array(to);
    crate::scenes::face(world, e, to);
    world.entity_mut(e).insert(crate::scenes::SceneWalk {
        to,
        speed: if l.run { 3.6 } else { 1.4 },
    });
}

/// Stops someone where they are, turned to the player.
fn stop_and_look(world: &mut World, e: Entity, l: &Leaving) {
    let (Some(at), Some(me)) = (
        pos_of(world, e),
        player(world).and_then(|p| pos_of(world, p)),
    ) else {
        return;
    };
    world.entity_mut(e).remove::<crate::scenes::SceneWalk>();
    // NPC AI's `facing` is a direction, not a point to face.
    let to = (me - at).with_y(0.0).normalize_or_zero();
    let step = json!({
        "errand": "go_to", "errand_name": format!("{}.look", l.name), "at": [at.x, at.y, at.z],
        "facing": [to.x, 0.0, to.z], "whom": "player",
    });
    match crate::quest_errands::apply(world, e, &step) {
        Ok(h) if !h.starts_with("stand-in") => {}
        _ => crate::scenes::face(world, e, me),
    }
}

// ------------------------------------------------------------------------------------ watch

/// A stage's `watch` step: standing while the stage stands.
pub(crate) fn watch(
    world: &mut World,
    quest: &str,
    stage: &str,
    a: &Json,
) -> Result<String, String> {
    let who = s(a, "watch").unwrap_or_default();
    let list = crate::quest_errands::people(world, quest, who);
    if list.is_empty() {
        return Err(format!("watch: there is no {who}"));
    }
    let name = s(a, "name")
        .map(str::to_string)
        .unwrap_or_else(|| format!("{quest}.watch"));
    let range = a.get("range").and_then(Json::as_f64).unwrap_or(WATCH_M);
    let mut step = a.clone();
    step["watch_name"] = json!(name);
    step["range"] = json!(range);
    let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
    let mut names = Vec::new();
    for (_, person) in list {
        sw.watches
            .retain(|x| !(x.name == person && s(&x.action, "watch_name") == Some(name.as_str())));
        let mut one = step.clone();
        one["watch"] = json!(person);
        sw.watches.push(Standing {
            quest: quest.to_string(),
            stage: stage.to_string(),
            name: person.clone(),
            action: one,
        });
        names.push(person);
    }
    sw.version += 1;
    Ok(format!(
        "{} watch for the player within {range:.0} m ({name})",
        names.join(", ")
    ))
}

/// The people on watch `name` now, the nearest the player first (for the live player going
/// to be seen).
pub fn on_watch(world: &mut World, name: &str) -> Vec<String> {
    let names: Vec<String> = world
        .get_resource::<StoryWorld>()
        .map(|sw| {
            sw.watches
                .iter()
                .filter(|x| s(&x.action, "watch_name") == Some(name) || x.name == name)
                .map(|x| x.name.clone())
                .collect()
        })
        .unwrap_or_default();
    let me = player(world).and_then(|p| pos_of(world, p));
    let mut far: Vec<(f64, String)> = names
        .into_iter()
        .map(|n| {
            let d = match (me, named(world, &n).and_then(|e| pos_of(world, e))) {
                (Some(a), Some(b)) => flat(a, b),
                _ => f64::INFINITY,
            };
            (d, n)
        })
        .collect();
    far.sort_by(|a, b| a.0.total_cmp(&b.0));
    far.into_iter().map(|(_, n)| n).collect()
}

/// The people leaving as `name` (a leave's name or a person's).
pub fn leaving(world: &World, name: &str) -> Vec<String> {
    world
        .get_resource::<StoryWorld>()
        .map(|sw| {
            sw.leaving
                .iter()
                .filter(|l| l.name == name || l.who == name)
                .map(|l| l.who.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Forgets the watches (and with `leaves` the leaves) of everyone `pattern` names, or of
/// quest `quest`. Someone removed while leaving is let be: the next look finds them gone and
/// says `left`.
pub(crate) fn forget(world: &mut World, pattern: Option<&str>, quest: Option<&str>, leaves: bool) {
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        let (a, b) = (sw.leaving.len(), sw.watches.len());
        let gone = |who: &str, q: &str| {
            pattern.is_some_and(|p| glob(p, who)) || quest.is_some_and(|x| x == q)
        };
        if leaves {
            sw.leaving.retain(|l| !gone(&l.who, &l.quest));
        }
        sw.watches.retain(|x| !gone(&x.name, &x.quest));
        if sw.leaving.len() != a || sw.watches.len() != b {
            sw.version += 1;
        }
    }
}

// ------------------------------------------------------------------------------------ step

/// Five times a second: people leaving walk on, look back and go once unseen; watches look.
pub(crate) fn step(world: &mut World) {
    let t = now(world);
    let dt = {
        let Some(mut sw) = world.get_resource_mut::<StoryWorld>() else {
            return;
        };
        if sw.leaving.is_empty() && sw.watches.is_empty() {
            sw.last_sight = t;
            return;
        }
        if t < sw.last_sight + CHECK_EVERY && t >= sw.last_sight {
            return;
        }
        let dt = (t - sw.last_sight).clamp(0.0, 1.0);
        sw.last_sight = t;
        dt
    };
    step_leaving(world, dt);
    step_watches(world);
}

fn step_leaving(world: &mut World, dt: f64) {
    let list = world
        .get_resource::<StoryWorld>()
        .map(|w| w.leaving.clone())
        .unwrap_or_default();
    if list.is_empty() {
        return;
    }
    let cam = main_camera(world);
    let me = player(world).and_then(|p| pos_of(world, p));
    let mut kept = Vec::new();
    let mut gone: Vec<Leaving> = Vec::new();
    for mut l in list {
        let Some(e) = named(world, &l.who) else {
            // Taken out by something else: as good as gone.
            gone.push(l);
            continue;
        };
        let Some(at) = pos_of(world, e) else {
            kept.push(l);
            continue;
        };
        l.walked += dt;
        let arrived =
            l.to.is_none_or(|p| flat(at, DVec3::from_array(p)) <= ARRIVE_M);
        // Looking back: stop and turn, then walk on.
        let mut looking = false;
        let mut start_look = false;
        if !arrived
            && let Some(lb) = l.look_back.as_mut()
            && !lb.done
        {
            match lb.until {
                None if l.walked >= lb.after => {
                    lb.until = Some(l.walked + lb.secs);
                    looking = true;
                    start_look = true;
                }
                Some(u) if l.walked < u => looking = true,
                Some(_) => {
                    lb.done = true;
                    lb.until = None;
                    l.sent = false;
                }
                None => {}
            }
        }
        if start_look {
            stop_and_look(world, e, &l.clone());
            let mut ev = StoryEvent::new("looked_back");
            ev.actor = l.who.clone();
            ev.target = "player".into();
            ev.item = l.name.clone();
            push_event(world, ev);
            let line = format!("{}: {} looks back", l.quest, l.who);
            note(world, line);
        }
        if !looking && !l.sent {
            let copy = l.clone();
            send(world, e, &copy);
            l.sent = true;
        }
        let seen = cam.is_some_and(|c| player_sees(world, c, e, at));
        l.unseen = if seen { 0.0 } else { l.unseen + dt };
        let d = me.map_or(f64::INFINITY, |p| flat(p, at));
        let quests = world.get::<QuestSpawned>(e).is_some_and(|q| !q.prop);
        let out_of_sight = l.unseen >= GONE_UNSEEN_S && d >= GONE_NEAR_M;
        let done = if quests {
            !looking && (d >= GONE_FAR_M || out_of_sight)
        } else {
            // Someone the quests didn't bring in walks there and stays.
            arrived && (out_of_sight || d >= GONE_FAR_M)
        };
        if done {
            gone.push(l);
        } else {
            kept.push(l);
        }
    }
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        sw.leaving = kept;
        sw.version += 1;
    }
    for l in gone {
        if let Some(e) = named(world, &l.who)
            && world.get::<QuestSpawned>(e).is_some_and(|q| !q.prop)
        {
            crate::quest_do::remove(world, &l.who);
        }
        let last = !world
            .get_resource::<StoryWorld>()
            .is_some_and(|w| w.leaving.iter().any(|x| x.name == l.name));
        let mut ev = StoryEvent::new("left");
        ev.actor = l.who.clone();
        if last {
            ev.item = l.name.clone();
        }
        push_event(world, ev);
        let line = format!("{}: {} has gone, out of sight ({})", l.quest, l.who, l.name);
        note(world, line);
    }
}

fn step_watches(world: &mut World) {
    let list = world
        .get_resource::<StoryWorld>()
        .map(|w| w.watches.clone())
        .unwrap_or_default();
    if list.is_empty() {
        return;
    }
    let judged: Vec<(Standing, bool)> = {
        let book = world.get_resource::<crate::story::QuestBook>();
        let sw = world.get_resource::<StoryWorld>();
        list.into_iter()
            .map(|st| {
                let w = crate::quest_errands::wanted(book, sw, &st);
                (st, w)
            })
            .collect()
    };
    let mut kept = Vec::new();
    let mut spotted: Vec<String> = Vec::new();
    for (st, still) in judged {
        let watch = s(&st.action, "watch_name").unwrap_or_default().to_string();
        if !still || spotted.contains(&watch) {
            continue;
        }
        let range = st
            .action
            .get("range")
            .and_then(Json::as_f64)
            .unwrap_or(WATCH_M);
        if let Some(e) = named(world, &st.name)
            && sees_player(world, e, range)
        {
            let mut ev = StoryEvent::new("spotted");
            ev.actor = st.name.clone();
            ev.target = "player".into();
            ev.item = watch.clone();
            push_event(world, ev);
            let line = format!("{}: {} sees the player ({watch})", st.quest, st.name);
            note(world, line);
            spotted.push(watch);
            continue;
        }
        kept.push(st);
    }
    kept.retain(|st| {
        !spotted
            .iter()
            .any(|w| s(&st.action, "watch_name") == Some(w.as_str()))
    });
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>()
        && sw.watches.len() != kept.len()
    {
        sw.watches = kept;
        sw.version += 1;
    }
}

/// After a load: people still leaving walk again.
pub(crate) fn after_load(world: &mut World) {
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        for l in &mut sw.leaving {
            l.sent = false;
            l.unseen = 0.0;
            if let Some(lb) = l.look_back.as_mut() {
                lb.until = None;
            }
        }
    }
}

/// Who a name stands for, for a description.
pub fn describe(a: &Json) -> String {
    if let Some(w) = s(a, "watch") {
        return format!("{w} watch for the player");
    }
    let who = s(a, "leave").or(s(a, "remove")).unwrap_or("someone");
    match a.get("to") {
        Some(t) => format!("{who} leave for {t}"),
        None => format!("{who} go once out of sight"),
    }
}

// ------------------------------------------------------------------------------------- show

/// Whether the story's sight is drawn while the script gizmos show ([`crate::ScriptGizmos`]):
/// what each watcher sees, where people leaving are going and whether the camera holds them,
/// and who is looking back. Unreal's AI debugger draws perception the same way. On unless
/// this says otherwise; the editor's Story tab has the switch (👁 Sight).
#[derive(Resource, Clone, Copy, Debug)]
pub struct ShowSight(pub bool);

impl Default for ShowSight {
    fn default() -> Self {
        Self(true)
    }
}

/// Over the ground, so the lines aren't lost in it (m).
const LIFT: f64 = 0.06;
/// Watching: their sight. Sees the player: red.
const WATCHING: engine_debug::Color = [1.0, 0.55, 0.1, 1.0];
const SEES: engine_debug::Color = [1.0, 0.12, 0.1, 1.0];
/// On their way; the ring over the head is the camera holding them (yellow) or not (grey).
const GOING: engine_debug::Color = [0.25, 0.85, 1.0, 1.0];
const HELD: engine_debug::Color = [1.0, 0.9, 0.15, 1.0];
const FREE: engine_debug::Color = [0.6, 0.62, 0.66, 1.0];
/// A live run's way round out of the watchers' sight (yellow, [`HELD`], while it waits).
const SNEAK: engine_debug::Color = [0.3, 1.0, 0.45, 1.0];

/// Where someone's feet and the top of their head are: a capsule body is centred on them (the
/// editor's stand-ins); anyone else stands on their position, 1.8 m tall.
fn feet_and_top(world: &World, e: Entity, at: DVec3) -> (DVec3, DVec3) {
    use engine_core::prelude::Transform;
    use engine_render::{MeshRef, MeshRenderer, Shape};
    if let Some(MeshRenderer {
        mesh: MeshRef::Shape(Shape::Capsule { height, .. }),
        ..
    }) = world.get::<MeshRenderer>(e)
    {
        let scale = world.get::<Transform>(e).map_or(1.0, |t| t.scale.y as f64);
        let half = DVec3::Y * (*height as f64 * scale * 0.5);
        return (at - half, at + half);
    }
    (at, at + DVec3::Y * 1.8)
}

/// Whether there is sight to draw this frame: the gizmos show, 👁 Sight is on, and someone is
/// watching or leaving ([`draw_sight`] runs only then, as it needs the whole world).
pub fn sight_to_draw(
    gizmos: Option<Res<crate::ScriptGizmos>>,
    show: Option<Res<ShowSight>>,
    sw: Option<Res<StoryWorld>>,
    debug: Option<Res<engine_debug::DebugDraw>>,
    live: Option<Res<crate::live::LiveRun>>,
) -> bool {
    gizmos.is_some_and(|g| g.all())
        && show.is_none_or(|s| s.0)
        && debug.is_some()
        && (sw.is_some_and(|w| !w.watches.is_empty() || !w.leaving.is_empty())
            || live.is_some_and(|r| r.playing && r.sneak.is_some()))
}

/// Draws the story's sight for this frame (see [`ShowSight`]).
pub fn draw_sight(world: &mut World) {
    use engine_debug::{DebugDraw, DebugShape, DepthMode, ShapeStyle};
    if !world
        .get_resource::<crate::ScriptGizmos>()
        .is_some_and(|g| g.all())
        || world.get_resource::<ShowSight>().is_some_and(|s| !s.0)
        || !world.contains_resource::<DebugDraw>()
    {
        return;
    }
    let Some((watches, leaving)) = world
        .get_resource::<StoryWorld>()
        .map(|w| (w.watches.clone(), w.leaving.clone()))
    else {
        return;
    };
    // A live run keeping out of sight: its way round, and whether it waits; for a watch still
    // to begin, the people who will watch (drawn as watching already: their view is what the
    // way keeps out of).
    let live = world.get_resource::<crate::live::LiveRun>().and_then(|r| {
        let sn = r.sneak.as_ref()?;
        (r.playing && !sn.route.points.is_empty()).then(|| {
            (
                sn.route.points.clone(),
                sn.held.is_some() && !sn.gave_up,
                r.quest.clone(),
                sn.ahead.clone(),
            )
        })
    });
    let mut views: Vec<(String, f64, bool)> = watches
        .iter()
        .map(|st| {
            let range = st
                .action
                .get("range")
                .and_then(Json::as_f64)
                .unwrap_or(WATCH_M);
            (st.name.clone(), range, true)
        })
        .collect();
    if let Some((_, _, quest, Some((to, then)))) = &live {
        for w in crate::sneak::watchers_ahead(world, quest, to, then) {
            views.push((w.name, w.range, false));
        }
    }
    if views.is_empty() && leaving.is_empty() {
        return;
    }
    // The player's chest, for arrows to them.
    let me_body = player(world).and_then(|p| {
        let at = pos_of(world, p)?;
        let (feet, top) = feet_and_top(world, p, at);
        Some(feet.lerp(top, 0.6))
    });
    let mut shapes = Vec::new();
    // A line drawn twice, a hand's width apart, to read at a distance.
    type Shapes = Vec<(DebugShape, engine_debug::Color, DepthMode)>;
    let bold = |a: DVec3, b: DVec3, c: engine_debug::Color, out: &mut Shapes| {
        let side = (b - a).cross(DVec3::Y).normalize_or_zero() * 0.03;
        for o in [DVec3::ZERO, side] {
            out.push((
                DebugShape::Line { a: a + o, b: b + o },
                c,
                DepthMode::Tested,
            ));
        }
    };
    let up = DVec3::Y * LIFT;
    let mut drawn: Vec<String> = Vec::new();
    for (name, range, watching) in &views {
        if drawn.contains(name) {
            continue;
        }
        drawn.push(name.clone());
        let Some(e) = named(world, name) else {
            continue;
        };
        let Some(at) = pos_of(world, e) else {
            continue;
        };
        let range = *range;
        let rot = crate::cutscene::world_pose(world, e).map_or(Quat::IDENTITY, |t| t.rotation);
        let fwd = (rot * -Vec3::Z).as_dvec3().with_y(0.0).normalize_or_zero();
        let sees = *watching && sees_player(world, e, range);
        let c = if sees { SEES } else { WATCHING };
        let (feet, top) = feet_and_top(world, e, at);
        // About Y by `a`: the edges of what is ahead of them, and the arc at their range.
        let turn = |a: f64| {
            let (s, co) = a.sin_cos();
            DVec3::new(fwd.x * co + fwd.z * s, 0.0, -fwd.x * s + fwd.z * co)
        };
        let half = AHEAD_DOT.acos();
        let o = feet + up;
        bold(o, o + turn(half) * range, c, &mut shapes);
        bold(o, o + turn(-half) * range, c, &mut shapes);
        const ARC: usize = 32;
        for i in 0..ARC {
            let a0 = -half + 2.0 * half * i as f64 / ARC as f64;
            let a1 = -half + 2.0 * half * (i + 1) as f64 / ARC as f64;
            bold(o + turn(a0) * range, o + turn(a1) * range, c, &mut shapes);
        }
        shapes.push((
            DebugShape::Circle {
                center: o,
                normal: Vec3::Y,
                radius: SENSE_M as f32,
            },
            c,
            DepthMode::Tested,
        ));
        if sees && let Some(p) = me_body {
            shapes.push((
                DebugShape::Arrow {
                    from: top - DVec3::Y * 0.15,
                    to: p,
                    head: 0.4,
                },
                SEES,
                DepthMode::OnTop,
            ));
        }
    }
    // A live run keeping out of sight: its way round from the player, corner by corner.
    if let Some((points, waiting, _, _)) = live
        && let Some(at) = player(world).and_then(|p| pos_of(world, p))
    {
        let c = if waiting { HELD } else { SNEAK };
        let mut prev = at + up;
        for q in points {
            let q = q + up;
            bold(prev, q, c, &mut shapes);
            shapes.push((
                DebugShape::Circle {
                    center: q,
                    normal: Vec3::Y,
                    radius: 0.25,
                },
                c,
                DepthMode::Tested,
            ));
            prev = q;
        }
    }
    for l in &leaving {
        let Some(e) = named(world, &l.who) else {
            continue;
        };
        let Some(at) = pos_of(world, e) else {
            continue;
        };
        let (feet, top) = feet_and_top(world, e, at);
        if let Some(to) = l.to.map(DVec3::from_array) {
            let to = DVec3::new(to.x, feet.y, to.z) + up;
            bold(feet + up, to, GOING, &mut shapes);
            shapes.push((
                DebugShape::Circle {
                    center: to,
                    normal: Vec3::Y,
                    radius: ARRIVE_M as f32,
                },
                GOING,
                DepthMode::Tested,
            ));
        }
        // Seen at the last check: the camera holds them here.
        let held = l.unseen <= 0.0;
        for r in [0.32, 0.36] {
            shapes.push((
                DebugShape::Circle {
                    center: top + DVec3::Y * 0.25,
                    normal: Vec3::Y,
                    radius: r,
                },
                if held { HELD } else { FREE },
                DepthMode::OnTop,
            ));
        }
        let looking = l
            .look_back
            .as_ref()
            .is_some_and(|lb| lb.until.is_some() && !lb.done);
        if looking && let Some(p) = me_body {
            shapes.push((
                DebugShape::Arrow {
                    from: top - DVec3::Y * 0.15,
                    to: p,
                    head: 0.4,
                },
                GOING,
                DepthMode::OnTop,
            ));
        }
    }
    let mut debug = world.resource_mut::<DebugDraw>();
    for (shape, color, depth) in &shapes {
        debug.styled(
            shape,
            ShapeStyle {
                color: *color,
                duration: 0.0,
                depth: *depth,
            },
        );
    }
}
