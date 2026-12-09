//! Scenes: conversations said in the world while the player walks about (scripting-research.md
//! §32). Skyrim's scenes are phases of actions per actor (a line, a walk, a wait) that the
//! player can walk through; Valve's choreography puts lines, moves, looks and gestures on a
//! timeline and holds a section until the player is there. Here a scene is a `.yarn` node
//! started with `dialogue.scene` (or a stage's `{"scene": ...}`): its lines are said over the
//! speakers' heads one after another (and as subtitles), the camera stays the player's, a line
//! waits while the player is out of earshot of its speaker, options show on the conversation
//! screen or by walking (`#spot:`), and stage directions are commands:
//!
//! * `<<walk Kit "tavern.door">>`, `<<run Who Where>>` (add `wait` to wait until there): by
//!   the NPC module's `npc.order` when it takes the order, else a stand-in glide. The order is
//!   to hold there (a move order is let go on arrival, and they drift back to their post while
//!   the scene still plays); once no scene plays, those it held are let go.
//! * `<<camera "Kit Fenn">>`, `<<camera off>>`: the animation module's conversation camera
//!   (`anim.talk_camera`) frames the two of them, the player and Kit, while it is on. The
//!   conversation screen turns it on by itself; a scene only when its file says so.
//! * `<<face Who Target>>`, `<<pose Kit slumped>>` (`anim.pose`, the animation module's;
//!   `<<pose Kit slumped now>>` puts them straight into it, `<<pose Kit stand>>` lets go),
//!   `<<die Kit>>` (`rpg.kill`, else the story marks them dead: a `kill` event),
//!   `<<ignite tavern.common 5>>` (`fire.ignite`).
//! * `<<wait_near player "tavern.cellar" 2>>`, `<<wait_for fact>>`: the scene holds until then.
//!
//! An actor who dies before the scene is done with them ends it, and node `<Start>_Interrupted`
//! is said instead when the file has one.
//!
//! What isn't in a game (no NPC module, no fire) is done as a stand-in or noted in the log, so
//! a scene plays in the editor's courtyard and in tests as it will in the game.

use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::{Name, Transform};
use engine_core::registry::{ApiRegistry, call_api};
use mlua::Lua;
use serde_json::{Value as Json, json};

use crate::access::with_world_as;
use crate::quest_world::{StoryEvent, StoryWorld, player, pos_of, push_event};
use crate::story::cast;

/// A stand-in walk: someone the NPC module doesn't move goes straight there.
#[derive(Component, Debug, Clone, Copy)]
pub struct SceneWalk {
    pub to: DVec3,
    /// Meters a second.
    pub speed: f64,
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

fn who(world: &mut World, name: &str) -> Option<Entity> {
    if name.eq_ignore_ascii_case("player") {
        player(world)
    } else {
        cast(world, name)
    }
}

/// Where a name is (an entity, `"player"`, a place, a room).
pub fn where_is(world: &mut World, name: &str) -> Option<DVec3> {
    crate::quest_do::where_of(world, "", &json!(name))
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    (d.x * d.x + d.z * d.z).sqrt()
}

/// Turns `e` (about its up axis) to look at `target`.
pub(crate) fn face(world: &mut World, e: Entity, target: DVec3) {
    let Some(at) = pos_of(world, e) else {
        return;
    };
    let d = target - at;
    if d.x * d.x + d.z * d.z < 1e-6 {
        return;
    }
    // Forward is -Z.
    let yaw = (-d.x).atan2(-d.z) as f32;
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = engine_core::math::Quat::from_rotation_y(yaw);
    }
}

/// A stage direction (`__story_direct(what, a, b, c)`); what it returns, or how it was done.
fn direct(world: &mut World, what: &str, a: &str, b: &str, c: f64) -> Json {
    match what {
        "player" => json!(player(world).is_some()),
        "exists" => json!(who(world, a).is_some()),
        "where" => match where_is(world, a) {
            Some(p) => json!([p.x, p.y, p.z]),
            None => Json::Null,
        },
        "walk" | "run" => {
            let Some(e) = who(world, a) else {
                return json!(format!("there is no {a} to {what}"));
            };
            let Some(to) = where_is(world, b) else {
                return json!(format!("there is no {b} to {what} to"));
            };
            world.entity_mut(e).remove::<SceneWalk>();
            // The NPC module walks its own people ("ordered": how many took it), held there
            // while scenes play; anyone else glides.
            if has_api(world, "npc.order")
                && call_api(
                    world,
                    "npc.order",
                    json!({ "ids": e.to_bits(), "order": { "hold": [to.x, to.y, to.z] } }),
                )
                .is_ok_and(|out| out["ordered"].as_u64().unwrap_or(1) > 0)
            {
                world.entity_mut(e).insert(SceneHeld);
                return json!("npc");
            }
            let speed = if what == "run" { 3.6 } else { 1.4 };
            face(world, e, to);
            world.entity_mut(e).insert(SceneWalk { to, speed });
            json!("glide")
        }
        "near" => {
            let (Some(e), Some(to)) = (who(world, a), where_is(world, b)) else {
                return json!(false);
            };
            // In a room of that name counts as there.
            if world
                .get_resource::<engine_world::Indoors>()
                .and_then(|i| i.room(b))
                .is_some()
            {
                return json!(crate::quest_world::at_place(world, a, b));
            }
            json!(pos_of(world, e).is_some_and(|p| flat(p, to) <= c.max(0.1)))
        }
        "face" => {
            if let (Some(e), Some(to)) = (who(world, a), where_is(world, b)) {
                face(world, e, to);
            }
            Json::Null
        }
        "die" => {
            let Some(e) = who(world, a) else {
                return json!(format!("there is no {a} to die"));
            };
            world.entity_mut(e).remove::<SceneWalk>();
            if has_api(world, "rpg.kill")
                && call_api(world, "rpg.kill", json!({ "who": a, "cause": "story" })).is_ok()
            {
                return json!("rpg");
            }
            // The story's own death: the dead remembered, a kill event (what a Died would do).
            let dead = world
                .get_resource::<StoryWorld>()
                .is_some_and(|s| s.dead.contains(a));
            if !dead {
                world
                    .get_resource_or_insert_with(StoryWorld::default)
                    .dead
                    .insert(a.to_string());
                let mut ev = StoryEvent::new("kill");
                ev.target = a.to_string();
                ev.data = json!({ "cause": "story" });
                push_event(world, ev);
            }
            json!("story")
        }
        "pose" => {
            if !has_api(world, "anim.pose") {
                return json!("none");
            }
            // By Name or Talk tag (anim.pose finds names only); `now` skips getting down.
            let target = who(world, a).map_or(json!(a), |e| json!(e.to_bits()));
            match call_api(
                world,
                "anim.pose",
                json!({ "who": target, "pose": b, "now": c > 0.0 }),
            ) {
                Ok(_) => json!("anim"),
                Err(e) => json!(format!("anim.pose: {e}")),
            }
        }
        "camera" => {
            // The animation module's conversation camera (anim.talk_camera): over the player's
            // shoulder onto whoever of the two is speaking; "off" lets go.
            if !has_api(world, "anim.talk_camera") {
                return json!("none");
            }
            let args = if a.is_empty() || a.eq_ignore_ascii_case("off") {
                json!({ "off": true })
            } else {
                let (Some(e), Some(me)) = (who(world, a), player(world)) else {
                    return json!("none");
                };
                json!({ "speaker": e.to_bits(), "to": me.to_bits() })
            };
            json!(if call_api(world, "anim.talk_camera", args).is_ok() {
                "anim"
            } else {
                "none"
            })
        }
        "ignite" => {
            let Some(at) = where_is(world, a) else {
                return json!(format!("there is no {a} to set alight"));
            };
            if has_api(world, "fire.ignite") {
                let r = call_api(
                    world,
                    "fire.ignite",
                    json!({ "at": [at.x, at.y, at.z], "radius": if c > 0.0 { c } else { 4.0 } }),
                );
                return json!(if r.is_ok() { "fire" } else { "none" });
            }
            json!("none")
        }
        _ => Json::Null,
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.globals().set(
        "__story_direct",
        lua.create_function(
            |lua, (what, a, b, c): (String, Option<String>, Option<String>, Option<f64>)| {
                let out = with_world_as(lua, "scenes", |w| {
                    Ok(direct(
                        w,
                        &what,
                        a.as_deref().unwrap_or(""),
                        b.as_deref().unwrap_or(""),
                        c.unwrap_or(0.0),
                    ))
                })?;
                crate::convert::to_lua(lua, &out)
            },
        )?,
    )?;
    Ok(())
}

/// Someone a scene walked somewhere by the NPC module's hold order: let go (their order
/// cleared, back to their day) once no scene plays.
#[derive(Component, Debug, Clone, Copy)]
pub struct SceneHeld;

/// Those scenes held where they walked them are let go once no scene plays.
fn let_go_held(world: &mut World) {
    let held: Vec<Entity> = world
        .query_filtered::<Entity, With<SceneHeld>>()
        .iter(world)
        .collect();
    if held.is_empty() {
        return;
    }
    let playing = world
        .get_resource::<crate::story::StoryRuns>()
        .is_some_and(|r| r.runs.iter().any(|x| x.scene && !x.done));
    if playing {
        return;
    }
    for e in held {
        world.entity_mut(e).remove::<SceneHeld>();
        if has_api(world, "npc.order") {
            let _ = call_api(
                world,
                "npc.order",
                json!({ "ids": e.to_bits(), "order": "clear" }),
            );
        }
    }
}

/// Stand-in walks go on (game time); there, they stop. Those held by scenes are let go once
/// none plays.
pub(crate) fn step_walks(world: &mut World) {
    let_go_held(world);
    let dt = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.delta_secs_f64())
        .unwrap_or(1.0 / 60.0)
        .min(0.1);
    let walkers: Vec<(Entity, SceneWalk)> = world
        .query::<(Entity, &SceneWalk)>()
        .iter(world)
        .map(|(e, w)| (e, *w))
        .collect();
    for (e, w) in walkers {
        let Some(mut t) = world.get_mut::<Transform>(e) else {
            continue;
        };
        let mut d = w.to - t.translation;
        d.y = 0.0;
        let left = d.length();
        let step = w.speed * dt;
        if left <= step.max(0.05) {
            t.translation.x = w.to.x;
            t.translation.z = w.to.z;
            world.entity_mut(e).remove::<SceneWalk>();
        } else {
            t.translation += d / left * step;
        }
    }
}

/// The name an entity goes by.
pub fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}
