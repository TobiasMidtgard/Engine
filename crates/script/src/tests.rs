//! The runtime end to end: scripts in a temporary folder, run by the plugin in a headless app.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use serde_json::{Value, json};

use crate::{Script, ScriptActor, ScriptPlugin, ScriptRuntime, ScriptSettings};

// Round 65 and on: tests.rs is near the 1 MiB file limit, so new rounds keep their tests in
// tests/ (child modules see this file's helpers).
mod arms;
mod bounds;
mod candlemas;
mod christmas;
mod constable;
mod curfew;
mod harvest;
mod lady_day;
mod martinmas;
mod michaelmas;
mod necromancer;
mod offices;
mod revenant;
mod shrine_ale;

/// A scripts folder of its own for one test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "engine_script_test_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, source: &str) {
        let full = self.0.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, source).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An app at 30 frames a second that runs scripts from `folder`, checking files every frame.
fn app_in(folder: &Path) -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 30.0,
        });
    app.insert_resource(ScriptSettings {
        folder: folder.display().to_string(),
        hot_reload: true,
        poll_secs: 0.0,
        call_limit_ms: 250.0,
        memory_limit_mb: 64,
        debug_port: None,
        parallel_vms: None,
    });
    app.register_api(
        "test.add",
        "Adds a and b.",
        r#"{"a": 1, "b": 2}"#,
        |_, args| {
            Ok(json!(
                args["a"].as_f64().unwrap_or(0.0) + args["b"].as_f64().unwrap_or(0.0)
            ))
        },
    );
    app.add_plugins(ScriptPlugin);
    app
}

fn spawn_script(app: &mut App, name: &str, path: &str) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Transform::default(),
            Script::new(path),
        ))
        .id()
}

fn eval(app: &mut App, code: &str) -> Value {
    call_api(&mut app.world, "script.eval", json!({ "code": code }))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
}

fn errors(app: &mut App) -> Vec<String> {
    let all = call_api(&mut app.world, "script.errors", json!({})).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .map(|e| e["message"].as_str().unwrap_or("").to_string())
        .collect()
}

/// What `script.list` says about one loaded file.
fn file_info(app: &mut App, path: &str) -> Value {
    let list = call_api(&mut app.world, "script.list", json!({})).unwrap();
    list["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .cloned()
        .unwrap_or_else(|| panic!("{path} isn't loaded: {list}"))
}

/// Rewrites a file so its stamp changes even within one clock tick (the length differs).
fn edit(folder: &Folder, path: &str, source: &str) {
    folder.write(path, source);
}

const MOVER: &str = r#"
local Mover = {}
Mover.props = { speed = 3 }

function Mover:start()
	self.sum = test.add({ a = 2, b = 3 })
	self.frames = 0
end

function Mover:update(dt)
	self.frames += 1
	self.entity.position += vec3(self.props.speed * dt, 0, 0)
end

return Mover
"#;

#[test]
fn a_script_calls_engine_functions_and_moves_its_entity() {
    let folder = Folder::new();
    folder.write("mover.luau", MOVER);
    let mut app = app_in(&folder.0);
    let e = spawn_script(&mut app, "Mover", "mover");
    app.update_n(31);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let x = app.world.get::<Transform>(e).unwrap().translation.x;
    assert!(
        (2.5..3.5).contains(&x),
        "moved {x} m in about a second at 3 m/s"
    );
    assert_eq!(eval(&mut app, "world.find('Mover').script.sum"), json!(5));
}

#[test]
fn props_on_the_entity_override_the_defaults() {
    let folder = Folder::new();
    folder.write("mover.luau", MOVER);
    let mut app = app_in(&folder.0);
    let e = app
        .world
        .spawn((
            Name::new("Fast"),
            Transform::default(),
            Script::new("mover.luau").with_props(json!({ "speed": 30 })),
        ))
        .id();
    app.update_n(31);
    let x = app.world.get::<Transform>(e).unwrap().translation.x;
    assert!(x > 25.0, "{x}");
    // Changing the component's props reaches the running script.
    app.world.get_mut::<Script>(e).unwrap().props = json!({ "speed": 0 });
    app.update_n(2);
    let before = app.world.get::<Transform>(e).unwrap().translation.x;
    app.update_n(10);
    assert_eq!(app.world.get::<Transform>(e).unwrap().translation.x, before);
}

const TUNED: &str = r#"
local wave = require("lib/wave")
local Tuned = {}
Tuned.props = {
	-- @group Light
	lumens = 1800, -- at full brightness @range 0 5000 @unit lm
	tint = vec3(1, 0.5, 0.25),
	-- @group Motion
	swing = math.pi / 4, -- how far it sways @angle
	wave = { speed = 2, height = 0.5 }, -- how it bobs
	target = "Door", -- who hears it @entity
}

function Tuned:start()
	self.t = 0
	self.lit = true
end

function Tuned:update(dt)
	self.t += dt
	self.height = self.props.wave.height
	self.speed = self.props.wave.speed
	self.bob = wave.bob(self.t, 1)
end

return Tuned
"#;

#[test]
fn the_editor_reads_props_with_their_hints_and_the_live_state() {
    use crate::props::{self, PropKind};
    let folder = Folder::new();
    folder.write(
        "lib/wave.luau",
        "return { bob = function(t, s) return math.sin(t * s) end }",
    );
    folder.write("tuned.luau", TUNED);
    let mut app = app_in(&folder.0);
    // Before anything runs: read in a VM of its own.
    let read = props::of(&mut app.world, "tuned").unwrap();
    let names: Vec<&str> = read.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["lumens", "tint", "swing", "wave", "target"]);
    assert_eq!(read[0].unit.as_deref(), Some("lm"));
    assert!(read[0].slider);
    assert_eq!(read[0].group.as_deref(), Some("Light"));
    assert_eq!(read[0].line, 6);
    assert_eq!(read[1].kind, PropKind::Color);
    assert_eq!(read[2].kind, PropKind::Angle);
    assert!((read[2].default.as_f64().unwrap() - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    assert_eq!(read[3].kind, PropKind::Table);
    assert_eq!(read[3].doc, "how it bobs");
    assert_eq!(read[4].kind, PropKind::Entity);
    assert!(
        !app.world.contains_resource::<ScriptRuntime>(),
        "reading runs nothing"
    );
    // Files to pick from: scripts, not the shared modules.
    assert_eq!(props::files(&app.world), ["tuned.luau"]);
    // A new version on disk is read again; a broken one says why.
    folder.write(
        "tuned.luau",
        &TUNED.replace("@range 0 5000", "@range 0 9000 50"),
    );
    let read = props::of(&mut app.world, "tuned").unwrap();
    assert_eq!((read[0].max, read[0].step), (Some(9000.0), Some(50.0)));
    folder.write(
        "tuned.luau",
        &TUNED.replace("swing = math.pi / 4", "swing = math.pi /"),
    );
    let err = props::of(&mut app.world, "tuned").unwrap_err();
    assert!(err.contains("tuned.luau:9"), "{err}");
    folder.write("tuned.luau", TUNED);

    // Playing: a table prop set in part keeps its other defaults, and the panel sees `self`.
    let e = app
        .world
        .spawn((
            Name::new("Tuned"),
            Transform::default(),
            Script::new("tuned").with_props(json!({ "wave": { "speed": 3 } })),
        ))
        .id();
    app.update_n(3);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let state = props::state(&app.world, e).unwrap();
    let names: Vec<&str> = state.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["bob", "height", "lit", "speed", "t"]);
    let value = |n: &str| state.iter().find(|v| v.name == n).unwrap().value.clone();
    assert_eq!(value("height"), "0.5");
    assert_eq!(value("speed"), "3");
    assert_eq!(value("lit"), "true");
    let plain = app.world.spawn(Name::new("No script")).id();
    assert!(props::state(&app.world, plain).is_none());
}

const COUNTER_V1: &str = r#"
local Counter = {}
Counter.props = { step = 1, label = "one" }

function Counter:start()
	self.count = 0
end

function Counter:update(dt)
	self.count += self.props.step
end

function Counter:name()
	return "first"
end

return Counter
"#;

const COUNTER_V2: &str = r#"
local Counter = {}
Counter.props = { step = 1, label = "two" }

function Counter:start()
	self.count = 0
end

function Counter:update(dt)
	self.count += self.props.step
end

function Counter:name()
	return "second"
end

function Counter:on_reload()
	self.reloaded = (self.reloaded or 0) + 1
end

return Counter
"#;

#[test]
fn hot_reload_keeps_state_and_swaps_in_the_new_methods() {
    let folder = Folder::new();
    folder.write("counter.luau", COUNTER_V1);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Counter", "counter.luau");
    app.update_n(10);
    let before = eval(&mut app, "world.find('Counter').script.count")
        .as_f64()
        .unwrap();
    assert!(before >= 9.0, "{before}");
    edit(&folder, "counter.luau", COUNTER_V2);
    app.update_n(3);
    let s = "world.find('Counter').script";
    assert_eq!(eval(&mut app, &format!("{s}:name()")), json!("second"));
    assert_eq!(eval(&mut app, &format!("{s}.reloaded")), json!(1));
    // The count kept going: the instance wasn't restarted.
    let after = eval(&mut app, &format!("{s}.count")).as_f64().unwrap();
    assert!(after > before, "{before} -> {after}");
    // A default the instance doesn't override follows the file.
    assert_eq!(eval(&mut app, &format!("{s}.props.label")), json!("two"));
    assert_eq!(file_info(&mut app, "counter.luau")["version"], json!(2));
}

#[test]
fn a_broken_edit_keeps_the_old_code_running_until_it_is_fixed() {
    let folder = Folder::new();
    folder.write("counter.luau", COUNTER_V1);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Counter", "counter.luau");
    app.update_n(5);
    edit(
        &folder,
        "counter.luau",
        "local Counter = {\nfunction Counter:update(\nreturn",
    );
    app.update_n(3);
    let errs = errors(&mut app);
    assert!(
        errs.iter().any(|e| e.contains("counter.luau")),
        "the compile error names the file: {errs:?}"
    );
    let s = "world.find('Counter').script";
    assert_eq!(eval(&mut app, &format!("{s}:name()")), json!("first"));
    let a = eval(&mut app, &format!("{s}.count")).as_f64().unwrap();
    app.update_n(3);
    let b = eval(&mut app, &format!("{s}.count")).as_f64().unwrap();
    assert!(b > a, "still counting on the old code");
    assert!(file_info(&mut app, "counter.luau")["error"].is_string());

    edit(&folder, "counter.luau", COUNTER_V2);
    app.update_n(2);
    assert_eq!(eval(&mut app, &format!("{s}:name()")), json!("second"));
    assert!(file_info(&mut app, "counter.luau")["error"].is_null());
}

#[test]
fn restart_on_reload_starts_instances_again() {
    let folder = Folder::new();
    let source = |n: u32| {
        format!(
            "local S = {{ reload = \"restart\" }}\nfunction S:start() self.v = {n} \
             self.started = (self.started or 0) + 1 end\nreturn S\n"
        )
    };
    folder.write("r.luau", &source(1));
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "R", "r");
    app.update_n(2);
    folder.write("r.luau", &source(22));
    app.update_n(2);
    assert_eq!(eval(&mut app, "world.find('R').script.v"), json!(22));
    assert_eq!(eval(&mut app, "world.find('R').script.started"), json!(1));
}

#[test]
fn waits_count_world_time_on_the_entitys_own_clock() {
    let folder = Folder::new();
    folder.write(
        "waiter.luau",
        "local W = {}\nfunction W:start()\n\ttask.wait(1)\n\tself.done = true\nend\nreturn W\n",
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Normal", "waiter");
    let slow = spawn_script(&mut app, "Slow", "waiter");
    app.world.entity_mut(slow).insert(LocalTimeScale {
        factor: 0.5,
        ..Default::default()
    });
    app.update_n(25);
    assert_eq!(
        eval(&mut app, "world.find('Normal').script.done"),
        Value::Null
    );
    app.update_n(10);
    assert_eq!(
        eval(&mut app, "world.find('Normal').script.done"),
        json!(true)
    );
    assert_eq!(
        eval(&mut app, "world.find('Slow').script.done"),
        Value::Null
    );
    app.update_n(30);
    assert_eq!(
        eval(&mut app, "world.find('Slow').script.done"),
        json!(true)
    );
}

#[test]
fn tasks_tweens_and_every_run_and_stop_with_their_entity() {
    let folder = Folder::new();
    folder.write(
        "ticker.luau",
        r#"
local T = {}
function T:start()
	self.ticks = 0
	self:every(0.1, "tick")
	task.spawn(function()
		task.tween(0.5, function(a) self.alpha = a end, ease.smooth)
		self.tweened = true
	end)
end
function T:tick()
	self.ticks += 1
end
return T
"#,
    );
    let mut app = app_in(&folder.0);
    let e = spawn_script(&mut app, "Ticker", "ticker");
    app.update_n(8);
    // A task that waits 0 seconds comes back next frame, so the tween takes its half second.
    let alpha = eval(&mut app, "world.find('Ticker').script.alpha")
        .as_f64()
        .unwrap();
    assert!(alpha > 0.0 && alpha < 1.0, "{alpha}");
    app.update_n(23);
    let ticks = eval(&mut app, "world.find('Ticker').script.ticks")
        .as_f64()
        .unwrap();
    assert!((8.0..=11.0).contains(&ticks), "{ticks} ticks in a second");
    assert_eq!(
        eval(&mut app, "world.find('Ticker').script.alpha"),
        json!(1)
    );
    assert_eq!(
        eval(&mut app, "world.find('Ticker').script.tweened"),
        json!(true)
    );
    let tasks = |app: &mut App| {
        call_api(&mut app.world, "script.list", json!({})).unwrap()["tasks"]
            .as_u64()
            .unwrap()
    };
    assert!(tasks(&mut app) >= 1);
    app.world.despawn(e);
    app.update_n(2);
    assert_eq!(tasks(&mut app), 0, "the entity's tasks went with it");
}

#[test]
fn an_endless_loop_is_stopped_instead_of_freezing_the_game() {
    let folder = Folder::new();
    folder.write(
        "stuck.luau",
        "local S = {}\nfunction S:update()\n\twhile true do\n\t\tpcall(function() while true do end end)\n\tend\nend\nreturn S\n",
    );
    folder.write("mover.luau", MOVER);
    let mut app = app_in(&folder.0);
    app.world.resource_mut::<ScriptSettings>().call_limit_ms = 40.0;
    spawn_script(&mut app, "Stuck", "stuck");
    let mover = spawn_script(&mut app, "Mover", "mover");
    let t0 = std::time::Instant::now();
    app.update_n(3);
    assert!(t0.elapsed().as_secs_f32() < 5.0);
    let errs = errors(&mut app);
    assert!(errs.iter().any(|e| e.contains("too long")), "{errs:?}");
    // The other script kept running.
    assert!(app.world.get::<Transform>(mover).unwrap().translation.x > 0.0);
}

#[test]
fn scripts_cannot_reach_each_others_globals_or_change_the_libraries() {
    let folder = Folder::new();
    folder.write(
        "a.luau",
        "local A = {}\nfunction A:start()\n\tleaked = 42\n\tself.ok = pcall(function() string.upper = nil end)\nend\nreturn A\n",
    );
    folder.write(
        "b.luau",
        "local B = {}\nfunction B:start()\n\tself.seen = leaked\nend\nreturn B\n",
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "A", "a");
    app.update_n(1);
    spawn_script(&mut app, "B", "b");
    app.update_n(2);
    assert_eq!(eval(&mut app, "world.find('A').script.ok"), json!(false));
    assert_eq!(eval(&mut app, "world.find('B').script.seen"), Value::Null);
    assert_eq!(eval(&mut app, "string.upper('x')"), json!("X"));
}

#[test]
fn editing_a_required_module_reloads_the_scripts_that_use_it() {
    let folder = Folder::new();
    folder.write(
        "lib/numbers.luau",
        "return { value = function() return 1 end }\n",
    );
    folder.write(
        "user.luau",
        "local numbers = require('lib/numbers')\nlocal U = {}\nfunction U:update()\n\tself.v = numbers.value()\nend\nreturn U\n",
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "User", "user");
    app.update_n(2);
    assert_eq!(eval(&mut app, "world.find('User').script.v"), json!(1));
    folder.write(
        "lib/numbers.luau",
        "return { value = function() return 2 end } -- edited\n",
    );
    app.update_n(3);
    assert_eq!(eval(&mut app, "world.find('User').script.v"), json!(2));
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

#[test]
fn the_console_runs_expressions_and_statements() {
    let folder = Folder::new();
    folder.write("mover.luau", MOVER);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Mover", "mover");
    app.update_n(1);
    assert_eq!(eval(&mut app, "1 + 2"), json!(3));
    assert_eq!(eval(&mut app, "vec3(1, 2, 3) * 2"), json!([2, 4, 6]));
    assert_eq!(eval(&mut app, "test.add { a = 1, b = 1 }"), json!(2));
    assert_eq!(
        eval(
            &mut app,
            "local e = world.find('Mover') e.position = vec3(0, 5, 0) return e.position.y"
        ),
        json!(5)
    );
    let bad = call_api(
        &mut app.world,
        "script.eval",
        json!({"code": "test.nope()"}),
    );
    assert!(
        bad.unwrap_err().contains("test.add"),
        "suggests a near name"
    );
}

#[test]
fn messages_and_interactions_reach_scripts() {
    let folder = Folder::new();
    folder.write(
        "door.luau",
        r#"
local Door = {}
function Door:open(data)
	task.wait(0.2) -- event handlers run as tasks, so they may wait
	self.opened = data.by
end
function Door:on_interact(actor)
	self.used_by = actor.name
end
return Door
"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::Interact>();
    let door = spawn_script(&mut app, "Door", "door");
    let player = app.world.spawn(Name::new("Player")).id();
    app.update_n(1);
    call_api(
        &mut app.world,
        "script.send",
        json!({"entity": {"name": "Door"}, "event": "open", "data": {"by": "lever"}}),
    )
    .unwrap();
    app.world.write_message(engine_world::Interact {
        actor: player,
        target: door,
        from: DVec3::ZERO,
    });
    app.update_n(3);
    assert_eq!(
        eval(&mut app, "world.find('Door').script.used_by"),
        json!("Player")
    );
    assert_eq!(
        eval(&mut app, "world.find('Door').script.opened"),
        Value::Null
    );
    app.update_n(6);
    assert_eq!(
        eval(&mut app, "world.find('Door').script.opened"),
        json!("lever")
    );
}

const BELL: &str = r#"
local Bell = {}
Bell.signals = {
	rang = "times: number, by: Entity", -- each ring
}
function Bell:ring(by)
	self.times = (self.times or 0) + 1
	self:emit("rang", self.times, by)
end
function Bell:typo()
	self:emit("rnag")
end
return Bell
"#;

const EAR: &str = r#"
local Ear = {}
function Ear:start()
	self.heard = {}
	self.fixed = {}
	-- Code listeners: every ring, and only the next one; and a task that waits for one.
	local bell = world.find("Bell")
	bell:on("rang", function(times, by)
		table.insert(self.heard, `{times} by {by.name}`)
	end)
	self.first = 0
	bell:once("rang", function(times)
		self.first += times
	end)
	task.spawn(function()
		local times = task.wait_for(bell, "rang")
		self.waited = times
	end)
end
function Ear:hear(times, by)
	self.wired = `{times} {by.name}`
end
function Ear:fixed_values(a, b)
	table.insert(self.fixed, `{a} {b}`)
end
return Ear
"#;

/// Signals: `self:emit` reaches the methods wired in the emitter's Script component (with the
/// signal's values or fixed ones, `once`), `entity:on` / `entity:once` listeners and
/// `task.wait_for`; an undeclared signal and a wire to a missing method are errors that say so.
#[test]
fn signals_reach_wired_methods_and_listeners() {
    let folder = Folder::new();
    folder.write("bell.luau", BELL);
    folder.write("ear.luau", EAR);
    let mut app = app_in(&folder.0);
    let bell = app
        .world
        .spawn((
            Name::new("Bell"),
            Transform::default(),
            Script::new("bell")
                .connect("rang", "Ear", "hear")
                .connect("rang", "Ear", "missing"),
        ))
        .id();
    {
        let mut s = app.world.get_mut::<Script>(bell).unwrap();
        s.connections.push(crate::Connection {
            signal: "rang".into(),
            target: "Ear".into(),
            method: "fixed_values".into(),
            args: vec![json!(2), json!("open")],
            once: true,
        });
    }
    spawn_script(&mut app, "Ear", "ear");
    app.update_n(2);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    eval(
        &mut app,
        "world.find('Bell').script:ring(world.find('Ear'))",
    );
    app.update_n(2);
    eval(
        &mut app,
        "world.find('Bell').script:ring(world.find('Bell'))",
    );
    app.update_n(2);
    let ear = |app: &mut App, field: &str| eval(app, &format!("world.find('Ear').script.{field}"));
    assert_eq!(ear(&mut app, "wired"), json!("2 Bell"));
    assert_eq!(ear(&mut app, "heard"), json!(["1 by Ear", "2 by Bell"]));
    assert_eq!(ear(&mut app, "first"), json!(1), "once hears one ring");
    assert_eq!(ear(&mut app, "waited"), json!(1));
    assert_eq!(
        ear(&mut app, "fixed"),
        json!(["2 open"]),
        "fixed values, once"
    );
    let s = app.world.get::<Script>(bell).unwrap();
    assert_eq!(s.connections.len(), 2, "the once wire is spent");
    let errs = errors(&mut app);
    assert!(
        errs.iter()
            .any(|e| e.contains("has no method or state event missing")),
        "{errs:?}"
    );
    // A signal the class doesn't declare: the error lists the ones it does.
    let typo = call_api(
        &mut app.world,
        "script.eval",
        json!({"code": "world.find('Bell').script:typo()"}),
    )
    .unwrap_err();
    assert!(
        typo.contains("no signal \"rnag\" in signals (rang)"),
        "{typo}"
    );
    // The editor's reading: the signal with its values and comment, the methods.
    let declared = crate::props::declared(&mut app.world, "ear.luau").unwrap();
    let names: Vec<&str> = declared.methods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["hear", "fixed_values", "start"], "hooks last");
    assert_eq!(declared.methods[0].params, "times, by");
    let declared = crate::props::declared(&mut app.world, "bell.luau").unwrap();
    assert_eq!(
        declared.signals,
        [crate::props::Signal {
            name: "rang".into(),
            params: "times: number, by: Entity".into(),
            doc: "each ring".into(),
            line: 4,
        }]
    );
}

/// A visual script in the same conversation: its Bind node hears the bell's `rang` and runs
/// its custom event `ring`, which emits the graph's own `chimed` (wired to a Luau method); the
/// bell's `rang` is also wired straight to the graph's `hush`, which has no node yet.
#[test]
fn graphs_bind_emit_and_take_wired_signals() {
    use crate::graph::{Graph, Link, Node};
    let node = |id: u32, kind: &str, of: &str, values: Value| Node {
        id,
        kind: kind.into(),
        of: of.into(),
        at: [0, id as i32 * 100],
        values: serde_json::from_value(values).unwrap(),
    };
    let link = |a: u32, ap: &str, b: u32, bp: &str| Link {
        from: (a, ap.into()),
        to: (b, bp.into()),
    };
    let chime = Graph {
        signals: [("chimed".to_string(), "times: number".to_string())].into(),
        events: [
            ("ring".to_string(), "times: number, by: Entity".to_string()),
            ("hush".to_string(), String::new()),
        ]
        .into(),
        vars: [("last".to_string(), json!(0))].into(),
        nodes: vec![
            node(1, "event.start", "", json!({})),
            node(
                2,
                "signal.bind",
                "ring",
                json!({"entity": "Bell", "signal": "rang"}),
            ),
            node(3, "event.custom", "ring", json!({})),
            node(4, "var.set", "last", json!({})),
            node(5, "signal.emit", "chimed", json!({})),
        ],
        links: vec![
            link(1, "then", 2, "in"),
            link(3, "then", 4, "in"),
            link(3, "times", 4, "value"),
            link(4, "then", 5, "in"),
            link(3, "times", 5, "times"),
        ],
        ..Default::default()
    };
    let folder = Folder::new();
    folder.write("bell.luau", BELL);
    folder.write("chime.graph", &chime.to_text());
    folder.write(
        "listener.luau",
        "local L = {}\nfunction L:start() self.got = {} end\n\
         function L:chimed(times: number) table.insert(self.got, times) end\nreturn L\n",
    );
    let mut app = app_in(&folder.0);
    app.world.spawn((
        Name::new("Bell"),
        Transform::default(),
        Script::new("bell").connect("rang", "Chime", "hush"),
    ));
    app.world.spawn((
        Name::new("Chime"),
        Transform::default(),
        Script::new("chime.graph").connect("chimed", "Listener", "chimed"),
    ));
    spawn_script(&mut app, "Listener", "listener");
    app.update_n(2);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    for _ in 0..2 {
        eval(
            &mut app,
            "world.find('Bell').script:ring(world.find('Listener'))",
        );
        app.update_n(3);
    }
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    assert_eq!(eval(&mut app, "world.find('Chime').script.last"), json!(2));
    assert_eq!(
        eval(&mut app, "world.find('Listener').script.got"),
        json!([1, 2])
    );
    // The Details panel sees the graph's signal and its custom events as wire targets.
    let declared = crate::props::declared(&mut app.world, "chime.graph").unwrap();
    assert_eq!(declared.signals.len(), 1);
    assert_eq!(declared.signals[0].params, "times: number");
    let methods: Vec<&str> = declared.methods.iter().map(|m| m.name.as_str()).collect();
    assert!(
        methods.contains(&"ring") && methods.contains(&"hush"),
        "{methods:?}"
    );
}

/// Steps `app` until the script test run is over (at most `frames`); returns `script.tests`.
fn finish_tests(app: &mut App, frames: usize) -> Value {
    for _ in 0..frames {
        let state = call_api(&mut app.world, "script.tests", json!({})).unwrap();
        if state["state"] != "running" {
            return state;
        }
        app.update();
    }
    panic!(
        "the tests are still running: {}",
        call_api(&mut app.world, "script.tests", json!({})).unwrap()
    );
}

/// A run started before any script has run (the editor's empty scene: Play, then a test run)
/// times its tests from the world's clock, not from the new VM's zero: the first test used to
/// time out at once when the world had been running for longer than its limit.
#[test]
fn a_test_run_on_a_fresh_vm_times_from_the_world_clock() {
    let folder = Folder::new();
    folder.write(
        "quick.test.luau",
        "it('waits a frame', function(t)\n\tt:frames(1)\nend, 2)\n",
    );
    let mut app = app_in(&folder.0);
    // Twelve seconds of world time with nothing scripted: no VM yet.
    app.update_n(30 * 12);
    assert!(app.world.get_resource::<ScriptRuntime>().is_none());
    call_api(&mut app.world, "script.test", json!({})).unwrap();
    let done = finish_tests(&mut app, 300);
    assert_eq!(done["passed"], json!(1), "{done:#}");
    assert!(
        done["results"][0]["secs"].as_f64().unwrap() < 0.5,
        "{done:#}"
    );
}

const DOOR: &str = r#"
local Door = {}
Door.signals = { opened = "by: Entity" }
function Door:start() self.open = false end
function Door:on_interact(by)
	self.open = not self.open
	if self.open then self:emit("opened", by) end
end
return Door
"#;

#[test]
fn script_tests_run_in_the_game_and_report_each_test() {
    let folder = Folder::new();
    folder.write("door.luau", DOOR);
    folder.write(
        "door.test.luau",
        r#"local SPEC = { name = "Test door", components = { Transform = {}, Script = { path = "door.luau" } } }
local order = {}
describe("Door", function()
	before_each(function(t) table.insert(order, "before " .. t.name) end)
	it("opens when pressed", function(t)
		local door = t:spawn(SPEC)
		expect(door.script.open).to_be(false)
		t:press(door)
		expect(door.script.open).to_be(true)
	end)
	it("tells listeners who opened it", function(t)
		local door = t:spawn(SPEC)
		local heard = t:listen(door, "opened")
		t:press(door, t:find("Player"))
		t:frames(2)
		expect(heard.count).to_be(1)
		expect(heard.last[1]).to_be(t:find("Player"))
	end)
	it("waits world time", function(t)
		local before = world.time()
		t:wait(1)
		expect(world.time() - before).to_be_near(1, 0.05)
		expect({ 1, { a = vec3(1, 2, 3) } }).to_equal({ 1, { a = vec3(1, 2, 3) } })
		expect("lamp").never.to_contain("x")
		expect(function() error("boom") end).to_throw("boom")
	end)
	it("fails on the line of the expect", function(t)
		local n = 1 + 1
		expect(n).to_be(3)
	end)
	it("reports an error", function(t)
		local nothing: any = nil
		nothing.field = 1
	end)
	it("stops at its time limit", function(t)
		t:wait(5)
	end, 0.5)
	it.skip("is skipped", function(t) end)
	describe("after a test", function()
		it("left nothing behind", function(t)
			expect(world.find("Test door")).to_be_nil()
			expect(#order).to_be(7)
		end)
	end)
end)
"#,
    );
    folder.write(
        "broken.test.luau",
        "describe('x', function()\n\tit('y', function(t)\nend)\n",
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::Interact>();
    app.world.spawn(Name::new("Player"));
    let started = call_api(&mut app.world, "script.test", json!({})).unwrap();
    assert_eq!(started["files"], json!(2), "{started}");
    assert_eq!(
        started["broken"][0]["file"], "broken.test.luau",
        "{started}"
    );
    let done = finish_tests(&mut app, 30 * 10);
    let results = done["results"].as_array().unwrap();
    let status = |title: &str| {
        results
            .iter()
            .find(|r| r["title"] == title)
            .unwrap_or_else(|| panic!("no {title} in {done}"))
    };
    for passing in [
        "Door › opens when pressed",
        "Door › tells listeners who opened it",
        "Door › waits world time",
        "Door › after a test › left nothing behind",
    ] {
        assert_eq!(status(passing)["status"], "passed", "{}", status(passing));
    }
    let failed = status("Door › fails on the line of the expect");
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["message"], "expected 3, got 2");
    assert_eq!(failed["failed_at"], json!(29), "{failed}");
    assert_eq!(failed["line"], json!(27), "{failed}");
    let error = status("Door › reports an error");
    assert_eq!(error["status"], "failed");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("attempt to index nil"),
        "{error}"
    );
    assert_eq!(error["failed_at"], json!(33), "{error}");
    let slow = status("Door › stops at its time limit");
    assert_eq!(slow["status"], "failed");
    assert!(
        slow["message"]
            .as_str()
            .unwrap()
            .starts_with("didn't finish within 0.5 s"),
        "{slow}"
    );
    assert_eq!(status("Door › is skipped")["status"], "skipped");
    assert_eq!(done["passed"], json!(4), "{done}");
    // Three tests and the broken file.
    assert_eq!(done["failed"], json!(4), "{done}");
    assert_eq!(done["skipped"], json!(1), "{done}");

    // One test, by the line of its `it`; `only` picks too.
    call_api(
        &mut app.world,
        "script.test",
        json!({"file": "door.test.luau", "line": 5}),
    )
    .unwrap();
    let one = finish_tests(&mut app, 30 * 5);
    assert_eq!(one["results"].as_array().unwrap().len(), 1, "{one}");
    assert_eq!(one["passed"], json!(1), "{one}");
    folder.write(
        "focus.test.luau",
        "it('a', function(t) end)\nit.only('b', function(t) end)\n",
    );
    call_api(
        &mut app.world,
        "script.test",
        json!({"files": ["focus.test.luau"]}),
    )
    .unwrap();
    let focus = finish_tests(&mut app, 30);
    assert_eq!(focus["passed"], json!(1), "{focus}");
    assert_eq!(focus["skipped"], json!(1), "{focus}");
}

/// A test the watchdog stops (a call that runs past `call_limit_ms` without yielding) is
/// reported at once, and the run goes on: its worker never reaches the end, and the runner
/// used to wait out the test's whole time limit for it.
#[test]
fn a_test_the_watchdog_stops_fails_at_once() {
    let folder = Folder::new();
    folder.write(
        "spin.test.luau",
        "it('spins', function(t)\n\twhile true do end\nend)\nit('runs after', function(t)\n\tt:frames(1)\nend)\n",
    );
    let mut app = app_in(&folder.0);
    app.world.resource_mut::<ScriptSettings>().call_limit_ms = 40.0;
    call_api(&mut app.world, "script.test", json!({})).unwrap();
    // Well inside the 10 s (300 frames) a test may take.
    let done = finish_tests(&mut app, 30);
    assert_eq!(done["passed"], json!(1), "{done:#}");
    assert_eq!(done["failed"], json!(1), "{done:#}");
    let spun = &done["results"][0];
    assert!(
        spun["message"].as_str().unwrap().contains("stopped"),
        "{spun}"
    );
}

/// The test files that ship with the engine pass, in a world with lights and materials.
#[test]
fn the_shipped_script_tests_pass() {
    shipped_tests_pass(1.0 / 30.0);
}

/// At 4 frames a second too, the world stepping a quarter second a frame (its longest step),
/// as in the editor's headless screenshot runs: a test that counts on a short state or a
/// threshold crossing being seen fails there.
#[test]
fn the_shipped_script_tests_pass_at_four_frames_a_second() {
    shipped_tests_pass(0.25);
}

fn shipped_tests_pass(step_secs: f64) {
    use engine_assets::Assets;
    use engine_render::{MeshRenderer, PointLight, StandardMaterial};

    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scripts");
    let files = crate::testing::test_files(&shipped);
    assert!(files.len() >= 2, "{files:?}");
    let mut app = app_in(&shipped);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs });
    {
        let mut settings = app.world.resource_mut::<ScriptSettings>();
        settings.hot_reload = false;
        // The watchdog's real-time limit is not what these test: on CI's two busy cores a
        // resume that spawns and starts a script took longer than 250 ms once and was stopped
        // ("Drawbridge › starts raised", c76e768).
        settings.call_limit_ms = 5_000.0;
    }
    app.insert_resource(Assets::<StandardMaterial>::default());
    app.register_component::<MeshRenderer>("A mesh.")
        .register_component::<PointLight>("A light.")
        .register_component::<engine_world::Interactable>("Something the player can use.")
        .add_message::<engine_world::Interact>();
    app.world.spawn(Name::new("Player"));
    call_api(&mut app.world, "script.test", json!({})).unwrap();
    let done = finish_tests(&mut app, 30 * 60);
    assert_eq!(done["failed"], json!(0), "{done:#}");
    assert!(done["passed"].as_u64().unwrap() >= 8, "{done:#}");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

#[test]
fn errors_name_the_file_and_line_and_dont_repeat() {
    let folder = Folder::new();
    folder.write(
        "bad.luau",
        "local Bad = {}\nfunction Bad:update()\n\tlocal x = nil\n\tx.y = 1\nend\nreturn Bad\n",
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Bad", "bad");
    app.update_n(20);
    let errs = errors(&mut app);
    assert_eq!(errs.len(), 1, "logged once while it repeats: {errs:?}");
    assert!(errs[0].contains("bad.luau:4"), "{}", errs[0]);
}

#[test]
fn the_api_writes_and_edits_script_files() {
    let folder = Folder::new();
    let mut app = app_in(&folder.0);
    call_api(
        &mut app.world,
        "script.write",
        json!({"path": "made/hello.luau", "source": "local H = {}\nfunction H:start() self.n = 10 end\nreturn H\n"}),
    )
    .unwrap();
    spawn_script(&mut app, "Hello", "made/hello");
    app.update_n(2);
    assert_eq!(eval(&mut app, "world.find('Hello').script.n"), json!(10));
    call_api(
        &mut app.world,
        "script.edit",
        json!({"path": "made/hello.luau", "find": "self.n = 10", "replace": "self.n = 11"}),
    )
    .unwrap();
    // A restart takes the file as it is now, even before the poller has seen the edit.
    call_api(
        &mut app.world,
        "script.restart",
        json!({"entity": {"name": "Hello"}}),
    )
    .unwrap();
    app.update_n(1);
    assert_eq!(eval(&mut app, "world.find('Hello').script.n"), json!(11));
    assert!(
        call_api(
            &mut app.world,
            "script.write",
            json!({"path": "../escape.luau", "source": ""})
        )
        .is_err()
    );
    let missing = call_api(
        &mut app.world,
        "script.edit",
        json!({"path": "made/hello.luau", "find": "nothing like this", "replace": ""}),
    );
    assert!(missing.is_err());
    let types = call_api(&mut app.world, "script.types", json!({})).unwrap();
    let text = std::fs::read_to_string(types["file"].as_str().unwrap()).unwrap();
    assert!(
        text.contains("declare test: {"),
        "registered functions are typed"
    );
    assert!(text.contains("add: (args:"), "{text}");
}

#[test]
fn animated_materials_edit_one_material_of_their_own() {
    use engine_assets::Assets;
    use engine_render::{MeshRenderer, Shape, StandardMaterial};

    let folder = Folder::new();
    folder.write(
        "glow.luau",
        "local G = {}\nfunction G:update(dt)\n\tself.t = (self.t or 0) + dt\n\tself.entity:material({ emissive_strength = 10 * self.t })\nend\nreturn G\n",
    );
    let mut app = app_in(&folder.0);
    app.insert_resource(Assets::<StandardMaterial>::default());
    let e = app
        .world
        .spawn((
            Name::new("Glow"),
            Transform::default(),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 1.0,
                    segments: 8,
                },
                StandardMaterial::color(1.0, 1.0, 1.0),
            ),
            Script::new("glow"),
        ))
        .id();
    app.update_n(20);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let own = app.world.get::<crate::OwnMaterial>(e).unwrap().0;
    let materials = app.world.resource::<Assets<StandardMaterial>>();
    assert_eq!(materials.len(), 1, "one material, edited in place");
    assert!(materials.get(own).unwrap().emissive_strength > 5.0);
    app.world.despawn(e);
    app.update_n(2);
    assert_eq!(
        app.world.resource::<Assets<StandardMaterial>>().len(),
        0,
        "freed with it"
    );
}

/// The showcase's courtyard and lever, as shipped, run without errors: the director builds its
/// lanterns and orrery, the lever's pull plays the ritual through.
#[test]
fn the_showcase_courtyard_builds_and_plays_its_ritual() {
    use engine_assets::Assets;
    use engine_render::{MeshRenderer, PointLight, StandardMaterial};

    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scripts");
    let mut app = app_in(&shipped);
    app.world.resource_mut::<ScriptSettings>().hot_reload = false;
    app.insert_resource(Assets::<StandardMaterial>::default());
    app.register_component::<MeshRenderer>("A mesh.")
        .register_component::<PointLight>("A light.")
        .register_component::<engine_world::Interactable>("Usable.")
        .add_message::<engine_world::Interact>();
    for name in ["vfx.spawn", "vfx.beam"] {
        app.register_api(name, "Stub.", "{}", |_, _| Ok(Value::Null));
    }
    let mut commands_queue = bevy_ecs::world::CommandQueue::default();
    let mut commands = Commands::new(&mut commands_queue, &app.world);
    crate::demo::spawn_demo(&mut commands, DVec3::new(70.0, 0.0, -105.0));
    commands_queue.apply(&mut app.world);
    // The swarm arrives 40 wisps a frame (courtyard.luau's WISPS_A_FRAME).
    app.update_n(12);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let lanterns = eval(&mut app, "#world.find_all('Lantern ')");
    assert_eq!(lanterns, json!(12));
    // The portcullis's state machine runs; its tour stops' press raises it.
    let gate = "world.find('Courtyard gate').script.state";
    assert_eq!(eval(&mut app, gate), json!("closed"));
    let (name, args) = crate::demo::GATE_PRESS;
    call_api(&mut app.world, name, serde_json::from_str(args).unwrap()).unwrap();
    assert_eq!(eval(&mut app, gate), json!("opening"));
    // The rune seal's: two runes leave it sealed, the third opens it.
    let seal = "local s = world.find('Rune seal').script return";
    assert_eq!(
        eval(&mut app, &format!("{seal} s:in_state('sealed')")),
        json!(true)
    );
    assert_eq!(eval(&mut app, "#world.find_all(' rune')"), json!(3));
    let (name, args) = crate::demo::SEAL_TWO;
    call_api(&mut app.world, name, serde_json::from_str(args).unwrap()).unwrap();
    let e = eval(&mut app, "return world.find('Rune seal').id")
        .as_u64()
        .unwrap();
    let live = crate::states::live(&app.world, Entity::from_bits(e)).unwrap();
    assert_eq!(live.current, ["left_lit", "middle_dark", "right_lit"]);
    assert_eq!(live.done.iter().collect::<Vec<_>>(), ["left", "right"]);
    let (name, args) = crate::demo::SEAL_ALL;
    call_api(&mut app.world, name, serde_json::from_str(args).unwrap()).unwrap();
    assert_eq!(eval(&mut app, &format!("{seal} s.state")), json!("opening"));
    // The swarm: wisps on the actor VMs.
    let wisps = eval(&mut app, "#world.find_all('Wisp ')");
    assert_eq!(wisps, json!(320));
    let list = call_api(&mut app.world, "script.list", json!({})).unwrap();
    let on_actors = list["instances"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["path"] == "showcase/wisp.luau" && i["vm"].as_u64() > Some(0))
        .count();
    assert_eq!(on_actors, 320, "{}", list["vms"]);
    const WISP_HEIGHT: &str =
        "local s = 0 for _, w in world.find_all('Wisp ') do s += w.position.y end return s / 320";
    let resting = eval(&mut app, WISP_HEIGHT).as_f64().unwrap();
    // No tour stop's camera stands in the swarm: a wisp passing a hand's width from the lens
    // fills the frame (one hid the crystal stop). Orbits swing 0.5 m and lag, so keep a meter.
    let widest = eval(
        &mut app,
        "local m = 0 for _, w in world.find_all('Wisp ') do \
         m = math.max(m, math.sqrt(w.position.x ^ 2 + w.position.z ^ 2)) end return m",
    )
    .as_f64()
    .unwrap();
    for view in crate::demo::VIEWS {
        let out = view.eye[0].hypot(view.eye[2]);
        assert!(
            out > widest + 1.0,
            "{}: camera {out:.2} m out, wisps to {widest:.2} m",
            view.key
        );
    }
    assert!(
        eval(&mut app, "world.find('Ring 3') ~= nil")
            .as_bool()
            .unwrap()
    );

    // The live-values stop: its logpoints sit on lines with code, and fill in.
    for (name, args) in crate::demo::LIVE_VALUES_ON {
        let out = call_api(&mut app.world, name, serde_json::from_str(args).unwrap()).unwrap();
        if *name == "script.logpoint" {
            assert_eq!(out["at"], out["line"], "{args} moved: {out}");
        }
    }
    app.update_n(2);
    let (_, values) = app
        .world
        .resource::<crate::ScriptRuntime>()
        .debugger
        .inline_values("showcase/courtyard.luau");
    assert_eq!(values.len(), 5, "{values:?}");
    assert!(values[&32].starts_with("glow = "), "{values:?}");
    call_api(&mut app.world, "script.logpoint", json!({"clear": true})).unwrap();

    // The profiler stops' recording, over the ritual.
    call_api(
        &mut app.world,
        "script.profile",
        json!({"seconds": 0, "hz": 4000}),
    )
    .unwrap();
    let lever = eval(&mut app, "world.find('Ritual lever').id")
        .as_u64()
        .unwrap();
    let player = app.world.spawn(Name::new("Player")).id();
    app.world.write_message(engine_world::Interact {
        actor: player,
        target: Entity::from_bits(lever),
        from: DVec3::ZERO,
    });
    // The ritual peaks about 6 s after the pull (the tour's ritual stop counts on it) and is
    // over by 13 s.
    app.update_n(30 * 6);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let director = "world.find('Courtyard director').script";
    assert_eq!(eval(&mut app, &format!("{director}.busy")), json!(true));
    let risen = eval(&mut app, WISP_HEIGHT).as_f64().unwrap();
    assert!(
        risen > resting + 3.0,
        "the swarm rises: {resting} -> {risen}"
    );
    assert!(
        eval(&mut app, &format!("{director}.flare"))
            .as_f64()
            .unwrap()
            > 1.2
    );
    app.update_n(30 * 8);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    assert_eq!(eval(&mut app, &format!("{director}.busy")), json!(false));
    // The pull is wired to the crystal graph's `flare` custom event too.
    assert_eq!(
        eval(&mut app, "world.find('Graph crystal').script.flares"),
        json!(1)
    );
    let profile = call_api(&mut app.world, "script.profile", json!({"stop": true})).unwrap();
    assert!(profile["samples"].as_u64().unwrap() > 10, "{profile}");
    let functions = profile["functions"].as_array().unwrap();
    assert!(
        functions
            .iter()
            .any(|f| f["name"] == "update" && f["source"] == "showcase/courtyard.luau"),
        "{profile}"
    );
    assert!(
        functions.iter().any(|f| f["engine"] == true),
        "engine calls are entries of their own: {profile}"
    );
    assert!(
        functions
            .iter()
            .any(|f| f["name"] == "parallel_update" && f["source"] == "showcase/wisp.luau"),
        "the actor VMs' samples are in it: {profile}"
    );
    // The error stop's typo is on a line the board shows once scrolled to `update`.
    let source = std::fs::read_to_string(shipped.join(crate::demo::COURTYARD_SCRIPT)).unwrap();
    let typo_line = source
        .lines()
        .position(|l| l.contains("local glow = lamp.dim * ("))
        .expect("the error stop's line is in the director script")
        + 1;
    assert!((17..17 + 28).contains(&typo_line), "{typo_line}");
    let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
    assert!(log.as_array().unwrap().is_empty(), "{log}");
}

#[test]
fn positions_a_script_keeps_follow_a_world_shift() {
    let folder = Folder::new();
    folder.write(
        "keeper.luau",
        r#"
local K = {}
function K:start()
	self.home = vec3(1, 2, 3)
end
function K:on_world_shift(shift)
	self.home = shift:point(self.home)
end
return K
"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::WorldShift>();
    spawn_script(&mut app, "Keeper", "keeper");
    app.update_n(2);
    app.world
        .write_message(engine_world::WorldShift::translate(DVec3::new(
            100.0, 0.0, -50.0,
        )));
    app.update_n(1);
    assert_eq!(
        eval(&mut app, "world.find('Keeper').script.home"),
        json!([101, 2, -47])
    );
}

const COUNTER: &str = "local Counter = {}
function Counter:start()
	self.count = 0
end
function Counter:update(dt)
	local step = 2
	self.count += step
	local double = self.count * 2
end
return Counter
";

/// A small Debug Adapter Protocol client, as VS Code talks to the debugger.
struct Client {
    stream: std::net::TcpStream,
    reader: std::io::BufReader<std::net::TcpStream>,
    seq: i64,
    events: Vec<Value>,
}

impl Client {
    fn connect(port: u16) -> Self {
        let stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(20)))
            .unwrap();
        let reader = std::io::BufReader::new(stream.try_clone().unwrap());
        Self {
            stream,
            reader,
            seq: 0,
            events: Vec::new(),
        }
    }

    fn read(&mut self) -> Value {
        crate::dap::read_message(&mut self.reader).expect("the debugger went away")
    }

    /// Sends a request without waiting for its response (which lands in `events`).
    fn send(&mut self, command: &str, arguments: Value) {
        use std::io::Write;
        self.seq += 1;
        let message = json!({"seq": self.seq, "type": "request", "command": command,
            "arguments": arguments});
        self.stream.write_all(&crate::dap::frame(&message)).unwrap();
    }

    /// Sends a request and returns its response's body (panics when it failed).
    fn request(&mut self, command: &str, arguments: Value) -> Value {
        self.send(command, arguments);
        loop {
            let m = self.read();
            if m["type"] == "response" && m["request_seq"] == self.seq {
                assert_eq!(m["success"], json!(true), "{command}: {m}");
                return m["body"].clone();
            }
            self.events.push(m);
        }
    }

    fn event(&mut self, name: &str) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["event"] == name) {
            return self.events.remove(i)["body"].clone();
        }
        loop {
            let m = self.read();
            if m["event"] == name {
                return m["body"].clone();
            }
            self.events.push(m);
        }
    }

    fn variable(&mut self, reference: &Value, name: &str) -> Value {
        let vars = self.request("variables", json!({"variablesReference": reference}));
        vars["variables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("no {name} in {vars}"))
    }
}

/// Runs frames while a client thread drives the debugger: a stop no longer holds a frame, so
/// the frames go on (the stopped script and the world's time wait) until it is done.
fn run_while_client(app: &mut App, client: &std::thread::JoinHandle<()>) {
    let start = std::time::Instant::now();
    while !client.is_finished() && start.elapsed().as_secs() < 60 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn the_debugger_stops_at_a_breakpoint_shows_variables_and_steps() {
    let folder = Folder::new();
    folder.write("debug/counter.luau", COUNTER);
    let mut app = app_in(&folder.0);
    let counter = spawn_script(&mut app, "Counter", "debug/counter");
    app.update_n(2);
    let port = call_api(&mut app.world, "script.debug", json!({"port": 0})).unwrap()["port"]
        .as_u64()
        .unwrap() as u16;
    let file = std::path::absolute(folder.0.join("debug/counter.luau"))
        .unwrap()
        .display()
        .to_string();

    // The client drives the session from its own thread while the game runs frames here; a
    // stop holds `app.update()` until the client continues.
    let client = std::thread::spawn(move || {
        let mut c = Client::connect(port);
        let caps = c.request("initialize", json!({"adapterID": "engine-luau"}));
        assert_eq!(caps["supportsLogPoints"], json!(true));
        c.event("initialized");
        c.request("attach", json!({}));
        let set = c.request(
            "setBreakpoints",
            json!({"source": {"path": file}, "breakpoints": [
                {"line": 7, "condition": "self.count >= 4"}
            ]}),
        );
        assert_eq!(set["breakpoints"][0]["verified"], json!(true), "{set}");
        assert_eq!(set["breakpoints"][0]["line"], json!(7));
        c.request("configurationDone", json!({}));

        let stopped = c.event("stopped");
        assert_eq!(stopped["reason"], json!("breakpoint"));
        let stack = c.request("stackTrace", json!({"threadId": 1}));
        let top = &stack["stackFrames"][0];
        assert_eq!(top["name"], json!("update"), "{stack}");
        assert_eq!(top["line"], json!(7));
        assert!(
            top["source"]["path"]
                .as_str()
                .unwrap()
                .ends_with("counter.luau")
        );
        let scopes = c.request("scopes", json!({"frameId": top["id"]}));
        let locals = scopes["scopes"][0]["variablesReference"].clone();
        assert_eq!(c.variable(&locals, "step")["value"], json!("2"));
        let this = c.variable(&locals, "self");
        let count: f64 = c.variable(&this["variablesReference"], "count")["value"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!(count >= 4.0, "the condition held: {count}");
        let sum = c.request(
            "evaluate",
            json!({"expression": "self.count + step", "frameId": top["id"], "context": "watch"}),
        );
        assert_eq!(sum["result"], json!((count + 2.0).to_string()));

        c.request("next", json!({"threadId": 1}));
        assert_eq!(c.event("stopped")["reason"], json!("step"));
        let stack = c.request("stackTrace", json!({"threadId": 1}));
        assert_eq!(stack["stackFrames"][0]["line"], json!(8), "{stack}");
        let now = c.request(
            "evaluate",
            json!({"expression": "self.count", "frameId": 0}),
        );
        assert_eq!(now["result"], json!((count + 2.0).to_string()));

        c.request(
            "setBreakpoints",
            json!({"source": {"path": file}, "breakpoints": []}),
        );
        c.request("continue", json!({"threadId": 1}));
        c.request("disconnect", json!({}));
    });
    run_while_client(&mut app, &client);
    client.join().expect("the debug session failed");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let before = eval(&mut app, "world.find('Counter').script.count")
        .as_f64()
        .unwrap();
    app.update_n(3);
    let after = eval(&mut app, "world.find('Counter').script.count")
        .as_f64()
        .unwrap();
    assert_eq!(
        after,
        before + 6.0,
        "the script runs on after the client left"
    );
    assert!(app.world.get::<Script>(counter).is_some());
}

#[test]
fn logpoints_print_values_without_stopping_and_survive_a_reload() {
    let folder = Folder::new();
    folder.write("debug/counter.luau", COUNTER);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Counter", "debug/counter");
    app.update_n(2);
    let set = call_api(
        &mut app.world,
        "script.logpoint",
        json!({"path": "debug/counter.luau", "line": 8, "message": "count = {self.count}", "log": true}),
    )
    .unwrap();
    assert_eq!(set["at"], json!(8), "{set}");
    app.update_n(3);
    let count = eval(&mut app, "world.find('Counter').script.count")
        .as_f64()
        .unwrap();
    let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
    let lines: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l.as_str())
        .collect();
    assert_eq!(lines.len(), 3, "once a frame: {log}");
    assert_eq!(lines[2], format!("debug/counter.luau:8: count = {count}"));
    let inline = |app: &mut App| {
        app.world
            .resource::<crate::ScriptRuntime>()
            .debugger
            .inline_values("debug/counter.luau")
    };
    let (v1, values) = inline(&mut app);
    assert_eq!(values.get(&8).cloned(), Some(format!("count = {count}")));

    // A hot reload moves the logpoint onto the new code.
    edit(
        &folder,
        "debug/counter.luau",
        &COUNTER.replace("local step = 2", "local step = 3"),
    );
    app.update_n(2);
    let (v2, values) = inline(&mut app);
    assert!(v2 > v1);
    let count = eval(&mut app, "world.find('Counter').script.count")
        .as_f64()
        .unwrap();
    assert_eq!(values.get(&8).cloned(), Some(format!("count = {count}")));

    let removed = call_api(&mut app.world, "script.logpoint", json!({"clear": true})).unwrap();
    assert_eq!(removed["removed"], json!(1));
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

#[test]
fn the_debugger_steps_over_waits_in_tasks_and_pauses_on_request() {
    let folder = Folder::new();
    folder.write(
        "debug/waiter.luau",
        "local Waiter = {}
function Waiter:start()
	self.n = 0
	while true do
		self.n += 1
		task.wait(0.1)
	end
end
return Waiter
",
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Waiter", "debug/waiter");
    app.update_n(2);
    let port = call_api(&mut app.world, "script.debug", json!({"port": 0})).unwrap()["port"]
        .as_u64()
        .unwrap() as u16;
    let file = std::path::absolute(folder.0.join("debug/waiter.luau"))
        .unwrap()
        .display()
        .to_string();
    let client = std::thread::spawn(move || {
        let mut c = Client::connect(port);
        c.request("initialize", json!({}));
        c.request("attach", json!({}));
        c.request(
            "setBreakpoints",
            json!({"source": {"path": file}, "breakpoints": [{"line": 6}]}),
        );
        c.request("configurationDone", json!({}));
        assert_eq!(c.event("stopped")["reason"], json!("breakpoint"));
        let n =
            c.request("evaluate", json!({"expression": "self.n", "frameId": 0}))["result"].clone();
        c.request(
            "setBreakpoints",
            json!({"source": {"path": file}, "breakpoints": []}),
        );
        // Over the wait: the task yields, and the step ends when it runs again, a few frames
        // later, still in start().
        c.request("next", json!({"threadId": 1}));
        assert_eq!(c.event("stopped")["reason"], json!("step"));
        let top = c.request("stackTrace", json!({"threadId": 1}))["stackFrames"][0].clone();
        assert_eq!(top["name"], json!("start"), "{top}");
        assert_eq!(
            c.request("evaluate", json!({"expression": "self.n", "frameId": 0}))["result"],
            n,
            "stopped before the loop counted again"
        );
        // A pause sent right behind a continue, before its answer (the two read in one
        // frame, as a client that doesn't wait sends them), pauses: it used to be taken as a
        // request to the stop that was ending, and dropped (CI, now and then).
        c.send("continue", json!({"threadId": 1}));
        c.request("pause", json!({"threadId": 1}));
        assert_eq!(c.event("stopped")["reason"], json!("pause"));
        // And one sent once the continue was answered.
        c.request("continue", json!({"threadId": 1}));
        c.request("pause", json!({"threadId": 1}));
        assert_eq!(c.event("stopped")["reason"], json!("pause"));
        c.request("continue", json!({"threadId": 1}));
        c.request("disconnect", json!({}));
    });
    run_while_client(&mut app, &client);
    client.join().expect("the debug session failed");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let before = eval(&mut app, "world.find('Waiter').script.n")
        .as_f64()
        .unwrap();
    app.update_n(10);
    let after = eval(&mut app, "world.find('Waiter').script.n")
        .as_f64()
        .unwrap();
    assert!(after > before, "the task runs on after the client left");
}

#[test]
fn error_locations_and_gists_are_read_from_messages() {
    use crate::runtime::{error_gist, error_location};
    let runtime = "runtime error: showcase/courtyard.luau:31: attempt to perform arithmetic (mul) \
                   on nil and number\nstack traceback:\n\tshowcase/courtyard.luau:31: in function 'update'";
    assert_eq!(
        error_location(runtime),
        Some(("showcase/courtyard.luau".into(), 31))
    );
    assert_eq!(
        error_gist(runtime),
        "attempt to perform arithmetic (mul) on nil and number"
    );
    // An engine call's error names the call; the traceback names the line.
    let callback = "runtime error: test.fail: no such thing\nstack traceback:\n\t[C]: in ?\n\t\
                    lib/util.lua:7: in function 'go'";
    assert_eq!(error_location(callback), Some(("lib/util.lua".into(), 7)));
    assert_eq!(error_gist(callback), "test.fail: no such thing");
    assert_eq!(error_location("no place at all: 3"), None);
}

#[test]
fn runtime_errors_mark_their_line_until_the_file_is_fixed() {
    let folder = Folder::new();
    folder.write(
        "faulty.luau",
        "local F = {}\nfunction F:update()\n\tlocal x = nil\n\tx.y = 1\nend\nreturn F\n",
    );
    folder.write(
        "calls.luau",
        "local C = {}\nfunction C:update()\n\ttest.fail({})\nend\nreturn C\n",
    );
    let mut app = app_in(&folder.0);
    app.register_api("test.fail", "Fails.", "{}", |_, _| {
        Err("no such thing".to_string())
    });
    spawn_script(&mut app, "Faulty", "faulty");
    spawn_script(&mut app, "Calls", "calls");
    app.update_n(10);
    let fault = &file_info(&mut app, "faulty.luau")["fault"];
    assert_eq!(fault["line"], json!(4), "{fault}");
    assert!(
        fault["message"]
            .as_str()
            .unwrap()
            .contains("attempt to index nil"),
        "{fault}"
    );
    assert!(
        fault["count"].as_u64().unwrap() >= 9,
        "counted every time: {fault}"
    );
    let fault = &file_info(&mut app, "calls.luau")["fault"];
    assert_eq!(
        fault["line"],
        json!(3),
        "an engine call's error marks the call: {fault}"
    );
    assert!(
        fault["message"].as_str().unwrap().contains("test.fail"),
        "{fault}"
    );

    edit(
        &folder,
        "faulty.luau",
        "local F = {}\nfunction F:update()\n\tlocal x = {}\n\tx.y = 1\nend\nreturn F\n",
    );
    app.update_n(3);
    assert_eq!(file_info(&mut app, "faulty.luau")["fault"], Value::Null);
}

const BUSY: &str = "local Busy = {}
local function hot(n)
\tlocal s = 0
\tfor i = 1, n do
\t\ts += math.sin(i) * math.cos(i)
\tend
\treturn s
end
local function cold(n)
\tlocal s = 0
\tfor i = 1, n do s += i end
\treturn s
end
function Busy:update(dt)
\tself.a = hot(20000)
\tself.b = cold(500)
\ttest.slow({ ms = 1 })
end
return Busy
";

#[test]
fn the_profiler_finds_the_hot_function_its_lines_and_slow_engine_calls() {
    let folder = Folder::new();
    folder.write("busy.luau", BUSY);
    let mut app = app_in(&folder.0);
    app.register_api("test.slow", "Busy-waits ms.", r#"{"ms": 1}"#, |_, args| {
        let until = std::time::Instant::now()
            + std::time::Duration::from_secs_f64(args["ms"].as_f64().unwrap_or(1.0) / 1000.0);
        while std::time::Instant::now() < until {
            std::hint::spin_loop();
        }
        Ok(Value::Null)
    });
    spawn_script(&mut app, "Busy", "busy");
    app.update_n(2);
    let started = call_api(
        &mut app.world,
        "script.profile",
        json!({"seconds": 0, "hz": 5000}),
    )
    .unwrap();
    assert_eq!(started["recording"], json!(true));
    let t0 = std::time::Instant::now();
    while t0.elapsed() < std::time::Duration::from_millis(700) {
        app.update();
    }
    let report = call_api(
        &mut app.world,
        "script.profile",
        json!({"stop": true, "folded": true}),
    )
    .unwrap();
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    assert_eq!(report["recording"], json!(false));
    assert!(report["samples"].as_u64().unwrap() > 40, "{report}");
    let functions = report["functions"].as_array().unwrap();
    let find = |name: &str| {
        functions
            .iter()
            .find(|f| f["name"] == name)
            .unwrap_or_else(|| panic!("no {name} in {report}"))
    };
    let pct = |f: &Value, key: &str| f[key].as_f64().unwrap();
    let (update, hot, slow) = (find("update"), find("hot"), find("test.slow"));
    assert_eq!(update["source"], json!("busy.luau"));
    assert_eq!(hot["line"], json!(2), "where hot starts");
    assert_eq!(slow["engine"], json!(true));
    assert!(pct(update, "total_pct") > 80.0, "{report}");
    assert!(pct(hot, "self_pct") > 15.0, "{report}");
    // test.slow busy-waits 1 ms a frame (however loaded the machine is, which makes Luau's
    // share vary): the samples that come due during it are charged to it.
    let frames = report["frames"].as_f64().unwrap();
    assert!(
        slow["self_ms"].as_f64().unwrap() > 0.6 * frames,
        "charged to the engine call: {report}"
    );
    let cold = functions
        .iter()
        .find(|f| f["name"] == "cold")
        .map_or(0.0, |f| pct(f, "total_pct"));
    assert!(pct(hot, "total_pct") > cold * 3.0, "{report}");
    // Lines: the call to hot and the engine call take their callees' time; the loop body
    // is the hottest line inside hot.
    let line = |n: u64| {
        report["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["line"] == n && l["source"] == "busy.luau")
            .map_or(0.0, |l| l["pct"].as_f64().unwrap())
    };
    assert!(line(15) >= pct(hot, "total_pct"), "{report}");
    assert!(line(17) >= pct(slow, "total_pct"), "{report}");
    // Built-ins like math.sin run on Luau's fast path, without the interrupt the samples come
    // from, so a tight loop's samples land on its back edge: the `for` line.
    assert!(line(4) + line(5) > line(11), "{report}");
    let lines = report["lines"].as_array().unwrap();
    let head = lines.iter().find(|l| l["line"] == 4).unwrap();
    assert_eq!(head["code"], json!("for i = 1, n do"));
    let folded = report["folded"].as_str().unwrap();
    assert!(
        folded.contains("update;update (busy.luau:14);test.slow "),
        "{folded}"
    );
    // Not recording, the scripts don't pay for it: reset drops the results.
    call_api(&mut app.world, "script.profile", json!({"reset": true})).unwrap();
    let empty = call_api(&mut app.world, "script.profile", json!({})).unwrap();
    assert_eq!(empty["samples"], json!(0), "{empty}");
}

const FAULTS: &str = r#"
local Faults = {}

function Faults:start()
	self.n = 0
	task.wait(0.5)
	local in_task = "yes"
	error("the task failed: " .. in_task)
end

function Faults:update(dt)
	self.n += 1
	local limit = 30
	if self.n > limit then
		local missing = nil
		missing.field = self.n
	end
end

return Faults
"#;

#[test]
fn the_debugger_stops_where_an_uncaught_error_is_raised() {
    let folder = Folder::new();
    folder.write("debug/faults.luau", FAULTS);
    let mut app = app_in(&folder.0);
    app.update_n(2);
    let port = call_api(&mut app.world, "script.debug", json!({"port": 0})).unwrap()["port"]
        .as_u64()
        .unwrap() as u16;
    // The script starts once the client is set up, so its errors come at known frames.
    let ready = Arc::new(AtomicBool::new(false));
    let configured = ready.clone();
    let client = std::thread::spawn(move || {
        let mut c = Client::connect(port);
        let caps = c.request("initialize", json!({"adapterID": "engine-luau"}));
        assert_eq!(
            caps["exceptionBreakpointFilters"][0]["filter"],
            json!("uncaught")
        );
        assert_eq!(caps["supportsExceptionInfoRequest"], json!(true));
        c.request("attach", json!({}));
        c.request("setExceptionBreakpoints", json!({"filters": ["uncaught"]}));
        c.request("configurationDone", json!({}));
        configured.store(true, Ordering::Relaxed);

        // The task's error: its coroutine keeps its frames, so the stop shows them.
        let stopped = c.event("stopped");
        assert_eq!(stopped["reason"], json!("exception"), "{stopped}");
        assert!(
            stopped["text"]
                .as_str()
                .unwrap()
                .contains("the task failed: yes")
        );
        let stack = c.request("stackTrace", json!({"threadId": 1}));
        let top = stack["stackFrames"][0].clone();
        assert_eq!(top["line"], json!(8), "{stack}");
        assert_eq!(top["name"], json!("start"), "{stack}");
        let scopes = c.request("scopes", json!({"frameId": top["id"]}));
        let locals = scopes["scopes"][0]["variablesReference"].clone();
        assert!(
            c.variable(&locals, "in_task")["value"]
                .as_str()
                .unwrap()
                .contains("yes")
        );
        c.request("continue", json!({"threadId": 1}));

        // The update hook's error: stopped before the stack unwinds.
        let stopped = c.event("stopped");
        assert_eq!(stopped["reason"], json!("exception"), "{stopped}");
        let info = c.request("exceptionInfo", json!({"threadId": 1}));
        assert!(
            info["description"]
                .as_str()
                .unwrap()
                .contains("attempt to index nil"),
            "{info}"
        );
        // Only the script's own lines under it, not the debugger's wrapper.
        let trace = info["details"]["stackTrace"].as_str().unwrap();
        assert!(
            !trace.contains("engine/") && !trace.contains("[C]"),
            "{trace}"
        );
        let stack = c.request("stackTrace", json!({"threadId": 1}));
        let top = stack["stackFrames"][0].clone();
        assert_eq!(top["line"], json!(16), "{stack}");
        assert_eq!(top["name"], json!("update"), "{stack}");
        assert!(
            stack["stackFrames"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| !f["source"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("debugger")),
            "the catching helper stays out of sight: {stack}"
        );
        let scopes = c.request("scopes", json!({"frameId": top["id"]}));
        let locals = scopes["scopes"][0]["variablesReference"].clone();
        assert_eq!(c.variable(&locals, "limit")["value"], json!("30"));
        assert_eq!(c.variable(&locals, "missing")["value"], json!("nil"));
        let n = c.request(
            "evaluate",
            json!({"expression": "self.n", "frameId": top["id"], "context": "watch"}),
        );
        assert_eq!(n["result"], json!("31"));
        // Stepping from an error goes on (the stack unwinds).
        c.request("next", json!({"threadId": 1}));
        // Filter off: the error repeats every frame but no longer stops.
        let stopped = c.event("stopped");
        assert_eq!(stopped["reason"], json!("exception"));
        c.request("setExceptionBreakpoints", json!({"filters": []}));
        c.request("continue", json!({"threadId": 1}));
        c.request("disconnect", json!({}));
    });
    let t0 = std::time::Instant::now();
    while !ready.load(Ordering::Relaxed) && !client.is_finished() && t0.elapsed().as_secs() < 30 {
        app.update();
    }
    spawn_script(&mut app, "Faults", "debug/faults");
    run_while_client(&mut app, &client);
    client.join().expect("the debug session failed");
    app.update_n(3);
    let errs = errors(&mut app);
    assert!(
        errs.iter().any(|e| e.contains("the task failed: yes")),
        "the errors are still reported: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("attempt to index nil")),
        "{errs:?}"
    );
    assert_eq!(
        file_info(&mut app, "debug/faults.luau")["fault"]["line"],
        json!(16)
    );
}

const PAIR: &str = r#"
local Pair = {}
Pair.props = { other = "" }

function Pair:start()
	self.other = world.find(self.props.other)
end

function Pair:parallel_update(dt)
	local x = self.other.position.x
	self.entity.position = vec3(x + 1, 0, 0)
	print(self.entity.name, "sees itself at", self.entity.position.x)
end

return Pair
"#;

/// An app whose scripts may use `vms` actor VMs.
fn app_with_vms(folder: &Path, vms: u32) -> App {
    let mut app = app_in(folder);
    app.world.resource_mut::<ScriptSettings>().parallel_vms = Some(vms);
    app
}

fn x_of(app: &App, e: Entity) -> f64 {
    app.world.get::<Transform>(e).unwrap().translation.x
}

#[test]
fn parallel_scripts_read_the_frame_start_and_their_changes_apply_after() {
    for vms in [0, 2] {
        let folder = Folder::new();
        folder.write("pair.luau", PAIR);
        let mut app = app_with_vms(&folder.0, vms);
        let a = spawn_script(&mut app, "A", "pair");
        let b = spawn_script(&mut app, "B", "pair");
        for (e, other, x) in [(a, "B", 0.0), (b, "A", 10.0)] {
            app.world.get_mut::<Script>(e).unwrap().props = json!({ "other": other });
            app.world.get_mut::<Transform>(e).unwrap().translation.x = x;
        }
        app.update();
        assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
        // Both read the other where the frame began (one after the other, B would see 11).
        assert_eq!(
            (x_of(&app, a), x_of(&app, b)),
            (11.0, 1.0),
            "with {vms} actor VMs"
        );
        let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
        let log = log.to_string();
        assert!(
            log.contains("A\\tsees itself at\\t11"),
            "reads its own change: {log}"
        );
        let actors: Vec<Option<u32>> = [a, b]
            .iter()
            .map(|&e| app.world.get::<ScriptActor>(e).map(|a| a.0))
            .collect();
        if vms == 0 {
            assert_eq!(actors, [None, None]);
        } else {
            assert_eq!(actors, [Some(1), Some(2)], "spread over the actor VMs");
            let list = call_api(&mut app.world, "script.list", json!({})).unwrap();
            assert_eq!(list["vms"], json!(3), "{list}");
        }
    }
}

const SWARM: &str = r#"
local Mote = {}
Mote.props = { seed = 0, leader = "" }

function Mote:start()
	self.leader = world.find(self.props.leader)
	self.phase = self.props.seed * 0.37
end

function Mote:parallel_update(dt)
	self.phase += dt
	local p = self.entity.position
	local to = self.leader.position - p
	local swirl = vec3(math.cos(self.phase), math.sin(self.phase * 1.3), math.sin(self.phase))
	self.entity.position = p + to * (0.05 * dt) + swirl * dt
	self.entity:rotate_y(dt * 0.5)
end

return Mote
"#;

/// Positions of a swarm of `n` motes, each following the one before it, after `frames`.
fn swarm_positions(vms: u32, n: usize, frames: usize) -> Vec<[f64; 3]> {
    let folder = Folder::new();
    folder.write("mote.luau", SWARM);
    let mut app = app_with_vms(&folder.0, vms);
    let motes: Vec<Entity> = (0..n)
        .map(|i| {
            let e = spawn_script(&mut app, &format!("Mote {i}"), "mote");
            app.world.get_mut::<Script>(e).unwrap().props =
                json!({ "seed": i, "leader": format!("Mote {}", (i + 1) % n) });
            app.world.get_mut::<Transform>(e).unwrap().translation =
                engine_core::math::DVec3::new(i as f64, (i % 7) as f64, -(i as f64) * 0.5);
            e
        })
        .collect();
    app.update_n(frames);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    if vms > 0 {
        let used: std::collections::BTreeSet<u32> = motes
            .iter()
            .filter_map(|&e| app.world.get::<ScriptActor>(e).map(|a| a.0))
            .collect();
        assert_eq!(used.len(), vms as usize, "every actor VM gets motes");
    }
    motes
        .iter()
        .map(|&e| {
            app.world
                .get::<Transform>(e)
                .unwrap()
                .translation
                .to_array()
        })
        .collect()
}

#[test]
fn parallel_scripts_give_the_same_result_on_any_number_of_vms() {
    let one = swarm_positions(0, 48, 20);
    let three = swarm_positions(3, 48, 20);
    assert_eq!(
        one, three,
        "parallel_update reads the frame's start, so no order shows"
    );
    assert_ne!(one[0], [0.0, 0.0, 0.0]);
}

const SYNCS: &str = r#"
local Syncs = {}

function Syncs:parallel_update(dt)
	if self.done then
		return
	end
	self.done = true
	local ok, err = pcall(test.add, { a = 1, b = 2 })
	print("parallel", ok, string.find(tostring(err), "task.synchronize", 1, true) ~= nil)
	self.entity.name = "Renamed"
	print("name until applied", self.entity.name)
	task.synchronize()
	print("serial", test.add({ a = 1, b = 2 }), self.entity.name)
	test.add({})
end

return Syncs
"#;

#[test]
fn engine_calls_wait_for_task_synchronize_and_changes_apply_after_the_phase() {
    let folder = Folder::new();
    folder.write("syncs.luau", SYNCS);
    let mut app = app_with_vms(&folder.0, 1);
    let e = spawn_script(&mut app, "Syncs", "syncs");
    app.update_n(2);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
    let log: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect();
    let line = |start: &str| {
        log.iter()
            .find(|l| l.contains(start))
            .unwrap_or_else(|| panic!("no {start} in {log:?}"))
            .to_string()
    };
    assert!(
        line("parallel").ends_with("parallel\tfalse\ttrue"),
        "{log:?}"
    );
    assert!(
        line("name until").ends_with("Syncs"),
        "a queued change shows after: {log:?}"
    );
    assert!(line("serial").ends_with("serial\t3\tRenamed"), "{log:?}");
    assert_eq!(app.world.get::<Name>(e).unwrap().as_str(), "Renamed");
    assert_eq!(app.world.get::<ScriptActor>(e), Some(&ScriptActor(1)));
}

const PINGER: &str = r#"
local Pinger = {}

function Pinger:parallel_update(dt)
	if not self.sent then
		self.sent = true
		world.find("Ponger"):send("ping", { from = self.entity.id })
	end
end

function Pinger:on_message(event, data)
	print("pinger got", event, data.n)
end

return Pinger
"#;

const PONGER: &str = r#"
local Ponger = {}

function Ponger:on_message(event, data)
	print("ponger got", event)
	world.entity(data.from):send("pong", { n = 7 })
end

return Ponger
"#;

#[test]
fn messages_reach_scripts_in_other_vms() {
    let folder = Folder::new();
    folder.write("pinger.luau", PINGER);
    folder.write("ponger.luau", PONGER);
    let mut app = app_with_vms(&folder.0, 2);
    let pinger = spawn_script(&mut app, "Pinger", "pinger");
    spawn_script(&mut app, "Ponger", "ponger");
    app.update_n(4);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    assert!(app.world.get::<ScriptActor>(pinger).is_some());
    let log = call_api(&mut app.world, "script.log", json!({}))
        .unwrap()
        .to_string();
    assert!(log.contains("ponger got\\tping"), "{log}");
    assert!(log.contains("pinger got\\tpong\\t7"), "{log}");
}

#[test]
fn parallel_errors_are_reported_marked_and_fixed_by_hot_reload() {
    let folder = Folder::new();
    folder.write(
        "faulty_mote.luau",
        "local M = {}\nfunction M:parallel_update(dt)\n\tlocal t = nil\n\tself.entity.position = t.x\nend\nreturn M\n",
    );
    let mut app = app_with_vms(&folder.0, 2);
    let e = spawn_script(&mut app, "Faulty", "faulty_mote");
    app.update_n(3);
    let errs = errors(&mut app);
    assert!(
        errs.iter().any(|m| m.contains("faulty_mote.luau:4")),
        "{errs:?}"
    );
    assert_eq!(
        file_info(&mut app, "faulty_mote.luau")["fault"]["line"],
        json!(4)
    );
    edit(
        &folder,
        "faulty_mote.luau",
        "local M = {}\nfunction M:parallel_update(dt)\n\tself.entity.position = vec3(5, 0, 0)\nend\nreturn M\n",
    );
    app.update_n(3);
    assert_eq!(x_of(&app, e), 5.0, "the actor VM reloaded the file");
    assert_eq!(
        file_info(&mut app, "faulty_mote.luau")["fault"],
        Value::Null
    );
}

/// How much faster `parallel_update` runs on several VMs:
/// `cargo test -p engine_script --release -- --ignored --nocapture parallel_speed`.
#[test]
#[ignore]
fn parallel_speed() {
    const BUSY_MOTE: &str = "local M = {}
function M:parallel_update(dt)
	local p = self.entity.position
	local s = 0
	for i = 1, 300 do s += math.sin(p.x + i) * math.cos(p.z + i) end
	self.entity.position = p + vec3(s * 1e-6, 0, 0)
end
return M
";
    for vms in [0, 1, 2, 3, 7] {
        let folder = Folder::new();
        folder.write("busy_mote.luau", BUSY_MOTE);
        let mut app = app_with_vms(&folder.0, vms);
        for i in 0..2000 {
            spawn_script(&mut app, &format!("Mote {i}"), "busy_mote");
        }
        app.update_n(5);
        let t0 = std::time::Instant::now();
        app.update_n(30);
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 30.0;
        let parallel_ms = app.world.resource::<ScriptRuntime>().parallel_ms();
        println!("{vms} actor VMs: {ms:.2} ms a frame (parallel phase {parallel_ms:.2} ms)");
    }
}

/// How fast a tight Luau loop runs, for comparing interrupt costs:
/// `cargo test -p engine_script --release -- --ignored --nocapture tight_loop`.
#[test]
#[ignore]
fn tight_loop_speed() {
    let folder = Folder::new();
    let mut app = app_in(&folder.0);
    app.world.resource_mut::<ScriptSettings>().call_limit_ms = 60_000.0;
    eval(&mut app, "return 1");
    for _ in 0..3 {
        let t0 = std::time::Instant::now();
        eval(
            &mut app,
            "local s = 0 for i = 1, 20000000 do s += i % 7 end return s",
        );
        let loop_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t0 = std::time::Instant::now();
        eval(
            &mut app,
            "local function f(x) return x + 1 end local s = 0 for i = 1, 5000000 do s = f(s) end return s",
        );
        let calls_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("20M loop iterations: {loop_ms:.0} ms; 5M calls: {calls_ms:.0} ms");
    }
}

/// What common script operations cost, a million times each:
/// `cargo test -p engine_script --release -- --ignored --nocapture math_speed`.
#[test]
#[ignore]
fn math_speed() {
    let folder = Folder::new();
    let mut app = app_in(&folder.0);
    app.world.resource_mut::<ScriptSettings>().call_limit_ms = 60_000.0;
    eval(&mut app, "return 1");
    for (label, code) in [
        (
            "1M plain adds",
            "local x = 1.5 local s = 0 for i = 1, 1000000 do s += x end return s",
        ),
        (
            "1M math.sin",
            "local s = 0 for i = 1, 1000000 do s += math.sin(i) end return s",
        ),
        (
            "1M local sin",
            "local sin = math.sin local s = 0 for i = 1, 1000000 do s += sin(i) end return s",
        ),
        (
            "1M p.x",
            "local p = vec3(1, 2, 3) local s = 0 for i = 1, 1000000 do s += p.x end return s",
        ),
        (
            "1M p + q",
            "local p = vec3(1, 2, 3) local q = p for i = 1, 1000000 do q = q + p end return q.x",
        ),
        (
            "1M p * 2",
            "local p = vec3(1, 2, 3) local q = p for i = 1, 1000000 do q = p * 2 end return q.x",
        ),
        (
            "1M vec3(x, y, z)",
            "local q for i = 1, 1000000 do q = vec3(i, 2, 3) end return q.x",
        ),
        (
            "1M v:length()",
            "local p = vec3(1, 2, 3) local s = 0 for i = 1, 1000000 do s += p:length() end return s",
        ),
        (
            "1M q * v",
            "local q = quat.axis_angle(vec3.up, 0.5) local v = vec3(1, 2, 3) local r for i = 1, 1000000 do r = q * v end return r.x",
        ),
        (
            "1M vector.x",
            "local p = vector.create(1, 2, 3) local s = 0 for i = 1, 1000000 do s += p.x end return s",
        ),
        (
            "1M vector +",
            "local p = vector.create(1, 2, 3) local q = p for i = 1, 1000000 do q = q + p end return q.x",
        ),
    ] {
        let t0 = std::time::Instant::now();
        let r = eval(&mut app, code);
        println!(
            "{label}: {:.1} ms ({r})",
            t0.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// What the editor's Scripts tab reads: output since a cursor (with file and line), a file's
/// marks (instances, the last runtime error's line and count, logpoint values), and scripts
/// held still while `ScriptsHeld` is there.
#[test]
fn an_editor_sees_output_marks_and_can_hold_scripts() {
    use crate::editing::{OutputCursor, ScriptsHeld, file_marks};

    let folder = Folder::new();
    folder.write(
        "lamp.luau",
        "local Lamp = {}\nfunction Lamp:start()\n\tself.t = 0\n\tprint('lit')\nend\n\
         function Lamp:update(dt)\n\tself.t += dt\n\tlocal glow = self.t * 2\n\tif self.t > 0.5 then\n\
         \t\terror('too bright')\n\tend\nend\nreturn Lamp\n",
    );
    let mut app = app_in(&folder.0);
    app.insert_resource(ScriptsHeld);
    let e = spawn_script(&mut app, "Lamp", "lamp");
    app.update_n(10);
    // Held: the editor's VM loads the file (for `construct` and gizmos), but nothing runs.
    let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
    assert!(!log.to_string().contains("lit"), "held: nothing ran: {log}");
    app.world.remove_resource::<ScriptsHeld>();
    call_api(
        &mut app.world,
        "script.logpoint",
        json!({"path": "lamp.luau", "line": 9, "message": "glow = {glow}"}),
    )
    .unwrap();
    app.update_n(30);
    let mut cursor = OutputCursor::default();
    let out = app
        .world
        .resource::<ScriptRuntime>()
        .output_since(&mut cursor);
    assert!(
        out.iter()
            .any(|l| !l.error && l.text.ends_with("lit") && l.at == Some(("lamp.luau".into(), 4))),
        "{out:?}"
    );
    let error = out.iter().find(|l| l.error).expect("the error");
    assert_eq!(error.at, Some(("lamp.luau".into(), 10)), "{error:?}");
    assert!(error.text.contains("too bright"), "{error:?}");
    // Only what is new comes next time.
    app.update_n(2);
    let again = app
        .world
        .resource::<ScriptRuntime>()
        .output_since(&mut cursor);
    assert!(again.iter().all(|l| l.error), "{again:?}");
    assert!(again.len() <= 2, "{again:?}");

    let marks = file_marks(&app.world, "lamp.luau");
    assert!(
        marks.loaded && marks.version == 1 && marks.instances == 1,
        "{marks:?}"
    );
    let fault = marks.fault.expect("a fault");
    assert_eq!(fault.line, Some(10));
    assert!(fault.count > 5, "{}", fault.count);
    assert!(
        marks
            .values
            .get(&9)
            .is_some_and(|v| v.starts_with("glow = ")),
        "{:?}",
        marks.values
    );
    let api = call_api(&mut app.world, "script.marks", json!({"path": "lamp.luau"})).unwrap();
    assert_eq!(api["fault"]["line"], json!(10));
    let check = call_api(
        &mut app.world,
        "script.check",
        json!({"source": "local x = (1 +"}),
    )
    .unwrap();
    assert_eq!(check["ok"], json!(false));
    // Luau's type checker, with every API this app registers in its definitions.
    let types = call_api(
        &mut app.world,
        "script.typecheck",
        json!({"path": "lamp.luau", "text": "--!strict\nlocal x: number = \"a\"\nreturn x\n"}),
    )
    .unwrap();
    assert_eq!(types["files"][0]["errors"], json!(1), "{types}");
    assert_eq!(
        types["files"][0]["problems"][0]["line"],
        json!(2),
        "{types}"
    );
    let _ = e;
}

/// A visual script: a `.graph` file runs like a `.luau` one, hot reloads keeping its state,
/// keeps its old version while an edit has mistakes, and can be watched (each node's runs and
/// each wire's value) by the editor and graph boards.
#[test]
fn a_graph_runs_reloads_and_is_watched() {
    use crate::editing::file_marks;
    use crate::graph::{self, Graph, Link, Node};

    let node = |id: u32, kind: &str, of: &str, values: Value| Node {
        id,
        kind: kind.into(),
        of: of.into(),
        at: [0, 0],
        values: serde_json::from_value(values).unwrap_or_default(),
    };
    let link = |a: u32, ap: &str, b: u32, bp: &str| Link {
        from: (a, ap.into()),
        to: (b, bp.into()),
    };
    // Every frame: count = count + dt × speed.
    let counter = |speed: f64| Graph {
        props: [("speed".to_string(), json!(speed))].into(),
        vars: [("count".to_string(), json!(0))].into(),
        nodes: vec![
            node(1, "event.update", "", json!({})),
            node(2, "var.set", "count", json!({})),
            node(3, "math.add", "", json!({})),
            node(4, "var.get", "count", json!({})),
            node(5, "math.multiply", "", json!({})),
            node(6, "prop.get", "speed", json!({})),
        ],
        links: vec![
            link(1, "then", 2, "in"),
            link(4, "value", 3, "a"),
            link(5, "value", 3, "b"),
            link(1, "dt", 5, "a"),
            link(6, "value", 5, "b"),
            link(3, "value", 2, "value"),
        ],
        ..Default::default()
    };
    let folder = Folder::new();
    folder.write("counter.graph", &counter(3.0).to_text());
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Counter", "counter.graph");
    app.update_n(10);
    let s = "world.find('Counter').script";
    let count = |app: &mut App| eval(app, &format!("return {s}.count")).as_f64().unwrap();
    let first = count(&mut app);
    assert!((0.8..=1.2).contains(&first), "{first}");

    // Faster, and the count goes on from where it was.
    edit(&folder, "counter.graph", &counter(30.0).to_text());
    app.update_n(3);
    assert_eq!(
        eval(&mut app, &format!("return {s}.props.speed")),
        json!(30)
    );
    let second = count(&mut app);
    assert!(second > first + 1.5, "{first} -> {second}");
    assert_eq!(file_info(&mut app, "counter.graph")["version"], json!(2));

    // A mistake (a variable that doesn't exist) keeps the last good version running.
    let mut broken = counter(30.0);
    broken.nodes[3].of = "nope".into();
    edit(&folder, "counter.graph", &broken.to_text());
    app.update_n(3);
    let errs = errors(&mut app);
    assert!(
        errs.iter()
            .any(|e| e.contains("counter.graph") && e.contains("no variable named 'nope'")),
        "{errs:?}"
    );
    assert!(count(&mut app) > second, "still counting");
    assert_eq!(file_info(&mut app, "counter.graph")["version"], json!(2));
    edit(&folder, "counter.graph", &counter(30.0).to_text());
    app.update_n(2);
    assert!(file_info(&mut app, "counter.graph")["error"].is_null());

    // Watched: node 2 runs every frame, and the wires carry their values.
    let compiled = graph::compile(&counter(30.0), "counter.graph");
    assert!(graph::watch(&app.world, "counter.graph", &compiled));
    app.update_n(5);
    let marks = file_marks(&app.world, "counter.graph");
    let live = graph::live(&compiled, &marks.hits, &marks.values);
    assert!(live.runs.get(&2).is_some_and(|n| *n >= 4), "{live:?}");
    let dt = live.values.get(&3).expect("the dt wire's value");
    assert!(
        dt.parse::<f64>()
            .is_ok_and(|v| (v - 1.0 / 30.0).abs() < 1e-3),
        "{dt}"
    );
    assert!(
        live.values
            .get(&4)
            .and_then(|v| v.parse::<f64>().ok())
            .is_some(),
        "{live:?}"
    );

    // The API compiles graphs and lists the nodes there are.
    let api = call_api(
        &mut app.world,
        "script.graph",
        json!({"path": "counter.graph"}),
    )
    .unwrap();
    assert_eq!(api["ok"], json!(true));
    assert!(
        api["luau"]
            .as_str()
            .unwrap()
            .contains("function Counter:update(dt: number)")
    );
    let nodes = call_api(&mut app.world, "script.graph_nodes", json!({})).unwrap();
    assert!(
        nodes
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["kind"] == "api.call" && n["of"] == "test.add"),
        "engine functions are nodes"
    );

    // Every timers follow the graph across reloads: one whose node is deleted stops.
    let ticker = |every: bool| Graph {
        vars: [("ticks".to_string(), json!(0))].into(),
        nodes: if every {
            vec![
                node(1, "event.every", "", json!({"seconds": 0.1})),
                node(2, "var.set", "ticks", json!({})),
                node(3, "math.add", "", json!({"b": 1})),
                node(4, "var.get", "ticks", json!({})),
            ]
        } else {
            vec![node(5, "event.update", "", json!({}))]
        },
        links: if every {
            vec![
                link(1, "then", 2, "in"),
                link(4, "value", 3, "a"),
                link(3, "value", 2, "value"),
            ]
        } else {
            Vec::new()
        },
        ..Default::default()
    };
    folder.write("ticker.graph", &ticker(true).to_text());
    spawn_script(&mut app, "Ticker", "ticker.graph");
    app.update_n(31);
    let ticks = |app: &mut App| {
        eval(app, "return world.find('Ticker').script.ticks")
            .as_f64()
            .unwrap()
    };
    assert!(ticks(&mut app) >= 8.0, "{}", ticks(&mut app));
    edit(&folder, "ticker.graph", &ticker(false).to_text());
    app.update_n(3);
    let stopped = ticks(&mut app);
    app.update_n(30);
    assert_eq!(ticks(&mut app), stopped, "the deleted node's timer stopped");
    let errs = errors(&mut app);
    assert!(!errs.iter().any(|e| e.contains("ticker")), "{errs:?}");
}

/// The courtyard's crystal graph runs as it says: it bobs, changes color every 1.5 s and
/// flares when sent "flare", counting its flares.
#[test]
fn the_showcase_crystal_graph_runs() {
    use engine_render::{MeshRenderer, PointLight, Shape, StandardMaterial};

    let folder = Folder::new();
    let graph = include_str!("../../../assets/scripts/showcase/crystal.graph");
    folder.write("showcase/crystal.graph", graph);
    let mut app = app_in(&folder.0);
    app.insert_resource(engine_assets::Assets::<StandardMaterial>::default());
    app.register_component::<MeshRenderer>("A mesh.")
        .register_component::<PointLight>("A light.");
    app.world.spawn((
        Name::new("Graph crystal"),
        Transform::from_translation(DVec3::new(0.0, 1.0, 0.0)),
        MeshRenderer::new(
            Shape::Sphere {
                radius: 0.2,
                segments: 6,
            },
            StandardMaterial::default(),
        ),
        PointLight::default(),
        Script::new("showcase/crystal.graph"),
    ));
    app.update_n(50);
    assert_eq!(errors(&mut app), Vec::<String>::new());
    let s = "world.find('Graph crystal')";
    let y = eval(&mut app, &format!("return {s}.position.y"))
        .as_f64()
        .unwrap();
    assert!(
        (y - 1.0).abs() > 1e-4 && (y - 1.0).abs() < 0.13,
        "bobbing: {y}"
    );
    // Every 1.5 s the other color: A first (as it started), then B.
    let red = |app: &mut App| {
        eval(app, &format!("return {s}:get('PointLight').color"))[0]
            .as_f64()
            .unwrap()
    };
    assert!(red(&mut app) < 0.3);
    app.update_n(45);
    assert!(red(&mut app) > 0.9);
    call_api(
        &mut app.world,
        "script.send",
        json!({"entity": {"name": "Graph crystal"}, "event": "flare"}),
    )
    .unwrap();
    app.update_n(10);
    let lm = eval(
        &mut app,
        &format!("return {s}:get('PointLight').intensity_lm"),
    )
    .as_f64()
    .unwrap();
    assert!(lm > 2000.0, "flaring: {lm}");
    app.update_n(45);
    assert_eq!(
        eval(&mut app, &format!("return {s}.script.flares")),
        json!(1)
    );
    assert_eq!(errors(&mut app), Vec::<String>::new());
}

/// The example graphs the editor's Graphs tab opens: the lamp breathes between its low and
/// high lumens, the stone floats above where it started.
#[test]
fn the_example_graphs_run() {
    use engine_render::{MeshRenderer, PointLight, Shape, StandardMaterial};

    let folder = Folder::new();
    for (path, text) in [
        (
            "examples/pulse.graph",
            include_str!("../../../assets/scripts/examples/pulse.graph"),
        ),
        (
            "examples/hover.graph",
            include_str!("../../../assets/scripts/examples/hover.graph"),
        ),
    ] {
        let compiled = crate::graph::compile_text(text, path).unwrap();
        assert!(
            compiled.problems.is_empty(),
            "{path}: {:?}",
            compiled.problems
        );
        folder.write(path, text);
    }
    let mut app = app_in(&folder.0);
    app.insert_resource(engine_assets::Assets::<StandardMaterial>::default());
    app.register_component::<MeshRenderer>("A mesh.")
        .register_component::<PointLight>("A light.");
    let sphere = || {
        MeshRenderer::new(
            Shape::Sphere {
                radius: 0.2,
                segments: 6,
            },
            StandardMaterial::default(),
        )
    };
    app.world.spawn((
        Name::new("Lamp"),
        Transform::default(),
        sphere(),
        PointLight::default(),
        Script::new("examples/pulse.graph"),
    ));
    app.world.spawn((
        Name::new("Stone"),
        Transform::from_translation(DVec3::new(0.0, 1.0, 0.0)),
        sphere(),
        Script::new("examples/hover.graph"),
    ));
    let mut seen = Vec::new();
    for _ in 0..8 {
        app.update_n(10);
        let lm = eval(
            &mut app,
            "return world.find('Lamp'):get('PointLight').intensity_lm",
        );
        seen.push(lm.as_f64().unwrap());
    }
    assert!(
        seen.iter().all(|lm| (250.0..=1800.0).contains(lm)),
        "{seen:?}"
    );
    assert!(
        seen.iter().any(|lm| (lm - seen[0]).abs() > 50.0),
        "breathing: {seen:?}"
    );
    let y = eval(&mut app, "return world.find('Stone').position.y")
        .as_f64()
        .unwrap();
    assert!(y > 1.5 && y < 2.2, "floating: {y}");
    assert_eq!(errors(&mut app), Vec::<String>::new());
}

const LANTERN: &str = "local Lantern = {}
function Lantern:start()
	self.t = 0
	self.lit = 0
end
function Lantern:light(k)
	local glow = k * 2
	return glow
end
function Lantern:update(dt)
	self.t += dt
	local k = self.t * 10
	local glow = self:light(k)
	self.lit += 1
end
return Lantern
";

const OTHER: &str = "local Other = {}
function Other:start()
	self.n = 0
end
function Other:update()
	self.n += 1
end
return Other
";

fn local_names(world: &World, frame: usize) -> Vec<String> {
    let scopes = crate::debug::scopes(world, frame);
    let locals = scopes
        .iter()
        .find(|s| s.name == "Locals")
        .expect("a Locals scope");
    crate::debug::children(world, locals.reference)
        .into_iter()
        .map(|v| v.name)
        .collect()
}

fn script_number(app: &mut App, entity: &str, field: &str) -> f64 {
    eval(
        app,
        &format!("return world.find('{entity}').script.{field}"),
    )
    .as_f64()
    .unwrap()
}

#[test]
fn the_editor_debugs_in_place_while_the_frames_go_on() {
    use crate::debug::{self, Go};
    let folder = Folder::new();
    folder.write("debug/lantern.luau", LANTERN);
    folder.write("debug/other.luau", OTHER);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Lantern", "debug/lantern");
    spawn_script(&mut app, "Other", "debug/other");
    app.update_n(3);
    assert_eq!(
        debug::set_breakpoints(&mut app.world, "debug/lantern.luau", &[13]),
        vec![Some(13)]
    );
    assert!(debug::attached(&app.world));
    app.update();
    let stop = debug::stopped(&app.world).expect("stopped at the breakpoint");
    assert_eq!(stop.reason, "breakpoint");
    assert!(stop.live && stop.exception.is_none());
    assert_eq!(stop.frames[0].name, "update");
    assert_eq!(stop.frames[0].path, "debug/lantern.luau");
    assert_eq!(stop.frames[0].line, 13);
    let names = local_names(&app.world, 0);
    for name in ["self", "dt", "k"] {
        assert!(names.contains(&name.to_string()), "{name} in {names:?}");
    }
    let k = debug::evaluate(&mut app.world, 0, "k").unwrap();
    let k: f64 = k.value.parse().unwrap();
    let twice = debug::evaluate(&mut app.world, 0, "k * 2").unwrap();
    let twice: f64 = twice.value.parse().unwrap();
    assert!(
        (twice - k * 2.0).abs() <= 0.01 * k.abs().max(1.0),
        "{twice} vs {k}"
    );
    assert_eq!(
        debug::breakpoints(&app.world, "debug/lantern.luau")[0].hits,
        1
    );

    // The frames go on, and everything waits: the stopped script, the others, the world's
    // time.
    let (lit, n) = (
        script_number(&mut app, "Lantern", "lit"),
        script_number(&mut app, "Other", "n"),
    );
    app.update_n(5);
    assert_eq!(debug::stopped(&app.world).map(|s| s.id), Some(stop.id));
    assert_eq!(script_number(&mut app, "Lantern", "lit"), lit);
    assert_eq!(script_number(&mut app, "Other", "n"), n);
    assert!(
        app.world
            .resource::<TimeDilation>()
            .is_active("script-debugger")
    );

    // In: the arrow in light(), its caller under it; the file's values by their lines.
    assert!(debug::go(&mut app.world, Go::StepIn));
    app.update();
    let stop = debug::stopped(&app.world).expect("stepped in");
    assert_eq!(stop.reason, "step");
    assert_eq!(
        (stop.frames[0].name.as_str(), stop.frames[0].line),
        ("light", 7)
    );
    assert_eq!(
        (stop.frames[1].name.as_str(), stop.frames[1].line),
        ("update", 13)
    );
    let here = debug::stop_in(&app.world, "debug/lantern.luau", LANTERN).unwrap();
    assert_eq!((here.frame, here.line), (0, 7));
    assert!(here.values[&6].contains("k = "), "{:?}", here.values);
    let caller = debug::stop_at(&app.world, "debug/lantern.luau", LANTERN, Some(1)).unwrap();
    assert_eq!((caller.frame, caller.line), (1, 13));
    assert!(caller.values[&10].contains("dt = "), "{:?}", caller.values);
    assert!(caller.values[&12].contains("k = "), "{:?}", caller.values);

    // Out, back in update; over, to the next line.
    assert!(debug::go(&mut app.world, Go::StepOut));
    app.update();
    let stop = debug::stopped(&app.world).expect("stepped out");
    assert_eq!(stop.frames[0].name, "update");
    let line = stop.frames[0].line;
    assert!((13..=14).contains(&line), "{line}");
    assert!(debug::go(&mut app.world, Go::StepOver));
    app.update();
    let stop = debug::stopped(&app.world).expect("stepped over");
    assert!(stop.frames[0].line > line, "{:?}", stop.frames[0]);

    // Breakpoint off, Continue: the scripts and the time go on.
    debug::set_breakpoints(&mut app.world, "debug/lantern.luau", &[]);
    assert!(debug::go(&mut app.world, Go::Continue));
    app.update_n(3);
    assert!(debug::stopped(&app.world).is_none());
    assert!(script_number(&mut app, "Lantern", "lit") > lit);
    assert!(script_number(&mut app, "Other", "n") > n);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));

    // A conditional breakpoint stops only when its condition holds.
    debug::set_breakpoints_with(
        &mut app.world,
        "debug/lantern.luau",
        &[(14, Some("self.lit % 4 == 3".into()))],
    );
    app.update();
    for _ in 0..4 {
        if debug::stopped(&app.world).is_some() {
            break;
        }
        app.update();
    }
    debug::stopped(&app.world).expect("stopped when the condition held");
    let lit = debug::evaluate(&mut app.world, 0, "self.lit").unwrap();
    assert_eq!(lit.value.parse::<f64>().unwrap() % 4.0, 3.0);
    debug::detach(&mut app.world);
    app.update_n(2);
    assert!(debug::stopped(&app.world).is_none(), "detaching goes on");
    assert!(!debug::attached(&app.world));
}

#[test]
fn the_editor_stops_in_tasks_on_errors_and_where_it_cannot_wait() {
    use crate::debug::{self, Go};
    let folder = Folder::new();
    folder.write(
        "debug/waiter.luau",
        "local Waiter = {}
function Waiter:start()
	self.n = 0
	while true do
		self.n += 1
		task.wait(0.1)
	end
end
return Waiter
",
    );
    folder.write(
        "debug/sorter.luau",
        "local Sorter = {}
function Sorter:start()
	self.sorted = 0
end
function Sorter:update()
	local items = { 3, 1, 2 }
	table.sort(items, function(a, b)
		return a < b
	end)
	self.sorted += 1
end
return Sorter
",
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Waiter", "debug/waiter");
    spawn_script(&mut app, "Sorter", "debug/sorter");
    app.update_n(2);

    // In a task: it waits at its line; a step over its wait ends when it runs again.
    debug::set_breakpoints(&mut app.world, "debug/waiter.luau", &[6]);
    let mut frames = 0;
    while debug::stopped(&app.world).is_none() && frames < 20 {
        app.update();
        frames += 1;
    }
    let stop = debug::stopped(&app.world).expect("stopped in the task");
    assert_eq!(
        (stop.frames[0].name.as_str(), stop.frames[0].line),
        ("start", 6)
    );
    assert!(stop.live);
    let n = debug::evaluate(&mut app.world, 0, "self.n").unwrap().value;
    debug::set_breakpoints(&mut app.world, "debug/waiter.luau", &[]);
    assert!(debug::go(&mut app.world, Go::StepOver));
    let mut frames = 0;
    app.update();
    while debug::stopped(&app.world).is_none() && frames < 30 {
        app.update();
        frames += 1;
    }
    let stop = debug::stopped(&app.world).expect("the step ended after the wait");
    assert_eq!(stop.reason, "step");
    assert_eq!(stop.frames[0].name, "start");
    assert_eq!(
        debug::evaluate(&mut app.world, 0, "self.n").unwrap().value,
        n
    );
    assert!(debug::go(&mut app.world, Go::Continue));
    app.update_n(2);
    assert!(debug::stopped(&app.world).is_none());

    // Inside a sort's comparator a script can't wait (engine code is between it and the
    // frame): the stop shows the values there and the code goes on.
    debug::set_breakpoints(&mut app.world, "debug/sorter.luau", &[8]);
    app.update();
    let stop = debug::stopped(&app.world).expect("stopped in the comparator");
    assert_eq!(stop.reason, "breakpoint");
    assert!(!stop.live, "a look, not a wait");
    assert_eq!(stop.frames[0].line, 8);
    let names = local_names(&app.world, 0);
    assert!(names.contains(&"a".to_string()), "{names:?}");
    assert!(
        stop.frames.iter().any(|f| f.name == "update"),
        "{:?}",
        stop.frames
    );
    debug::set_breakpoints(&mut app.world, "debug/sorter.luau", &[]);
    assert!(debug::go(&mut app.world, Go::Continue));
    app.update_n(2);
    assert!(debug::stopped(&app.world).is_none());

    // On errors: where it was raised, with the locals there; going on, it stops again at the
    // next one until errors no longer stop.
    folder.write(
        "debug/sorter.luau",
        "local Sorter = {}
function Sorter:update(dt)
	self.n = (self.n or 0) + 1
	local limit = 30
	if self.n > 0 then
		local missing = nil
		missing.field = self.n
	end
end
return Sorter
",
    );
    debug::set_break_on_errors(&mut app.world, true);
    let mut frames = 0;
    while debug::stopped(&app.world).is_none() && frames < 10 {
        app.update();
        frames += 1;
    }
    let stop = debug::stopped(&app.world).expect("stopped on the error");
    let e = stop.exception.clone().expect("an exception stop");
    assert!(e.contains("attempt to index nil"), "{e}");
    assert!(!stop.live);
    assert_eq!(
        (stop.frames[0].name.as_str(), stop.frames[0].line),
        ("update", 7)
    );
    assert_eq!(
        debug::evaluate(&mut app.world, 0, "limit").unwrap().value,
        "30"
    );
    // `self` too: the VM writes an error over the frame's first registers once it unwinds.
    let n = debug::evaluate(&mut app.world, 0, "self.n").unwrap();
    assert!(n.kind == "integer" || n.kind == "number", "{n:?}");
    assert!(
        debug::go(&mut app.world, Go::StepOver),
        "goes on from an error"
    );
    app.update_n(2);
    let again = debug::stopped(&app.world).expect("the next error stops again");
    assert!(again.id > stop.id);
    debug::set_break_on_errors(&mut app.world, false);
    assert!(debug::go(&mut app.world, Go::Continue));
    app.update_n(3);
    assert!(debug::stopped(&app.world).is_none());
    assert!(
        errors(&mut app)
            .iter()
            .any(|e| e.contains("attempt to index nil")),
        "the errors are still reported"
    );
}

#[test]
fn script_break_debugs_from_the_api() {
    let folder = Folder::new();
    folder.write("debug/lantern.luau", LANTERN);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Lantern", "debug/lantern");
    app.update_n(2);
    let set = call_api(
        &mut app.world,
        "script.break",
        json!({"path": "debug/lantern.luau", "lines": [12]}),
    )
    .unwrap();
    assert_eq!(set["attached"], json!(true));
    assert_eq!(set["stopped"], Value::Null);
    app.update();
    let stop = call_api(&mut app.world, "script.break", json!({})).unwrap();
    assert_eq!(stop["stopped"]["reason"], json!("breakpoint"), "{stop}");
    assert_eq!(stop["stopped"]["frames"][0]["line"], json!(12));
    let locals = stop["stopped"]["locals"].as_array().unwrap();
    assert!(locals.iter().any(|l| l["name"] == "dt"), "{stop}");
    call_api(&mut app.world, "script.break", json!({"go": "over"})).unwrap();
    app.update();
    let stop = call_api(&mut app.world, "script.break", json!({})).unwrap();
    assert_eq!(stop["stopped"]["reason"], json!("step"), "{stop}");
    assert_eq!(stop["stopped"]["frames"][0]["line"], json!(13));
    assert!(call_api(&mut app.world, "script.break", json!({"go": "sideways"})).is_err());
    let lit = script_number(&mut app, "Lantern", "lit");
    call_api(&mut app.world, "script.break", json!({"detach": true})).unwrap();
    app.update_n(3);
    let done = call_api(&mut app.world, "script.break", json!({})).unwrap();
    assert_eq!(done["stopped"], Value::Null);
    assert!(script_number(&mut app, "Lantern", "lit") > lit);
    assert_eq!(done["attached"], json!(false));
}

const LIFT: &str = r#"
local Lift = {}
Lift.props = { wait = 0.5 }
Lift.states = {
	initial = "on",
	on = { reset = "on" },
	states = {
		on = {
			initial = "down",
			history = true,
			on = { cut = "off" },
			states = {
				down = { on = { call = { to = "rising", guard = "allowed" } } },
				rising = { done = "up" },
				up = { after = { "wait", "falling" }, when = { ["not allowed"] = "falling" } },
				falling = { done = "down" },
			},
		},
		off = { on = { cut = "on" } },
	},
}
function Lift:start()
	self.allowed = true
	self.trace = {}
end
function Lift:enter_rising()
	table.insert(self.trace, "rise")
	task.wait(0.2)
	table.insert(self.trace, "risen")
end
function Lift:exit_rising()
	table.insert(self.trace, "left rising")
end
function Lift:enter_falling()
	task.wait(0.1)
end
function Lift:update_up(dt)
	self.up_time = (self.up_time or 0) + dt
end
return Lift
"#;

fn lift_state(app: &mut App) -> String {
    eval(app, "return world.find('Lift').script.state")
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// Runs frames until the lift is in `want`; how many it took.
fn until_state(app: &mut App, want: &str, max: usize) -> usize {
    for k in 0..max {
        if lift_state(app) == want {
            return k;
        }
        app.update();
    }
    panic!(
        "not {want} after {max} frames but {}: {:?}",
        lift_state(app),
        errors(app)
    );
}

fn send(app: &mut App, to: &str, event: &str) {
    call_api(
        &mut app.world,
        "script.send",
        json!({"entity": {"name": to}, "event": event}),
    )
    .unwrap();
}

/// A class's `states` table runs as a hierarchical state machine: it starts in the first state
/// of the first group, messages are events (with guards), `done` follows an enter task that
/// waited, `after` counts a prop's seconds, `when` checks a condition every frame, a group with
/// history comes back to where it was, and leaving a state stops its enter task.
#[test]
fn a_states_table_runs_as_a_state_machine() {
    let folder = Folder::new();
    folder.write("lift.luau", LIFT);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Lift", "lift");
    app.update_n(2);
    assert_eq!(lift_state(&mut app), "down");
    assert_eq!(
        eval(&mut app, "return world.find('Lift').script:in_state('on')"),
        json!(true)
    );

    // A guard that doesn't hold: the event changes nothing.
    eval(&mut app, "world.find('Lift').script.allowed = false");
    send(&mut app, "Lift", "call");
    app.update_n(2);
    assert_eq!(lift_state(&mut app), "down");
    eval(&mut app, "world.find('Lift').script.allowed = true");

    // An event; `done` once the enter task has waited its 0.2 s (6 frames).
    send(&mut app, "Lift", "call");
    until_state(&mut app, "rising", 3);
    let rising = until_state(&mut app, "up", 12);
    assert!((5..=8).contains(&rising), "rising took {rising} frames");
    assert_eq!(
        eval(
            &mut app,
            "return table.concat(world.find('Lift').script.trace, ', ')"
        ),
        json!("rise, risen, left rising")
    );
    // `after` the `wait` prop's 0.5 s, falling, and down again when its wait is done.
    let up = until_state(&mut app, "falling", 30);
    assert!((14..=17).contains(&up), "up for {up} frames");
    let up_time = eval(&mut app, "return world.find('Lift').script.up_time")
        .as_f64()
        .unwrap();
    assert!((0.4..0.6).contains(&up_time), "update_up ran {up_time} s");
    until_state(&mut app, "down", 6);

    // History: cut the power while rising, back on goes on rising (its enter starts again);
    // leaving rising stopped the first enter task before it finished.
    eval(&mut app, "world.find('Lift').script.trace = {}");
    send(&mut app, "Lift", "call");
    until_state(&mut app, "rising", 3);
    send(&mut app, "Lift", "cut");
    until_state(&mut app, "off", 3);
    app.update_n(10);
    send(&mut app, "Lift", "cut");
    until_state(&mut app, "rising", 3);
    assert_eq!(
        eval(
            &mut app,
            "return table.concat(world.find('Lift').script.trace, ', ')"
        ),
        json!("rise, left rising, rise")
    );
    until_state(&mut app, "up", 12);

    // `when`: a condition that comes true moves it on the next frame.
    eval(&mut app, "world.find('Lift').script.allowed = false");
    app.update_n(1);
    assert_eq!(lift_state(&mut app), "falling");

    // The outer table's transitions work from any state; self:go and self:trigger from code.
    eval(&mut app, "world.find('Lift').script:go('off')");
    assert_eq!(lift_state(&mut app), "off");
    assert_eq!(
        eval(
            &mut app,
            "return world.find('Lift').script:trigger('nothing')"
        ),
        json!(false)
    );
    assert_eq!(
        eval(
            &mut app,
            "return world.find('Lift').script:trigger('reset')"
        ),
        json!(true)
    );
    // History again: `on` resumes in the state it was in, falling.
    assert_eq!(lift_state(&mut app), "falling");

    // What the editor reads: states, transitions with their lines, the active path and the log.
    let lift = app
        .world
        .query::<(Entity, &Name)>()
        .iter(&app.world)
        .find(|(_, n)| n.as_str() == "Lift")
        .map(|(e, _)| e)
        .unwrap();
    let d = call_api(
        &mut app.world,
        "script.states",
        json!({"entity": {"name": "Lift"}}),
    )
    .unwrap();
    assert_eq!(d["active"], json!(["on", "falling"]), "{d:#}");
    let names: Vec<&str> = d["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["off", "on", "down", "falling", "rising", "up"]);
    let after = d["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["trigger"] == "after wait (0.5 s)")
        .unwrap_or_else(|| panic!("{d:#}"));
    let line = LIFT.lines().position(|l| l.contains("after = {")).unwrap() as u64 + 1;
    assert_eq!(after["line"], json!(line));
    let live = crate::states::live(&app.world, lift).unwrap();
    let whys: Vec<&str> = live.log.iter().map(|c| c.why.as_str()).collect();
    assert!(whys.contains(&"call"), "{whys:?}");
    assert!(whys.contains(&"done"), "{whys:?}");
    assert!(whys.contains(&"after 0.5 s"), "{whys:?}");
    assert!(whys.contains(&"when not allowed"), "{whys:?}");
    assert_eq!(live.current(), Some("falling"));
    // The Live values don't show the machine's own bookkeeping.
    let values = crate::props::state(&app.world, lift).unwrap();
    assert!(values.iter().any(|v| v.name == "state"));
    assert!(values.iter().all(|v| !v.name.starts_with("__")));
}

/// Hot reload keeps the states that still exist (and their tasks); a state that went away
/// starts its group again. Wired signals and interactions are events too.
#[test]
fn state_machines_reload_and_hear_signals_and_interactions() {
    let folder = Folder::new();
    folder.write("lift.luau", LIFT);
    folder.write(
        "button.luau",
        r#"
local Button = {}
Button.signals = { pressed = "" }
function Button:on_interact(by)
	self:emit("pressed")
end
return Button
"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::Interact>();
    let lift = spawn_script(&mut app, "Lift", "lift");
    let button = app
        .world
        .spawn((
            Name::new("Button"),
            Transform::default(),
            Script::new("button").connect("pressed", "Lift", "call"),
        ))
        .id();
    let player = app.world.spawn(Name::new("Player")).id();
    app.update_n(2);
    app.world.write_message(engine_world::Interact {
        actor: player,
        target: button,
        from: DVec3::ZERO,
    });
    app.update_n(3);
    assert_eq!(lift_state(&mut app), "rising", "{:?}", errors(&mut app));
    app.update_n(8);
    assert_eq!(lift_state(&mut app), "up");

    // An edit that keeps `up`: still up, the same time in it.
    edit(
        &folder,
        "lift.luau",
        &LIFT.replace("wait = 0.5", "wait = 5"),
    );
    app.update_n(2);
    assert_eq!(lift_state(&mut app), "up");
    // An edit that renames `up`: the group starts again from its first state.
    let renamed = LIFT
        .replace("wait = 0.5", "wait = 5")
        .replace("done = \"up\"", "done = \"top\"")
        .replace("\t\t\t\tup = {", "\t\t\t\ttop = {")
        .replace("update_up", "update_top");
    edit(&folder, "lift.luau", &renamed);
    app.update_n(2);
    assert_eq!(lift_state(&mut app), "down", "{:?}", errors(&mut app));
    let live = crate::states::live(&app.world, lift).unwrap();
    assert_eq!(live.log.last().unwrap().why, "reload");

    // Interactions are the `interact` event.
    edit(
        &folder,
        "lift.luau",
        &renamed.replace(
            "down = { on = { call =",
            "down = { on = { interact = \"rising\", call =",
        ),
    );
    app.update_n(2);
    app.world.write_message(engine_world::Interact {
        actor: player,
        target: lift,
        from: DVec3::ZERO,
    });
    app.update_n(2);
    assert_eq!(lift_state(&mut app), "rising", "{:?}", errors(&mut app));
    let live = crate::states::live(&app.world, lift).unwrap();
    assert_eq!(live.log.last().unwrap().why, "interact by Player");
}

/// Mistakes in a states table are errors that name the state and what is wrong, and a loop of
/// transitions that never waits is stopped.
#[test]
fn state_machine_mistakes_say_what_is_wrong() {
    let folder = Folder::new();
    folder.write(
        "typo.luau",
        r#"
local Typo = {}
Typo.states = {
	initial = "a",
	states = {
		a = { on = { go = "bb" } },
		b = {},
	},
}
return Typo
"#,
    );
    folder.write(
        "spin.luau",
        r#"
local Spin = {}
Spin.states = {
	initial = "a",
	states = { a = { done = "b" }, b = { done = "a" } },
}
return Spin
"#,
    );
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Typo", "typo");
    spawn_script(&mut app, "Spin", "spin");
    app.update_n(2);
    let errs = errors(&mut app);
    assert!(
        errs.iter().any(
            |e| e.contains("states: state a: on go goes to \"bb\", which isn't a state (a, b)")
        ),
        "{errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("more than 32 changes in one frame")),
        "{errs:?}"
    );
    // The editor finds the line of the mistake.
    let declared = crate::props::declared(&mut app.world, "typo.luau").unwrap();
    let problem = declared.machine.unwrap().unwrap_err();
    assert_eq!(problem.line, 6, "{problem:?}");
}

const TURRET: &str = r#"
local Turret = {}
Turret.states = {
	initial = "active",
	states = {
		off = { on = { power = "active" } },
		active = {
			parallel = true,
			on = { power = "off" },
			states = {
				aim = {
					initial = "scanning",
					states = {
						scanning = { on = { seen = "tracking", alarm = "tracking" } },
						tracking = { on = { lost = "scanning" } },
					},
				},
				gun = {
					initial = "ready",
					states = {
						ready = { on = { fire = "reloading", alarm = "reloading" } },
						reloading = { after = { 0.2, "ready" } },
						jammed = { on = { fix = "ready" } },
					},
				},
			},
		},
	},
}
function Turret:start()
	self.trace = {}
end
function Turret:enter_active()
	table.insert(self.trace, "+active")
end
function Turret:exit_active()
	table.insert(self.trace, "-active")
end
function Turret:exit_gun()
	table.insert(self.trace, "-gun")
end
return Turret
"#;

fn turret(app: &mut App, code: &str) -> Value {
    eval(
        app,
        &format!("local t = world.find('Turret').script return {code}"),
    )
}

/// A `parallel = true` group runs all its states at once: each region keeps its own state, an
/// event reaches every region (one event can change both), `after` counts in each, leaving the
/// group leaves every region and coming back starts each from its first state; `go` changes
/// only the region of the state it goes to. The log keeps every state active after each
/// change, so the editor can show the machine as it was.
#[test]
fn parallel_states_run_side_by_side() {
    let folder = Folder::new();
    folder.write("turret.luau", TURRET);
    let mut app = app_in(&folder.0);
    let e = spawn_script(&mut app, "Turret", "turret");
    app.update_n(2);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(
        live.active,
        ["active", "aim", "scanning", "gun", "ready"],
        "document order: a group before its states, regions one after another"
    );
    assert_eq!(live.current, ["scanning", "ready"]);
    assert_eq!(turret(&mut app, "t.state"), json!("scanning"));
    assert_eq!(turret(&mut app, "t:in_state('ready')"), json!(true));

    // Each region on its own: firing reloads the gun, the aim keeps scanning.
    send(&mut app, "Turret", "fire");
    app.update();
    assert_eq!(turret(&mut app, "t:in_state('reloading')"), json!(true));
    assert_eq!(turret(&mut app, "t:in_state('scanning')"), json!(true));
    for _ in 0..12 {
        app.update();
    }
    assert_eq!(
        turret(&mut app, "t:in_state('ready')"),
        json!(true),
        "after 0.2 s"
    );

    // One event, both regions.
    send(&mut app, "Turret", "alarm");
    app.update();
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["tracking", "reloading"]);
    let alarms: Vec<&str> = live
        .log
        .iter()
        .filter(|c| c.why == "alarm")
        .map(|c| c.to.as_str())
        .collect();
    assert_eq!(alarms, ["tracking", "reloading"]);

    // `go` changes only its region.
    eval(&mut app, "world.find('Turret').script:go('jammed')");
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["tracking", "jammed"]);

    // Leaving the group leaves both regions; back, each starts from its first state.
    send(&mut app, "Turret", "power");
    app.update();
    assert_eq!(turret(&mut app, "t.state"), json!("off"));
    assert_eq!(turret(&mut app, "t:in_state('aim')"), json!(false));
    send(&mut app, "Turret", "power");
    app.update();
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["scanning", "ready"]);
    assert_eq!(
        turret(&mut app, "table.concat(t.trace, ' ')"),
        json!("+active -gun -active +active")
    );

    // The machine as it was after the alarm.
    let machine = crate::props::declared(&mut app.world, "turret.luau")
        .unwrap()
        .machine
        .unwrap()
        .unwrap();
    assert!(machine.state("active").unwrap().parallel);
    let k = live.log.iter().position(|c| c.why == "alarm").unwrap() + 1;
    let then = live.as_of(k, &machine);
    assert_eq!(then.current, ["tracking", "reloading"]);
    assert_eq!(then.clock, live.log[k].t);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A breakpoint on a state's entry or exit is reached when the machine enters or leaves it: the
/// runtime hands the editor which entity, which state and why.
#[test]
fn state_breakpoints_are_reached() {
    let folder = Folder::new();
    folder.write("turret.luau", TURRET);
    let mut app = app_in(&folder.0);
    let e = spawn_script(&mut app, "Turret", "turret");
    app.update_n(2);
    {
        let mut b = app.world.resource_mut::<crate::states::StateBreakpoints>();
        b.set("turret.luau", "reloading", false, true);
        b.set("turret.luau", "tracking", true, true);
    }
    app.update();
    send(&mut app, "Turret", "fire");
    send(&mut app, "Turret", "seen");
    app.update();
    send(&mut app, "Turret", "lost");
    app.update();
    let hits = std::mem::take(
        &mut app
            .world
            .resource_mut::<crate::states::StateBreakpoints>()
            .hits,
    );
    let seen: Vec<(Entity, &str, &str, &str)> = hits
        .iter()
        .map(|h| (h.entity, h.kind.as_str(), h.state.as_str(), h.why.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            (e, "enter", "reloading", "fire"),
            (e, "exit", "tracking", "lost")
        ]
    );
    assert_eq!(hits[0].path, "turret.luau");
    // Cleared: no more.
    app.world
        .resource_mut::<crate::states::StateBreakpoints>()
        .set("turret.luau", "reloading", false, false);
    app.update_n(10);
    send(&mut app, "Turret", "fire");
    app.update();
    assert!(
        app.world
            .resource::<crate::states::StateBreakpoints>()
            .hits
            .is_empty()
    );

    // A parallel group can't say which state starts: they all do.
    folder.write(
        "bad.luau",
        "local Bad = {}\nBad.states = {\n\tstates = {\n\t\tboth = { parallel = true, initial = \"a\", states = { a = {}, b = {} } },\n\t},\n}\nreturn Bad\n",
    );
    spawn_script(&mut app, "Bad", "bad");
    app.update_n(2);
    let errs = errors(&mut app);
    assert!(
        errs.iter().any(|e| e.contains(
            "state both is parallel: all its states start together, so it has no initial"
        )),
        "{errs:?}"
    );
}

const SEAL: &str = r#"
local Seal = {}
Seal.props = { hold = 0.2 }
Seal.states = {
	initial = "sealed",
	states = {
		sealed = {
			parallel = true,
			done = "open",
			states = {
				a = {
					initial = "a_dark",
					states = { a_dark = { on = { touch_a = "a_lit" } }, a_lit = { final = true } },
				},
				b = {
					initial = "b_dark",
					states = { b_dark = { on = { touch_b = "b_lit" } }, b_lit = { final = true } },
				},
			},
		},
		open = { after = { "hold", "spent" } },
		spent = { final = true },
	},
}
function Seal:start()
	self.opened = 0
end
function Seal:enter_open()
	self.opened += 1
end
return Seal
"#;

/// `final = true` ends a group: a parallel group's `done` follows once every region is in a
/// final state (XState's onDone), and a final state at the outer level ends the machine:
/// events change nothing until a `go` starts it again. Each change keeps the script's values.
#[test]
fn final_states_finish_groups_and_end_the_machine() {
    let folder = Folder::new();
    folder.write("seal.luau", SEAL);
    let mut app = app_in(&folder.0);
    let e = spawn_script(&mut app, "Seal", "seal");
    app.update_n(2);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let seal = |app: &mut App, code: &str| {
        eval(
            app,
            &format!("local s = world.find('Seal').script return {code}"),
        )
    };
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["a_dark", "b_dark"]);
    assert!(live.done.is_empty() && !live.over);

    // One region done: the group waits for the other.
    send(&mut app, "Seal", "touch_a");
    app.update();
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["a_lit", "b_dark"]);
    assert_eq!(live.done.iter().collect::<Vec<_>>(), ["a"]);
    assert_eq!(seal(&mut app, "s:in_state('sealed')"), json!(true));

    // Both: the group is done and its `done` goes on, the same frame.
    send(&mut app, "Seal", "touch_b");
    app.update();
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["open"]);
    let last = live.log.last().unwrap();
    assert_eq!((last.to.as_str(), last.why.as_str()), ("open", "done"));
    let value = |c: &crate::states::Change, name: &str| {
        c.values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(value(last, "opened").as_deref(), Some("1"), "{last:?}");
    assert_eq!(value(last, "props.hold").as_deref(), Some("0.2"));
    let before = &live.log[live.log.len() - 2];
    assert_eq!(value(before, "opened").as_deref(), Some("0"));

    // The machine as it was after the first rune: region a done.
    let machine = crate::props::declared(&mut app.world, "seal.luau")
        .unwrap()
        .machine
        .unwrap()
        .unwrap();
    assert!(machine.state("a_lit").unwrap().is_final);
    let k = live.log.iter().position(|c| c.to == "a_lit").unwrap();
    let then = live.as_of(k, &machine);
    assert_eq!(then.done.iter().collect::<Vec<_>>(), ["a"]);
    assert!(!then.over);

    // A final state at the outer level ends the machine.
    app.update_n(8);
    let live = crate::states::live(&app.world, e).unwrap();
    assert_eq!(live.current, ["spent"]);
    assert!(live.over);
    assert!(live.as_of(live.log.len() - 1, &machine).over);
    assert_eq!(seal(&mut app, "s:trigger('touch_a')"), json!(false));
    app.update_n(3);
    assert_eq!(seal(&mut app, "s.state"), json!("spent"));

    // `go` starts it again: each region from its first state.
    seal(&mut app, "s:go('sealed')");
    let live = crate::states::live(&app.world, e).unwrap();
    assert!(!live.over);
    assert_eq!(live.current, ["a_dark", "b_dark"]);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

const GUARD: &str = r#"
local Guard = {}
Guard.states = {
	initial = "patrol",
	states = {
		patrol = {
			initial = "route",
			history = "deep",
			on = { alarm = "alert", swap = "watch" },
			states = {
				route = {
					initial = "north",
					states = {
						north = { on = { next = "east" } },
						east = { on = { next = "south" } },
						south = {},
					},
				},
			},
		},
		alert = { on = { calm = "patrol" } },
		watch = {
			initial = "post",
			history = true,
			on = { swap = "patrol" },
			states = {
				post = {
					initial = "left",
					states = { left = { on = { turn = "right" } }, right = {} },
				},
			},
		},
	},
}
return Guard
"#;

/// `history = "deep"` brings a group back to where it was all the way in; `history = true`
/// only to the state directly inside it (the groups in that one start from their first).
#[test]
fn deep_history_resumes_inside_groups() {
    let folder = Folder::new();
    folder.write("guard.luau", GUARD);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Guard", "guard");
    app.update_n(2);
    let state = |app: &mut App| eval(app, "return world.find('Guard').script.state");
    assert_eq!(state(&mut app), json!("north"));
    for (event, want) in [
        ("next", "east"),
        ("alarm", "alert"),
        ("calm", "east"),
        ("swap", "left"),
        ("turn", "right"),
        ("swap", "east"),
        ("swap", "left"),
    ] {
        send(&mut app, "Guard", event);
        app.update();
        assert_eq!(state(&mut app), json!(want), "after {event}");
    }
    let machine = crate::props::declared(&mut app.world, "guard.luau")
        .unwrap()
        .machine
        .unwrap()
        .unwrap();
    let patrol = machine.state("patrol").unwrap();
    assert!(patrol.history && patrol.deep);
    let watch = machine.state("watch").unwrap();
    assert!(watch.history && !watch.deep);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

const CHAIN: &str = r#"
local Chain = {}
Chain.states = {
	initial = "a",
	states = {
		a = { on = { push = "b" } },
		b = { on = { next = "c" } },
		c = {},
		d = {},
	},
}
function Chain:start()
	self.trace = {}
end
function Chain:exit_a()
	table.insert(self.trace, "exit a")
end
function Chain:enter_b()
	table.insert(self.trace, "enter b")
	local took = self:trigger("next")
	table.insert(self.trace, `trigger {took} in {self.state}`)
end
function Chain:exit_b()
	table.insert(self.trace, "exit b")
end
function Chain:enter_c()
	table.insert(self.trace, "enter c")
	self:go("d")
	table.insert(self.trace, `go in {self.state}`)
end
function Chain:enter_d()
	table.insert(self.trace, "enter d")
end
return Chain
"#;

/// An event or a `go` sent from an enter or exit hook waits until the change it is part of has
/// settled (run to completion, as SCXML and XState), so every change finishes its exits and
/// enters first; a hook sees the state it is entering.
#[test]
fn events_from_hooks_wait_for_the_change() {
    let folder = Folder::new();
    folder.write("chain.luau", CHAIN);
    let mut app = app_in(&folder.0);
    let e = spawn_script(&mut app, "Chain", "chain");
    app.update_n(2);
    send(&mut app, "Chain", "push");
    app.update();
    assert_eq!(
        eval(
            &mut app,
            "return table.concat(world.find('Chain').script.trace, ', ')"
        ),
        json!("exit a, enter b, trigger true in b, exit b, enter c, go in c, enter d")
    );
    let live = crate::states::live(&app.world, e).unwrap();
    let path: Vec<&str> = live.log.iter().map(|c| c.to.as_str()).collect();
    assert_eq!(path, ["a", "b", "c", "d"]);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// Mistakes with final states and history say what is wrong.
#[test]
fn final_and_history_mistakes_say_what_is_wrong() {
    let folder = Folder::new();
    let cases = [
        (
            "out.luau",
            "a = { final = true, on = { poke = \"b\" } }, b = {}",
            "state a is final, so it has no way out (on): reaching it ends its group",
        ),
        (
            "never.luau",
            "a = { done = \"b\", states = { x = {} } }, b = {}",
            "state a: done follows when it reaches a final state, and none of its states is final",
        ),
        (
            "region.luau",
            "a = { parallel = true, done = \"b\", states = { x = { final = true }, y = { states = { y1 = {} } } } }, b = {}",
            "state a: done follows when every region is in a final state, and y never is",
        ),
        (
            "leaf.luau",
            "a = { history = true }, b = {}",
            "state a has history but no states inside",
        ),
        (
            "both.luau",
            "a = { parallel = true, history = true, states = { x = {}, y = {} } }, b = {}",
            "state a is parallel, so it enters all its states anyway: history = \"deep\"",
        ),
    ];
    for (file, states, _) in &cases {
        folder.write(
            file,
            &format!(
                "local M = {{}}\nM.states = {{\n\tinitial = \"a\",\n\tstates = {{ {states} }},\n}}\nreturn M\n"
            ),
        );
    }
    let mut app = app_in(&folder.0);
    for (file, _, _) in &cases {
        spawn_script(&mut app, file, file.trim_end_matches(".luau"));
    }
    app.update_n(2);
    let errs = errors(&mut app);
    for (_, _, want) in &cases {
        assert!(errs.iter().any(|e| e.contains(want)), "{want}: {errs:?}");
    }
}

const BUILDER: &str = r#"
local B = {}
B.props = {
	width = 2, -- where the part stands @handle x
}
function B:construct()
	self.part = self.entity:spawn({
		name = "Part",
		components = { Transform = { translation = vec3(self.props.width, 0, 0) } },
	})
	task.spawn(function() task.wait(1) print("never in edit mode") end)
end
function B:start()
	self.found = self.part ~= nil and self.part:exists()
end
function B:draw_gizmos()
	draw.sphere(vec3(1, 0, 0), 0.5, "orange")
end
function B:draw_gizmos_selected()
	draw.line(vec3.zero, vec3(0, 3, 0), { color = "cyan", on_top = true })
end
return B
"#;

/// The parts a script's `construct` built, with where they stand (their Transform).
fn parts_of(app: &mut App, by: Entity) -> Vec<(Entity, DVec3)> {
    let mut q = app
        .world
        .query::<(Entity, &crate::Constructed, &Transform)>();
    q.iter(&app.world)
        .filter(|(_, c, _)| c.by == by)
        .map(|(e, _, t)| (e, t.translation))
        .collect()
}

/// In an editor's edit mode (`ScriptsHeld`) a script's `construct` builds its parts on a
/// stand-in, again when its props change (the old parts go), and nothing else of it runs; once
/// playing, the stand-in's parts go and the script builds its own before `start`. Stopping the
/// script takes its parts with it.
#[test]
fn construct_builds_in_edit_mode_and_before_start() {
    let folder = Folder::new();
    folder.write("builder.luau", BUILDER);
    let mut app = app_in(&folder.0);
    app.insert_resource(crate::ScriptsHeld);
    let e = spawn_script(&mut app, "Builder", "builder");
    app.update_n(3);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let parts = parts_of(&mut app, e);
    assert_eq!(parts.len(), 1, "built once: {parts:?}");
    assert_eq!(parts[0].1, DVec3::new(2.0, 0.0, 0.0));
    assert_eq!(
        app.world.get::<ChildOf>(parts[0].0).map(|c| c.parent()),
        Some(e)
    );
    let first = parts[0].0;

    // A props change (a Details edit, a handle drag) builds it again.
    app.world.get_mut::<Script>(e).unwrap().props = json!({"width": 3.5});
    app.update_n(2);
    let parts = parts_of(&mut app, e);
    assert_eq!(parts.len(), 1, "{parts:?}");
    assert_eq!(parts[0].1, DVec3::new(3.5, 0.0, 0.0));
    assert!(app.world.get_entity(first).is_err(), "the old part went");
    // Its task was dropped: nothing runs in edit mode.
    app.update_n(40);
    let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
    assert!(!log.to_string().contains("never in edit mode"), "{log}");

    // Play: built anew by the script itself, before its `start`.
    app.world.remove_resource::<crate::ScriptsHeld>();
    app.update_n(2);
    let parts = parts_of(&mut app, e);
    assert_eq!(parts.len(), 1, "the stand-in's part went: {parts:?}");
    assert_eq!(
        eval(&mut app, "return world.find('Builder').script.found"),
        json!(true)
    );
    // The script goes, and its parts with it.
    app.world.entity_mut(e).remove::<Script>();
    app.update_n(2);
    assert!(parts_of(&mut app, e).is_empty());
}

/// `draw_gizmos` runs while gizmos show, `draw_gizmos_selected` for the selected entities,
/// both in the entity's own space; edit mode draws them from the stand-in. `draw` from any
/// code reaches the debug lines.
#[test]
fn gizmos_draw_in_the_entitys_space() {
    let folder = Folder::new();
    folder.write("builder.luau", BUILDER);
    let mut app = app_in(&folder.0);
    app.insert_resource(engine_debug::DebugDraw::default());
    app.insert_resource(crate::ScriptsHeld);
    let e = app
        .world
        .spawn((
            Name::new("Builder"),
            Transform::from_translation(DVec3::new(10.0, 0.0, 0.0))
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            Script::new("builder"),
        ))
        .id();
    let lines = |app: &mut App| -> Vec<(DVec3, DVec3)> {
        let mut d = app.world.resource_mut::<engine_debug::DebugDraw>();
        let all: Vec<(DVec3, DVec3)> = [
            engine_debug::DepthMode::Tested,
            engine_debug::DepthMode::OnTop,
        ]
        .into_iter()
        .flat_map(|m| d.lines(m).map(|l| (l.a, l.b)).collect::<Vec<_>>())
        .collect();
        d.clear();
        all
    };
    app.update_n(2);
    assert!(lines(&mut app).is_empty(), "gizmos are off by default");

    app.world.resource_mut::<crate::ScriptGizmos>().show = true;
    app.update_n(1);
    let drawn = lines(&mut app);
    assert!(!drawn.is_empty());
    // The sphere at (1, 0, 0) in its space: turned a quarter, that is (10, 0, -1).
    let mid = drawn.iter().fold(DVec3::ZERO, |s, (a, b)| s + *a + *b) / (2 * drawn.len()) as f64;
    assert!((mid - DVec3::new(10.0, 0.0, -1.0)).length() < 0.05, "{mid}");

    app.world.resource_mut::<crate::ScriptGizmos>().selected = vec![e];
    app.update_n(1);
    let drawn = lines(&mut app);
    assert!(
        drawn
            .iter()
            .any(|(a, b)| (*a - DVec3::new(10.0, 0.0, 0.0)).length() < 1e-6
                && (*b - DVec3::new(10.0, 3.0, 0.0)).length() < 1e-6),
        "the selected line, up from the entity"
    );

    // Playing, and from the console.
    app.world.remove_resource::<crate::ScriptsHeld>();
    app.update_n(2);
    assert!(!lines(&mut app).is_empty(), "the running script draws too");
    eval(&mut app, "draw.line(vec3(0, 0, 0), vec3(0, 0, 7), 'red')");
    app.update_n(1);
    assert!(
        lines(&mut app)
            .iter()
            .any(|(a, b)| *a == DVec3::ZERO && *b == DVec3::new(0.0, 0.0, 7.0))
    );
    let err = call_api(
        &mut app.world,
        "script.eval",
        json!({"code": "draw.line(vec3.zero, vec3.one, 'chartreuse')"}),
    )
    .unwrap_err();
    assert!(err.contains("no color named"), "{err}");
}

const TOOLED: &str = r#"
local T = {}
T.props = {
	count = 2, -- parts @int
	baked = false, -- @hide
}
function T:construct()
	if self.props.baked then return end
	for i = 1, self.props.count do
		self.entity:spawn({ name = `Built {i}`, components = { Transform = {} } })
	end
end
-- Makes the parts for good. @button
function T:bake()
	for i = 1, self.props.count do
		self.entity:spawn({ name = `Kept {i}`, components = { Transform = {} } })
	end
	self.props.baked = true
end
-- One more. @button Add one
function T:add_one()
	self.props.count += 1
end
-- @button
function T:oops()
	error("no stones here")
end
function T:not_a_button() end
return T
"#;

/// `@button` methods: listed with their labels, run in edit mode on the stand-in (what they
/// set in `self.props` is kept in the Script, what they spawn stays), and while playing on the
/// running script; an error comes back to the caller.
#[test]
fn tool_buttons_run_before_play_and_keep_their_props() {
    let folder = Folder::new();
    folder.write("tooled.luau", TOOLED);
    let mut app = app_in(&folder.0);
    app.insert_resource(crate::ScriptsHeld);
    let e = spawn_script(&mut app, "Tooled", "tooled");
    app.update_n(2);
    let methods = crate::props::declared(&mut app.world, "tooled.luau")
        .unwrap()
        .methods;
    let buttons: Vec<(String, String, String)> = methods
        .iter()
        .filter_map(|m| m.button.clone().map(|b| (m.name.clone(), b, m.doc.clone())))
        .collect();
    assert_eq!(
        buttons,
        [
            (
                "bake".into(),
                "Bake".into(),
                "Makes the parts for good.".into()
            ),
            ("add_one".into(), "Add one".into(), "One more.".into()),
            ("oops".into(), "Oops".into(), String::new()),
        ]
    );
    assert_eq!(parts_of(&mut app, e).len(), 2);

    let tool = |app: &mut App, method: &str| {
        call_api(
            &mut app.world,
            "script.tool",
            json!({"entity": {"name": "Tooled"}, "method": method}),
        )
    };
    let out = tool(&mut app, "add_one").unwrap();
    assert_eq!(out["changed"], json!({"count": 3}));
    app.update_n(2);
    assert_eq!(parts_of(&mut app, e).len(), 3, "rebuilt with the new count");

    tool(&mut app, "bake").unwrap();
    app.update_n(2);
    let script = app.world.get::<Script>(e).unwrap().clone();
    assert_eq!(script.props["baked"], json!(true));
    assert!(
        parts_of(&mut app, e).is_empty(),
        "baked: construct builds nothing"
    );
    let kept = eval(&mut app, "return #world.find('Tooled'):children()");
    assert_eq!(kept, json!(3), "the baked parts stay");

    let err = tool(&mut app, "oops").unwrap_err();
    assert!(err.contains("no stones here"), "{err}");
    assert!(
        tool(&mut app, "missing")
            .unwrap_err()
            .contains("no method missing")
    );

    // Playing: on the running script.
    app.world.remove_resource::<crate::ScriptsHeld>();
    app.update_n(2);
    let out = tool(&mut app, "add_one").unwrap();
    assert_eq!(out["changed"], json!({"count": 4}));
    assert_eq!(
        eval(&mut app, "return world.find('Tooled').script.props.count"),
        json!(4)
    );
}

/// Tool files in `tools/` are listed with their titles and run on a selection.
#[test]
fn tool_files_run_on_the_selection() {
    let folder = Folder::new();
    folder.write(
        "tools/shout.luau",
        "--!strict\n-- Names the selection in capitals.\nlocal Tool = {}\nTool.title = \"Shout\"\n\
         function Tool.run(selection: { Entity })\n\tfor _, e in selection do\n\t\t\
         e.name = string.upper(e.name or \"\")\n\tend\nend\nreturn Tool\n",
    );
    folder.write("tools/quiet.luau", "return { run = function() end }\n");
    let mut app = app_in(&folder.0);
    app.insert_resource(crate::ScriptsHeld);
    app.world.spawn((Name::new("crate"), Transform::default()));
    app.world.spawn((Name::new("barrel"), Transform::default()));
    app.update_n(1);
    let list = call_api(&mut app.world, "script.tools", json!({})).unwrap();
    assert_eq!(
        list[0]["title"],
        json!("Quiet"),
        "titled from its name: {list}"
    );
    assert_eq!(list[1]["title"], json!("Shout"));
    assert_eq!(list[1]["doc"], json!("Names the selection in capitals."));
    call_api(
        &mut app.world,
        "script.tool",
        json!({"file": "tools/shout.luau", "selection": ["crate", "barrel"]}),
    )
    .unwrap();
    assert!(
        call_api(
            &mut app.world,
            "script.eval",
            json!({"code": "return world.find('CRATE') ~= nil and world.find('BARREL') ~= nil"})
        )
        .unwrap()
            == json!(true)
    );
}

const WATCHER: &str = r#"
local Watcher = {}
Watcher.props = { speed = 2 }
Watcher.signals = { spotted = "" }
Watcher.states = {
	initial = "idle",
	states = {
		idle = { after = { 0.5, "alert" } },
		alert = {},
	},
}

function Watcher:construct()
	self.eye = self.entity:spawn({ name = "Eye", components = { Transform = { translation = vec3(0, 1, 0) } } })
end

function Watcher:start()
	self.flown = 0
end

function Watcher:update(dt)
	self.flown += self.props.speed * dt
	self.eye.position = vec3(self.flown, 1, 0)
	draw.sphere(vec3(0, 0, 0), 1, "red")
	if self.flown > 1 and not self.said then
		self.said = true
		print("past one meter")
		world.find("Ear"):send("hello")
		self:emit("spotted")
	end
	if self.flown > 1.5 and not self.failed then
		self.failed = true
		error("boom")
	end
end
return Watcher
"#;

/// The rewind recorder keeps each script's values (when they change), its states, where it
/// and the parts it holds were, what happened (prints, messages both ways, signals, errors) and
/// what it drew, frame by frame; it answers what was when, and forgets what is too old.
#[test]
fn the_rewind_recorder_keeps_what_each_script_did_frame_by_frame() {
    let folder = Folder::new();
    folder.write("watcher.luau", WATCHER);
    folder.write(
        "ear.luau",
        "local Ear = {}\nfunction Ear:hello() self.heard = true end\nreturn Ear\n",
    );
    let mut app = app_in(&folder.0);
    app.insert_resource(crate::ScriptRewind::recording());
    let watcher = spawn_script(&mut app, "Watcher", "watcher");
    spawn_script(&mut app, "Ear", "ear");
    // 2 m/s at 30 frames a second: past 1 m after 15 frames, 1.5 m after 23.
    app.update_n(40);

    let rw = app.world.resource::<crate::ScriptRewind>();
    let (from, to) = rw.span().expect("frames were recorded");
    assert!(to - from > 1.2, "{from}..{to}");
    let track = rw.track(watcher).expect("the watcher has a track");
    assert_eq!(track.name, "Watcher");
    assert_eq!(track.path, "watcher.luau");
    // `flown` grows every frame; the prop never changes, so it is kept once.
    let flown = track.values.iter().find(|s| s.name == "flown").unwrap();
    assert!(flown.points.len() > 30, "{}", flown.points.len());
    let speed = track
        .values
        .iter()
        .find(|s| s.name == "props.speed")
        .unwrap();
    assert_eq!(speed.points.len(), 1);
    // Half a second in: idle; a second in: alert (the machine's `state` isn't a value).
    let half = rw.frame_at(from + 0.25).unwrap();
    let later = rw.frame_at(from + 1.0).unwrap();
    assert_eq!(track.states_at(half), ["idle"]);
    assert_eq!(track.states_at(later), ["alert"]);
    assert!(track.value_at("state", later).is_none());
    // The eye it holds moved with `flown`; the watcher itself stayed put.
    let eye = track.parts.iter().find(|p| p.field == "eye").unwrap();
    let at_later = eye.pose_at(later).unwrap().position.x;
    let flown_later = track
        .value_at("flown", later)
        .and_then(|v| v.number())
        .unwrap();
    assert!(
        (at_later - flown_later).abs() < 1e-6,
        "{at_later} vs {flown_later}"
    );
    assert_eq!(track.parts[0].poses.len(), 1);
    // What happened, each in its frame: the print, the message (both ends), the signal, the
    // error; and the sphere it drew every frame.
    let kinds: Vec<&str> = track.events.iter().map(|e| e.kind.name()).collect();
    for kind in ["print", "sent", "signal", "error"] {
        assert!(kinds.contains(&kind), "{kind} missing from {kinds:?}");
    }
    let sent = track
        .events
        .iter()
        .find(|e| e.kind.name() == "sent")
        .unwrap();
    assert_eq!(sent.text, "hello to Ear");
    let printed = track
        .events
        .iter()
        .find(|e| e.kind.name() == "print")
        .unwrap();
    let said_at = track
        .values
        .iter()
        .find(|s| s.name == "said")
        .unwrap()
        .points[0]
        .0;
    assert_eq!(
        printed.frame, said_at,
        "the print is in the frame `said` was set"
    );
    let ear = rw.tracks().iter().find(|t| t.name == "Ear").unwrap();
    assert!(
        ear.events.iter().any(|e| e.text == "hello from Watcher"),
        "{:?}",
        ear.events
    );
    let last = rw.frame_span().unwrap().1;
    assert_eq!(track.shapes_at(rw, last, to).count(), 1);

    // The API: as it was, one value over time, and the errors.
    let then = call_api(&mut app.world, "script.rewind", json!({"at": from + 1.0})).unwrap();
    let w = then["scripts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Watcher")
        .unwrap()
        .clone();
    assert_eq!(w["states"], json!(["alert"]));
    assert!(w["values"]["flown"].as_f64().unwrap() > 1.9, "{w}");
    let series = call_api(
        &mut app.world,
        "script.rewind",
        json!({"entity": {"name": "Watcher"}, "value": "flown"}),
    )
    .unwrap();
    assert!(series["points"].as_array().unwrap().len() > 30, "{series}");
    let errors = call_api(
        &mut app.world,
        "script.rewind",
        json!({"events": true, "kind": "error"}),
    )
    .unwrap();
    assert_eq!(errors.as_array().unwrap().len(), 1, "{errors}");
    assert!(
        errors[0]["text"].as_str().unwrap().contains("boom"),
        "{errors}"
    );

    // Kept for `keep_secs`: older frames go, and what was set before stays known.
    call_api(&mut app.world, "script.rewind", json!({"keep_secs": 1.0})).unwrap();
    app.update_n(60);
    let rw = app.world.resource::<crate::ScriptRewind>();
    let (first_before, _) = (from, to);
    let (from, to) = rw.span().unwrap();
    // It trims in steps: back to 1 s once over 1.1 s and a second.
    assert!(from > first_before + 1.0, "{first_before} then {from}");
    assert!(to - from <= 2.15, "{from}..{to}");
    let track = rw.track(watcher).unwrap();
    let first = rw.frame_span().unwrap().0;
    assert!(track.value_at("props.speed", first).is_some());
    assert_eq!(track.states_at(first), ["alert"]);

    // Stopped: nothing more is kept.
    call_api(&mut app.world, "script.rewind", json!({"record": false})).unwrap();
    let frames = app.world.resource::<crate::ScriptRewind>().frame_count();
    app.update_n(5);
    assert_eq!(
        app.world.resource::<crate::ScriptRewind>().frame_count(),
        frames
    );
}

const TWEENER: &str = r#"
local Tweener = {}

function Tweener:start()
	self.glow = 0
	self.peak = 0
	self.log = {}
	self.door = world.find("Door")
	self.lift = world.find("Lift")
	self.slow = world.find("Slow")
	-- An entity's position, linear over a second, then a callback.
	self.move = self:tween(self.door, { position = vec3(4, 0, 0) }, 1, {
		ease = "linear",
		done = function()
			table.insert(self.log, "moved")
		end,
	})
	-- A field of self, overshooting.
	self:tween(self, { glow = 1 }, 0.5, { ease = ease.out_back })
	-- A sequence: up, a call, then 2 m along x from wherever it is.
	self:sequence()
		:to(self.lift, { position = vec3(0, 1, 0) }, 0.5, { ease = "linear" })
		:call(function()
			table.insert(self.log, "up")
		end)
		:to(self.lift, { position = vec3(2, 0, 0) }, 0.5, { ease = "linear", relative = true })
	-- A component's field.
	self:tween(self.slow, { ["LocalTimeScale.factor"] = 0.25 }, 0.5, { ease = "linear" })
end

function Tweener:update()
	self.peak = math.max(self.peak, self.glow)
end

return Tweener
"#;

fn spawn_at(app: &mut App, name: &str, at: DVec3) -> Entity {
    app.world
        .spawn((Name::new(name.to_string()), Transform::from_translation(at)))
        .id()
}

/// Tweens move entities, a script's own fields and components' fields, through their eases;
/// sequences run their steps in order with calls between; a newer tween takes a value over.
#[test]
fn tweens_and_sequences_move_values_over_time() {
    let folder = Folder::new();
    folder.write("tweener.luau", TWEENER);
    let mut app = app_in(&folder.0);
    let door = spawn_at(&mut app, "Door", DVec3::ZERO);
    let lift = spawn_at(&mut app, "Lift", DVec3::ZERO);
    let slow = app
        .world
        .spawn((
            Name::new("Slow"),
            Transform::default(),
            LocalTimeScale {
                factor: 1.0,
                ignore_world_dilation: false,
            },
        ))
        .id();
    spawn_script(&mut app, "Tweener", "tweener.luau");
    let x = |app: &App, e: Entity| app.world.get::<Transform>(e).unwrap().translation;
    // The start frame, then half a second (the tween starts the frame after it's made).
    app.update_n(2 + 15);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let half = x(&app, door).x;
    assert!((half - 2.0).abs() < 0.2, "half way at half time: {half}");
    assert!((x(&app, lift).y - 1.0).abs() < 0.1, "{}", x(&app, lift));
    app.update_n(20);
    assert!((x(&app, door).x - 4.0).abs() < 1e-9, "{}", x(&app, door));
    let lifted = x(&app, lift);
    assert!(
        (lifted - DVec3::new(2.0, 1.0, 0.0)).length() < 1e-6,
        "up, then 2 m along: {lifted}"
    );
    let factor = app.world.get::<LocalTimeScale>(slow).unwrap().factor;
    assert!((factor - 0.25).abs() < 1e-6, "{factor}");
    assert_eq!(
        eval(&mut app, "return world.find('Tweener').script.log"),
        json!(["up", "moved"])
    );
    let peak = eval(&mut app, "return world.find('Tweener').script.peak");
    assert!(peak.as_f64().unwrap() > 1.05, "out_back overshoots: {peak}");
    assert_eq!(
        eval(&mut app, "return world.find('Tweener').script.glow"),
        json!(1)
    );
    assert!(eval(&mut app, "return world.find('Tweener').script.move.done") == json!(true));

    // A newer tween on the same value takes it over; the older one stops moving it.
    eval(
        &mut app,
        "local d = world.find('Door')
         tween.to(d, { position = vec3(0, 0, 0) }, 10, { ease = 'linear', label = 'slow' })
         tween.to(d, { position = vec3(0, 3, 0) }, 0.2, { ease = 'linear' })",
    );
    app.update_n(12);
    assert!(
        (x(&app, door) - DVec3::new(0.0, 3.0, 0.0)).length() < 1e-6,
        "{}",
        x(&app, door)
    );
    let rows = app.world.resource::<ScriptRuntime>().tweens();
    assert!(
        rows.is_empty(),
        "the slow one lost its only value: {rows:?}"
    );

    // Loops and yoyo: there and back, twice.
    eval(
        &mut app,
        "tween.to(world.find('Door'), { position = vec3(1, 3, 0) }, 0.2, { ease = 'linear', loops = 4, yoyo = true })",
    );
    // Its first frame starts it; three more are 0.1 s.
    app.update_n(1 + 3);
    assert!((x(&app, door).x - 0.5).abs() < 0.05, "{}", x(&app, door));
    app.update_n(7);
    assert!(x(&app, door).x < 0.4, "on its way back: {}", x(&app, door));
    app.update_n(30);
    assert!(
        x(&app, door).x.abs() < 1e-6,
        "back where it began: {}",
        x(&app, door)
    );

    // Mistakes are said where they're made.
    let err = eval(
        &mut app,
        "local ok, err = pcall(tween.to, world.find('Door'), { postion = vec3(1, 0, 0) }, 1)
         return tostring(err)",
    );
    assert!(
        err.as_str().unwrap().contains("can't tween \"postion\""),
        "{err}"
    );
    let err = eval(
        &mut app,
        "local ok, err = pcall(tween.to, world.find('Door'), { position = vec3(1, 0, 0) }, 1, { ease = 'out_wobble' })
         return tostring(err)",
    );
    assert!(
        err.as_str().unwrap().contains("no ease \"out_wobble\""),
        "{err}"
    );
}

/// A spring follows its goal without overshooting (critically damped), and calling it again
/// moves the goal; a bouncy one overshoots.
#[test]
fn springs_follow_their_goal() {
    let folder = Folder::new();
    let mut app = app_in(&folder.0);
    let ball = spawn_at(&mut app, "Ball", DVec3::ZERO);
    let bob = spawn_at(&mut app, "Bob", DVec3::ZERO);
    eval(
        &mut app,
        "tween.spring(world.find('Ball'), { position = vec3(3, 0, 0) }, { halflife = 0.1 })
         tween.spring(world.find('Bob'), { position = vec3(3, 0, 0) }, { halflife = 0.2, bounce = 0.6 })",
    );
    let mut ball_max = 0.0f64;
    let mut bob_max = 0.0f64;
    for _ in 0..30 {
        app.update();
        ball_max = ball_max.max(app.world.get::<Transform>(ball).unwrap().translation.x);
        bob_max = bob_max.max(app.world.get::<Transform>(bob).unwrap().translation.x);
    }
    assert!(
        ball_max <= 3.0 + 1e-6,
        "critical: no overshoot ({ball_max})"
    );
    assert!(bob_max > 3.05, "bouncy: past the goal ({bob_max})");
    let x = app.world.get::<Transform>(ball).unwrap().translation.x;
    assert!((x - 3.0).abs() < 0.01, "{x}");
    eval(
        &mut app,
        "tween.spring(world.find('Ball'), { position = vec3(-1, 0, 0) }, { halflife = 0.1 })",
    );
    app.update_n(45);
    let x = app.world.get::<Transform>(ball).unwrap().translation.x;
    assert!((x + 1.0).abs() < 1e-3, "{x}");
}

const TIMELINE_DOOR: &str = r#"
local Door = {}
Door.timelines = {
	open = {
		tracks = {
			swing = { { 0, 0, "linear" }, { 1, 1 } },
			glow = "curves/glow.curve",
		},
		events = { creak = 0.25, thud = 1 },
	},
}

function Door:start()
	self.events = {}
	self.swing = 0
	self.glow = 0
end

function Door:on_open(v)
	self.swing = v.swing
	self.glow = v.glow
end

function Door:creak()
	table.insert(self.events, "creak")
end

function Door:thud()
	table.insert(self.events, "thud")
end

function Door:on_open_done(tl)
	table.insert(self.events, "done " .. tl.direction)
end

return Door
"#;

/// A class's timelines play their tracks (keys in the script, or a .curve file that follows
/// edits), call their events' methods as they pass them either way, and say when they end.
#[test]
fn timelines_play_tracks_and_events_both_ways() {
    let folder = Folder::new();
    folder.write("door.luau", TIMELINE_DOOR);
    folder.write(
        "curves/glow.curve",
        r#"{ "keys": [ { "t": 0, "v": 0, "interp": "linear" }, { "t": 1, "v": 2 } ] }"#,
    );
    let mut app = app_in(&folder.0);
    let door = spawn_script(&mut app, "Door", "door.luau");
    app.update_n(2);
    eval(
        &mut app,
        "world.find('Door').script:timeline('open'):play()",
    );
    app.update_n(15);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    let get = |app: &mut App, k: &str| eval(app, &format!("return world.find('Door').script.{k}"));
    let swing = get(&mut app, "swing").as_f64().unwrap();
    assert!((swing - 0.5).abs() < 0.05, "{swing}");
    let glow = get(&mut app, "glow").as_f64().unwrap();
    assert!((glow - 1.0).abs() < 0.1, "{glow}");
    assert_eq!(get(&mut app, "events"), json!(["creak"]));
    app.update_n(20);
    assert_eq!(get(&mut app, "swing"), json!(1));
    assert_eq!(get(&mut app, "events"), json!(["creak", "thud", "done 1"]));

    // The editor sees where it is, its tracks and events.
    let tl = app
        .world
        .resource_scope(|world, rt: Mut<ScriptRuntime>| rt.timelines_of(world, door));
    assert_eq!(tl.len(), 1);
    assert_eq!(tl[0].name, "open");
    assert_eq!(tl[0].length, 1.0);
    assert_eq!(tl[0].tracks.len(), 2);
    assert_eq!(tl[0].events.len(), 2);

    // Back from the end: creak again, then done backward.
    eval(
        &mut app,
        "world.find('Door').script:timeline('open'):reverse()",
    );
    app.update_n(40);
    assert_eq!(get(&mut app, "swing"), json!(0));
    assert_eq!(
        get(&mut app, "events"),
        json!(["creak", "thud", "done 1", "creak", "done -1"])
    );

    // The curve file changes: the next play follows it.
    std::thread::sleep(std::time::Duration::from_millis(20));
    folder.write(
        "curves/glow.curve",
        r#"{ "keys": [ { "t": 0, "v": 5, "interp": "constant" }, { "t": 1, "v": 5 } ] }"#,
    );
    app.update_n(2);
    eval(
        &mut app,
        "world.find('Door').script:timeline('open'):play_from_start()",
    );
    app.update_n(3);
    assert_eq!(get(&mut app, "glow"), json!(5));
}

/// Eases by name, CSS beziers and curves made from keys.
#[test]
fn eases_and_curves_for_scripts() {
    let folder = Folder::new();
    let mut app = app_in(&folder.0);
    assert_eq!(eval(&mut app, "return ease.out_cubic(0.5)"), json!(0.875));
    assert_eq!(eval(&mut app, "return ease.in_out(0.25)"), json!(0.125));
    let b = eval(&mut app, "return ease.bezier(0.42, 0, 0.58, 1)(0.5)");
    assert!((b.as_f64().unwrap() - 0.5).abs() < 1e-5, "{b}");
    assert_eq!(
        eval(&mut app, "return curve({ {0, 0}, {1, 2} }):at(0.5)"),
        json!(1)
    );
    assert_eq!(
        eval(&mut app, "return curve({ {0, 0}, {2, 4} }).length"),
        json!(2)
    );
    assert_eq!(eval(&mut app, "return #ease.names()"), json!(44));
}

const STAGE_CUT: &str = r#"{
  "length": 4,
  "blend_in": 0,
  "marks": [ { "t": 3, "name": "late" } ],
  "tracks": [
    { "kind": "cuts", "cuts": [ { "t": 0, "camera": "A" }, { "t": 2, "camera": "B", "blend": 1 } ] },
    { "kind": "events", "bind": "Ear", "events": [
      { "t": 0, "event": "heard", "data": { "word": "start" } },
      { "t": 1, "event": "heard", "data": { "word": "one" } },
      { "t": 3.5, "event": "heard", "data": { "word": "late" }, "retro": true }
    ] },
    { "kind": "value", "bind": "Box", "prop": "position", "channels": {
      "x": { "keys": [ { "t": 0, "v": 0, "interp": "linear" }, { "t": 4, "v": 8 } ] } } },
    { "kind": "value", "bind": "Box", "prop": "scale", "finished": "restore", "channels": {
      "y": { "keys": [ { "t": 0, "v": 1, "interp": "linear" }, { "t": 4, "v": 3 } ] } } }
  ]
}"#;

const CUT_EAR: &str = r#"
local Ear = {}
function Ear:start() self.words = {} end
function Ear:heard(data) table.insert(self.words, data.word) end
return Ear
"#;

/// The stage for the cutscene tests: a box, a script that hears events, two cameras.
fn cutscene_stage(folder: &Folder) -> (App, Entity, Entity, Entity) {
    folder.write("cutscenes/stage.cutscene", STAGE_CUT);
    folder.write("ear.luau", CUT_EAR);
    let mut app = app_in(&folder.0);
    let boxed = app
        .world
        .spawn((Name::new("Box"), Transform::from_xyz(0.0, 1.0, 5.0)))
        .id();
    spawn_script(&mut app, "Ear", "ear.luau");
    let off = engine_render::Camera {
        active: false,
        ..engine_render::Camera::perspective(40.0)
    };
    let a = app
        .world
        .spawn((Name::new("A"), Transform::from_xyz(10.0, 2.0, 0.0), off))
        .id();
    let b = app
        .world
        .spawn((
            Name::new("B"),
            Transform::from_xyz(-10.0, 2.0, 0.0),
            engine_render::Camera {
                active: false,
                ..engine_render::Camera::perspective(80.0)
            },
        ))
        .id();
    // The game's own camera, behind the cutscene's view.
    app.world
        .spawn((Transform::default(), engine_render::Camera::default()));
    app.update_n(2);
    let _ = a;
    (app, boxed, a, b)
}

fn the_view(app: &mut App) -> Option<(Transform, engine_render::Camera)> {
    let mut q = app.world.query::<(
        &Transform,
        &engine_render::Camera,
        &crate::cutscene::CutsceneView,
    )>();
    q.iter(&app.world).next().map(|(t, c, _)| (*t, *c))
}

/// A cutscene moves its objects on their curves, sends its events in order, looks through its
/// cameras (blending between them), and at its end keeps or restores what each track says.
#[test]
fn cutscenes_move_objects_send_events_and_cut_cameras() {
    let folder = Folder::new();
    let (mut app, boxed, _, _) = cutscene_stage(&folder);
    let id = call_api(
        &mut app.world,
        "script.cutscene",
        json!({"path": "cutscenes/stage", "play": true}),
    )
    .unwrap()["id"]
        .as_u64()
        .unwrap();
    // 1 s in (30 frames): the box a quarter of the way, its scale too; camera A shown.
    app.update_n(30);
    let t = *app.world.get::<Transform>(boxed).unwrap();
    assert!((t.translation.x - 2.0).abs() < 0.15, "{t:?}");
    assert_eq!(t.translation.y, 1.0, "axes without curves keep their value");
    assert!((t.scale.y - 1.5).abs() < 0.1, "{t:?}");
    let (view, lens) = the_view(&mut app).expect("a view camera while it plays");
    assert!((view.translation.x - 10.0).abs() < 1e-6, "{view:?}");
    assert_eq!(lens.order, crate::cutscene::VIEW_ORDER);
    assert!(lens.active);
    app.update_n(5);
    assert_eq!(
        eval(&mut app, "return world.find('Ear').script.words"),
        json!(["start", "one"])
    );
    // 2.5 s: half way through the blend from A to B, the lens between.
    app.update_n(40);
    let (view, lens) = the_view(&mut app).unwrap();
    assert!(view.translation.x.abs() < 1.5, "{view:?}");
    let engine_render::Projection::Perspective { fov_y_deg, .. } = lens.projection else {
        panic!()
    };
    assert!(fov_y_deg > 50.0 && fov_y_deg < 70.0, "{fov_y_deg}");
    // To the end: the box kept where it ended, its scale put back, the view gone.
    app.update_n(60);
    let t = *app.world.get::<Transform>(boxed).unwrap();
    assert!((t.translation.x - 8.0).abs() < 1e-6, "{t:?}");
    assert_eq!(t.scale.y, 1.0, "a restore track puts it back");
    assert!(the_view(&mut app).is_none());
    assert!(app.world.resource::<crate::Cutscenes>().get(id).is_none());
    app.update_n(2);
    assert_eq!(
        eval(&mut app, "return world.find('Ear').script.words"),
        json!(["start", "one", "late"])
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// From a script: a handle to pause, seek to a mark, skip (its retro events still sent), and
/// `restore` putting back everything.
#[test]
fn scripts_play_pause_seek_and_skip_cutscenes() {
    let folder = Folder::new();
    let (mut app, boxed, _, _) = cutscene_stage(&folder);
    let ear = "world.find('Ear').script";
    eval(
        &mut app,
        &format!("{ear}.cs = cutscene.play('cutscenes/stage', {{ cameras = false }})"),
    );
    app.update_n(15);
    eval(&mut app, &format!("{ear}.cs:pause()"));
    let x = app.world.get::<Transform>(boxed).unwrap().translation.x;
    app.update_n(15);
    assert_eq!(app.world.get::<Transform>(boxed).unwrap().translation.x, x);
    assert_eq!(
        eval(&mut app, &format!("return {ear}.cs.playing")),
        json!(false)
    );
    assert!(the_view(&mut app).is_none(), "cameras = false: no view");
    // To the "late" mark: posed there at once.
    eval(&mut app, &format!("{ear}.cs:seek('late')"));
    let x = app.world.get::<Transform>(boxed).unwrap().translation.x;
    assert!((x - 6.0).abs() < 1e-6, "{x}");
    assert_eq!(
        eval(&mut app, &format!("return {ear}.cs.time")).as_f64(),
        Some(3.0)
    );
    eval(&mut app, &format!("{ear}.cs:skip()"));
    app.update_n(3);
    assert_eq!(
        eval(&mut app, &format!("return {ear}.cs.done")),
        json!(true)
    );
    assert_eq!(
        eval(&mut app, "return world.find('Ear').script.words"),
        json!(["start", "late"]),
        "the jump to 'late' sends nothing; the skip sends the retro event"
    );
    // restore = true: everything goes back when it ends.
    eval(
        &mut app,
        &format!("{ear}.cs = cutscene.play('cutscenes/stage', {{ restore = true, rate = 4 }})"),
    );
    app.update_n(10);
    let x = app.world.get::<Transform>(boxed).unwrap().translation.x;
    assert!(
        x > 1.0 && x < 6.0,
        "{x}: from the start again, four times as fast"
    );
    app.update_n(30);
    let t = *app.world.get::<Transform>(boxed).unwrap();
    assert!(
        (t.translation.x - 8.0).abs() < 1e-6,
        "{t:?}: kept from the first play"
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A `CutscenePlayer` plays by itself when the game runs, finding names below it first; a
/// looping one goes round, sending a `once` event only the first time.
#[test]
fn a_cutscene_player_autoplays_and_loops() {
    let folder = Folder::new();
    folder.write(
        "cutscenes/spin.cutscene",
        r#"{ "length": 1, "tracks": [
  { "kind": "value", "bind": "Wheel", "prop": "rotation", "channels": {
    "yaw": { "keys": [ { "t": 0, "v": 0, "interp": "linear" }, { "t": 1, "v": 90 } ] } } },
  { "kind": "events", "events": [ { "t": 0.5, "event": "half", "once": true }, { "t": 0.25, "event": "tick" } ] }
] }"#,
    );
    folder.write(
        "counter.luau",
        "local C = {}\nfunction C:start() self.halves = 0 self.ticks = 0 end\nfunction C:half() self.halves += 1 end\nfunction C:tick() self.ticks += 1 end\nreturn C\n",
    );
    let mut app = app_in(&folder.0);
    // Another Wheel elsewhere: the player's own child is the one that turns.
    let elsewhere = app
        .world
        .spawn((Name::new("Wheel"), Transform::default()))
        .id();
    let player = app
        .world
        .spawn((
            Name::new("Spinner"),
            Transform::default(),
            Script::new("counter.luau"),
            crate::CutscenePlayer {
                path: "cutscenes/spin".into(),
                looping: true,
                ..Default::default()
            },
        ))
        .id();
    let wheel = app
        .world
        .spawn((Name::new("Wheel"), Transform::default(), ChildOf(player)))
        .id();
    app.update_n(15);
    let yaw = |app: &App, e: Entity| {
        app.world
            .get::<Transform>(e)
            .unwrap()
            .rotation
            .to_euler(engine_core::math::EulerRot::YXZ)
            .0
            .to_degrees()
    };
    assert!(
        (yaw(&app, wheel) - 45.0).abs() < 4.0,
        "{}",
        yaw(&app, wheel)
    );
    assert_eq!(yaw(&app, elsewhere), 0.0);
    app.update_n(80);
    assert_eq!(
        eval(&mut app, "return world.find('Spinner').script.halves"),
        json!(1)
    );
    let ticks = eval(&mut app, "return world.find('Spinner').script.ticks")
        .as_f64()
        .unwrap();
    assert!(ticks >= 3.0, "{ticks}: once a loop");
    assert_eq!(app.world.resource::<crate::Cutscenes>().playing.len(), 1);
}

/// The shipped cutscenes read back as the editor writes them (a key a line), and the
/// courtyard's names are the showcase's.
#[test]
fn the_shipped_cutscenes_read_back_as_the_editor_writes_them() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scripts");
    let files = crate::cutscene::find_files(&root);
    assert!(files.len() >= 2, "{files:?}");
    for f in &files {
        let text = std::fs::read_to_string(root.join(f)).unwrap();
        let c = crate::cutscene::Cutscene::parse(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!(
            c.to_text(),
            text,
            "{f} isn't written as the editor writes it"
        );
    }
    let text = std::fs::read_to_string(root.join("cutscenes/courtyard.cutscene")).unwrap();
    let c = crate::cutscene::Cutscene::parse(&text).unwrap();
    for name in c.names() {
        assert!(
            [
                "Herald",
                "Cam wide",
                "Cam herald",
                "Cam bridge",
                crate::demo::BRIDGE_NAME
            ]
            .contains(&name.as_str()),
            "{name}"
        );
    }
}

// ------------------------------------------------------------------------------- story

const GUIDE_YARN: &str = r#"title: Start
when: once
---
<<declare $gold = 5>>
Guide: Hello, {$name}. You have {$gold} gold.
<<wave 2>>
-> Buy a map (3 gold) <<if $gold >= 3>>
    <<set $gold -= 3>>
    <<set $has_map to true>>
    Guide: Here you are.
-> Ask the way
    <<detour Way>>
    Guide: Anything else?
-> Rob me <<if $gold > 100>>
-> Leave
    <<stop>>
Guide: Safe travels.
<<shout "bye now" 2>>
===
title: Start
when: always
---
=> Guide: Back so soon?
=> Guide: Map treating you well? <<if $has_map>>
<<wait 0.5>>
Guide: Off you go.
===
title: Way
---
Guide: North, past the seal.
<<return>>
Guide: (never said)
===
title: Broken
---
Guide: Fine so far.
Guide: {10 / $zero}
===
"#;

const GUIDE_SCRIPT: &str = r#"local Guide = {}
function Guide:start()
	self.waves = 0
	dialogue.commands.shout = function(words, times)
		self.shouted = `{words} x{times}`
	end
end
function Guide:wave(n)
	self.waves += n
end
return Guide
"#;

fn story_now(app: &mut App) -> Value {
    call_api(&mut app.world, "story.state", json!({})).unwrap()["current"].clone()
}

fn story_last(app: &mut App, id: u64) -> Value {
    call_api(&mut app.world, "story.state", json!({ "id": id })).unwrap()
}

fn start_guide(app: &mut App, node: &str) -> u64 {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/guide", "node": node, "owner": "Guide", "headless": true}),
    )
    .unwrap_or_else(|e| panic!("{e}"))["id"]
        .as_u64()
        .unwrap()
}

/// A Yarn conversation: its lines with facts in them, a command on the script that started
/// it, options shown by their conditions, picks, `<<set>>`, a detour and its return, and a
/// command of `dialogue.commands`; then the node group's other node, its line group and a
/// wait.
#[test]
fn conversations_run_lines_options_and_commands() {
    let folder = Folder::new();
    folder.write("dialogue/guide.yarn", GUIDE_YARN);
    folder.write("guide.luau", GUIDE_SCRIPT);
    let mut app = app_in(&folder.0);
    spawn_script(&mut app, "Guide", "guide.luau");
    app.update_n(2);

    // The detour first.
    let id = start_guide(&mut app, "Start");
    let now = story_now(&mut app);
    assert_eq!(now["text"], "Hello, . You have 5 gold.", "{now}");
    assert_eq!(now["speaker"], "Guide");
    assert_eq!(now["waiting"], "options");
    assert_eq!(
        now["options"],
        json!(["Buy a map (3 gold)", "Ask the way", "Leave"]),
        "Rob me is hidden by its condition"
    );
    assert_eq!(
        eval(&mut app, "return world.find('Guide').script.waves"),
        json!(2)
    );
    call_api(&mut app.world, "story.choose", json!({"index": 2})).unwrap();
    app.update_n(2);
    let done = story_last(&mut app, id);
    assert_eq!(done["done"], true, "{done}");
    assert_eq!(done["text"], "Safe travels.");
    assert_eq!(done["taken"], json!(["Start", "Way"]));
    assert_eq!(
        eval(&mut app, "return world.find('Guide').script.shouted"),
        json!("bye now x2")
    );
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap();
    assert_eq!(facts["facts"]["gold"], json!(5));
    assert_eq!(facts["visited"]["Start"], json!(1));
    assert_eq!(facts["visited"]["Way"], json!(1));

    // Again from the start of the story: the map bought this time.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"clear": true, "set": {"name": "Ada"}}),
    )
    .unwrap();
    let id = start_guide(&mut app, "Start");
    assert_eq!(story_now(&mut app)["text"], "Hello, Ada. You have 5 gold.");
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "id": id}),
    )
    .unwrap();
    app.update_n(2);
    assert_eq!(story_last(&mut app, id)["done"], true);
    assert_eq!(
        eval(&mut app, "return { facts.gold, facts.has_map }"),
        json!([2, true]),
        "scripts read what the conversation set"
    );

    // The once node is spent: the other one, whose line group picks the line that tests more,
    // then waits half a second of game time.
    let id = start_guide(&mut app, "Start");
    let now = story_last(&mut app, id);
    assert_eq!(now["text"], "Map treating you well?", "{now}");
    assert_eq!(now["waiting"], "time");
    app.update_n(10);
    assert_eq!(story_last(&mut app, id)["done"], false, "still waiting");
    app.update_n(8);
    let end = story_last(&mut app, id);
    assert_eq!(end["done"], true, "{end}");
    assert_eq!(end["text"], "Off you go.");

    // A mistake at run time ends it with its .yarn line, in the script errors too.
    let id = start_guide(&mut app, "Broken");
    app.update_n(1);
    let broken = story_last(&mut app, id);
    assert_eq!(broken["done"], true);
    let error = broken["error"].as_str().unwrap_or("").to_string();
    assert!(
        error.contains("dialogue/guide.yarn:37") && error.contains("divided by zero"),
        "{error}"
    );
    assert!(errors(&mut app).iter().any(|e| e.contains("guide.yarn:37")));
    // And one in the file itself names its line before anything runs.
    folder.write("dialogue/bad.yarn", "title: A\n---\n<<if $x>>\nHi\n===\n");
    let e = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/bad", "node": "A", "headless": true}),
    )
    .unwrap_err();
    assert!(e.contains("dialogue/bad.yarn:3"), "{e}");
}

const GATE_YARN: &str = r#"title: Start
---
<<declare $skill_persuade = 1>>
<<bonus persuade 2 "Knows his name">>
Guard: Halt.
-> Talk him round #check:persuade:8
    <<if passed()>>
        Guard: Fine, go on.
    <<else>>
        Guard: Nice try.
    <<endif>>
-> Shove past #check:might:10 #red
    Guard: Oof. {passed()}
-> Leave
===
title: Chatter
when: $mood == "happy"
---
Guard: Lovely day.
Guard: Isn't it?
===
title: Chatter
when: $mood == "cross"
---
Guard: Hm.
===
"#;

fn close(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-9)
}

/// The odds are counted over every way the dice fall, with double six and double one (or a
/// natural 20 and 1) deciding by themselves.
#[test]
fn check_odds_count_every_roll() {
    use crate::story::check_chance;
    assert_eq!(
        check_chance("2d6", 0.0, 13.0),
        1.0 / 36.0,
        "double six still passes"
    );
    assert_eq!(
        check_chance("2d6", 0.0, 2.0),
        35.0 / 36.0,
        "double one still fails"
    );
    assert_eq!(check_chance("2d6", 3.0, 8.0), 30.0 / 36.0);
    assert_eq!(check_chance("2d6", 0.0, 10.0), 6.0 / 36.0);
    assert_eq!(check_chance("d20", 0.0, 11.0), 0.5);
    assert_eq!(check_chance("d20", 0.0, 40.0), 0.05, "a natural 20");
    assert_eq!(check_chance("d20", 0.0, -5.0), 0.95, "a natural 1");
}

/// Skill checks on options: their odds with the skill and bonuses in them, the result in the
/// option's lines through passed(), a failed white check shut until the skill is higher, a
/// red check gone once rolled, luck after a failure, and the difficulty setting.
#[test]
fn checks_roll_remember_and_shut() {
    let folder = Folder::new();
    folder.write("dialogue/gate.yarn", GATE_YARN);
    let mut app = app_in(&folder.0);
    app.update_n(2);
    let start = |app: &mut App| -> u64 {
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/gate", "headless": true}),
        )
        .unwrap_or_else(|e| panic!("{e}"))["id"]
            .as_u64()
            .unwrap()
    };

    let id = start(&mut app);
    let now = story_now(&mut app);
    assert_eq!(now["waiting"], "options", "{now}");
    let talk = &now["checks"][0];
    assert_eq!(talk["option"].as_f64(), Some(1.0), "{now}");
    assert_eq!(talk["skill"], "persuade");
    assert_eq!(talk["value"].as_f64(), Some(1.0));
    assert_eq!(talk["bonuses"], json!([[2.0, "Knows his name"]]));
    assert!(close(&talk["chance"], 30.0 / 36.0), "{talk}");
    let shove = &now["checks"][1];
    assert_eq!(shove["red"], true);
    assert!(close(&shove["chance"], 6.0 / 36.0), "{shove}");

    // The talk fails (decided here, not rolled): its failure lines, and it is shut.
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": false}),
    )
    .unwrap();
    app.update_n(2);
    let done = story_last(&mut app, id);
    assert_eq!(done["done"], true, "{done}");
    assert_eq!(done["text"], "Nice try.", "{done}");
    assert_eq!(done["roll"]["passed"], false);
    assert_eq!(done["roll"]["how"], "forced");
    assert!(
        done["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["roll"] == true && l["text"] == "Persuade 8: failure (decided, not rolled)"),
        "{done}"
    );

    // Again: the talk is shut until Persuade is above 1, and luck helps the shove.
    let id = start(&mut app);
    let now = story_now(&mut app);
    assert_eq!(now["options"], json!(["Shove past", "Leave"]), "{now}");
    assert_eq!(
        now["shut"],
        json!([{"text": "Talk him round", "skill": "persuade", "above": 1.0}])
    );
    assert_eq!(now["checks"][0]["bonuses"], json!([[1.0, "Luck"]]));
    assert!(close(&now["checks"][0]["chance"], 10.0 / 36.0), "{now}");
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": true}),
    )
    .unwrap();
    app.update_n(2);
    assert_eq!(story_last(&mut app, id)["text"], "Oof. true");

    // Better at persuading: the talk opens again; the shove, a red check, is gone for good,
    // and the pass took the luck away.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"skill_persuade": 2}}),
    )
    .unwrap();
    call_api(
        &mut app.world,
        "story.settings",
        json!({"difficulty": "hard"}),
    )
    .unwrap();
    let id = start(&mut app);
    let now = story_now(&mut app);
    assert_eq!(now["options"], json!(["Talk him round", "Leave"]), "{now}");
    assert_eq!(now["checks"][0]["target"].as_f64(), Some(10.0), "hard: +2");
    assert_eq!(
        now["checks"][0]["bonuses"],
        json!([[2.0, "Knows his name"]])
    );
    // Rolled for real this time: the dice and the sum in the roll.
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    app.update_n(2);
    let done = story_last(&mut app, id);
    let roll = &done["roll"];
    let dice: Vec<f64> = roll["dice"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_f64().unwrap())
        .collect();
    assert_eq!(dice.len(), 2, "{roll}");
    assert_eq!(roll["total"].as_f64(), Some(dice[0] + dice[1] + 4.0));
    let passed = roll["passed"].as_bool().unwrap();
    assert_eq!(
        done["text"],
        if passed { "Fine, go on." } else { "Nice try." },
        "{done}"
    );
}

/// Barks: a node group said over the speaker's head, the best fit for the facts, line after
/// line in real time; nothing when no node fits.
#[test]
fn barks_say_the_best_fit_over_the_speaker() {
    let folder = Folder::new();
    folder.write("dialogue/gate.yarn", GATE_YARN);
    let mut app = app_in(&folder.0);
    app.world.spawn((Name::new("Guard"), Transform::default()));
    app.update_n(2);
    let bark = |app: &mut App| {
        call_api(
            &mut app.world,
            "story.bark",
            json!({"path": "dialogue/gate", "node": "Chatter", "owner": "Guard"}),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    };
    let barks = |app: &mut App| {
        call_api(&mut app.world, "story.state", json!({})).unwrap()["barks"].clone()
    };
    assert_eq!(bark(&mut app)["id"], Value::Null, "no node fits yet");
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"mood": "happy"}}),
    )
    .unwrap();
    assert!(bark(&mut app)["id"].is_u64());
    app.update_n(1);
    let now = barks(&mut app);
    assert_eq!(now[0]["speaker"], "Guard", "{now}");
    assert_eq!(now[0]["text"], "Lovely day.");
    assert!(
        story_now(&mut app).is_null(),
        "a bark is not a conversation going on"
    );
    // 1.6 s up (1.1 s + 0.05 s a letter, at least 1.6), then the next line.
    app.update_n(52);
    let now = barks(&mut app);
    assert_eq!(now[0]["text"], "Isn't it?", "{now}");
    app.update_n(60);
    assert_eq!(barks(&mut app), json!([]));
}

const RELIC_QUEST: &str = r#"{
  "title": "The Relic",
  "start_when": "$met_priest",
  "facts": { "relics": 0 },
  "objectives": [
    { "text": "Find the relics", "progress": "$relics", "count": 3 },
    { "text": "Bring them back", "done_when": "$returned" },
    { "text": "Find the bonus", "done_when": "$bonus", "optional": true }
  ],
  "on_done": { "blessed": true }
}"#;

const ESCORT_QUEST: &str = r#"{
  "id": "escort",
  "title": "Escort",
  "fail_when": "$merchant_hp <= 0",
  "objectives": [{ "text": "Reach the gate", "done_when": "$at_gate" }],
  "on_fail": { "merchant_lost": true }
}"#;

fn quest(app: &mut App, id: &str) -> Value {
    let all = call_api(&mut app.world, "story.quests", json!({})).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no quest {id} in {all}"))
}

/// Quests are data: one starts by itself once its condition holds, its objectives follow the
/// facts (a count, a condition; an optional one isn't needed), and finishing sets its facts.
/// Another fails by its condition.
#[test]
fn quests_follow_the_facts() {
    let folder = Folder::new();
    folder.write("quests/relic.quest", RELIC_QUEST);
    folder.write("quests/escort.quest", ESCORT_QUEST);
    let mut app = app_in(&folder.0);
    app.update_n(2);
    assert_eq!(quest(&mut app, "relic")["state"], "inactive");
    let set = |app: &mut App, facts: Value| {
        call_api(&mut app.world, "story.facts", json!({ "set": facts })).unwrap();
        app.update_n(1);
    };
    set(&mut app, json!({"met_priest": true}));
    let q = quest(&mut app, "relic");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(
        eval(&mut app, "return facts.relics"),
        json!(0),
        "its starting facts"
    );
    set(&mut app, json!({"relics": 2}));
    let q = quest(&mut app, "relic");
    assert_eq!(q["objectives"][0]["progress"], 2);
    assert_eq!(q["objectives"][0]["done"], false);
    set(&mut app, json!({"relics": 3}));
    assert_eq!(quest(&mut app, "relic")["objectives"][0]["done"], true);
    // Done stays done.
    set(&mut app, json!({"relics": 1}));
    assert_eq!(quest(&mut app, "relic")["objectives"][0]["done"], true);
    set(&mut app, json!({"returned": true}));
    assert_eq!(quest(&mut app, "relic")["state"], "completed");
    assert_eq!(eval(&mut app, "return facts.blessed"), json!(true));
    assert_eq!(
        eval(&mut app, "return quests.state('relic')"),
        json!("completed")
    );

    // Started by hand (from a script here), failed by its condition.
    eval(&mut app, "quests.start('escort')");
    set(&mut app, json!({"merchant_hp": 5}));
    assert_eq!(quest(&mut app, "escort")["state"], "active");
    set(&mut app, json!({"merchant_hp": 0}));
    assert_eq!(quest(&mut app, "escort")["state"], "failed");
    assert_eq!(eval(&mut app, "return facts.merchant_lost"), json!(true));
    // A mistake in a condition is the quest's error, not a crash.
    folder.write(
        "quests/odd.quest",
        r#"{"title": "Odd", "start_when": "$a / 0 > 1", "objectives": []}"#,
    );
    app.update_n(20);
    let odd = quest(&mut app, "odd");
    assert_eq!(odd["state"], "inactive");
    assert!(
        odd["error"]
            .as_str()
            .unwrap_or("")
            .contains("divided by zero"),
        "{odd}"
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

const WATCH_QUEST: &str = r#"{
  "id": "watch",
  "title": "The Watch",
  "stages": [
    { "id": "post", "log": "Report to the post.",
      "objectives": [{ "text": "Get to the post", "reach": "Post", "radius": 2 }],
      "next": [{ "to": "deserted", "when": "$ran == true" }, { "to": ["north", "south"] }] },
    { "id": "north", "objectives": [{ "text": "Light the north fire", "done_when": "$north_lit" }],
      "next": [{ "to": "relief" }] },
    { "id": "south", "objectives": [{ "text": "Light the south fire", "done_when": "$south_lit" }],
      "next": [{ "to": "relief" }] },
    { "id": "relief", "after": ["north", "south"], "log": "Both fires burn.",
      "set": { "relieved": true },
      "objectives": [{ "text": "Wait for the relief", "done_when": "$relief_came" }] },
    { "id": "deserted", "fail": true, "log": "I ran." }
  ],
  "on_done": { "watch_kept": true }
}"#;

/// A quest of stages: "go there" done by walking within its radius, a fork into two stages,
/// a join that waits for both, a stage's facts, the end with no exits; an exit by condition
/// taken before the objectives are done (to a fail stage); a stage set by hand.
#[test]
fn quest_stages_fork_join_and_end() {
    let folder = Folder::new();
    folder.write("quests/watch.quest", WATCH_QUEST);
    let mut app = app_in(&folder.0);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(0.0, 0.0, 0.0),
            engine_world::Interactor,
        ))
        .id();
    app.world
        .spawn((Name::new("Post"), Transform::from_xyz(10.0, 0.0, 0.0)));
    app.update_n(2);
    let set = |app: &mut App, facts: Value| {
        call_api(&mut app.world, "story.facts", json!({ "set": facts })).unwrap();
        app.update_n(1);
    };
    call_api(&mut app.world, "story.quests", json!({"start": "watch"})).unwrap();
    app.update_n(1);
    let q = quest(&mut app, "watch");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(q["active"], json!(["post"]));
    assert_eq!(q["stages"][0]["objectives"][0]["at"], "Post");
    assert_eq!(
        eval(&mut app, "return quests.stage('watch')"),
        json!("post")
    );
    // Not there yet; then within 2 m of the post (height doesn't count).
    app.update_n(3);
    assert_eq!(quest(&mut app, "watch")["active"], json!(["post"]));
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(8.6, 3.0, 0.5);
    app.update_n(2);
    let q = quest(&mut app, "watch");
    assert_eq!(q["active"], json!(["north", "south"]), "{q}");
    assert_eq!(q["passed"], json!(["post"]));
    // The join waits for both.
    set(&mut app, json!({"north_lit": true}));
    let q = quest(&mut app, "watch");
    assert_eq!(q["active"], json!(["south"]), "{q}");
    assert_eq!(eval(&mut app, "return facts.relieved"), Value::Null);
    set(&mut app, json!({"south_lit": true}));
    let q = quest(&mut app, "watch");
    assert_eq!(q["active"], json!(["relief"]), "{q}");
    assert_eq!(eval(&mut app, "return facts.relieved"), json!(true));
    // No exits: done once its objectives are.
    set(&mut app, json!({"relief_came": true}));
    assert_eq!(quest(&mut app, "watch")["state"], "completed");
    assert_eq!(eval(&mut app, "return facts.watch_kept"), json!(true));

    // Again from the start: an exit's condition goes before the objectives, to a fail stage.
    call_api(&mut app.world, "story.facts", json!({"clear": true})).unwrap();
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::ZERO;
    call_api(
        &mut app.world,
        "story.quests",
        json!({"reset": true, "start": "watch"}),
    )
    .unwrap();
    set(&mut app, json!({"ran": true}));
    let q = quest(&mut app, "watch");
    assert_eq!(q["state"], "failed", "{q}");
    assert_eq!(q["passed"], json!(["post", "deserted"]));

    // Into a stage by hand (started again), from Luau.
    eval(&mut app, "quests.set_stage('watch', 'south')");
    app.update_n(1);
    let q = quest(&mut app, "watch");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(q["active"], json!(["south"]));
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));

    // A file's mistakes: an exit to a stage it hasn't got, two stages of one name.
    let check = |text: &str| crate::story::check_quest(text).map(|(_, m)| m);
    assert_eq!(check(WATCH_QUEST), None);
    let to_nowhere = r#"{"stages": [{"id": "a", "next": [{"to": "b"}]}]}"#;
    assert!(check(to_nowhere).unwrap().contains("no stage 'b'"));
    let twice = r#"{"stages": [{"id": "a"}, {"id": "a"}]}"#;
    assert!(check(twice).unwrap().contains("two stages"));
}

/// The shipped conversation and quest compile without problems.
#[test]
fn the_shipped_story_files_compile() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scripts");
    for f in crate::story::find_files(&shipped, crate::story::DIALOGUE_FOLDER, "yarn") {
        let text = std::fs::read_to_string(shipped.join(&f)).unwrap();
        let c = crate::story::compile_yarn(&text, &f);
        assert!(c.problems.is_empty(), "{f}: {:?}", c.problems);
    }
    let mut book = crate::story::QuestBook::default();
    book.reload(&shipped);
    assert!(book.problems.is_empty(), "{:?}", book.problems);
    assert!(book.def("sealed_bridge").is_some());
    assert!(book.def("dawn_parley").is_some_and(|d| d.staged()));
}

const YARD_YARN: &str = r#"title: Start
---
Guard: Where do you stand?
<<spots 2 0.5>>
-> Stay #spot:here #fallback
    Guard: As you were.
-> Go left #spot:left
    Guard: Left it is. <<if standing_at("left")>>
-> Go right #spot:right
    Guard: Right it is.
===

title: Lost
---
Guard: Nowhere to go.
-> Up there #spot:roof
    Guard: Up it is.
-> Stay
    Guard: Fine.
===
"#;

/// A yard with a walker standing in the spot "here", and spots "left" and "right" 3 m away.
fn yard() -> (Folder, App, Entity) {
    let folder = Folder::new();
    folder.write("dialogue/yard.yarn", YARD_YARN);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::Interact>();
    let walker = app
        .world
        .spawn((Name::new("Walker"), Transform::from_xyz(0.0, 0.0, 0.0)))
        .id();
    for (name, x) in [("here", 0.0), ("left", -3.0), ("right", 3.0)] {
        app.world.spawn((
            Name::new(format!("Spot {name}")),
            Transform::from_xyz(x, 0.0, 0.0),
            crate::spots::StorySpot {
                name: name.into(),
                radius_m: 0.5,
            },
        ));
    }
    app.update_n(2);
    (folder, app, walker)
}

fn walk_in_yard(app: &mut App, node: &str) -> u64 {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/yard", "node": node, "headless": true, "chooser": "Walker"}),
    )
    .unwrap_or_else(|e| panic!("{e}"))["id"]
        .as_u64()
        .unwrap()
}

fn rings(app: &mut App) -> usize {
    let mut q = app.world.query::<&crate::spots::SpotRing>();
    q.iter(&app.world).count()
}

/// Options tagged `#spot:` are picked by walking: standing in a ring for a moment (not the one
/// you stood in when the choice opened), E on a ring, the fallback when time runs out, or
/// `story.choose`; the world slows meanwhile while the walker keeps its speed, and everything
/// the choice put up goes when it lands.
#[test]
fn choices_are_made_by_walking_to_spots() {
    let (_folder, mut app, walker) = yard();
    let id = walk_in_yard(&mut app, "Start");
    app.update_n(1);
    let now = story_last(&mut app, id);
    assert_eq!(now["waiting"], "spots", "{now}");
    let spots = call_api(&mut app.world, "story.state", json!({})).unwrap()["spots"].clone();
    assert_eq!(spots[0]["prompt"], "Where do you stand?", "{spots}");
    assert_eq!(spots[0]["options"][0]["spot"], "here");
    assert_eq!(spots[0]["options"][0]["inside"], true);
    assert_eq!(spots[0]["options"][0]["fallback"], true);
    assert!(
        rings(&mut app) >= 3 * 5,
        "a ring, its discs and light for each spot"
    );
    // Standing where it opened picks nothing; the world slows, the walker doesn't.
    app.update_n(12);
    assert_eq!(story_last(&mut app, id)["waiting"], "spots");
    assert!(app.world.resource::<TimeDilation>().factor() < 0.9);
    assert_eq!(
        app.world
            .get::<LocalTimeScale>(walker)
            .map(|l| l.ignore_world_dilation),
        Some(true)
    );
    // Over to the left: in its ring for 0.7 s.
    app.world.get_mut::<Transform>(walker).unwrap().translation = DVec3::new(-2.8, 0.0, 0.2);
    app.update_n(10);
    assert_eq!(
        story_last(&mut app, id)["waiting"],
        "spots",
        "still filling"
    );
    app.update_n(16);
    let done = story_last(&mut app, id);
    assert_eq!(done["done"], true, "{done}");
    assert_eq!(done["text"], "Left it is.", "standing_at sees it");
    // The rings, the view and the slow motion go; the walker's clock is its own again.
    app.update_n(30);
    assert_eq!(rings(&mut app), 0);
    assert!(app.world.get::<LocalTimeScale>(walker).is_none());
    let mut views = app.world.query::<&crate::spots::SpotView>();
    assert_eq!(views.iter(&app.world).count(), 0);
    app.update_n(15);
    assert!(app.world.resource::<TimeDilation>().factor() > 0.99);

    // Nothing chosen in two seconds: the fallback.
    app.world.get_mut::<Transform>(walker).unwrap().translation = DVec3::ZERO;
    let id = walk_in_yard(&mut app, "Start");
    app.update_n(70);
    let done = story_last(&mut app, id);
    assert_eq!(done["text"], "As you were.", "{done}");

    // E on the right ring.
    app.update_n(30);
    let id = walk_in_yard(&mut app, "Start");
    app.update_n(1);
    let ring = {
        let mut q = app
            .world
            .query::<(Entity, &crate::spots::SpotRing, &engine_world::Interactable)>();
        q.iter(&app.world)
            .find(|(_, r, _)| r.option == 2)
            .map(|(e, _, i)| (e, i.verb.clone()))
            .unwrap()
    };
    assert_eq!(ring.1, "Go right");
    app.world.write_message(engine_world::Interact {
        actor: walker,
        target: ring.0,
        from: DVec3::ZERO,
    });
    app.update_n(2);
    assert_eq!(story_last(&mut app, id)["text"], "Right it is.");

    // story.choose still picks.
    app.update_n(30);
    let id = walk_in_yard(&mut app, "Start");
    app.update_n(1);
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 3, "id": id}),
    )
    .unwrap();
    app.update_n(2);
    assert_eq!(story_last(&mut app, id)["text"], "Right it is.");
    app.update_n(30);
    assert_eq!(rings(&mut app), 0);

    // A spot that isn't there: the options show as a menu instead.
    let id = walk_in_yard(&mut app, "Lost");
    app.update_n(1);
    assert_eq!(story_last(&mut app, id)["waiting"], "options");
    assert!(
        logs(&mut app)
            .iter()
            .any(|l| l.contains("no StorySpot named 'roof'")),
        "{:?}",
        logs(&mut app)
    );
}

/// What scripts printed (and warned), each entry as text.
fn logs(app: &mut App) -> Vec<String> {
    let log = call_api(&mut app.world, "script.log", json!({})).unwrap();
    log.as_array()
        .map(|a| a.iter().map(|l| l.to_string()).collect())
        .unwrap_or_default()
}

#[test]
fn far_rest_scripts_stop_updating_beyond_their_distance_and_wake_on_return() {
    const BOB: &str = r#"
local Bob = {}
Bob.far = 50

function Bob:update(dt)
	local p = self.entity.position
	self.entity.position = vec3(p.x, p.y + 1, p.z)
end

function Bob:parallel_update(dt)
	local p = self.entity.position
	self.entity.position = vec3(p.x, p.y, p.z + 1)
end

return Bob
"#;
    let folder = Folder::new();
    folder.write("bob.luau", BOB);
    let mut app = app_with_vms(&folder.0, 2);
    let at = |x: f64| engine_core::math::DVec3::new(x, 0.0, 0.0);
    let near = spawn_script(&mut app, "near", "bob");
    let far = spawn_script(&mut app, "far", "bob");
    app.world.get_mut::<Transform>(far).unwrap().translation = at(500.0);
    app.world.init_resource::<engine_world::FocusPoints>();
    let focus = |app: &mut App, x: f64| {
        let mut f = app.world.resource_mut::<engine_world::FocusPoints>();
        f.points.clear();
        f.points.push(engine_core::math::DVec3::new(x, 0.0, 0.0));
    };
    focus(&mut app, 0.0);
    app.update_n(3);
    let moved = |app: &App, e| {
        let t = app.world.get::<Transform>(e).unwrap().translation;
        (t.y, t.z)
    };
    let (far0, near0) = (moved(&app, far), moved(&app, near));
    app.update_n(10);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    assert_eq!(moved(&app, far), far0, "500 m off it should rest");
    let near1 = moved(&app, near);
    assert_eq!(
        (near1.0 - near0.0, near1.1 - near0.1),
        (10.0, 10.0),
        "the near one runs update and parallel_update every frame"
    );
    // The player walks over: it takes up where it left off.
    focus(&mut app, 480.0);
    app.update_n(10);
    let far1 = moved(&app, far);
    assert!(
        far1.0 - far0.0 >= 9.0 && far1.1 - far0.1 >= 9.0,
        "back in range it runs again: {far0:?} -> {far1:?}"
    );
}

const SLOW_START: &str = r#"
local Slow = {}

function Slow:start()
	-- A dear start (a script building its parts): about a millisecond.
	local t = os.clock()
	while os.clock() - t < 0.001 do end
end

return Slow
"#;

#[test]
fn in_play_many_new_scripts_start_over_a_few_frames() {
    let folder = Folder::new();
    folder.write("slow.luau", SLOW_START);
    let mut app = app_in(&folder.0);
    // The real clock, as in play.
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Realtime);
    for i in 0..40 {
        spawn_script(&mut app, &format!("Slow {i}"), "slow");
    }
    let instances = |app: &App| app.world.resource::<ScriptRuntime>().instances.len();
    app.update();
    let first = instances(&app);
    assert!(
        (1..40).contains(&first),
        "{first} of 40 started in the first frame"
    );
    for _ in 0..200 {
        if instances(&app) == 40 {
            break;
        }
        app.update();
    }
    assert_eq!(instances(&app), 40, "the rest started at the next frames");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A script file whose loading is dear (a big module run at load): about a millisecond.
const SLOW_LOAD: &str = r#"
local t = os.clock()
while os.clock() - t < 0.001 do end
local Loaded = {}
function Loaded:update(dt) end
return Loaded
"#;

#[test]
fn in_play_new_scripts_past_the_budget_wait_before_their_files_are_loaded() {
    let folder = Folder::new();
    for i in 0..40 {
        folder.write(&format!("load{i}.luau"), SLOW_LOAD);
    }
    let mut app = app_in(&folder.0);
    // The real clock, as in play.
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Realtime);
    for i in 0..40 {
        spawn_script(&mut app, &format!("Load {i}"), &format!("load{i}"));
    }
    let loaded = |app: &App| {
        let rt = app.world.resource::<ScriptRuntime>();
        (0..40)
            .filter(|i| {
                rt.files()
                    .map
                    .contains_key(&crate::runtime::normalize(&format!("load{i}")))
            })
            .count()
    };
    app.update();
    let first = loaded(&app);
    assert!(
        (1..40).contains(&first),
        "{first} of 40 files were loaded in the first frame"
    );
    for _ in 0..200 {
        if loaded(&app) == 40 {
            break;
        }
        app.update();
    }
    assert_eq!(loaded(&app), 40, "the rest were loaded at the next frames");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

#[test]
fn in_play_the_actor_vms_are_made_on_a_worker_and_parallel_scripts_wait_for_them() {
    let folder = Folder::new();
    folder.write("mote.luau", SWARM);
    let mut app = app_with_vms(&folder.0, 3);
    // The real clock, as in play.
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Realtime);
    let motes: Vec<Entity> = (0..12)
        .map(|i| {
            let e = spawn_script(&mut app, &format!("Mote {i}"), "mote");
            app.world.get_mut::<Script>(e).unwrap().props =
                json!({ "seed": i, "leader": format!("Mote {}", (i + 1) % 12) });
            e
        })
        .collect();
    app.update();
    let placed = |app: &App| {
        motes
            .iter()
            .filter(|&&e| app.world.get::<ScriptActor>(e).is_some())
            .count()
    };
    assert_eq!(placed(&app), 0, "the first frame doesn't wait for the VMs");
    assert!(app.world.resource::<ScriptRuntime>().actors.is_empty());
    for _ in 0..2_000 {
        if placed(&app) == motes.len() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        app.update();
    }
    assert_eq!(placed(&app), motes.len(), "every mote went to an actor VM");
    app.update_n(5);
    let used: std::collections::BTreeSet<u32> = motes
        .iter()
        .filter_map(|&e| app.world.get::<ScriptActor>(e).map(|a| a.0))
        .collect();
    assert_eq!(used.len(), 3, "every actor VM gets motes");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

#[test]
fn in_play_a_class_is_read_for_its_board_with_a_vm_made_off_the_frame() {
    let folder = Folder::new();
    folder.write(
        "lamp.luau",
        "local Lamp = {}\nLamp.props = { watts = 40 }\nfunction Lamp:start() end\nreturn Lamp\n",
    );
    // A manual clock reads at once.
    let mut app = app_in(&folder.0);
    assert!(crate::props::ready(&mut app.world, "lamp.luau"));
    // In play the first read waits for a VM made on a worker.
    let mut app = app_in(&folder.0);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Realtime);
    assert!(!crate::props::ready(&mut app.world, "lamp.luau"));
    let mut waited = 0;
    while !crate::props::ready(&mut app.world, "lamp.luau") {
        assert!(waited < 2_000, "no VM came");
        std::thread::sleep(std::time::Duration::from_millis(2));
        waited += 1;
    }
    let declared = crate::props::declared(&mut app.world, "lamp.luau").unwrap();
    assert_eq!(declared.props.len(), 1);
    // Read once, it answers at once from then on.
    assert!(crate::props::ready(&mut app.world, "lamp.luau"));
}

// ------------------------------------------------------------------ radiant quests and talk

const BOUNTY_QUEST: &str = r#"{
  "id": "bounty",
  "title": "Wolves at {den}",
  "giver": "{giver}",
  "pool": "board",
  "repeat": { "after_hours": 24 },
  "start_on": { "event": "use", "when": "event(\"target\") == \"Board\"" },
  "roles": [
    { "id": "giver", "tag": "innkeeper" },
    { "id": "den", "place": { "kind": "den" }, "fresh": true, "pick": "random" }
  ],
  "facts": { "paid": false },
  "stages": [
    { "id": "hunt",
      "objectives": [{ "text": "Kill the wolves at {den}", "count": 3, "at": "@den",
        "on": { "event": "kill", "when": "event(\"place\") == role(\"den\")" } }],
      "next": [{ "to": "collect" }] },
    { "id": "collect", "objectives": [{ "text": "Get paid by {giver}", "at": "@giver" }],
      "next": [{ "to": "paid", "when": "$paid == true" }] },
    { "id": "paid", "complete": true }
  ]
}"#;

const LETTER_QUEST: &str = r#"{
  "id": "letter",
  "title": "A letter for {to}",
  "pool": "board",
  "repeat": { "after_hours": 24 },
  "start_on": { "event": "use", "when": "event(\"target\") == \"Board\"" },
  "roles": [{ "id": "to", "one_of": ["Smith", "Miller"], "pick": "first" }],
  "objectives": [{ "text": "Take it to {to}", "reach": "@to", "radius": 2 }]
}"#;

const DENS: &str = r#"// Two dens, far apart.
{ "places": [
  { "id": "north_den", "name": "the north den", "kind": "den", "at": [0, 0, 40], "radius": 5 },
  { "id": "south_den", "name": "the south den", "kind": "den", "at": [0, 0, -40], "radius": 5 }
]}"#;

fn story_event(app: &mut App, ev: Value) {
    call_api(&mut app.world, "story.event", ev).unwrap_or_else(|e| panic!("{e}"));
    app.update_n(1);
}

fn console(app: &mut App, line: &str) -> String {
    call_api(&mut app.world, "story.console", json!({ "command": line }))
        .unwrap_or_else(|e| panic!("{line}: {e}"))["output"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The board's town: a player, an innkeeper (Talk tags), the two people letters go to.
fn board_town(folder: &Folder) -> (App, Entity) {
    folder.write("quests/bounty.quest", BOUNTY_QUEST);
    folder.write("quests/letter.quest", LETTER_QUEST);
    folder.write("places/dens.places", DENS);
    let mut app = app_in(&folder.0);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ))
        .id();
    app.world.spawn((
        Name::new("Ada"),
        Transform::from_xyz(3.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.world
        .spawn((Name::new("Smith"), Transform::from_xyz(-20.0, 0.0, 0.0)));
    app.world
        .spawn((Name::new("Miller"), Transform::from_xyz(20.0, 0.0, 0.0)));
    app.update_n(2);
    (app, player)
}

/// A radiant job: an event starts it (reading the board), its roles are filled from the world
/// (the innkeeper by tag, a den by kind), its texts name them, kills count only at its den,
/// and it moves on by stages. Of the board's pool only one job starts per reading, the other
/// next time; a day after it ends it is back, at the den it didn't send you to.
#[test]
fn radiant_jobs_fill_roles_count_events_and_come_back() {
    let folder = Folder::new();
    let (mut app, _) = board_town(&folder);
    assert_eq!(quest(&mut app, "bounty")["state"], "inactive");
    // Something else used: nothing starts.
    story_event(&mut app, json!({"kind": "use", "target": "Barrel"}));
    assert_eq!(quest(&mut app, "bounty")["state"], "inactive");
    story_event(&mut app, json!({"kind": "use", "target": "Board"}));
    let (b, l) = (quest(&mut app, "bounty"), quest(&mut app, "letter"));
    let started: Vec<&str> = [&b, &l]
        .iter()
        .filter(|q| q["state"] == "active")
        .map(|q| q["id"].as_str().unwrap())
        .collect();
    assert_eq!(started.len(), 1, "one of the pool: {b} {l}");
    // The bounty first, whichever the board gave: set the other aside by hand.
    if started[0] == "letter" {
        console(&mut app, "resetquest letter");
        console(&mut app, "startquest bounty");
        app.update_n(1);
    }
    let q = quest(&mut app, "bounty");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(q["roles"]["giver"], "Ada", "{q}");
    let den = q["roles"]["den"].as_str().unwrap().to_string();
    assert!(den == "north_den" || den == "south_den", "{q}");
    let other = if den == "north_den" {
        "south_den"
    } else {
        "north_den"
    };
    assert_eq!(
        q["title_text"],
        format!("Wolves at the {}", &den[..5]) + " den",
        "{q}"
    );
    // Kills elsewhere don't count; at the den they do, the amount too.
    story_event(
        &mut app,
        json!({"kind": "kill", "target": "Wolf", "place": other}),
    );
    assert_eq!(
        quest(&mut app, "bounty")["stages"][0]["objectives"][0]["progress"],
        0
    );
    story_event(
        &mut app,
        json!({"kind": "kill", "target": "Wolf", "place": den}),
    );
    story_event(
        &mut app,
        json!({"kind": "kill", "target": "Wolf", "place": den, "amount": 2}),
    );
    let q = quest(&mut app, "bounty");
    assert_eq!(q["active"], json!(["collect"]), "{q}");
    // From Luau too: a script's event (nothing to count now), then the giver pays.
    eval(
        &mut app,
        "quests.event('kill', { target = 'Wolf', place = 'north_den' })",
    );
    assert_eq!(
        eval(&mut app, "return quests.role('bounty', 'giver')"),
        json!("Ada")
    );
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"paid": true}}),
    )
    .unwrap();
    app.update_n(2);
    let q = quest(&mut app, "bounty");
    assert_eq!(q["state"], "completed", "{q}");
    assert_eq!(q["times"], 1);

    // The board again: the letter's turn (the pool's least run).
    story_event(&mut app, json!({"kind": "use", "target": "Board"}));
    assert_eq!(quest(&mut app, "letter")["state"], "active");
    assert_eq!(quest(&mut app, "letter")["roles"]["to"], "Smith");
    assert_eq!(
        quest(&mut app, "bounty")["state"],
        "completed",
        "not yet back"
    );
    // Delivered by walking there.
    console(&mut app, "movetoqt letter");
    app.update_n(2);
    assert_eq!(quest(&mut app, "letter")["state"], "completed");
    // A day later both are back, and the bounty sends you to the other den.
    console(&mut app, "wait 25");
    app.update_n(1);
    assert_eq!(quest(&mut app, "bounty")["state"], "inactive");
    story_event(&mut app, json!({"kind": "use", "target": "Board"}));
    let q = quest(&mut app, "bounty");
    if q["state"] != "active" {
        // The letter came up (equal runs): finish it and read again.
        console(&mut app, "completequest letter");
        console(&mut app, "wait 25");
        story_event(&mut app, json!({"kind": "use", "target": "Board"}));
    }
    let q = quest(&mut app, "bounty");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(q["roles"]["den"], other, "fresh: not the den of last time");
    assert_eq!(q["times"], 2);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A role that is one of a list of names takes only those in the world (the letter goes to
/// Miller when Smith isn't here), and a quest whose objective goes to a role that nothing in
/// the world fills doesn't start: the board offers its other job instead.
#[test]
fn a_list_role_takes_who_is_here_or_the_job_waits() {
    let folder = Folder::new();
    let (mut app, _) = board_town(&folder);
    let named = |app: &mut App, name: &str| {
        let mut q = app.world.query::<(Entity, &Name)>();
        q.iter(&app.world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
            .unwrap()
    };
    let smith = named(&mut app, "Smith");
    app.world.despawn(smith);
    app.update_n(1);
    console(&mut app, "startquest letter");
    assert_eq!(quest(&mut app, "letter")["roles"]["to"], "Miller");
    console(&mut app, "resetquest letter");
    let miller = named(&mut app, "Miller");
    app.world.despawn(miller);
    app.update_n(1);
    let err = call_api(
        &mut app.world,
        "story.console",
        json!({"command": "startquest letter"}),
    )
    .map(|v| v.to_string())
    .unwrap_or_else(|e| e);
    assert!(err.contains("no Smith or Miller is in the world"), "{err}");
    assert_eq!(quest(&mut app, "letter")["state"], "inactive");
    // Reading the board starts the bounty, every time.
    story_event(&mut app, json!({"kind": "use", "target": "Board"}));
    assert_eq!(quest(&mut app, "bounty")["state"], "active");
    assert_eq!(quest(&mut app, "letter")["state"], "inactive");
}

/// A role nothing fits: the quest doesn't start, and says why.
#[test]
fn a_role_nothing_fits_keeps_the_quest_from_starting() {
    let folder = Folder::new();
    folder.write(
        "quests/smith.quest",
        r#"{"id": "smith", "title": "Smith", "start_on": {"event": "use"},
            "roles": [{"id": "smith", "tag": "blacksmith"}],
            "objectives": [{"text": "Find {smith}", "reach": "@smith"}]}"#,
    );
    let mut app = app_in(&folder.0);
    app.update_n(2);
    story_event(&mut app, json!({"kind": "use", "target": "Anvil"}));
    assert_eq!(quest(&mut app, "smith")["state"], "inactive");
    let out = call_api(
        &mut app.world,
        "story.console",
        json!({"command": "startquest smith"}),
    );
    assert!(
        out.as_ref().is_err_and(|e| e.contains("tagged blacksmith")),
        "{out:?}"
    );
    let err = call_api(&mut app.world, "story.quests", json!({"start": "smith"}));
    assert!(err.as_ref().is_err_and(|e| e.contains("smith")), "{err:?}");
    // Someone with the tag turns up: it starts with them.
    app.world.spawn((
        Name::new("Brann"),
        Transform::default(),
        crate::quest_world::Talk {
            tags: vec!["blacksmith".into()],
            ..Default::default()
        },
    ));
    story_event(&mut app, json!({"kind": "use", "target": "Anvil"}));
    let q = quest(&mut app, "smith");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(q["roles"]["smith"], "Brann");
}

const SHARED_TALK: &str = r#"title: Talk
---
<<talk>>
===

title: Greeting
when: always
---
_: Well met.
===

title: Greeting
when: $level >= 10
---
_: I know your name.
===

title: Rent
topic: A room for the night.
when: speaker_tag("innkeeper")
---
<<rent_room 10>>
<<if ok()>>
    _: Upstairs.
<<else>>
    _: No coin, no bed.
<<endif>>
===

title: Trade
topic: What do you sell?
when: speaker_tag("merchant")
---
<<trade>>
===

title: Favour
topic: Can I ask a favour?
when: always
---
_: Depends on the favour.
-> Smile and ask nicely. #check:persuasion:40
    <<if passed()>>
        _: Oh, go on then.
    <<else>>
        _: Not a chance.
    <<endif>>
-> Never mind.
===
"#;

/// With the UI module there, `dialogue` is its API namespace, which raises on a name it doesn't
/// have: the topics' Goodbye (`dialogue.goodbye`, a setting the game may leave out) is read
/// without asking it, so a talk with topics still lists them (the RPG's film died here).
#[test]
fn topics_list_under_a_dialogue_namespace_without_a_goodbye() {
    let folder = Folder::new();
    folder.write("dialogue/shared/talk.yarn", SHARED_TALK);
    let mut app = app_in(&folder.0);
    app.register_api(
        "dialogue.log",
        "Stub: makes `dialogue` an API namespace.",
        "{}",
        |_, _| Ok(json!({"open": false})),
    );
    app.register_api("rpg.facts", "Stub.", "{}", |_, _| {
        Ok(json!({"version": 1, "facts": {"level": 12}}))
    });
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.world.spawn((
        Name::new("Ada"),
        Transform::from_xyz(1.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.update_n(12);
    assert!(
        eval(
            &mut app,
            "local ok = pcall(function() return dialogue.goodbye end) return ok"
        ) == json!(false),
        "the stub makes `dialogue` raise on names it doesn't have"
    );
    console(&mut app, "talk Ada");
    app.update_n(2);
    for _ in 0..10 {
        let now = story_now(&mut app);
        assert!(now["error"].is_null(), "{now}");
        if now["waiting"] == "options" {
            assert_eq!(
                now["options"].as_array().and_then(|o| o.last()),
                Some(&json!("Goodbye.")),
                "{now}"
            );
            return;
        }
        call_api(&mut app.world, "story.choose", json!({"index": 0})).ok();
        app.update_n(2);
    }
    panic!("no topics: {}", story_now(&mut app));
}

/// Talking through the shared files: anyone with a Talk component greets with the best
/// greeting for the facts (the RPG's included), lists the topics that fit them (an
/// innkeeper's room, not a merchant's trade), runs services through the RPG's API (ok()
/// is its answer) and checks on the RPG's skills (rpg.check's chance), back to the topics
/// after each, until Goodbye.
#[test]
fn talk_greets_lists_topics_and_calls_the_rpg() {
    let folder = Folder::new();
    folder.write("dialogue/shared/talk.yarn", SHARED_TALK);
    let mut app = app_in(&folder.0);
    let rented = Arc::new(AtomicU32::new(0));
    let r = rented.clone();
    app.register_api("rpg.rent_room", "Stub.", "{}", move |_, args| {
        assert_eq!(args["innkeeper"], "Ada", "{args}");
        assert_eq!(args["price"], 10);
        let n = r.fetch_add(1, Ordering::SeqCst);
        Ok(if n == 0 {
            json!({"ok": true})
        } else {
            json!({"ok": false, "why": "not enough chits"})
        })
    });
    app.register_api("rpg.facts", "Stub.", "{}", |_, _| {
        Ok(json!({"version": 1, "facts": {"level": 12, "skill_persuasion": 30}}))
    });
    app.register_api("rpg.check", "Stub.", "{}", |_, args| {
        assert_eq!(args["skill"], "persuasion", "{args}");
        assert_eq!(args["speaker"], "Ada");
        Ok(json!({"chance": 0.75, "parts": [{"value": 30, "why": "Persuasion"}]}))
    });
    app.register_api("rpg.use_skill", "Stub.", "{}", |_, _| {
        Ok(json!({"ok": true}))
    });
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.world.spawn((
        Name::new("Ada"),
        Transform::from_xyz(1.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.update_n(12);
    assert_eq!(
        eval(&mut app, "return facts.level"),
        json!(12),
        "the RPG's facts mirrored"
    );
    console(&mut app, "talk Ada");
    app.update_n(2);
    let now = story_now(&mut app);
    assert_eq!(now["speaker"], "Ada", "{now}");
    assert_eq!(now["text"], "I know your name.", "the best greeting: {now}");
    // Read on to the topics.
    let topics = |app: &mut App| -> Value {
        for _ in 0..10 {
            let now = story_now(app);
            if now["waiting"] == "options" {
                return now;
            }
            call_api(&mut app.world, "story.choose", json!({"index": 0})).ok();
            app.update_n(2);
        }
        panic!("no topics: {}", story_now(app));
    };
    let now = topics(&mut app);
    let options: Vec<String> = now["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        options,
        ["A room for the night.", "Can I ask a favour?", "Goodbye."],
        "the innkeeper's topics, not a merchant's: {now}"
    );
    assert_eq!(now["topics"].as_array().map(Vec::len), Some(2), "{now}");
    // A favour: its check is the RPG's (rpg.check's chance), then back to the topics.
    // (story.choose counts options from 1; 0 reads on.)
    call_api(&mut app.world, "story.choose", json!({"index": 2})).unwrap();
    app.update_n(2);
    let now = topics(&mut app);
    assert_eq!(now["text"], "Depends on the favour.", "{now}");
    let check = &now["checks"][0];
    assert_eq!(check["dice"], "rpg", "{check}");
    assert!(
        (check["chance"].as_f64().unwrap() - 0.75).abs() < 1e-6,
        "{check}"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    app.update_n(2);
    let said = story_now(&mut app)["text"].clone();
    assert!(
        said == "Oh, go on then." || said == "Not a chance.",
        "{said}"
    );
    let now = topics(&mut app);
    assert_eq!(
        now["options"][0], "A room for the night.",
        "back to the topics: {now}"
    );
    // A room: paid, then the topics again; the second time there is no money.
    let room = 1;
    call_api(&mut app.world, "story.choose", json!({"index": room})).unwrap();
    app.update_n(2);
    assert_eq!(story_now(&mut app)["text"], "Upstairs.");
    let now = topics(&mut app);
    assert_eq!(rented.load(Ordering::SeqCst), 1);
    call_api(&mut app.world, "story.choose", json!({"index": room})).unwrap();
    app.update_n(2);
    assert_eq!(story_now(&mut app)["text"], "No coin, no bed.", "{now}");
    let now = topics(&mut app);
    let bye = now["options"].as_array().unwrap().len();
    call_api(&mut app.world, "story.choose", json!({"index": bye})).unwrap();
    app.update_n(3);
    assert!(story_now(&mut app).is_null(), "{}", story_now(&mut app));
    // The talk was a story event.
    let events = call_api(&mut app.world, "story.events", json!({})).unwrap();
    assert!(
        events["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "talk" && e["target"] == "Ada"),
        "{events}"
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// The console: stages, facts and quests by hand, as Skyrim's (sqo, setstage, getstage,
/// set, get, wait, help).
#[test]
fn the_quest_console_sets_stages_and_facts() {
    let folder = Folder::new();
    let (mut app, _) = board_town(&folder);
    assert!(console(&mut app, "help").contains("setstage"));
    assert_eq!(console(&mut app, "sqo"), "no quest is running");
    console(&mut app, "startquest bounty");
    app.update_n(1);
    let sqo = console(&mut app, "sqo");
    assert!(sqo.contains("bounty") && sqo.contains("▶ hunt"), "{sqo}");
    assert!(sqo.contains("(0/3)"), "{sqo}");
    console(&mut app, "setstage bounty collect");
    app.update_n(1);
    assert_eq!(
        console(&mut app, "getstage bounty"),
        "bounty: collect (active)"
    );
    console(&mut app, "set paid true");
    app.update_n(2);
    assert_eq!(quest(&mut app, "bounty")["state"], "completed");
    console(&mut app, "set gold 50");
    assert!(console(&mut app, "get gold").contains("50"));
    let before = eval(&mut app, "return quests.hours()").as_f64().unwrap();
    console(&mut app, "wait 5");
    let after = eval(&mut app, "return quests.hours()").as_f64().unwrap();
    assert!((after - before - 5.0).abs() < 0.01, "{before} {after}");
    assert!(console(&mut app, "places").contains("north_den"));
    let err = call_api(
        &mut app.world,
        "story.console",
        json!({"command": "setstage bounty nowhere"}),
    );
    assert!(err.is_err(), "{err:?}");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A quest plays itself: every way through it, each to an end, with the story put back
/// between ways; a stage no way reaches is a problem, and so is an exit that holds before
/// anything happened.
#[test]
fn quests_play_every_path_themselves() {
    let folder = Folder::new();
    let (mut app, player) = board_town(&folder);
    folder.write("quests/watch.quest", WATCH_QUEST);
    app.world
        .spawn((Name::new("Post"), Transform::from_xyz(10.0, 0.0, 0.0)));
    app.update_n(2);
    let at = app.world.get::<Transform>(player).unwrap().translation;
    let play = |app: &mut App, id: &str| {
        call_api(&mut app.world, "story.play", json!({ "quest": id }))
            .unwrap_or_else(|e| panic!("{id}: {e}"))
    };
    story_event(&mut app, json!({"kind": "use", "target": "Barrel"}));
    let events_before = call_api(&mut app.world, "story.events", json!({})).unwrap();
    let r = play(&mut app, "watch");
    // The planner's events aren't the player's: the list is as it was.
    app.update_n(1);
    let events_after = call_api(&mut app.world, "story.events", json!({})).unwrap();
    assert_eq!(events_after["events"], events_before["events"]);
    assert_eq!(r["unreached"], json!([]), "{r:#}");
    assert_eq!(r["problems"], json!([]), "{r:#}");
    let ends: Vec<&str> = r["ends"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert!(
        ends.contains(&"completed") && ends.contains(&"failed"),
        "{r:#}"
    );
    // Put back: inactive, the player where they stood.
    assert_eq!(quest(&mut app, "watch")["state"], "inactive");
    assert_eq!(app.world.get::<Transform>(player).unwrap().translation, at);
    let r = play(&mut app, "bounty");
    assert_eq!(r["unreached"], json!([]), "{r:#}");
    assert_eq!(r["problems"], json!([]), "{r:#}");
    assert_eq!(
        r["ends"]
            .as_object()
            .map(|m| m.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["completed".to_string()]),
        "{r:#}"
    );

    // An exit that holds at once (an unset fact equals false): the quest goes straight past
    // its first stage, so the stage behind the other exit (c) is never reached, nor one no
    // exit leads to (d).
    folder.write(
        "quests/hasty.quest",
        r#"{"id": "hasty", "title": "Hasty", "stages": [
            {"id": "a", "objectives": [{"text": "Wait", "done_when": "$ready"}],
             "next": [{"to": "b", "when": "$refused == false"}, {"to": "c"}]},
            {"id": "b", "complete": true},
            {"id": "c", "complete": true},
            {"id": "d", "complete": true}
        ]}"#,
    );
    app.update_n(2);
    let r = play(&mut app, "hasty");
    assert_eq!(r["unreached"], json!(["c", "d"]), "{r:#}");
    assert!(
        r["problems"]
            .to_string()
            .contains("stage a was left at once"),
        "{r:#}"
    );
    // Fixed (the exit says what was refused): every stage but d is reached, c by refusing.
    folder.write(
        "quests/hasty.quest",
        r#"{"id": "hasty", "title": "Hasty", "stages": [
            {"id": "a", "objectives": [{"text": "Wait", "done_when": "$ready"}],
             "next": [{"to": "b", "when": "$agreed == true"}, {"to": "c"}]},
            {"id": "b", "complete": true},
            {"id": "c", "complete": true},
            {"id": "d", "complete": true}
        ]}"#,
    );
    app.update_n(2);
    let r = play(&mut app, "hasty");
    assert_eq!(r["unreached"], json!(["d"]), "{r:#}");
    assert!(!r["problems"].to_string().contains("left at once"), "{r:#}");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// The story is one entry of a save game: facts, quests (stage, roles, progress, runs), the
/// clock and the places, back exactly as they were after more play, through the save
/// registry the engine's saves use; conversations going on end at a load.
#[test]
fn the_story_saves_and_loads_through_save_games() {
    let folder = Folder::new();
    let (mut app, player) = board_town(&folder);
    console(&mut app, "startquest bounty");
    app.update_n(1);
    let den = quest(&mut app, "bounty")["roles"]["den"].clone();
    story_event(&mut app, json!({"kind": "kill", "place": den.clone()}));
    console(&mut app, "set gold 7");
    console(&mut app, "wait 3");
    // Visit the den: a place visited, and the player in it.
    let spot = if den == "north_den" { 40.0 } else { -40.0 };
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(0.0, 0.0, spot);
    app.update_n(12);
    assert!(
        console(&mut app, "places").contains("▶"),
        "{}",
        console(&mut app, "places")
    );
    let reg = app
        .world
        .resource::<engine_world::save::SaveRegistry>()
        .clone();
    let entry = reg
        .resources
        .iter()
        .find(|r| r.name == crate::quest_play::SAVE_NAME)
        .expect("the story keeps itself in saves");
    let saved = (entry.get)(&app.world).unwrap();
    let before = (
        quest(&mut app, "bounty"),
        eval(&mut app, "return facts.gold"),
    );
    // More play: another kill, the gold spent, the quest reset, a day passed.
    story_event(&mut app, json!({"kind": "kill", "place": den.clone()}));
    console(&mut app, "set gold 0");
    console(&mut app, "resetquest bounty");
    console(&mut app, "wait 30");
    let id = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/none", "node": "Start", "headless": true}),
    );
    // The game said something just before the load (a kill at the den) that no one read yet:
    // it belongs to the world that was left, not to the one loaded.
    if app
        .world
        .get_resource::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .is_none()
    {
        app.add_message::<engine_world::StoryEvent>();
    }
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "kill".into(),
            place: den.as_str().unwrap_or_default().into(),
            ..Default::default()
        });
    // Back as saved (through JSON text, as the file has it).
    let text = serde_json::to_string(&saved).unwrap();
    (entry.set)(&mut app.world, serde_json::from_str(&text).unwrap()).unwrap();
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::save::GameLoaded>>()
        .write(engine_world::save::GameLoaded {
            slot: "test".into(),
            result: Ok(()),
        });
    app.update_n(2);
    let after = (
        quest(&mut app, "bounty"),
        eval(&mut app, "return facts.gold"),
    );
    assert_eq!(after.1, before.1);
    assert_eq!(after.0["state"], "active");
    assert_eq!(after.0["roles"], before.0["roles"]);
    assert_eq!(
        after.0["stages"][0]["objectives"][0]["progress"],
        json!(1),
        "{}",
        after.0
    );
    let hours = eval(&mut app, "return quests.hours()").as_f64().unwrap();
    assert!((3.0..3.5).contains(&hours), "{hours}");
    if let Ok(id) = id {
        let run = story_last(&mut app, id["id"].as_u64().unwrap());
        assert_eq!(run["done"], true, "ended at the load: {run}");
    }
}

/// The courtyard as shipped: its innkeeper, notice board, dens and wolves build without
/// errors, reading the board starts a job with its roles filled from the courtyard, and every
/// shipped quest plays every path to an end by itself (the planner), nothing unreached.
#[test]
fn the_shipped_quests_play_every_path_in_the_courtyard() {
    use engine_assets::Assets;
    use engine_render::{MeshRenderer, PointLight, StandardMaterial};

    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scripts");
    let mut app = app_in(&shipped);
    app.world.resource_mut::<ScriptSettings>().hot_reload = false;
    app.insert_resource(Assets::<StandardMaterial>::default());
    app.register_component::<MeshRenderer>("A mesh.")
        .register_component::<PointLight>("A light.")
        .register_component::<engine_world::Interactable>("Usable.")
        .add_message::<engine_world::Interact>();
    for name in ["vfx.spawn", "vfx.beam"] {
        app.register_api(name, "Stub.", "{}", |_, _| Ok(Value::Null));
    }
    let origin = DVec3::new(70.0, 0.0, -105.0);
    let mut commands_queue = bevy_ecs::world::CommandQueue::default();
    let mut commands = Commands::new(&mut commands_queue, &app.world);
    crate::demo::spawn_demo(&mut commands, origin);
    commands_queue.apply(&mut app.world);
    app.world.spawn((
        Name::new("Player"),
        Transform::from_translation(origin + DVec3::new(0.0, 0.9, 4.0)),
        engine_world::Interactor,
    ));
    app.update_n(12);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    assert_eq!(eval(&mut app, "#world.find_all(' wolf ')"), json!(6));
    let places = console(&mut app, "places");
    assert!(
        places.contains("kennel_yard") && places.contains("old_well"),
        "{places}"
    );
    // Reading the board starts one of its jobs, the innkeeper its giver.
    story_event(&mut app, json!({"kind": "use", "target": "Notice board"}));
    let (b, l) = (
        quest(&mut app, "wolf_bounty"),
        quest(&mut app, "board_letter"),
    );
    let job = if b["state"] == "active" { &b } else { &l };
    assert_eq!(job["state"], "active", "{b} {l}");
    assert_eq!(job["roles"]["giver"], "Innkeeper", "{job}");
    console(&mut app, "resetquest wolf_bounty");
    console(&mut app, "resetquest board_letter");
    for id in [
        "wolf_bounty",
        "board_letter",
        "dawn_parley",
        "sealed_bridge",
    ] {
        let r = call_api(&mut app.world, "story.play", json!({ "quest": id }))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(r["unreached"], json!([]), "{id}: {r:#}");
        assert_eq!(r["problems"], json!([]), "{id}: {r:#}");
        assert!(!r["paths"].as_array().unwrap().is_empty(), "{id}: {r:#}");
    }
    // A wolf struck: it falls, and the kill is a story event at its den.
    let wolf = eval(&mut app, "return world.find('Old well wolf 1').id")
        .as_u64()
        .unwrap();
    let player = crate::quest_world::player(&mut app.world).unwrap();
    app.world.write_message(engine_world::Interact {
        actor: player,
        target: Entity::from_bits(wolf),
        from: DVec3::ZERO,
    });
    app.update_n(4);
    let events = call_api(&mut app.world, "story.events", json!({})).unwrap();
    assert!(
        events["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "kill" && e["place"] == "old_well"),
        "{events}"
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

const REPORT_QUEST: &str = r#"{"id": "errand", "title": "Errand", "stages": [
    {"id": "a", "next": [{"to": "b", "when": "$went"}],
     "objectives": [{"text": "Go", "done_when": "$went"}]},
    {"id": "b", "complete": true}
]}"#;

/// A world for bug reports: a quest, a hall, the player standing in it with Wenna near.
fn report_world() -> (Folder, App, Entity) {
    let folder = Folder::new();
    folder.write(
        "places/inn.places",
        r#"{"places": [{"id": "hall", "name": "the hall", "kind": "room", "at": [5, 2.5, 5], "radius": 6}]}"#,
    );
    folder.write("quests/errand.quest", REPORT_QUEST);
    let mut app = app_in(&folder.0);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(5.0, 3.4, 5.0),
            engine_world::Interactor,
            engine_world::physics::CharacterController::default(),
        ))
        .id();
    app.world.spawn((
        Name::new("Wenna"),
        Transform::from_xyz(7.0, 2.5, 5.0),
        crate::quest_world::Talk::default(),
    ));
    app.update_n(4);
    let dir = folder.0.join("reports");
    call_api(
        &mut app.world,
        "story.report",
        json!({"dir": dir.to_string_lossy()}),
    )
    .unwrap();
    (folder, app, player)
}

/// A bug report says where the player stood (feet on the hall's floor), who was near, the quests
/// and the conversations, and carries the story's state: loaded back, the quest is at the stage it
/// was and the player where they stood.
#[test]
fn a_bug_report_says_where_and_loads_the_story_back() {
    let (_folder, mut app, player) = report_world();
    console(&mut app, "startquest errand");
    app.update_n(2);
    let r = call_api(
        &mut app.world,
        "story.report",
        json!({"note": "Wenna looks the wrong way"}),
    )
    .unwrap();
    let id = r["queued"].as_str().unwrap().to_string();
    assert!(id.ends_with("-wenna-looks-the-wrong-way"), "{id}");
    app.update_n(1);
    let rep = call_api(&mut app.world, "story.report", json!({"read": id})).unwrap();
    assert_eq!(rep["version"], 1, "{rep:#}");
    assert_eq!(rep["note"], "Wenna looks the wrong way");
    let feet = rep["where"]["feet"].as_array().unwrap();
    assert!((feet[1].as_f64().unwrap() - 2.5).abs() < 1e-3, "{rep:#}");
    assert_eq!(rep["where"]["places"], json!(["hall"]), "{rep:#}");
    assert_eq!(rep["people"][0]["name"], "Wenna", "{rep:#}");
    assert!((rep["people"][0]["m"].as_f64().unwrap() - 2.0).abs() < 1e-3);
    assert!(rep["quests"].to_string().contains("errand"), "{rep:#}");
    assert!(rep["game_save"].is_null(), "no game save without game.save");
    let list = call_api(&mut app.world, "story.report", json!({"list": true})).unwrap();
    assert_eq!(list["reports"][0]["id"], json!(id), "{list:#}");
    // The story moves on and the player walks off; the report puts both back.
    console(&mut app, "set went true");
    app.update_n(4);
    assert_eq!(quest(&mut app, "errand")["state"], "completed");
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(40.0, 0.9, 0.0);
    call_api(
        &mut app.world,
        "story.report",
        json!({"load": id, "game": false}),
    )
    .unwrap();
    app.update_n(2);
    assert_eq!(quest(&mut app, "errand")["state"], "active");
    let at = app.world.get::<Transform>(player).unwrap().translation;
    assert!((at - DVec3::new(5.0, 3.4, 5.0)).length() < 1e-6, "{at}");
}

/// With `auto` on, a live run that fails files its report (with its moves, log and the move it
/// failed on); the same failure again is counted in it, not filed twice; and the failed move
/// played again from the story as it was when it began fails the same way each time.
#[test]
fn a_failed_live_run_files_a_report_and_its_move_fails_again() {
    let (_folder, mut app, _player) = report_world();
    call_api(&mut app.world, "story.report", json!({"auto": true})).unwrap();
    let play = |app: &mut App| {
        call_api(
            &mut app.world,
            "story.live",
            json!({"quest": "errand", "moves": ["a ➡ nowhere"], "speed": 1}),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        for _ in 0..300 {
            app.update_n(1);
            let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
            if s["playing"] != json!(true) {
                return s;
            }
        }
        panic!("the live run never stopped");
    };
    let s = play(&mut app);
    assert!(s["failure"].is_object(), "{s:#}");
    app.update_n(1);
    let list = call_api(&mut app.world, "story.report", json!({"list": true})).unwrap();
    let reports = list["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 1, "{list:#}");
    let id = reports[0]["id"].as_str().unwrap().to_string();
    assert_eq!(reports[0]["move"], "a ➡ nowhere", "{list:#}");
    let rep = call_api(&mut app.world, "story.report", json!({"read": id})).unwrap();
    assert_eq!(rep["by"], "live");
    assert_eq!(rep["live"]["failure"]["kind"], "story", "{rep:#}");
    assert!(
        rep["live"]["log"].to_string().contains("isn't open now"),
        "{rep:#}"
    );
    // Again: the same report, seen twice.
    play(&mut app);
    app.update_n(1);
    let list = call_api(&mut app.world, "story.report", json!({"list": true})).unwrap();
    assert_eq!(list["reports"].as_array().unwrap().len(), 1, "{list:#}");
    assert_eq!(list["reports"][0]["seen"], 2, "{list:#}");
    // Its failed move, twice more: it fails the same way both times.
    call_api(
        &mut app.world,
        "story.report",
        json!({"replay": id, "times": 2}),
    )
    .unwrap();
    for _ in 0..900 {
        app.update_n(1);
        let s = call_api(&mut app.world, "story.report", json!({})).unwrap();
        if s["finished"].is_object() {
            assert_eq!(s["finished"]["reproduced"], 2, "{s:#}");
            assert_eq!(s["finished"]["of"], 2, "{s:#}");
            assert!(s["said"].to_string().contains("reproduced 2 of 2"), "{s:#}");
            // Replays don't file reports of their own.
            let list = call_api(&mut app.world, "story.report", json!({"list": true})).unwrap();
            assert_eq!(list["reports"][0]["seen"], 2, "{list:#}");
            return;
        }
    }
    panic!("the replay never finished");
}

/// Put somewhere, people stand there: a body with a character controller (the game's player)
/// is centred on its position, so its feet go on the place's floor, not its middle (the RPG's
/// film fell through the tavern's upper floor); someone moved beside a person stands on the
/// floor that person stands on.
#[test]
fn people_put_somewhere_stand_on_its_floor() {
    let folder = Folder::new();
    folder.write(
        "places/inn.places",
        r#"{"places": [{"id": "hall", "name": "the hall", "kind": "room", "at": [5, 2.5, 5], "radius": 4}]}"#,
    );
    folder.write(
        "quests/walk.quest",
        r#"{"id": "walk", "title": "Walk", "stages": [
            {"id": "a", "do": [{"move": "Wenna", "to": "player"}],
             "objectives": [{"text": "Wait", "done_when": "false"}]}
        ]}"#,
    );
    let mut app = app_in(&folder.0);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(0.0, 0.9, 0.0),
            engine_world::Interactor,
            engine_world::physics::CharacterController::default(),
        ))
        .id();
    let wenna = app
        .world
        .spawn((
            Name::new("Wenna"),
            Transform::from_xyz(-4.0, 0.9, 0.0),
            engine_world::physics::CharacterController::default(),
        ))
        .id();
    app.update_n(4);
    let out = console(&mut app, "visit hall");
    assert!(out.contains("moved to"), "{out}");
    let y = |app: &App, e| app.world.get::<Transform>(e).unwrap().translation.y;
    assert!(
        (y(&app, player) - 3.4).abs() < 1e-4,
        "the player's middle 0.9 m over the floor: {}",
        y(&app, player)
    );
    let feet = crate::quest_world::feet_of(&app.world, player).unwrap();
    assert!((feet.y - 2.5).abs() < 1e-4, "{feet}");
    console(&mut app, "startquest walk");
    app.update_n(4);
    assert!(
        (y(&app, wenna) - 3.4).abs() < 1e-4,
        "Wenna on the hall's floor beside the player: {}",
        y(&app, wenna)
    );
}

/// A stage's steps: someone brought in at a place (a group spread round it, a talker with
/// tags), a script put on a prop, an API called with its place as a position (and a stand-in
/// note when the game hasn't the API), an item given. What they put in the world stays through
/// a save and a load (the people come back unless they died), and goes with a quest reset.
#[test]
fn stage_steps_bring_people_in_and_keep_them_through_a_load() {
    let folder = Folder::new();
    folder.write(
        "places/inn.places",
        r#"{"places": [{"id": "tavern", "name": "the tavern", "kind": "inn", "at": [10, 0, 0], "radius": 6}]}"#,
    );
    folder.write(
        "actors/door.luau",
        "local D = {}\nfunction D:start() end\nreturn D\n",
    );
    folder.write(
        "quests/courier.quest",
        r#"{"id": "courier", "title": "Courier", "stages": [
            {"id": "supper", "do": [
                {"spawn": "Kit Fenn", "at": "tavern", "tags": ["courier"]},
                {"spawn": "Grey coat", "count": 2, "at": [20, 0, 0]},
                {"script": "actors/door", "on": "Cellar door"},
                {"api": "test.ignite", "args": {"at": "tavern", "radius": 3}},
                {"api": "fire.ignite", "args": {"at": "tavern"}, "stand_in": "the tavern burns"},
                {"give": "kits_case"}
             ],
             "objectives": [{"text": "Hear Kit out", "reach": "Kit Fenn"}],
             "next": [{"to": "after"}]},
            {"id": "after", "do": [{"remove": "Grey coat*"}],
             "objectives": [{"text": "Bury Kit", "done_when": "dead(\"Kit Fenn\")"}]}
        ]}"#,
    );
    let mut app = app_in(&folder.0);
    let lit = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let l2 = lit.clone();
    app.register_api("test.ignite", "Stub.", "{}", move |_, args| {
        l2.lock().unwrap().push(args);
        Ok(json!({}))
    });
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.world.spawn((
        Name::new("Cellar door"),
        Transform::from_xyz(12.0, 0.0, 0.0),
    ));
    app.update_n(2);
    console(&mut app, "startquest courier");
    app.update_n(2);
    let kit = crate::story::named(&mut app.world, "Kit Fenn").expect("Kit came in");
    let at = app.world.get::<Transform>(kit).unwrap().translation;
    assert!((at - DVec3::new(10.0, 0.0, 0.0)).length() < 1e-6, "{at}");
    let talk = app.world.get::<crate::quest_world::Talk>(kit).unwrap();
    assert_eq!(talk.tags, vec!["courier".to_string()]);
    for n in ["Grey coat 1", "Grey coat 2"] {
        let e = crate::story::named(&mut app.world, n).unwrap_or_else(|| panic!("{n}"));
        let p = app.world.get::<Transform>(e).unwrap().translation;
        assert!(
            (p.distance(DVec3::new(20.0, 0.0, 0.0)) - 1.6).abs() < 1e-6,
            "{n} {p}"
        );
    }
    let door = crate::story::named(&mut app.world, "Cellar door").unwrap();
    assert_eq!(app.world.get::<Script>(door).unwrap().path, "actors/door");
    assert_eq!(
        *lit.lock().unwrap(),
        vec![json!({"at": [10.0, 0.0, 0.0], "radius": 3})]
    );
    let log = app
        .world
        .resource::<crate::quest_do::StageLog>()
        .lines
        .clone();
    let log = log.iter().cloned().collect::<Vec<_>>().join("\n");
    assert!(
        log.contains("fire.ignite isn't in this game (stand-in: the tavern burns)")
            && log.contains("rpg.give isn't in this game"),
        "{log}"
    );

    // A save, then the world without them (a fresh load): they come back.
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    for n in ["Kit Fenn", "Grey coat 1"] {
        let e = crate::story::named(&mut app.world, n).unwrap();
        app.world.despawn(e);
    }
    call_api(&mut app.world, "story.load", json!({ "state": saved })).unwrap();
    assert!(crate::story::named(&mut app.world, "Kit Fenn").is_some());
    assert!(crate::story::named(&mut app.world, "Grey coat 1").is_some());

    // On: the grey coats go; Kit dies, and a load doesn't bring the dead back.
    let p = crate::quest_world::player(&mut app.world).unwrap();
    app.world.get_mut::<Transform>(p).unwrap().translation = DVec3::new(10.0, 0.0, 1.0);
    app.update_n(2);
    assert_eq!(quest(&mut app, "courier")["active"], json!(["after"]));
    assert!(crate::story::named(&mut app.world, "Grey coat 1").is_none());
    assert!(crate::story::named(&mut app.world, "Grey coat 2").is_none());
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    app.world
        .resource_mut::<crate::quest_world::StoryWorld>()
        .dead
        .insert("Kit Fenn".into());
    let kit = crate::story::named(&mut app.world, "Kit Fenn").unwrap();
    app.world.despawn(kit);
    app.update_n(2);
    assert_eq!(quest(&mut app, "courier")["state"], "completed");
    app.update_n(40);
    assert!(
        crate::story::named(&mut app.world, "Kit Fenn").is_none(),
        "the dead stay dead"
    );
    // Back to the save before he died: he is there again.
    call_api(&mut app.world, "story.load", json!({ "state": saved })).unwrap();
    assert!(crate::story::named(&mut app.world, "Kit Fenn").is_some());

    // A reset takes out whom the quest brought in, and its script from the prop.
    console(&mut app, "resetquest courier");
    assert!(crate::story::named(&mut app.world, "Kit Fenn").is_none());
    let door = crate::story::named(&mut app.world, "Cellar door").expect("the prop stays");
    assert!(app.world.get::<Script>(door).is_none());
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A cellar (a room 3 m deep) under the floor a live player stands on, 1.5 m from the middle
/// of it as the crow flies; the player's stick is pushed but nothing here moves them (as when
/// they can't find the way down).
fn cellar_below(folder: &Folder) -> (App, Entity) {
    use bevy_ecs::system::RunSystemOnce;
    use engine_world::interior::{Room, RoomBox, gather_indoors_system};
    let mut app = app_in(&folder.0);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(1.5, 0.9, 0.0),
            engine_world::Interactor,
            engine_world::locomotion::MoveIntent::default(),
        ))
        .id();
    app.world.spawn((
        Transform::default(),
        GlobalTransform::default(),
        Room {
            name: "cellar".into(),
            boxes: vec![RoomBox {
                center: Vec3::new(0.0, -1.5, 0.0),
                half_extents: Vec3::new(3.0, 1.5, 3.0),
            }],
            ..Default::default()
        },
    ));
    app.world.init_resource::<engine_world::Indoors>();
    app.world.init_resource::<engine_world::FocusPoints>();
    app.world
        .run_system_once(gather_indoors_system)
        .expect("rooms gathered");
    (app, player)
}

/// Plays quest `id` live by its first way to the end; the run's status.
fn live_to_the_end(app: &mut App, id: &str) -> Value {
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": id, "way": 0, "speed": 1}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for frame in 0.. {
        app.update_n(1);
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        if s["playing"] != json!(true) {
            return s;
        }
        assert!(frame < 60 * 30, "{s:#}");
    }
    unreachable!()
}

/// A scene that waits for the player in a room under the floor they stand on (the innkeeper's
/// "Down, quick!" into the cellar) wants them in it: near its middle as the crow flies isn't
/// there. A live player who can't find the way down is put there after a few seconds, and the
/// scene goes on (it waited for ever before).
#[test]
fn a_scene_waiting_in_the_cellar_below_has_the_player_put_in_it() {
    let folder = Folder::new();
    folder.write(
        "dialogue/down.yarn",
        r#"title: Down
---
Keeper: Down, quick! Mind the steps!
<<wait_near player "cellar" 3>>
<<set $down to true>>
Keeper: Good.
===
"#,
    );
    folder.write(
        "quests/down.quest",
        r#"{"id": "down", "title": "Down", "stages": [
            {"id": "top", "do": [{"scene": "dialogue/down", "node": "Down"}],
             "next": [{"to": "below", "when": "$down"}]},
            {"id": "below", "complete": true}
        ]}"#,
    );
    let (mut app, player) = cellar_below(&folder);
    app.world
        .spawn((Name::new("Keeper"), Transform::from_xyz(0.0, 0.0, 2.0)));
    let s = live_to_the_end(&mut app, "down");
    assert_eq!(s["ended"], "completed", "{s:#}");
    assert!(
        s["log"]
            .to_string()
            .contains("stuck on the way to where a scene waits: put there"),
        "{s:#}"
    );
    let y = app.world.get::<Transform>(player).unwrap().translation.y;
    assert!(y < 0.0, "in the cellar: {y}");
}

/// A rat in the cellar under the player's feet, near as the crow flies, is gone down to before
/// it is killed (it was killed from upstairs).
#[test]
fn a_rat_in_the_cellar_below_is_gone_down_to() {
    let folder = Folder::new();
    folder.write(
        "quests/rat.quest",
        r#"{"id": "rat", "title": "Rat", "stages": [
            {"id": "hunt", "next": [{"to": "dead", "when": "count_dead(\"Rat\") >= 1"}]},
            {"id": "dead", "complete": true}
        ]}"#,
    );
    let (mut app, player) = cellar_below(&folder);
    app.world
        .spawn((Name::new("Rat"), Transform::from_xyz(0.5, -3.0, 0.0)));
    let s = live_to_the_end(&mut app, "rat");
    assert_eq!(s["ended"], "completed", "{s:#}");
    assert!(
        s["log"]
            .to_string()
            .contains("stuck on the way to Rat: put there"),
        "{s:#}"
    );
    let y = app.world.get::<Transform>(player).unwrap().translation.y;
    assert!(y < 0.0, "down in the cellar: {y}");
}

/// A scene: its lines are said over the speakers' heads while the player walks about, a line
/// waits while the player is out of earshot, someone walks somewhere (a stand-in glide) and
/// the scene waits for them, someone dies in it and it goes on; an actor who dies before the
/// scene is done with them ends it, and its _Interrupted node is said instead.
#[test]
fn scenes_are_said_in_the_world_and_wait_for_the_player() {
    let folder = Folder::new();
    folder.write(
        "dialogue/courier.yarn",
        r#"title: Dying
---
Kit Fenn: You're nobody, aren't you.
<<camera "Kit Fenn">>
<<walk Innkeeper Hearth wait>>
Innkeeper: I'll fetch the healer.
<<die "Kit Fenn">>
Innkeeper: He's gone.
===

title: Arrive
---
Warden: Good evening.
<<wait_for warden_let_in>>
Warden: We are looking for a courier.
Warden: A young man, in a coat like this.
===

title: Arrive_Interrupted
---
Innkeeper: That one won't be asking anything now.
===

title: Guard
---
Gate Guard: Halt. Who goes there?
===
"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::Died>();
    app.add_message::<engine_world::SpokenLine>();
    // The animation module's conversation camera, as a stand-in that remembers its calls.
    let camera: std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>> = Default::default();
    {
        let camera = camera.clone();
        app.register_api("anim.talk_camera", "test", "{}", move |_, args| {
            camera.lock().unwrap().push(args.clone());
            Ok(json!({}))
        });
    }
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ))
        .id();
    for (n, x) in [
        ("Kit Fenn", 2.0),
        ("Innkeeper", 3.0),
        ("Hearth", 8.0),
        ("Warden", 40.0),
    ] {
        app.world
            .spawn((Name::new(n), Transform::from_xyz(x, 0.0, 0.0)));
    }
    app.update_n(2);
    let said = |app: &App| -> Vec<String> {
        app.world
            .get_resource::<crate::story::StoryBarks>()
            .map(|b| {
                b.lines
                    .iter()
                    .map(|l| format!("{}: {}", l.speaker, l.text))
                    .collect()
            })
            .unwrap_or_default()
    };
    let run = |app: &App, id: u64| {
        app.world
            .resource::<crate::story::StoryRuns>()
            .get(id)
            .cloned()
            .unwrap()
    };
    let id = call_api(
        &mut app.world,
        "story.scene",
        json!({"path": "dialogue/courier", "node": "Dying", "owner": "Kit Fenn"}),
    )
    .unwrap()["id"]
        .as_u64()
        .unwrap();
    app.update_n(1);
    assert_eq!(said(&app), vec!["Kit Fenn: You're nobody, aren't you."]);
    assert!(run(&app, id).scene);
    // Said for faces, voices and subtitles too (engine_world's speech contract): by Kit, to
    // the player, with the line's stable id.
    {
        let lines = app
            .world
            .resource::<bevy_ecs::message::Messages<engine_world::SpokenLine>>();
        let spoken: Vec<_> = lines.get_cursor().read(lines).cloned().collect();
        assert_eq!(spoken.len(), 1, "{spoken:?}");
        let l = &spoken[0];
        assert_eq!(l.text, "You're nobody, aren't you.");
        assert_eq!(l.speaker, crate::story::named(&mut app.world, "Kit Fenn"));
        assert_eq!(l.to, Some(player));
        assert_eq!(l.kind, engine_world::LineKind::Conversation);
        assert!(
            l.line_id.contains("courier") && l.line_id.contains(":Dying:L"),
            "{}",
            l.line_id
        );
        assert!(l.secs > 1.0 && l.run == id);
    }
    // The innkeeper walks to the hearth (5 m at a walk) before the next line.
    let mut frames = 0;
    while !said(&app).iter().any(|l| l.starts_with("Innkeeper: I'll")) {
        app.update_n(1);
        frames += 1;
        assert!(frames < 600, "{:?} {:?}", said(&app), run(&app, id));
    }
    let inn = crate::story::named(&mut app.world, "Innkeeper").unwrap();
    let x = app.world.get::<Transform>(inn).unwrap().translation.x;
    assert!((x - 8.0).abs() < 1.3, "{x}");
    assert!(frames > 60, "a walk takes time: {frames}");
    app.update_n(300);
    let r = run(&app, id);
    assert!(r.done, "{r:?}");
    assert_eq!(r.ended_by, "");
    assert_eq!(r.lines.last().unwrap().text, "He's gone.");
    assert!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .dead
            .contains("Kit Fenn")
    );
    // <<camera "Kit Fenn">> framed Kit and the player; the scene's end let go.
    let kit = crate::story::named(&mut app.world, "Kit Fenn").unwrap();
    assert_eq!(
        *camera.lock().unwrap(),
        vec![
            json!({"speaker": kit.to_bits(), "to": player.to_bits()}),
            json!({"off": true})
        ]
    );

    // Out of earshot: nothing is said until the player comes near the warden.
    let id = call_api(
        &mut app.world,
        "story.scene",
        json!({"path": "dialogue/courier", "node": "Arrive", "owner": "Warden", "earshot": 10}),
    )
    .unwrap()["id"]
        .as_u64()
        .unwrap();
    app.update_n(30);
    assert_eq!(run(&app, id).earshot_of, "Warden");
    assert!(run(&app, id).lines.is_empty());
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(34.0, 0.0, 0.0);
    app.update_n(2);
    assert_eq!(run(&app, id).lines.len(), 1, "{:?}", run(&app, id));
    // It holds for a fact, then goes on.
    app.update_n(200);
    assert_eq!(run(&app, id).lines.len(), 1);
    app.world
        .resource_mut::<crate::story::StoryFacts>()
        .set("warden_let_in", json!(true));
    app.update_n(10);
    assert_eq!(run(&app, id).lines.len(), 2, "{:?}", run(&app, id));
    // The warden is killed mid-scene: it ends, and the innkeeper says its _Interrupted node.
    let warden = crate::story::named(&mut app.world, "Warden").unwrap();
    app.world
        .resource_mut::<Messages<engine_world::Died>>()
        .write(engine_world::Died {
            entity: warden,
            killer: Some(player),
            cause: engine_world::DamageKind::Slash,
            point: DVec3::ZERO,
        });
    app.update_n(3);
    let r = run(&app, id);
    assert!(r.done && r.ended_by == "Warden died", "{r:?}");
    // The innkeeper is far off by the hearth: the line waits until the player is near.
    let next = app
        .world
        .resource::<crate::story::StoryRuns>()
        .runs
        .last()
        .cloned()
        .unwrap();
    assert_eq!(
        (next.node.as_str(), next.earshot_of.as_str()),
        ("Arrive_Interrupted", "Innkeeper")
    );
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(10.0, 0.0, 0.0);
    app.update_n(3);
    assert!(
        said(&app).contains(&"Innkeeper: That one won't be asking anything now.".to_string()),
        "{:?}",
        said(&app)
    );
    // A speaker no one is named is whoever has that Talk tag: "Gate Guard" is Hild.
    let hild = app
        .world
        .spawn((
            Name::new("Hild Brenner"),
            Transform::from_xyz(11.0, 0.0, 0.0),
            crate::quest_world::Talk {
                tags: vec!["gate_guard".into()],
                ..Default::default()
            },
        ))
        .id();
    call_api(
        &mut app.world,
        "story.scene",
        json!({"path": "dialogue/courier", "node": "Guard"}),
    )
    .unwrap();
    app.update_n(2);
    let by = app
        .world
        .resource::<crate::story::StoryBarks>()
        .lines
        .iter()
        .find(|l| l.text.starts_with("Halt."))
        .and_then(|l| l.entity);
    assert_eq!(by, Some(hild));
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// The RPG game's scripts folder (assets/rpg/scripts), with a player and the props the
/// opening's quests put scripts on, and a stand-in for the RPG module's items: give, take,
/// pay and the facts (has_<item>, chits).
fn valley(
    folder: &Path,
) -> (
    App,
    Entity,
    Arc<std::sync::Mutex<std::collections::BTreeMap<String, i64>>>,
) {
    use std::collections::BTreeMap;
    let mut app = app_in(folder);
    app.world.resource_mut::<ScriptSettings>().hot_reload = false;
    app.add_message::<engine_world::Died>();
    app.register_component::<engine_world::Interactable>("Usable.")
        .add_message::<engine_world::Interact>();
    let bag = Arc::new(std::sync::Mutex::new(BTreeMap::<String, i64>::new()));
    let version = Arc::new(AtomicU32::new(1));
    let (b, v) = (bag.clone(), version.clone());
    app.register_api("rpg.give", "Stub.", "{}", move |_, args| {
        let item = args["item"].as_str().unwrap_or("").to_string();
        *b.lock().unwrap().entry(item).or_default() += args["count"].as_i64().unwrap_or(1);
        v.fetch_add(1, Ordering::Relaxed);
        Ok(json!({"ok": true}))
    });
    let (b, v) = (bag.clone(), version.clone());
    app.register_api("rpg.take", "Stub.", "{}", move |_, args| {
        let item = args["item"].as_str().unwrap_or("").to_string();
        let n = args["count"].as_i64().unwrap_or(1);
        let mut bag = b.lock().unwrap();
        let have = bag.get(&item).copied().unwrap_or(0);
        if have < n {
            return Ok(json!({"ok": false, "why": "you haven't one"}));
        }
        bag.insert(item, have - n);
        bag.retain(|_, c| *c > 0);
        v.fetch_add(1, Ordering::Relaxed);
        Ok(json!({"ok": true}))
    });
    let (b, v) = (bag.clone(), version.clone());
    app.register_api("rpg.pay", "Stub.", "{}", move |_, args| {
        let n = args["amount"].as_i64().unwrap_or(0);
        let mut bag = b.lock().unwrap();
        let have = bag.get("chit").copied().unwrap_or(0);
        if have < n {
            return Ok(json!({"ok": false, "why": "not enough chits"}));
        }
        bag.insert("chit".into(), have - n);
        v.fetch_add(1, Ordering::Relaxed);
        Ok(json!({"ok": true}))
    });
    let (b, v) = (bag.clone(), version.clone());
    app.register_api("rpg.facts", "Stub.", "{}", move |_, _| {
        let bag = b.lock().unwrap();
        let mut f = serde_json::Map::new();
        for (k, n) in bag.iter() {
            if k == "chit" {
                f.insert("chits".into(), json!(n));
            } else {
                f.insert(format!("has_{k}"), json!(n));
            }
        }
        Ok(json!({"version": v.load(Ordering::Relaxed), "facts": f}))
    });
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(125.0, 0.0, -30.0),
            engine_world::Interactor,
        ))
        .id();
    for (n, at) in [
        ("Coal store door", DVec3::new(16.5, -2.6, 10.8)),
        ("Cheese barrel", DVec3::new(19.0, -2.6, 13.0)),
        ("Cellar trap door", DVec3::new(21.0, -0.2, 11.0)),
        ("Cellar lantern", DVec3::new(21.5, -1.0, 12.0)),
        ("Wheel beam", DVec3::new(329.0, 0.0, -644.0)),
    ] {
        app.world.spawn((
            Name::new(n),
            Transform::from_translation(at),
            engine_world::Interactable::new("Use"),
        ));
    }
    app.update_n(4);
    (app, player, bag)
}

const VALLEY_QUESTS: [&str; 6] = [
    "valley_dawn",
    "a_rat_in_the_cellar",
    "the_bell_road",
    "first_blood",
    "wolves_at_the_woodline",
    "boat_on_the_lake",
];

/// The Valley opening as shipped (the RPG game's quests): every quest plays every path to an
/// end by itself, every stage reached, nothing it can't do: the rat four ways, the grey coats
/// at the door four ways, the Bell Road with and without the case, the wardens at the mill
/// four ways, Sorrel surrendering, flooded out or killed, and the three side jobs.
#[test]
fn the_valley_opening_plays_every_path() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _, _) = valley(&shipped);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
    // Every file reads: the .yarn compiles, the .quest parses, the props' scripts type-check.
    for f in crate::story::find_files(&shipped, "dialogue", "yarn") {
        let text = std::fs::read_to_string(shipped.join(&f)).unwrap();
        assert_eq!(crate::story::check_yarn(&text, &f), None, "{f}");
    }
    for f in crate::story::find_files(&shipped, "quests", "quest") {
        let text = std::fs::read_to_string(shipped.join(&f)).unwrap();
        assert_eq!(crate::story::check_quest(&text), None, "{f}");
    }
    let checked = call_api(&mut app.world, "script.typecheck", json!({})).unwrap();
    for f in checked["files"].as_array().unwrap() {
        assert_eq!(f["errors"], json!(0), "{f:#}");
    }
    let places = console(&mut app, "places");
    for p in [
        "sheepfold",
        "tavern.cellar",
        "halfbell",
        "mill.cellar",
        "bear_den",
    ] {
        assert!(places.contains(p), "{p}: {places}");
    }
    for id in VALLEY_QUESTS {
        let r = call_api(
            &mut app.world,
            "story.play",
            json!({ "quest": id, "max_paths": 256 }),
        )
        .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(r["unreached"], json!([]), "{id}: {r:#}");
        assert_eq!(r["problems"], json!([]), "{id}: {r:#}");
        assert!(
            r["ends"]["completed"].as_u64().unwrap_or(0) >= 1,
            "{id}: {r:#}"
        );
    }
    let ways = |r: &Value| r["paths"].as_array().map_or(0, Vec::len);
    let rat = call_api(
        &mut app.world,
        "story.play",
        json!({ "quest": "a_rat_in_the_cellar", "max_paths": 64 }),
    )
    .unwrap();
    assert!(
        ways(&rat) >= 16,
        "4 ways with the rat × 4 at the door: {}",
        ways(&rat)
    );
    // The planner put the world back: nobody it brought in is left standing about.
    for n in [
        "Kit Fenn",
        "Grey coat 1",
        "Cellar rat",
        "Bandit 1",
        "Old Sorrel",
    ] {
        assert!(crate::story::named(&mut app.world, n).is_none(), "{n}");
    }
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// The Valley opening start to finish, played as a player would: wolves at dawn, Ostrow's
/// news, the rat lured into a barrel with the cheese, the wardens' questions, Kit Fenn's death
/// as a scene walked through, a lie at the door, the fire, out by the river bank and down the
/// river road; then the Bell Road to Halfbell, a caravan seat, the wardens led into the
/// bandits' ambush at the Burnt Mill, Sorrel's surrender and her strongbox.
#[test]
fn the_valley_opening_plays_start_to_finish() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, player, bag) = valley(&shipped);
    let stage = |app: &mut App, id: &str| -> String {
        let q = quest(app, id);
        q["active"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| q["state"].as_str().unwrap_or("").to_string())
    };
    let go = |app: &mut App, place: &str| {
        let at = crate::quest_do::where_of(&mut app.world, "", &json!(place))
            .unwrap_or_else(|| panic!("no place {place}"));
        app.world.get_mut::<Transform>(player).unwrap().translation =
            at + DVec3::new(0.3, 0.0, 0.0);
        app.update_n(12);
    };
    let kill = |app: &mut App, name: &str| {
        let e = crate::story::named(&mut app.world, name).unwrap_or_else(|| panic!("no {name}"));
        app.world
            .resource_mut::<Messages<engine_world::Died>>()
            .write(engine_world::Died {
                entity: e,
                killer: Some(player),
                cause: engine_world::DamageKind::Pierce,
                point: DVec3::ZERO,
            });
        app.update_n(3);
    };
    // Talks to someone: their topics by text, then goodbye (waits for a scene of theirs).
    let talk = |app: &mut App, who: &str, picks: &[&str]| {
        let e = crate::story::named(&mut app.world, who).unwrap_or_else(|| panic!("no {who}"));
        for _ in 0..900 {
            let busy = app
                .world
                .resource::<crate::story::StoryRuns>()
                .runs
                .iter()
                .any(|r| !r.done && r.owner == who);
            if !busy {
                break;
            }
            app.update_n(1);
        }
        app.world.write_message(engine_world::Interact {
            actor: player,
            target: e,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        for text in picks.iter().chain(std::iter::once(&"Goodbye.")) {
            let mut done = false;
            for _ in 0..600 {
                let open = app
                    .world
                    .resource::<crate::story::StoryRuns>()
                    .runs
                    .iter()
                    .rev()
                    .find(|r| !r.done && r.owner == who)
                    .cloned();
                let Some(r) = open else {
                    break;
                };
                if let Some(i) = r.options.iter().position(|o| o.contains(text)) {
                    call_api(
                        &mut app.world,
                        "story.choose",
                        json!({"id": r.id, "index": i + 1}),
                    )
                    .unwrap();
                    app.update_n(2);
                    done = true;
                    break;
                }
                app.update_n(1);
            }
            assert!(
                done || *text == "Goodbye.",
                "talking to {who}: no option '{text}' ({:?})",
                app.world.resource::<crate::story::StoryRuns>().runs.last()
            );
        }
        app.update_n(4);
    };
    let wait_for = |app: &mut App, what: &str, f: &dyn Fn(&mut App) -> bool| {
        for _ in 0..1800 {
            if f(app) {
                return;
            }
            app.update_n(1);
        }
        panic!(
            "{what}: {:?}",
            app.world.resource::<crate::story::StoryRuns>().runs.last()
        );
    };

    // Wolves at dawn.
    console(&mut app, "startquest valley_dawn");
    app.update_n(2);
    assert_eq!(stage(&mut app, "valley_dawn"), "fold");
    kill(&mut app, "Sheepfold wolf 1");
    kill(&mut app, "Sheepfold wolf 3");
    assert_eq!(stage(&mut app, "valley_dawn"), "bitten");
    assert!(
        crate::story::named(&mut app.world, "Sheepfold wolf 2").is_none(),
        "the last one ran"
    );
    assert_eq!(bag.lock().unwrap().get("bandage"), Some(&1));
    go(&mut app, "farm");
    talk(&mut app, "Ostrow", &["The wolves are gone"]);
    assert_eq!(stage(&mut app, "valley_dawn"), "news");
    go(&mut app, "tavern");
    assert_eq!(quest(&mut app, "valley_dawn")["state"], "completed");

    // A rat in the cellar: the cheese in the barrel.
    app.update_n(4);
    assert_eq!(stage(&mut app, "a_rat_in_the_cellar"), "job");
    assert_eq!(
        quest(&mut app, "a_rat_in_the_cellar")["roles"]["innkeeper"],
        "Innkeeper"
    );
    talk(
        &mut app,
        "Innkeeper",
        &["Have you any work?", "I'll do it."],
    );
    assert_eq!(stage(&mut app, "a_rat_in_the_cellar"), "cellar");
    assert!(crate::story::named(&mut app.world, "Cellar rat").is_some());
    call_api(&mut app.world, "rpg.give", json!({"item": "cheese_wedge"})).unwrap();
    go(&mut app, "tavern.cellar");
    let barrel = crate::story::named(&mut app.world, "Cheese barrel").unwrap();
    assert_eq!(
        app.world.get::<Script>(barrel).unwrap().path,
        "actors/cheese_barrel"
    );
    app.world.write_message(engine_world::Interact {
        actor: player,
        target: barrel,
        from: DVec3::ZERO,
    });
    wait_for(&mut app, "the rat goes for the cheese", &|app| {
        stage(app, "a_rat_in_the_cellar") == "report"
    });
    assert_eq!(
        bag.lock().unwrap().get("cheese_wedge"),
        None,
        "the cheese went in"
    );
    assert!(crate::story::named(&mut app.world, "Cellar rat").is_none());
    go(&mut app, "tavern.common");
    talk(&mut app, "Innkeeper", &["The rat's dealt with."]);
    assert_eq!(
        bag.lock().unwrap().get("chit"),
        Some(&40),
        "Ostrow's 2 marks and hers"
    );

    // The wardens' questions; supper; Kit Fenn walks in and dies (a scene walked through).
    assert_eq!(stage(&mut app, "a_rat_in_the_cellar"), "wardens");
    assert!(crate::story::named(&mut app.world, "Grey coat 2").is_some());
    wait_for(&mut app, "the wardens ask the room", &|app| {
        app.world
            .resource::<crate::story::StoryRuns>()
            .runs
            .iter()
            .any(|r| r.node == "Questions" && r.done)
    });
    let hour = eval(&mut app, "return quests.hours() % 24")
        .as_f64()
        .unwrap();
    console(
        &mut app,
        &format!("wait {}", (18.5 - hour).rem_euclid(24.0)),
    );
    app.update_n(12);
    assert_eq!(stage(&mut app, "a_rat_in_the_cellar"), "courier");
    assert!(
        crate::story::named(&mut app.world, "Grey coat 1").is_none(),
        "gone out"
    );
    wait_for(
        &mut app,
        "Kit staggers to the fire and calls you over",
        &|app| {
            app.world
                .resource::<crate::story::StoryRuns>()
                .runs
                .iter()
                .any(|r| {
                    !r.done
                        && r.node == "Arrives"
                        && r.lines.iter().any(|l| l.text == "You. Come here.")
                })
        },
    );
    go(&mut app, "tavern.hearth");
    wait_for(&mut app, "Kit dies", &|app| {
        stage(app, "a_rat_in_the_cellar") == "door"
    });
    assert_eq!(bag.lock().unwrap().get("kits_case"), Some(&1));
    let kit_run = app
        .world
        .resource::<crate::story::StoryRuns>()
        .runs
        .iter()
        .find(|r| r.node == "Arrives")
        .cloned()
        .unwrap();
    assert!(
        kit_run
            .lines
            .iter()
            .any(|l| l.text.starts_with("You're nobody, aren't you.")),
        "{kit_run:?}"
    );

    // The grey coats at the door: a lie. The fire; out by the river bank; the river road.
    talk(
        &mut app,
        "Grey coat 1",
        &["About the case.", "I never saw a case."],
    );
    assert_eq!(stage(&mut app, "a_rat_in_the_cellar"), "fire");
    let log: Vec<String> = app
        .world
        .resource::<crate::quest_do::StageLog>()
        .lines
        .iter()
        .cloned()
        .collect();
    assert!(
        log.iter()
            .any(|l| l.contains("fire.ignite_room isn't in this game")),
        "{log:?}"
    );
    go(&mut app, "tavern.cellar");
    go(&mut app, "river_bank");
    assert_eq!(stage(&mut app, "a_rat_in_the_cellar"), "road");
    go(&mut app, "river_road");
    assert_eq!(quest(&mut app, "a_rat_in_the_cellar")["state"], "completed");
    assert_eq!(bag.lock().unwrap().get("outrider_coat"), Some(&1));

    // The Bell Road: Halfbell, a caravan seat, the Burnt Mill.
    app.update_n(4);
    assert_eq!(stage(&mut app, "the_bell_road"), "road");
    go(&mut app, "halfbell");
    assert_eq!(stage(&mut app, "the_bell_road"), "halfbell");
    talk(
        &mut app,
        "Imke Dunmore",
        &["About the road south.", "The cargo."],
    );
    assert_eq!(stage(&mut app, "the_bell_road"), "caravan");
    go(&mut app, "burnt_mill");
    assert_eq!(stage(&mut app, "the_bell_road"), "catch_up");
    for n in [
        "Bandit 3",
        "Bandit archer",
        "Mill dog 2",
        "Old Sorrel",
        "Grey coat 2",
    ] {
        assert!(crate::story::named(&mut app.world, n).is_some(), "{n}");
    }
    go(&mut app, "mill.trough");
    talk(
        &mut app,
        "Grey coat 1",
        &["What do you want?", "There's shelter at the mill."],
    );
    assert_eq!(stage(&mut app, "the_bell_road"), "bandits");
    kill(&mut app, "Bandit 1");
    kill(&mut app, "Bandit archer");
    assert_eq!(stage(&mut app, "the_bell_road"), "surrender");
    go(&mut app, "mill.cellar");
    talk(&mut app, "Old Sorrel", &["Talk, then.", "Go."]);
    assert_eq!(stage(&mut app, "the_bell_road"), "strongbox");
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "wardens_letter"}),
    )
    .unwrap();
    app.update_n(12);
    assert_eq!(stage(&mut app, "the_bell_road"), "onward");
    go(&mut app, "bell_road_south");
    assert_eq!(quest(&mut app, "the_bell_road")["state"], "completed");
    assert_eq!(
        bag.lock().unwrap().get("kits_case"),
        Some(&1),
        "the case is still mine"
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// Lines get stable ids written into the file: every line, option and line-group item once,
/// none twice, the same id after its text is rewritten (a new line alone gets a new one); the
/// table says who says each, its mood, how far its writing is (line, node, then file) and its
/// note; the CSV reads back; a table compared with one written before lists what changed.
#[test]
fn lines_get_ids_that_stay_through_rewrites_and_go_to_a_table() {
    use crate::lines::{compare, line_table, parse_csv, tag_lines, tag_yarn, to_csv};
    use std::collections::HashSet;
    let folder = Folder::new();
    let text = "// A test.\n#status:stand_in\n\ntitle: Start\ntags: draft\n---\n\
                // Quietly, as if someone might hear.\n\
                Keeper: Welcome, \"traveller\", to the seal. #whisper\n\
                Keeper: The bridge is out. <<if $bridge_out>>\n\
                -> Ask about the bridge\n    Keeper: Washed away. #status:written\n\
                -> Leave <<if true>>\n\
                => Keeper: Safe roads.\n=> Keeper: Mind the wolves.\n===\n";
    folder.write("dialogue/keeper.yarn", text);
    folder.write(
        "dialogue/other.yarn",
        "title: Start\n---\nGuard: Halt. #line:aaaa0001\n===\n",
    );
    let mut taken = HashSet::new();
    let (tagged, n) = tag_yarn(text, "dialogue/keeper", &mut taken);
    assert_eq!(n, 7, "{tagged}");
    // Nothing else changed: the same lines, each with " #line:xxxxxxxx" at its end.
    for (a, b) in text.lines().zip(tagged.lines()) {
        assert!(b.starts_with(a.trim_end()), "{a} / {b}");
    }
    let c = crate::story::compile_yarn(&tagged, "dialogue/keeper.yarn");
    assert!(c.problems.is_empty(), "{:?}", c.problems);
    let ids: Vec<&str> = c
        .said
        .iter()
        .map(|l| crate::story::tag_value(&l.tags, "line").unwrap())
        .collect();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 7);
    assert!(
        ids.iter()
            .all(|i| i.len() == 8 && i.chars().all(|c| c.is_ascii_hexdigit()))
    );
    // Tagged again: nothing to do. A line rewritten keeps its id; a new line gets one.
    assert_eq!(tag_yarn(&tagged, "dialogue/keeper", &mut taken).1, 0);
    let rewritten = tagged
        .replace("The bridge is out.", "The bridge went in the flood.")
        .replace("-> Leave", "Keeper: One more thing.\n-> Leave");
    let (again, n) = tag_yarn(&rewritten, "dialogue/keeper", &mut taken);
    assert_eq!(n, 1);
    let c2 = crate::story::compile_yarn(&again, "dialogue/keeper.yarn");
    let flood = c2.said.iter().find(|l| l.text.contains("flood")).unwrap();
    assert_eq!(crate::story::tag_value(&flood.tags, "line"), Some(ids[1]));
    // The same id twice in a file is a problem.
    let twice = again.replace(ids[2], ids[1]);
    assert!(
        crate::story::check_yarn(&twice, "dialogue/keeper")
            .is_some_and(|(_, m)| m.contains("is on line")),
    );
    // The whole folder: the other file's id is taken already, so it isn't given again.
    let done = tag_lines(&folder.0, None).unwrap();
    assert_eq!(
        done,
        vec![
            ("dialogue/keeper.yarn".to_string(), 7),
            ("dialogue/other.yarn".to_string(), 0)
        ]
    );
    let (rows, problems) = line_table(&folder.0, None);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(rows.len(), 8);
    assert!(rows.iter().all(|r| !r.id.is_empty()));
    let welcome = &rows[0];
    assert_eq!(welcome.speaker, "Keeper");
    assert_eq!(welcome.mood, "whisper");
    assert_eq!(welcome.status, "draft", "the node's tags: over the file's");
    assert_eq!(welcome.note, "Quietly, as if someone might hear.");
    assert_eq!(
        welcome.key,
        format!("dialogue/keeper.yarn:Start:{}", welcome.id)
    );
    let washed = rows.iter().find(|r| r.text == "Washed away.").unwrap();
    assert_eq!(washed.status, "written", "the line's own tag first");
    let ask = rows.iter().find(|r| r.kind == "option").unwrap();
    assert_eq!(ask.speaker, "player");
    let halt = rows
        .iter()
        .find(|r| r.file == "dialogue/other.yarn")
        .unwrap();
    assert_eq!((halt.id.as_str(), halt.status.as_str()), ("aaaa0001", ""));
    // CSV: a header, then a row a line; quotes and commas survive the trip.
    let csv = to_csv(&rows);
    let back = parse_csv(&csv);
    assert_eq!(back.len(), 9);
    assert_eq!(back[0][..3], ["id", "speaker", "text"]);
    assert_eq!(back[1][2], "Welcome, \"traveller\", to the seal.");
    assert_eq!(
        compare(&rows, &csv).unwrap(),
        crate::lines::Changes::default()
    );
    // Rewritten since: changed (its voice is out of date), new, gone.
    let mut before = rows.clone();
    for r in &mut before {
        if r.text == "Washed away." {
            r.text = "Gone.".into();
            r.lock = crate::lines::lock_of(&r.text);
        }
        if r.id == halt.id {
            r.id = "bbbb0002".into();
        }
    }
    let old = to_csv(&before);
    let ch = compare(&rows, &old).unwrap();
    assert_eq!(ch.changed, vec![washed.id.clone()]);
    assert_eq!(ch.new, vec!["aaaa0001".to_string()]);
    assert_eq!(ch.gone, vec!["bbbb0002".to_string()]);
    // An id used in two files is the table's problem.
    folder.write(
        "dialogue/third.yarn",
        &format!(
            "title: Start\n---\nGuard: Again. #line:{}\n===\n",
            welcome.id
        ),
    );
    let (_, problems) = line_table(&folder.0, None);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].2.contains("also dialogue/keeper.yarn"));
}

/// story.walk plays every way through a conversation: each option in turn, a skill check
/// passing and failing, a topic list asked round until goodbye; it says which lines no way
/// reached, what each way set and the commands it met, does nothing in the world, and puts
/// the facts back.
#[test]
fn story_walk_plays_every_way_through_a_conversation() {
    let folder = Folder::new();
    folder.write(
        "dialogue/gate.yarn",
        r#"title: Start
---
Guard: Halt.
<<if $never_set>>
    Guard: You again! I'd know that face anywhere.
<<endif>>
-> Bribe him #check:persuade:20
    <<if passed()>>
        Guard: Fine. Go on through.
        <<set $let_in to true>>
        <<give gate_pass>>
    <<else>>
        Guard: Are you trying to bribe me?
        <<jump Cells>>
    <<endif>>
-> Ask about the road
    Guard: Washed out.
    <<open_gate>>
-> Sneak past <<if $never_set>>
    <<jump Sneak>>
-> Leave
===

title: Sneak
---
Guard: Hey! You there!
===

title: Cells
---
Guard: Into the cells with you.
<<set $jailed to true>>
===

title: Unused
---
Guard: Nobody comes here.
===
"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::SpokenLine>();
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"skill_persuade": 1, "met_guard": true}}),
    )
    .unwrap();
    let before = app.world.resource::<crate::story::StoryFacts>().clone();
    let r = call_api(
        &mut app.world,
        "story.walk",
        json!({"path": "dialogue/gate"}),
    )
    .unwrap();
    // Four ways: the bribe passes, the bribe fails, ask, leave.
    let ways = r["ways"].as_array().unwrap();
    assert_eq!(ways.len(), 4, "{r:#}");
    assert_eq!(r["errors"], json!(0), "{r:#}");
    let way = |pick: &str, how: &str| {
        ways.iter()
            .find(|w| {
                let p = w["picks"].as_array().unwrap();
                p[0] == json!(pick) && p.get(1).is_none_or(|x| x == &json!(how))
            })
            .unwrap_or_else(|| panic!("{pick} {how}: {r:#}"))
    };
    let passed = way("Bribe him", "(passed)");
    assert_eq!(passed["sets"]["let_in"], json!(true));
    assert_eq!(passed["sets"]["has_gate_pass"], json!(1));
    assert_eq!(passed["commands"], json!(["give gate_pass"]));
    let failed = way("Bribe him", "(failed)");
    assert_eq!(failed["sets"]["jailed"], json!(true));
    assert_eq!(failed["node"], json!("Cells"));
    let ask = way("Ask about the road", "");
    assert_eq!(ask["commands"], json!(["open_gate"]), "noted, not run");
    // The line behind a fact nothing set, and the node nothing goes to.
    let unreached: Vec<&str> = r["unreached"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["text"].as_str().unwrap())
        .collect();
    // (Unused is no part of this conversation: nothing in it goes there.)
    assert_eq!(
        unreached,
        vec![
            "Guard: You again! I'd know that face anywhere.",
            "Sneak past",
            "Guard: Hey! You there!"
        ],
        "{r:#}"
    );
    assert_eq!(
        r["nodes_not_entered"],
        json!([{"file": "dialogue/gate.yarn", "node": "Sneak", "line": 24}])
    );
    assert_eq!(
        r["lines"].as_u64().unwrap(),
        r["lines_reached"].as_u64().unwrap() + 3
    );
    // Nothing happened: the facts as they were, no line said in the world, no conversation.
    assert_eq!(*app.world.resource::<crate::story::StoryFacts>(), before);
    let said = app
        .world
        .resource::<bevy_ecs::message::Messages<engine_world::SpokenLine>>();
    assert_eq!(said.get_cursor().read(said).count(), 0);
    let state = call_api(&mut app.world, "story.state", json!({})).unwrap();
    assert!(state["conversation"].is_null(), "{state:#}");
    // With the fact set for the walk, the line is reached.
    let r = call_api(
        &mut app.world,
        "story.walk",
        json!({"path": "dialogue/gate", "facts": {"never_set": true}, "max_paths": 2}),
    )
    .unwrap();
    assert_eq!(r["ways"].as_array().unwrap().len(), 2, "{r:#}");
    assert_eq!(r["cut_short"], json!(true));
    assert!(
        r["unreached"]
            .as_array()
            .unwrap()
            .iter()
            .all(|u| !u["text"].as_str().unwrap().contains("You again"))
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// The story's files checked against each other: a fact a quest waits for that nothing sets
/// (one with only a starting value too), one the game is to set (an ask, not an error), a
/// scene node and a place that aren't there; a fact set that nothing reads and a node nothing
/// starts are notes.
#[test]
fn loose_ends_find_what_the_story_waits_for_that_never_comes() {
    use crate::loose_ends::{GAME_FACTS, loose_ends};
    let folder = Folder::new();
    folder.write(
        "places/town.places",
        r#"{"places": [{"id": "square", "name": "the square", "at": [0, 0, 0], "radius": 5}]}"#,
    );
    folder.write(
        "dialogue/town.yarn",
        "#from_game:weather\ntitle: Start\n---\n<<declare $gate_open = false>>\n\
         Crier: Hear ye. <<if $weather == \"rain\" and $skill_persuade > 2>>\n\
         <<set $heard_crier to true>>\n<<set $told_crier to true>>\n===\n\
         title: Lonely\n---\nCrier: Nobody asks me this.\n===\n",
    );
    folder.write(
        "quests/town.quest",
        r#"{
  "id": "town", "title": "Town",
  "facts": {"gate_open": false},
  "from_game": {"rung_bell": "the bell tower (a prop script, not written yet)"},
  "stages": [
    { "id": "a",
      "do": [{ "scene": "dialogue/town", "node": "Hello" }],
      "objectives": [{ "text": "Hear the crier", "place": "market", "done_when": "$heard_crier and $rung_bell" }],
      "next": [{ "to": "b", "when": "$gate_open or $bridge_mended or inside(\"square\")" }] },
    { "id": "b", "objectives": [{ "text": "Done", "done_when": "true" }] }
  ]
}"#,
    );
    let game: Vec<String> = GAME_FACTS.iter().map(|s| s.to_string()).collect();
    let r = loose_ends(&folder.0, &game);
    let errors: Vec<&str> = r.errors().map(|e| e.message.as_str()).collect();
    let has = |list: &[&str], s: &str| list.iter().any(|m| m.contains(s));
    assert!(has(&errors, "$bridge_mended is waited for"), "{errors:#?}");
    assert!(has(&errors, "$gate_open is waited for"), "{errors:#?}");
    assert!(has(&errors, "only a starting value"), "{errors:#?}");
    assert!(has(&errors, "has no node 'Hello'"), "{errors:#?}");
    assert!(has(&errors, "place \"market\""), "{errors:#?}");
    assert!(!has(&errors, "heard_crier"), "a <<set>> sets it");
    assert!(!has(&errors, "skill_persuade"), "the game's");
    assert!(
        !has(&errors, "rung_bell") && !has(&errors, "weather"),
        "asks"
    );
    assert_eq!(errors.len(), 4, "{errors:#?}");
    let notes: Vec<&str> = r
        .ends
        .iter()
        .filter(|e| e.severity == "note")
        .map(|e| e.message.as_str())
        .collect();
    assert!(
        has(
            &notes,
            "$rung_bell waits for the game to set it: the bell tower"
        ),
        "{notes:#?}"
    );
    assert!(has(&notes, "$weather waits for the game"), "{notes:#?}");
    assert!(
        has(&notes, "$told_crier is set but nothing reads it"),
        "{notes:#?}"
    );
    assert!(has(&notes, "node Lonely: nothing starts it"), "{notes:#?}");
    let bridge = r.facts.iter().find(|f| f.name == "bridge_mended").unwrap();
    assert_eq!(bridge.read_by, vec![("quests/town.quest".to_string(), 9)]);
    assert!(bridge.set_by.is_empty());
}

/// The game's own story has no loose ends (its asks to the game aside), and every line has an
/// id: the opening's are stand-ins but Kit's last words (the wiki's).
#[test]
fn the_shipped_story_has_no_loose_ends_and_every_line_an_id() {
    let game: Vec<String> = crate::loose_ends::GAME_FACTS
        .iter()
        .map(|s| s.to_string())
        .collect();
    for dir in ["../../assets/rpg/scripts", "../../assets/scripts"] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        let r = crate::loose_ends::loose_ends(&root, &game);
        let errors: Vec<_> = r.errors().collect();
        assert!(errors.is_empty(), "{dir}: {errors:#?}");
        let (rows, problems) = crate::lines::line_table(&root, None);
        assert!(problems.is_empty(), "{dir}: {problems:?}");
        let bare: Vec<_> = rows.iter().filter(|r| r.id.is_empty()).collect();
        assert!(bare.is_empty(), "{dir}: lines with no #line: id {bare:#?}");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (rows, _) = crate::lines::line_table(&root, None);
    let written: Vec<&str> = rows
        .iter()
        .filter(|r| r.status == "written")
        .map(|r| r.speaker.as_str())
        .collect();
    assert_eq!(written, vec!["Kit Fenn"; 3]);
    assert!(
        rows.iter()
            .all(|r| r.status == "stand_in" || r.status == "written")
    );
}

// ------------------------------------------------------------------ playing a quest live

const CHORES_QUEST: &str = r#"{
  "id": "chores",
  "title": "Chores",
  "roles": [{ "id": "keeper", "tag": "innkeeper" }],
  "stages": [
    { "id": "ask", "objectives": [{ "text": "Ask {keeper} for work", "at": "@keeper", "done_when": "$job_taken" }],
      "next": [{ "to": "lantern" }] },
    { "id": "lantern", "objectives": [{ "text": "Take the lantern", "at": "Lantern", "done_when": "$has_lantern > 0" }],
      "next": [{ "to": "rat" }] },
    { "id": "rat", "objectives": [{ "text": "Kill the rat", "at": "Rat" }],
      "next": [{ "to": "paid", "when": "dead(\"Rat\")" }] },
    { "id": "paid", "objectives": [{ "text": "Get paid", "at": "@keeper", "done_when": "$job_paid" }],
      "next": [{ "to": "done" }] },
    { "id": "done", "complete": true }
  ]
}"#;

const CHORES_TALK: &str = r#"title: Talk
---
<<talk>>
===

title: Greeting
when: always
---
_: Morning.
===

title: Weather
topic: Nice day.
when: speaker_tag("innkeeper")
---
_: Too nice to work.
===

title: Work
topic: Any work?
when: speaker_tag("innkeeper") and quest_stage("chores") == "ask"
---
_: There's a rat in the cellar.
-> Not today.
    _: Suit yourself.
-> I'll see to it.
    _: Mind the barrels.
    <<set $job_taken to true>>
===

title: Pay
topic: The rat's dead.
when: speaker_tag("innkeeper") and quest_stage("chores") == "paid"
---
_: Here's your pay.
<<set $job_paid to true>>
===
"#;

/// A quest played live, as a player would (research §34): the player walks to the keeper
/// (where the objective's role is), talks, and the walker's picks take the job (the topic,
/// then "I'll see to it", not "Not today"); the lantern the game would give is gone to and
/// used, then set as a stand-in (nothing in this world sets it); the rat is walked to and
/// dies; the pay is talked for; each move moves the quest on, to the end. Nothing teleports:
/// the player walks the whole way, so it takes time.
#[test]
fn a_quest_plays_live_walking_talking_and_picking_what_it_needs() {
    let folder = Folder::new();
    folder.write("quests/chores.quest", CHORES_QUEST);
    folder.write("dialogue/shared/talk.yarn", CHORES_TALK);
    let mut app = app_in(&folder.0);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ))
        .id();
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(6.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.world
        .spawn((Name::new("Lantern"), Transform::from_xyz(6.0, 0.0, 8.0)));
    app.world
        .spawn((Name::new("Rat"), Transform::from_xyz(-4.0, 0.0, 8.0)));
    app.update_n(2);
    let r = call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "chores", "way": 0}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        r["moves"],
        json!([
            "ask ➡ lantern (objectives done)",
            "lantern ➡ rat (objectives done)",
            "rat ➡ paid",
            "paid ➡ done (objectives done)"
        ]),
        "{r}"
    );
    let status = |app: &mut App| call_api(&mut app.world, "story.live", json!({})).unwrap();
    let mut frames = 0;
    let mut nearest_keeper = f64::MAX;
    loop {
        app.update_n(1);
        frames += 1;
        let at = app.world.get::<Transform>(player).unwrap().translation;
        nearest_keeper = nearest_keeper.min((at - DVec3::new(6.0, 0.0, 0.0)).length());
        let s = status(&mut app);
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            assert_eq!(s["ended"], "completed", "{s:#}");
            break;
        }
        assert!(frames < 30 * 240, "{s:#}");
    }
    assert_eq!(quest(&mut app, "chores")["state"], "completed");
    let s = status(&mut app);
    let log: Vec<String> = s["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{} {}",
                l["kind"].as_str().unwrap(),
                l["text"].as_str().unwrap()
            )
        })
        .collect();
    let has = |want: &str| log.iter().any(|l| l.contains(want));
    assert!(has("step go to Keeper"), "{log:#?}");
    assert!(has("step talk to Keeper"), "{log:#?}");
    assert!(has("pick “Any work?”"), "{log:#?}");
    assert!(has("pick “I'll see to it.”"), "{log:#?}");
    assert!(!has("pick “Not today.”"), "{log:#?}");
    assert!(
        has("step go to Lantern") && has("step use Lantern"),
        "{log:#?}"
    );
    assert!(has("stand-in: $has_lantern set"), "{log:#?}");
    assert!(
        has("step go to Rat") && has("stand-in: Rat dies"),
        "{log:#?}"
    );
    assert!(has("pick “The rat's dead.”"), "{log:#?}");
    assert!(has("end the quest is completed"), "{log:#?}");
    assert!(!has("put there"), "nothing teleports here: {log:#?}");
    assert!(nearest_keeper < 2.2, "{nearest_keeper}");
    // 6 m, 8 m, 10 m and back about 11 m at a walk, with the talk read at reading pace.
    assert!(frames > 30 * 25, "{frames}");
    // The console says how it went.
    let said = crate::quest_play::console(&mut app.world, "live").unwrap();
    assert!(said.starts_with("chores: stopped, move 4 of 4"), "{said}");
    assert!(said.contains("end the quest is completed"), "{said}");
    // A way that isn't open stops it, as a failure of the story.
    let _ = call_api(&mut app.world, "story.quests", json!({"reset": true}));
    let _ = call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"job_taken": false, "has_lantern": 0, "job_paid": false}}),
    );
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "chores", "moves": ["ask ➡ lantern (objectives done)", "paid ➡ done (objectives done)"]}),
    )
    .unwrap();
    for _ in 0..30 * 120 {
        app.update_n(1);
        if status(&mut app)["playing"] != json!(true) {
            break;
        }
    }
    let s = status(&mut app);
    assert_eq!(s["failure"]["kind"], "story", "{s:#}");
    assert!(
        s["failure"]["why"]
            .as_str()
            .unwrap()
            .contains("\"paid ➡ done (objectives done)\" isn't open now"),
        "{s:#}"
    );
}

/// A game that stops its world's time while a conversation is on screen (the RPG's is modal,
/// and it stops time under a modal screen): the live run still reads the lines and picks the
/// options, as a player does in real time, instead of waiting on a clock that stands still.
#[test]
fn a_live_run_talks_on_while_the_game_stops_time_for_the_conversation() {
    let folder = Folder::new();
    folder.write("quests/chores.quest", CHORES_QUEST);
    folder.write("dialogue/shared/talk.yarn", CHORES_TALK);
    let mut app = app_in(&folder.0);
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(6.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.world
        .spawn((Name::new("Lantern"), Transform::from_xyz(6.0, 0.0, 8.0)));
    app.world
        .spawn((Name::new("Rat"), Transform::from_xyz(-4.0, 0.0, 8.0)));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "chores", "way": 0}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut stopped_frames = 0;
    for frame in 0.. {
        // As the RPG's menu pause: no world time while a talk is open.
        let talking = app
            .world
            .resource::<crate::story::StoryRuns>()
            .runs
            .iter()
            .any(|r| !r.done && !r.bark && !r.scene);
        app.world
            .resource_mut::<Time>()
            .set_base_scale(if talking { 0.0 } else { 1.0 });
        if talking {
            stopped_frames += 1;
        }
        app.update_n(1);
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            assert_eq!(s["ended"], "completed", "{s:#}");
            break;
        }
        assert!(frame < 30 * 240, "{s:#}");
    }
    assert!(
        stopped_frames > 30,
        "the talks stopped time for {stopped_frames} frames"
    );
    assert_eq!(quest(&mut app, "chores")["state"], "completed");
    let log = live_log(&mut app);
    let has = |want: &str| log.iter().any(|l| l.contains(want));
    assert!(has("pick “I'll see to it.”"), "{log:#?}");
    assert!(has("pick “The rat's dead.”"), "{log:#?}");
    assert!(!has("stood still"), "{log:#?}");
}

/// A body whose health something owns (NPC AI's animals and people): the live player kills it
/// with a blow (engine_world's DamageEvent), the owner says it died (Died), and the quest moves
/// on from that, with no stand-in death.
#[test]
fn a_live_kill_is_a_killing_blow_when_something_owns_the_body() {
    use bevy_ecs::message::{MessageReader, MessageWriter};
    use engine_world::{DamageEvent, Died};
    let folder = Folder::new();
    folder.write("quests/chores.quest", CHORES_QUEST);
    folder.write("dialogue/shared/talk.yarn", CHORES_TALK);
    let mut app = app_in(&folder.0);
    app.add_message::<Died>().add_message::<DamageEvent>();
    // The health owner: any blow of 10 or more kills.
    app.add_systems(
        Update,
        |mut hits: MessageReader<DamageEvent>, mut died: MessageWriter<Died>| {
            for h in hits.read() {
                if h.amount >= 10.0 {
                    died.write(Died {
                        entity: h.target,
                        killer: h.source,
                        cause: h.kind,
                        point: h.point,
                    });
                }
            }
        },
    );
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(6.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.world
        .spawn((Name::new("Lantern"), Transform::from_xyz(6.0, 0.0, 8.0)));
    app.world
        .spawn((Name::new("Rat"), Transform::from_xyz(-4.0, 0.0, 8.0)));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "chores", "way": 0, "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut s = json!({});
    for _ in 0..30 * 240 {
        app.update_n(1);
        s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        if s["playing"] != json!(true) {
            break;
        }
    }
    assert_eq!(s["ended"], "completed", "{s:#}");
    let log = s["log"].to_string();
    assert!(log.contains("a killing blow on Rat (damage)"), "{s:#}");
    assert!(!log.contains("stand-in: Rat dies"), "{s:#}");
    assert!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .dead
            .contains("Rat")
    );
}

/// A Rat in the Cellar as shipped, played live from the planner's way with the rat killed and
/// a lie told at the door: the player walks to the innkeeper and takes the job (the walker's
/// picks), goes down for the lantern and the rat, is paid, stays for supper, walks over to Kit
/// Fenn when his scene waits for it and takes the case from him as he dies, waits for the grey
/// coats' scene at the door to finish and then lies to them, and gets out by the river bank
/// and down the river road.
#[test]
fn a_rat_in_the_cellar_plays_live_scenes_and_all() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, player, bag) = valley(&shipped);
    let ways = call_api(
        &mut app.world,
        "story.play",
        json!({"quest": "a_rat_in_the_cellar", "max_paths": 64}),
    )
    .unwrap();
    let moves = ways["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["moves"].clone())
        .find(|m| {
            let has = |x: &str| m.as_array().unwrap().iter().any(|l| l == x);
            has("cellar ➡ killed") && has("door ➡ talked")
        })
        .unwrap_or_else(|| panic!("{ways:#}"));
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "a_rat_in_the_cellar", "moves": moves, "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let status = |app: &mut App| call_api(&mut app.world, "story.live", json!({})).unwrap();
    let mut beside_kit = false;
    let kitchen = crate::quest_do::where_of(&mut app.world, "", &json!("tavern.kitchen")).unwrap();
    let mut through_kitchen = false;
    for frame in 0.. {
        app.update_n(1);
        if quest(&mut app, "a_rat_in_the_cellar")["active"] == json!(["fire"]) {
            let a = app.world.get::<Transform>(player).unwrap().translation;
            through_kitchen |= (a - kitchen).length() < 3.2;
        }
        if let Some(kit) = crate::story::named(&mut app.world, "Kit Fenn") {
            let a = app.world.get::<Transform>(player).unwrap().translation;
            let b = app.world.get::<Transform>(kit).unwrap().translation;
            beside_kit |= DVec3::new(a.x - b.x, 0.0, a.z - b.z).length() < 2.6;
        }
        let s = status(&mut app);
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            break;
        }
        assert!(frame < 30 * 900, "{s:#}");
    }
    let s = status(&mut app);
    assert_eq!(s["ended"], "completed", "{s:#}");
    let log: Vec<String> = s["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{} {}",
                l["kind"].as_str().unwrap(),
                l["text"].as_str().unwrap()
            )
        })
        .collect();
    let has = |want: &str| log.iter().any(|l| l.contains(want));
    assert!(has("pick “Have you any work?”"), "{log:#?}");
    assert!(has("step go to Cellar rat"), "{log:#?}");
    // Kit dies in his scene while it holds the player (who watches), or the live player waits
    // for it: either way his death moves the quest on, not a stand-in kill.
    assert!(
        has("step wait for Kit Fenn to die in their scene")
            || has("courier ➡ door (it happened by itself"),
        "{log:#?}"
    );
    assert!(!has("Kit Fenn dies at once"), "{log:#?}");
    assert!(beside_kit, "the player walked over to Kit: {log:#?}");
    assert_eq!(bag.lock().unwrap().get("kits_case"), Some(&1), "{log:#?}");
    assert!(has("step talk to Grey coat 1"), "{log:#?}");
    assert!(has("pick “About the case.”"), "{log:#?}");
    assert!(has("pick “I never saw a case.”"), "{log:#?}");
    assert!(has("step go to river_road"), "{log:#?}");
    // The fire: the innkeeper leads the way out through the kitchen and the cellar.
    assert!(through_kitchen, "led out through the kitchen: {log:#?}");
    assert!(
        has("the scene asks the player over to tavern.kitchen"),
        "{log:#?}"
    );
    assert!(
        has("the scene asks the player over to tavern.cellar"),
        "{log:#?}"
    );
    let said: Vec<String> = app
        .world
        .resource::<crate::story::StoryRuns>()
        .runs
        .iter()
        .filter(|r| r.node == "Fire")
        .flat_map(|r| r.lines.iter().map(|l| l.text.clone()))
        .collect();
    assert!(
        said.iter().any(|l| l.starts_with("There, the back door.")),
        "{said:?}"
    );
    assert_eq!(quest(&mut app, "a_rat_in_the_cellar")["state"], "completed");
    assert_eq!(bag.lock().unwrap().get("outrider_coat"), Some(&1));
}

const SEARCH_QUEST: &str = r#"{
  "id": "watch",
  "title": "Watched",
  "stages": [
    { "id": "start",
      "do": [
        { "spawn": "Warden", "count": 2, "at": [4, 0, 0] },
        { "errand": "search", "who": "Warden*", "rooms": ["house.upstairs"], "name": "w.search" }
      ],
      "next": [
        { "to": "hidden", "when": "happened(\"searched\", \"w.search\")" },
        { "to": "found", "when": "happened(\"found\", \"w.search\")" }
      ] },
    { "id": "hidden", "next": [{ "to": "gone", "when": "$never" }] },
    { "id": "found", "next": [{ "to": "gone", "when": "$never" }] },
    { "id": "gone", "complete": true }
  ]
}"#;

/// A way played live that the world turns another way (the searchers find you hiding) stops
/// as the world's doing, not as a move done.
#[test]
fn a_live_way_the_world_turns_another_way_stops_as_the_worlds() {
    let folder = Folder::new();
    folder.write("quests/watch.quest", SEARCH_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "watch", "moves": ["start ➡ hidden"], "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    app.update_n(20);
    let status = |app: &mut App| call_api(&mut app.world, "story.live", json!({})).unwrap();
    assert_eq!(
        status(&mut app)["playing"],
        json!(true),
        "{:#}",
        status(&mut app)
    );
    app.world.write_message(engine_world::StoryEvent {
        kind: "found".into(),
        item: "w.search".into(),
        ..Default::default()
    });
    for _ in 0..120 {
        app.update_n(1);
        if status(&mut app)["playing"] != json!(true) {
            break;
        }
    }
    let s = status(&mut app);
    assert_eq!(s["playing"], json!(false), "{s:#}");
    let failure = s["failure"].to_string();
    assert!(failure.contains("world"), "{s:#}");
    assert!(failure.contains("went another way (now found)"), "{s:#}");
}

/// A stage's `errand` step gives NPC AI's errand to everyone it names, through engine_world's
/// save registry (as residents, whom by a `PersistentId` given from the name); the searchers
/// saying they found nobody (their errand's name as the event's item) moves the quest on, and
/// the errands come off when it leaves the stage. The planner plays both outcomes.
#[test]
fn a_stage_gives_npc_errands_and_takes_them_off() {
    use engine_world::SaveAppExt;
    #[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
    #[serde(default)]
    struct Resident {
        id: String,
    }
    #[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
    struct Errand {
        task: Value,
        run: bool,
        name: String,
    }
    let folder = Folder::new();
    folder.write("quests/watch.quest", SEARCH_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.save_component::<Resident>().save_component::<Errand>();
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ))
        .id();
    app.update_n(2);
    let ways = call_api(&mut app.world, "story.play", json!({"quest": "watch"})).unwrap();
    let ends: Vec<String> = ways["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["moves"].to_string())
        .collect();
    assert!(
        ends.iter().any(|m| m.contains("start ➡ hidden")),
        "{ways:#}"
    );
    assert!(ends.iter().any(|m| m.contains("start ➡ found")), "{ways:#}");
    call_api(&mut app.world, "story.quests", json!({"start": "watch"})).unwrap();
    app.update_n(3);
    let pid = app
        .world
        .get::<engine_world::PersistentId>(player)
        .expect("the player was given an id to be searched for")
        .0;
    let mut wardens = Vec::new();
    for n in ["Warden 1", "Warden 2"] {
        let e = crate::story::named(&mut app.world, n).unwrap_or_else(|| panic!("no {n}"));
        let errand = app
            .world
            .get::<Errand>(e)
            .unwrap_or_else(|| panic!("{n} has no errand"));
        assert_eq!(errand.task["task"], "search");
        assert_eq!(errand.task["rooms"], json!(["house.upstairs"]));
        assert_eq!(errand.task["whom"]["id"], json!(pid));
        assert_eq!(errand.name, "w.search");
        assert!(!errand.run);
        assert!(
            app.world.get::<Resident>(e).is_some(),
            "{n} isn't a resident"
        );
        wardens.push(e);
    }
    assert_eq!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .errands
            .len(),
        2
    );
    app.world.write_message(engine_world::StoryEvent {
        kind: "searched".into(),
        actor: Some(wardens[0]),
        target: None,
        item: "w.search".into(),
        place: String::new(),
        amount: 0.0,
    });
    app.update_n(75);
    let stage = app.world.resource::<crate::story::QuestBook>().runs["watch"]
        .active
        .clone();
    assert_eq!(stage, vec!["hidden".to_string()]);
    for e in wardens {
        assert!(app.world.get::<Errand>(e).is_none(), "an errand stayed on");
    }
    assert!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .errands
            .is_empty()
    );
    let log = app
        .world
        .resource::<crate::quest_do::StageLog>()
        .lines
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        log.contains("Warden 1 searches house.upstairs for the player (NPC AI's errands)"),
        "{log}"
    );
    assert!(
        log.contains("Warden 2 is done with its errand (w.search)"),
        "{log}"
    );
}

/// A Rat in the Cellar's hide played live in a world where nobody runs errands: the player
/// goes down into the cellar when the grey coats come to the door and stays there while
/// their search would go on. Nothing says the search ended, so after a while the run says
/// it did, as a stand-in, and the quest goes on to hidden and the fire.
#[test]
fn a_rat_in_the_cellar_hides_live_while_they_search() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, _bag) = valley(&shipped);
    let ways = call_api(
        &mut app.world,
        "story.play",
        json!({"quest": "a_rat_in_the_cellar", "max_paths": 128}),
    )
    .unwrap();
    let moves = ways["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["moves"].clone())
        .find(|m| {
            let has = |x: &str| m.as_array().unwrap().iter().any(|l| l == x);
            has("cellar ➡ killed") && has("hiding ➡ hidden")
        })
        .unwrap_or_else(|| panic!("{ways:#}"));
    assert!(
        ways["paths"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["moves"].to_string().contains("hiding ➡ found")),
        "the planner also plays being found"
    );
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "a_rat_in_the_cellar", "moves": moves, "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let status = |app: &mut App| call_api(&mut app.world, "story.live", json!({})).unwrap();
    let mut hid_in_cellar = false;
    for frame in 0.. {
        app.update_n(1);
        if quest(&mut app, "a_rat_in_the_cellar")["active"] == json!(["hiding"]) {
            hid_in_cellar |= app
                .world
                .resource::<crate::quest_world::StoryWorld>()
                .inside
                .iter()
                .any(|p| p == "tavern.cellar");
        }
        let s = status(&mut app);
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            break;
        }
        assert!(frame < 30 * 900, "{s:#}");
    }
    let s = status(&mut app);
    assert_eq!(s["ended"], "completed", "{s:#}");
    let log = s["log"].to_string();
    assert!(log.contains("door ➡ hiding"), "{s:#}");
    assert!(log.contains("wait for searched (wardens.search)"), "{s:#}");
    assert!(log.contains("stand-in: searched (wardens.search)"), "{s:#}");
    assert!(hid_in_cellar, "the player stayed in the cellar: {s:#}");
    assert_eq!(
        app.world
            .resource::<crate::story::StoryFacts>()
            .get("warden_way"),
        Some(&json!("hid"))
    );
}

const LEAVE_QUEST: &str = r#"{
  "id": "leave",
  "title": "Leaving",
  "stages": [
    { "id": "start",
      "do": [
        { "spawn": "Warden", "count": 2, "at": [4, 0, 0] },
        { "leave": "Warden*", "to": [20, 0, 0], "name": "w.leave",
          "look_back": { "who": "Warden 2", "after": 1, "secs": 1 } }
      ],
      "next": [{ "to": "gone", "when": "happened(\"left\", \"w.leave\")" }] },
    { "id": "gone", "complete": true }
  ]
}"#;

fn stages(app: &App, quest: &str) -> Vec<String> {
    app.world.resource::<crate::story::QuestBook>().runs[quest]
        .active
        .clone()
}

fn yaw_dir(app: &App, e: Entity) -> engine_core::math::Vec3 {
    app.world.get::<Transform>(e).unwrap().rotation * -engine_core::math::Vec3::Z
}

/// People a stage sends off walk away (a stand-in glide where nobody walks them), one of
/// them stopping on the way to turn and look back at the player; they stay in the world while
/// the camera sees them, even where they were going, and go only once it looks away (Skyrim's
/// camera-clipped sight; open worlds take people out where nobody sees it). The last one gone
/// says `left` with the leave's name, and the quest goes on.
#[test]
fn people_leave_out_of_sight_and_one_looks_back() {
    use engine_core::math::Quat;
    let folder = Folder::new();
    folder.write("quests/leave.quest", LEAVE_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    // The player's camera looks along +x, at them.
    let cam = app
        .world
        .spawn((
            engine_render::Camera::perspective(60.0),
            Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
                .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
        ))
        .id();
    app.update_n(2);
    call_api(&mut app.world, "story.quests", json!({"start": "leave"})).unwrap();
    app.update_n(3);
    let w1 = crate::story::named(&mut app.world, "Warden 1").unwrap();
    let w2 = crate::story::named(&mut app.world, "Warden 2").unwrap();
    // After a second and a half Warden 2 has stopped, turned to the player.
    app.update_n(45);
    let d = yaw_dir(&app, w2);
    assert!(d.x < -0.9, "Warden 2 isn't looking back: {d:?}");
    let happened = |app: &App, kind: &str, who: &str| {
        crate::quest_world::has_happened(
            app.world.resource::<crate::quest_world::StoryWorld>(),
            kind,
            who,
        )
    };
    assert!(happened(&app, "looked_back", "Warden 2"));
    assert!(!happened(&app, "looked_back", "Warden 1"));
    // Then walks on; in plain view they reach where they were going and stay there.
    app.update_n(30 * 16);
    for e in [w1, w2] {
        let x = app.world.get::<Transform>(e).unwrap().translation.x;
        assert!((x - 20.0).abs() < 0.5, "not there: {x}");
    }
    assert_eq!(stages(&app, "leave"), vec!["start".to_string()]);
    assert!(app.world.get_entity(w1).is_ok() && app.world.get_entity(w2).is_ok());
    // The camera turns away: a second later they are gone.
    app.world.get_mut::<Transform>(cam).unwrap().rotation =
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    app.update_n(50);
    assert!(app.world.get_entity(w1).is_err() && app.world.get_entity(w2).is_err());
    assert!(happened(&app, "left", "w.leave"));
    assert!(happened(&app, "left", "Warden 1"));
    app.update_n(3);
    assert_eq!(quest(&mut app, "leave")["state"], "completed");
    let log = app
        .world
        .resource::<crate::quest_do::StageLog>()
        .lines
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(log.contains("Warden 2 looks back"), "{log}");
    assert!(
        log.contains("Warden 1 has gone, out of sight (w.leave)"),
        "{log}"
    );
}

/// Where NPC AI walks them (here its saved `Errand`), the look back is an errand to stand
/// where they are, facing the player: a direction, as NPC AI reads `facing`.
#[test]
fn a_look_back_through_npc_ai_faces_the_player() {
    use engine_world::SaveAppExt;
    #[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
    #[serde(default)]
    struct Resident {
        id: String,
    }
    #[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
    struct Errand {
        task: Value,
        run: bool,
        name: String,
    }
    let folder = Folder::new();
    folder.write("quests/leave.quest", LEAVE_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.save_component::<Resident>().save_component::<Errand>();
    app.world.spawn((
        Name::new("Player"),
        Transform::from_translation(DVec3::new(0.0, 0.0, 3.0)),
        engine_world::Interactor,
    ));
    app.update_n(2);
    call_api(&mut app.world, "story.quests", json!({"start": "leave"})).unwrap();
    app.update_n(3);
    let w2 = crate::story::named(&mut app.world, "Warden 2").unwrap();
    app.update_n(10);
    assert_eq!(app.world.get::<Errand>(w2).unwrap().task["task"], "go_to");
    app.update_n(45);
    let at = app.world.get::<Transform>(w2).unwrap().translation;
    let task = app.world.get::<Errand>(w2).unwrap().task.clone();
    assert_eq!(task["task"], "go_to", "{task:#}");
    assert!(
        (task["at"][0].as_f64().unwrap() - at.x).abs() < 1e-3,
        "{task:#}"
    );
    let f = DVec3::new(
        task["facing"][0].as_f64().unwrap(),
        task["facing"][1].as_f64().unwrap(),
        task["facing"][2].as_f64().unwrap(),
    );
    let want = (DVec3::new(0.0, 0.0, 3.0) - at).with_y(0.0).normalize();
    assert!((f.length() - 1.0).abs() < 1e-6, "not a direction: {f:?}");
    assert!(f.dot(want) > 0.99, "facing {f:?}, want {want:?}");
}

/// Without a camera nobody is looking: they go once 8 m from the player. The planner doesn't
/// wait for the walk, and plays the leave through.
#[test]
fn people_leave_at_once_where_nobody_looks_and_the_planner_plays_it() {
    let folder = Folder::new();
    folder.write("quests/leave.quest", LEAVE_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    let ways = call_api(&mut app.world, "story.play", json!({"quest": "leave"})).unwrap();
    let moves = ways["paths"][0]["moves"].to_string();
    assert!(moves.contains("start ➡ gone"), "{ways:#}");
    assert_eq!(ways["paths"][0]["end"], json!("completed"), "{ways:#}");
    call_api(&mut app.world, "story.quests", json!({"start": "leave"})).unwrap();
    // Warden 1 starts 5.6 m out: at 1.4 m/s it is 8 m out in under two seconds.
    app.update_n(30 * 3);
    assert!(crate::story::named(&mut app.world, "Warden 1").is_none());
    assert!(crate::story::named(&mut app.world, "Warden 2").is_some());
    app.update_n(30 * 6);
    assert!(crate::story::named(&mut app.world, "Warden 2").is_none());
    app.update_n(3);
    assert_eq!(quest(&mut app, "leave")["state"], "completed");
}

const GUARD_QUEST: &str = r#"{
  "id": "guarded",
  "title": "Guarded",
  "stages": [
    { "id": "start",
      "do": [
        { "spawn": "Guard", "at": [0, 0, -10] },
        { "watch": "Guard", "name": "g.watch", "range": 15 },
        { "event": { "kind": "bell", "place": "yard" }, "after": 2 }
      ],
      "next": [
        { "to": "seen", "when": "happened(\"spotted\", \"g.watch\")" },
        { "to": "rang", "when": "happened(\"bell\", \"yard\")" }
      ] },
    { "id": "rang", "next": [{ "to": "seen", "when": "happened(\"spotted\", \"g.watch\")" }] },
    { "id": "seen", "complete": true }
  ]
}"#;

/// With the script gizmos on, the story's sight is drawn: the watcher's view (two edges and
/// an arc at its range, and the 2 m all round) in orange, red with an arrow to the player once
/// they see them; nothing with 👁 Sight off.
#[test]
fn the_sight_overlay_draws_what_a_watcher_sees() {
    use engine_debug::{DebugDraw, DepthMode};
    let folder = Folder::new();
    folder.write("quests/guarded.quest", GUARD_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    call_api(&mut app.world, "story.quests", json!({"start": "guarded"})).unwrap();
    app.update_n(10);
    app.world.insert_resource(crate::ScriptGizmos {
        show: true,
        ..Default::default()
    });
    app.world.insert_resource(DebugDraw::default());
    let lines = |app: &mut App| {
        app.world.resource_mut::<DebugDraw>().clear();
        crate::quest_sight::draw_sight(&mut app.world);
        let d = app.world.resource::<DebugDraw>();
        let c = |m| d.lines(m).map(|l| l.color).collect::<Vec<_>>();
        (c(DepthMode::Tested), c(DepthMode::OnTop))
    };
    // Facing away: the view, orange, and no arrow.
    let (ground, top) = lines(&mut app);
    assert!(ground.len() > 60, "{}", ground.len());
    assert!(ground.iter().all(|c| c[1] > 0.5), "not orange: {ground:?}");
    assert!(top.is_empty());
    app.world
        .insert_resource(crate::quest_sight::ShowSight(false));
    assert!(lines(&mut app).0.is_empty());
    app.world
        .insert_resource(crate::quest_sight::ShowSight(true));
    // Turned round: red, and an arrow from their eyes to the player.
    let g = crate::story::named(&mut app.world, "Guard").unwrap();
    app.world.get_mut::<Transform>(g).unwrap().rotation =
        engine_core::math::Quat::from_rotation_y(std::f32::consts::PI);
    let (ground, top) = lines(&mut app);
    assert!(ground.iter().all(|c| c[1] < 0.3), "not red: {ground:?}");
    assert!(!top.is_empty());
}

/// A stage's `watch` says `spotted` the first time the one watching sees the player: not
/// while they face away (the player is 10 m behind them), at once when they turn round. A
/// step with `after` waits its seconds, and one whose stage has passed is dropped; the watch
/// lasts while the stage that gave it does.
#[test]
fn a_watch_says_spotted_when_they_see_the_player_and_steps_wait_after() {
    use engine_core::math::Quat;
    let folder = Folder::new();
    folder.write("quests/guarded.quest", GUARD_QUEST);
    let make = || {
        let mut app = app_in(&folder.0);
        app.add_message::<engine_world::StoryEvent>();
        app.world.spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ));
        app.update_n(2);
        app
    };
    let mut app = make();
    let ways = call_api(&mut app.world, "story.play", json!({"quest": "guarded"})).unwrap();
    let all = ways["paths"].to_string();
    assert!(all.contains("start ➡ seen"), "{ways:#}");
    assert!(all.contains("rang ➡ seen"), "{ways:#}");
    call_api(&mut app.world, "story.quests", json!({"start": "guarded"})).unwrap();
    app.update_n(30);
    // Facing -z, away from the player at the origin: nothing yet, and the bell waits.
    assert_eq!(stages(&app, "guarded"), vec!["start".to_string()]);
    assert_eq!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .watches
            .len(),
        1
    );
    app.update_n(45);
    assert_eq!(stages(&app, "guarded"), vec!["rang".to_string()]);
    // The stage that gave it has passed: the watch is off.
    app.update_n(10);
    assert!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .watches
            .is_empty()
    );
    // Again, turned round this time before the bell: spotted, and the bell never rings.
    let mut app = make();
    call_api(&mut app.world, "story.quests", json!({"start": "guarded"})).unwrap();
    app.update_n(5);
    let guard = crate::story::named(&mut app.world, "Guard").unwrap();
    app.world.get_mut::<Transform>(guard).unwrap().rotation =
        Quat::from_rotation_y(std::f32::consts::PI);
    app.update_n(15);
    assert_eq!(quest(&mut app, "guarded")["state"], "completed");
    assert!(
        app.world
            .resource::<crate::quest_world::StoryWorld>()
            .delayed
            .is_empty()
    );
    let log = app
        .world
        .resource::<crate::quest_do::StageLog>()
        .lines
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(log.contains("Guard sees the player (g.watch)"), "{log}");
}

/// A yard with a gate 30 m off, and someone watching it: being seen fails the quest, getting to
/// the gate unseen completes it.
const SNEAK_QUEST: &str = r#"{
  "id": "sneaky",
  "title": "Sneaky",
  "stages": [
    { "id": "out",
      "do": [
        { "spawn": "Guard 1", "at": [-3, 0, -15] },
        { "spawn": "Guard 2", "at": [3, 0, -15] },
        { "watch": "Guard*", "name": "g.watch", "range": 10 }
      ],
      "objectives": [{ "text": "Get to the gate unseen", "at": "gate" }],
      "next": [
        { "to": "caught", "when": "happened(\"spotted\", \"g.watch\")" },
        { "to": "away", "when": "inside(\"gate\")" }
      ] },
    { "id": "caught", "fail": true },
    { "id": "away", "complete": true }
  ]
}"#;

const SNEAK_YARD: &str = r#"{ "places": [
  { "id": "gate", "name": "the gate", "kind": "gate", "at": [0, 0, -30], "radius": 2 }
]}"#;

/// The yard (SNEAK_QUEST, with `quest` for its stage's `do`), a player at the origin, and the
/// way that gets away played live at speed 4.
fn sneak_yard(quest: &str) -> (Folder, App, Entity) {
    let folder = Folder::new();
    folder.write("quests/sneaky.quest", quest);
    folder.write("places/yard.places", SNEAK_YARD);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ))
        .id();
    app.update_n(2);
    let ways = call_api(&mut app.world, "story.play", json!({"quest": "sneaky"})).unwrap();
    let way = ways["paths"]
        .as_array()
        .unwrap()
        .iter()
        .position(|p| p["moves"].to_string().contains("out ➡ away"))
        .unwrap_or_else(|| panic!("no way gets away: {ways:#}"));
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "sneaky", "way": way, "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    (folder, app, player)
}

fn live_log(app: &mut App) -> Vec<String> {
    call_api(&mut app.world, "story.live", json!({})).unwrap()["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{} {}",
                l["kind"].as_str().unwrap(),
                l["text"].as_str().unwrap()
            )
        })
        .collect()
}

/// A live run gets past a watch unseen, as a player would: the straight way to the gate runs
/// in front of two guards, so it goes round, out of their sight the whole way, and the quest
/// takes the exit for getting away, not the one for being seen.
#[test]
fn a_live_run_keeps_out_of_sight_of_a_watch() {
    let (_folder, mut app, player) = sneak_yard(SNEAK_QUEST);
    let mut frames = 0;
    let mut widest: f64 = 0.0;
    let mut seen_at = Vec::new();
    let mut straight_seen = false;
    loop {
        app.update_n(1);
        frames += 1;
        let at = app.world.get::<Transform>(player).unwrap().translation;
        widest = widest.max(at.x.abs());
        let ws = crate::sneak::watchers(&mut app.world, "sneaky");
        let me = Some(player);
        if !ws.is_empty() {
            straight_seen |= ws
                .iter()
                .all(|w| crate::sneak::sees(&app.world, w, DVec3::new(0.0, 0.0, -20.0), me));
            if !crate::sneak::seen_by(&app.world, &ws, at, me).is_empty() {
                seen_at.push(at);
            }
        }
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            break;
        }
        assert!(frames < 30 * 120, "{s:#}");
    }
    let log = live_log(&mut app);
    let has = |want: &str| log.iter().any(|l| l.contains(want));
    assert_eq!(quest(&mut app, "sneaky")["state"], "completed", "{log:#?}");
    assert!(
        straight_seen,
        "the straight way should be in both guards' sight"
    );
    assert!(seen_at.is_empty(), "seen at {seen_at:?}: {log:#?}");
    assert!(
        has("keeps out of sight of Guard 1, Guard 2: a way round"),
        "{log:#?}"
    );
    assert!(has("kept out of sight of Guard 1, Guard 2"), "{log:#?}");
    assert!(!has("put there"), "{log:#?}");
    // Round them, beyond their 10 m: well out to one side.
    assert!(widest > 8.0, "{widest}");
}

/// Where the last stretch is in someone's sight, a live run waits out of it for them to look
/// away (the way drawn yellow while it waits), then goes on once they have: here a lookout
/// stands 8 m short of the gate, facing it, and turns round while the player waits.
#[test]
fn a_live_run_waits_for_a_lookout_to_look_away() {
    use engine_debug::{DebugDraw, DepthMode};
    let quest_text = SNEAK_QUEST.replace(
        r#"{ "spawn": "Guard 1", "at": [-3, 0, -15] },
        { "spawn": "Guard 2", "at": [3, 0, -15] },
        { "watch": "Guard*", "name": "g.watch", "range": 10 }"#,
        r#"{ "spawn": "Lookout", "at": [0, 0, -22] },
        { "watch": "Lookout", "name": "g.watch", "range": 12 }"#,
    );
    assert!(quest_text.contains("Lookout"));
    let (_folder, mut app, player) = sneak_yard(&quest_text);
    app.world.insert_resource(crate::ScriptGizmos {
        show: true,
        ..Default::default()
    });
    app.world.insert_resource(DebugDraw::default());
    let drawn = |app: &mut App| {
        app.world.resource_mut::<DebugDraw>().clear();
        crate::quest_sight::draw_sight(&mut app.world);
        app.world
            .resource::<DebugDraw>()
            .lines(DepthMode::Tested)
            .map(|l| l.color)
            .collect::<Vec<_>>()
    };
    let green = |c: &[f32; 4]| c[1] > 0.9 && c[0] < 0.5;
    let yellow = |c: &[f32; 4]| c[0] > 0.9 && c[1] > 0.8 && c[2] < 0.3;
    let mut frames = 0;
    let mut saw_green = false;
    // Until it waits.
    loop {
        app.update_n(1);
        frames += 1;
        saw_green |= drawn(&mut app).iter().any(green);
        if live_log(&mut app)
            .iter()
            .any(|l| l.contains("waits for Lookout to look away"))
        {
            break;
        }
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        assert!(s["playing"] == json!(true), "{s:#}");
        assert!(frames < 30 * 60, "{:#?}", live_log(&mut app));
    }
    assert!(saw_green, "the way round is drawn green");
    // Waiting: still, out of sight, the way drawn yellow.
    let held_at = app.world.get::<Transform>(player).unwrap().translation;
    app.update_n(30);
    let at = app.world.get::<Transform>(player).unwrap().translation;
    assert!((at - held_at).length() < 0.05, "{held_at} -> {at}");
    assert_eq!(stages(&app, "sneaky"), vec!["out".to_string()]);
    assert!(
        drawn(&mut app).iter().any(yellow),
        "waiting is drawn yellow"
    );
    // Behind the lookout's gate, beyond their 12 m.
    assert!((at - DVec3::new(0.0, 0.0, -22.0)).length() > 11.0, "{at}");
    // They turn round: on it goes, to the gate.
    let lookout = crate::story::named(&mut app.world, "Lookout").unwrap();
    app.world.get_mut::<Transform>(lookout).unwrap().rotation =
        engine_core::math::Quat::from_rotation_y(std::f32::consts::PI);
    loop {
        app.update_n(1);
        frames += 1;
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            break;
        }
        assert!(frames < 30 * 120, "{s:#}");
    }
    let log = live_log(&mut app);
    let has = |want: &str| log.iter().any(|l| l.contains(want));
    assert_eq!(quest(&mut app, "sneaky")["state"], "completed", "{log:#?}");
    assert!(has("the way is clear after"), "{log:#?}");
    assert!(!has("goes on in their sight"), "{log:#?}");
}

/// In a game with a clock (engine_world's GameClock), the planner's "wait until 18 o'clock"
/// moves the story's clock on while it plays, so a stage waiting for the evening moves on (the
/// game's clock only jumps a frame later, and the planner runs no frames); afterwards the
/// game's clock is where it was, with no wait left for it to make.
#[test]
fn the_planner_waits_for_the_hour_without_moving_the_game_clock() {
    let folder = Folder::new();
    folder.write(
        "quests/evening.quest",
        r#"{
  "id": "evening",
  "title": "Evening",
  "stages": [
    { "id": "day", "next": [{ "to": "evening", "when": "hour() >= 18" }] },
    { "id": "evening", "complete": true }
  ]
}"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::WaitRequest>();
    app.world
        .insert_resource(engine_world::GameClock::default());
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    let before = app.world.resource::<engine_world::GameClock>().seconds;
    let ways = call_api(&mut app.world, "story.play", json!({"quest": "evening"})).unwrap();
    assert_eq!(ways["ends"]["completed"], 1, "{ways:#}");
    assert!(
        ways["paths"]
            .to_string()
            .contains("wait until 18.0 o'clock"),
        "{ways:#}"
    );
    assert_eq!(
        app.world.resource::<engine_world::GameClock>().seconds,
        before
    );
    assert!(
        app.world
            .resource::<Messages<engine_world::WaitRequest>>()
            .is_empty()
    );
    assert_eq!(app.world.resource::<crate::story::QuestBook>().ahead, 0.0);
    let hour = crate::quest_world::game_hours(&app.world).rem_euclid(24.0);
    assert!((hour - 8.0).abs() < 0.01, "{hour}");
}

/// A film part with `from_hour` begins at that hour at the earliest: earlier, the game's clock is
/// moved on to it first (a wait, so the people are where their day puts them then) and a
/// "time" cue says so; the quest then plays at that hour.
#[test]
fn a_film_part_waits_for_its_hour() {
    let folder = Folder::new();
    folder.write(
        "quests/late.quest",
        r#"{"id": "late", "title": "Late", "stages": [
            {"id": "a", "next": [{"to": "b", "when": "hour() >= 10"}]},
            {"id": "b", "complete": true}
        ]}"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::WaitRequest>();
    app.world
        .insert_resource(engine_world::GameClock::default());
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.film",
        json!({"inline": {"title": "Late", "parts": [{"quest": "late", "from_hour": 10.5}]}}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    app.update_n(2);
    let waits: Vec<f64> = app
        .world
        .resource_mut::<Messages<engine_world::WaitRequest>>()
        .drain()
        .map(|w| w.hours)
        .collect();
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert!((waits[0] - 2.5).abs() < 0.01, "8:00 to 10:30: {waits:?}");
    // The game's clock jumps (engine_world's, which this test world hasn't).
    app.world.resource_mut::<engine_world::GameClock>().seconds += waits[0] * 3600.0;
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    assert!(
        s["cues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["kind"] == "time" && c["name"] == "10:30"),
        "{s:#}"
    );
    for _ in 0..600 {
        app.update_n(1);
        let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
        if s["ended"] == json!(true) {
            break;
        }
    }
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    assert_eq!(s["ended"], json!(true), "{}", crate::film::text(&s));
    assert!(s["failure"].is_null(), "{}", crate::film::text(&s));
}

/// Two parts where the second's way depends on how the first went: the coin taken (it waits
/// for 9 o'clock) or left, and a second quest that starts by itself once the first is done.
fn coin_folder() -> Folder {
    let folder = Folder::new();
    folder.write(
        "quests/coin.quest",
        r#"{"id": "coin", "title": "Coin", "stages": [
            {"id": "table", "do": [{"spawn": "Keeper", "at": [3, 0, 0]}],
             "next": [{"to": "took", "when": "$coin_taken and hour() >= 9"},
                      {"to": "left", "when": "$coin_left"}]},
            {"id": "took", "complete": true},
            {"id": "left", "complete": true}
        ]}"#,
    );
    folder.write(
        "quests/after.quest",
        r#"{"id": "after", "title": "After", "start_when": "quest_done(\"coin\")", "stages": [
            {"id": "road", "do": [{"spawn": "Guard", "at": [-3, 0, 0]}],
             "next": [{"to": "rich", "when": "$coin_taken and $paid"},
                      {"to": "poor", "when": "not $coin_taken and $paid"}]},
            {"id": "rich", "complete": true},
            {"id": "poor", "complete": true}
        ]}"#,
    );
    folder
}

fn coin_app(folder: &Folder) -> App {
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::WaitRequest>();
    app.world
        .insert_resource(engine_world::GameClock::default());
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    app
}

/// The stages a quest went through and is in.
fn stages_of(app: &mut App, id: &str) -> Vec<String> {
    let q = quest(app, id);
    ["passed", "active"]
        .iter()
        .flat_map(|k| q[*k].as_array().cloned().unwrap_or_default())
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect()
}

fn fact(app: &App, name: &str) -> Value {
    app.world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.get(name).cloned())
        .unwrap_or(Value::Null)
}

const COIN_FILM: &str = r#"{"title": "Coin", "parts": [
    {"quest": "coin", "through": ["table ➡ took"]},
    {"quest": "after", "from_hour": 10.5}
]}"#;

/// Filmed from its second part, a film first brings the first part's quest through its way at
/// once and keeps what came of it (the coin taken, the keeper it brought in), so the second
/// part plays as the first left the story: its quest starts by itself, live, not while the
/// first is brought through. The hours the first part took (to 9) and the second's
/// `from_hour` (10:30) are one wait on the game's clock, not two.
#[test]
fn a_film_from_a_later_part_brings_the_earlier_ones_through_first() {
    let folder = coin_folder();
    let mut app = coin_app(&folder);
    let film: Value = serde_json::from_str(COIN_FILM).unwrap();
    call_api(
        &mut app.world,
        "story.film",
        json!({"inline": film, "from": 1}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // Held while the first was brought through: not started, the guard not brought in (the
    // book read directly: story.quests would start it now).
    assert_eq!(
        app.world
            .resource::<crate::story::QuestBook>()
            .state("after"),
        crate::story::QuestState::Inactive
    );
    assert!(crate::story::named(&mut app.world, "Guard").is_none());
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    let log = crate::film::text(&s);
    assert_eq!(quest(&mut app, "coin")["state"], "completed", "{log}");
    assert_eq!(stages_of(&mut app, "coin"), ["table", "took"], "{log}");
    assert_eq!(fact(&app, "coin_taken"), json!(true), "{log}");
    assert!(
        crate::story::named(&mut app.world, "Keeper").is_some(),
        "{log}"
    );
    assert!(
        log.contains("coin brought through at once (completed)"),
        "{log}"
    );
    assert_eq!(app.world.resource::<crate::story::QuestBook>().ahead, 0.0);
    assert!(
        s["cues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["kind"] == "time" && c["name"] == "10:30"),
        "{s:#}"
    );
    let mut waits = || -> Vec<f64> {
        app.world
            .resource_mut::<Messages<engine_world::WaitRequest>>()
            .drain()
            .map(|w| w.hours)
            .collect()
    };
    let w = waits();
    assert_eq!(w.len(), 1, "{w:?}");
    assert!((w[0] - 2.5).abs() < 0.01, "8:00 to 10:30: {w:?}");
    // The game's clock jumps (engine_world's, which this test world hasn't).
    app.world.resource_mut::<engine_world::GameClock>().seconds += w[0] * 3600.0;
    app.update_n(2);
    let again: Vec<f64> = app
        .world
        .resource_mut::<Messages<engine_world::WaitRequest>>()
        .drain()
        .map(|w| w.hours)
        .collect();
    assert!(again.is_empty(), "the part's hour is seen to: {again:?}");
    // It starts by itself now, live.
    assert_eq!(quest(&mut app, "after")["state"], "active", "{log}");
    assert!(crate::story::named(&mut app.world, "Guard").is_some());
    let mut s = json!({});
    for _ in 0..600 {
        app.update_n(1);
        s = call_api(&mut app.world, "story.film", json!({})).unwrap();
        if s["ended"] == json!(true) {
            break;
        }
    }
    let log = crate::film::text(&s);
    assert_eq!(s["ended"], json!(true), "{log}");
    assert!(s["failure"].is_null(), "{log}");
    assert_eq!(stages_of(&mut app, "after"), ["road", "rich"], "{log}");
    let hour = crate::quest_world::game_hours(&app.world).rem_euclid(24.0);
    assert!((10.5..11.0).contains(&hour), "{hour}");
}

/// `catch_up: false` films the story as it is (the first part's quest never played); a way
/// that isn't there fails the film's start and leaves the story as it was.
#[test]
fn a_film_from_a_later_part_can_take_the_story_as_it_is() {
    let folder = coin_folder();
    let mut app = coin_app(&folder);
    let film: Value = serde_json::from_str(COIN_FILM).unwrap();
    call_api(
        &mut app.world,
        "story.film",
        json!({"inline": film, "from": 1, "catch_up": false}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(quest(&mut app, "coin")["state"], "inactive");
    assert_eq!(fact(&app, "coin_taken"), Value::Null);
    call_api(&mut app.world, "story.film", json!({"stop": true})).unwrap();

    let mut bad: Value = serde_json::from_str(COIN_FILM).unwrap();
    bad["parts"][0]["through"] = json!(["table ➡ nowhere"]);
    let e = call_api(
        &mut app.world,
        "story.film",
        json!({"inline": bad, "from": 1}),
    )
    .expect_err("no such way");
    assert!(e.contains("can't be brought through"), "{e}");
    assert!(e.contains("table ➡ took"), "the ways there are named: {e}");
    assert_eq!(quest(&mut app, "coin")["state"], "inactive");
    assert_eq!(fact(&app, "coin_taken"), Value::Null);
    assert_eq!(app.world.resource::<crate::story::QuestBook>().ahead, 0.0);
    assert!(
        app.world
            .resource::<crate::story::QuestBook>()
            .blocked
            .is_empty()
    );
}

/// `--film-from 2` in the RPG: the Valley opening filmed from the Bell Road alone. The wolves at
/// dawn and the rat in the cellar are brought through first (the rat by its film way: killed,
/// then talked at the door, so Kit keeps the case and the Bell Road has its catch_up stage),
/// and the film then plays only the Bell Road, live, to the end.
#[test]
fn the_valley_opening_films_from_the_bell_road() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, _bag) = valley(&shipped);
    call_api(
        &mut app.world,
        "story.film",
        json!({"film": "opening", "speed": 4, "from": 2}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let status = |app: &mut App| call_api(&mut app.world, "story.film", json!({})).unwrap();
    let s = status(&mut app);
    let log = crate::film::text(&s);
    for q in ["valley_dawn", "a_rat_in_the_cellar"] {
        assert_eq!(quest(&mut app, q)["state"], "completed", "{q}\n{log}");
    }
    let rat = stages_of(&mut app, "a_rat_in_the_cellar");
    assert!(rat.iter().any(|s| s == "killed"), "{rat:?}");
    assert!(rat.iter().any(|s| s == "talked"), "{rat:?}");
    assert_ne!(fact(&app, "case_handed_over"), json!(true), "{log}");
    assert!(
        log.contains("a_rat_in_the_cellar brought through at once"),
        "{log}"
    );
    for frame in 0.. {
        app.update_n(1);
        if frame % 20 == 0 && status(&mut app)["playing"] != json!(true) {
            break;
        }
        assert!(
            frame < 60 * 60 * 15,
            "{}",
            crate::film::text(&status(&mut app))
        );
    }
    let s = status(&mut app);
    let log = crate::film::text(&s);
    assert!(s["failure"].is_null(), "{log}");
    assert_eq!(s["ended"], json!(true), "{log}");
    let road = stages_of(&mut app, "the_bell_road");
    for st in ["catch_up", "ambush", "bandits", "surrender"] {
        assert!(road.iter().any(|s| s == st), "{st}: {road:?}\n{log}");
    }
    // Only the Bell Road was filmed.
    let parts: std::collections::BTreeSet<u64> = s["shots"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["part"].as_u64())
        .collect();
    assert_eq!(parts, [2].into(), "{log}");
}

/// Out the back while they wait at the door: the watch begins once the player is round the
/// back, and seeing them then takes the quest another way.
const SLIP_QUEST: &str = r#"{
  "id": "slip",
  "title": "Slip",
  "stages": [
    { "id": "door",
      "do": [{ "spawn": "Guard", "at": [0, 0, -15] }],
      "objectives": [{ "text": "Round the back", "at": "back" }],
      "next": [{ "to": "ran", "when": "inside(\"back\")" }] },
    { "id": "ran",
      "do": [{ "watch": "Guard", "name": "g.watch", "range": 10 }],
      "objectives": [{ "text": "Away", "at": "gate" }],
      "next": [
        { "to": "caught", "when": "happened(\"spotted\", \"g.watch\")" },
        { "to": "away", "when": "inside(\"gate\")" }
      ] },
    { "id": "caught", "fail": true },
    { "id": "away", "complete": true }
  ]
}"#;

/// A move into a stage that will watch keeps out of the sight they will have: here the back
/// is in front of the guard, so the player waits short of it, out of their view, until they
/// look away, and only then steps in; the watch begins with nobody in sight, and the way goes
/// on to the gate.
#[test]
fn a_live_run_keeps_out_of_sight_before_a_watch_begins() {
    use engine_core::math::Quat;
    let folder = Folder::new();
    folder.write("quests/slip.quest", SLIP_QUEST);
    folder.write(
        "places/yard.places",
        r#"{ "places": [
  { "id": "back", "name": "the back", "kind": "yard", "at": [0, 0, -7], "radius": 2 },
  { "id": "gate", "name": "the gate", "kind": "gate", "at": [0, 0, 8], "radius": 2 }
]}"#,
    );
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::default(),
            engine_world::Interactor,
        ))
        .id();
    app.update_n(2);
    let ways = call_api(&mut app.world, "story.play", json!({"quest": "slip"})).unwrap();
    let way = ways["paths"]
        .as_array()
        .unwrap()
        .iter()
        .position(|p| p["moves"].to_string().contains("ran ➡ away"))
        .unwrap_or_else(|| panic!("{ways:#}"));
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "slip", "way": way, "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut frames = 0;
    // The guard faces the way the player comes (their back is the way to the gate).
    let guard = loop {
        app.update_n(1);
        frames += 1;
        if let Some(g) = crate::story::named(&mut app.world, "Guard") {
            break g;
        }
        assert!(frames < 30, "no guard");
    };
    app.world.get_mut::<Transform>(guard).unwrap().rotation =
        Quat::from_rotation_y(std::f32::consts::PI);
    loop {
        app.update_n(1);
        frames += 1;
        if live_log(&mut app)
            .iter()
            .any(|l| l.contains("waits for Guard to look away"))
        {
            break;
        }
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        assert!(s["playing"] == json!(true), "{s:#}");
        assert!(frames < 30 * 60, "{:#?}", live_log(&mut app));
    }
    app.update_n(30);
    let at = app.world.get::<Transform>(player).unwrap().translation;
    assert_eq!(stages(&app, "slip"), vec!["door".to_string()]);
    // Short of the back, out of the view they will have.
    assert!(at.z > -6.0, "{at}");
    // They look away: round the back, and on to the gate unseen.
    app.world.get_mut::<Transform>(guard).unwrap().rotation = Quat::IDENTITY;
    loop {
        app.update_n(1);
        frames += 1;
        let s = call_api(&mut app.world, "story.live", json!({})).unwrap();
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            break;
        }
        assert!(frames < 30 * 120, "{s:#}");
    }
    let log = live_log(&mut app);
    let has = |want: &str| log.iter().any(|l| l.contains(want));
    assert_eq!(quest(&mut app, "slip")["state"], "completed", "{log:#?}");
    assert!(
        has("keeps out of sight of Guard, who will watch once it is in ran"),
        "{log:#?}"
    );
    assert!(has("the way is clear after"), "{log:#?}");
    assert!(has("ok ran ➡ away"), "{log:#?}");
}

/// The way round a watch: out of their sight (by the story's own rule) where it can be, the
/// straight line with nobody watching, and as short as the ground allows.
#[test]
fn the_way_round_a_watch_stays_out_of_their_sight() {
    use crate::sneak::{Watcher, route, sees};
    let world = World::new();
    let e = Entity::PLACEHOLDER;
    let w = Watcher {
        e,
        name: "Guard".into(),
        at: DVec3::new(0.0, 0.0, -10.0),
        facing: DVec3::new(0.0, 0.0, 1.0),
        range: 8.0,
    };
    let (from, to) = (DVec3::ZERO, DVec3::new(0.0, 0.0, -20.0));
    // Nobody watching: straight.
    let r = route(&world, from, to, 0.0, &[], None);
    assert_eq!(r.points, vec![to]);
    assert!((r.length - 20.0).abs() < 1e-9);
    // Facing the player: round, outside their 8 m, never in sight.
    let r = route(&world, from, to, 0.0, std::slice::from_ref(&w), None);
    assert!(sees(&world, &w, DVec3::new(0.0, 0.0, -5.0), None));
    assert_eq!(*r.points.last().unwrap(), to);
    assert!(r.seen_m < 0.01, "{r:?}");
    assert!(r.length > 22.0 && r.length < 45.0, "{r:?}");
    let mut prev = from;
    for &p in &r.points {
        for k in 0..=40 {
            let q = prev.lerp(p, k as f64 / 40.0);
            assert!(!sees(&world, &w, q, None), "seen at {q} on {r:?}");
        }
        prev = p;
    }
}

/// A Rat in the Cellar's hand-over played live: the player hands Kit's case to the grey coats
/// at the door, they thank them and leave down the river road (Grey coat 2 looking back on
/// the way), and the fire waits until they are gone, out of the player's sight; in this world
/// with no camera that is once they are 8 m off.
#[test]
fn a_rat_in_the_cellar_hand_over_waits_for_them_to_leave() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, bag) = valley(&shipped);
    let ways = call_api(
        &mut app.world,
        "story.play",
        json!({"quest": "a_rat_in_the_cellar", "max_paths": 128}),
    )
    .unwrap();
    let all = ways["paths"].to_string();
    for m in ["handed ➡ fire", "ran ➡ found", "ran ➡ fire"] {
        assert!(all.contains(m), "{m}: {ways:#}");
    }
    let moves = ways["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["moves"].clone())
        .find(|m| {
            let has = |x: &str| m.as_array().unwrap().iter().any(|l| l == x);
            has("cellar ➡ killed") && has("door ➡ handed")
        })
        .unwrap_or_else(|| panic!("{ways:#}"));
    call_api(
        &mut app.world,
        "story.live",
        json!({"quest": "a_rat_in_the_cellar", "moves": moves, "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let status = |app: &mut App| call_api(&mut app.world, "story.live", json!({})).unwrap();
    for frame in 0.. {
        app.update_n(1);
        let s = status(&mut app);
        if s["playing"] != json!(true) {
            assert!(s["failure"].is_null(), "{s:#}");
            break;
        }
        assert!(frame < 30 * 900, "{s:#}");
    }
    let s = status(&mut app);
    assert_eq!(s["ended"], "completed", "{s:#}");
    assert!(
        s["log"]
            .to_string()
            .contains("wait for left (wardens.leave)"),
        "{s:#}"
    );
    // A fact nothing has set reads as false: no waiting on it, no stand-in.
    assert!(!s["log"].to_string().contains("$lied_to_wardens"), "{s:#}");
    let log = app
        .world
        .resource::<crate::quest_do::StageLog>()
        .lines
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(log.contains("Grey coat 2 looks back"), "{log}");
    assert!(
        log.contains("Grey coat 1 has gone, out of sight (wardens.leave)"),
        "{log}"
    );
    assert_eq!(
        app.world
            .resource::<crate::story::StoryFacts>()
            .get("warden_way"),
        Some(&json!("handed"))
    );
    assert_eq!(bag.lock().unwrap().get("kits_case"), None);
}

/// The Valley opening filmed start to finish (`story.film`, films/opening.film): the three
/// quests played live one after the other as they chain, and the director's shot list: the
/// wolves fought, Ostrow and the innkeeper talked to over the shoulder from one side of the
/// line each, the places arrived at, the grey coats let go unseen, the tavern's fire as a
/// moment, and the Burnt Mill.
#[test]
fn the_valley_opening_films_start_to_finish() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, _bag) = valley(&shipped);
    let listed = call_api(&mut app.world, "story.film", json!({"list": true})).unwrap();
    assert!(listed["films"].to_string().contains("opening"), "{listed}");
    let r = call_api(
        &mut app.world,
        "story.film",
        json!({"film": "opening", "speed": 4}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        r["parts"],
        json!(["valley_dawn", "a_rat_in_the_cellar", "the_bell_road"])
    );
    let status = |app: &mut App| call_api(&mut app.world, "story.film", json!({})).unwrap();
    let views = |app: &mut App| {
        let mut q = app
            .world
            .query_filtered::<Entity, With<crate::film::FilmView>>();
        q.iter(&app.world).count()
    };
    let mut filmed = false;
    for frame in 0.. {
        app.update_n(1);
        if frame % 20 == 0 {
            filmed |= views(&mut app) == 1;
            let s = status(&mut app);
            if s["playing"] != json!(true) {
                break;
            }
        }
        assert!(
            frame < 60 * 60 * 25,
            "{}",
            crate::film::text(&status(&mut app))
        );
    }
    let s = status(&mut app);
    let live = call_api(&mut app.world, "story.live", json!({})).unwrap();
    let shots = s["shots"].as_array().cloned().unwrap_or_default();
    let edl = shots
        .iter()
        .map(|x| {
            format!(
                "{:7.1} {} {} {:+} on {} ({})",
                x["t"].as_f64().unwrap_or(0.0),
                x["part"],
                x["idiom"].as_str().unwrap_or(""),
                x["side"].as_i64().unwrap_or(0),
                x["who"].as_str().unwrap_or(""),
                x["why"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        s["failure"].is_null(),
        "{}\n{edl}\nlive: {live:#}",
        crate::film::text(&s)
    );
    assert_eq!(s["ended"], json!(true), "{}", crate::film::text(&s));
    assert!(filmed, "the film's camera was up while it played");
    for q in ["valley_dawn", "a_rat_in_the_cellar", "the_bell_road"] {
        assert_eq!(quest(&mut app, q)["state"], "completed", "{q}\n{edl}");
    }
    // The idioms the opening needs.
    let idioms: std::collections::BTreeSet<&str> =
        shots.iter().filter_map(|x| x["idiom"].as_str()).collect();
    for i in ["talk", "scene", "fight", "establish", "moment"] {
        assert!(idioms.contains(i), "no {i} shot:\n{edl}");
    }
    assert!(
        idioms.contains("travel") || idioms.contains("still"),
        "{edl}"
    );
    // The 180° rule: every shot of a conversation from one side of the line.
    let mut sides: std::collections::BTreeMap<u64, i64> = Default::default();
    for x in &shots {
        let run = x["run"].as_u64().unwrap_or(0);
        if run == 0 {
            continue;
        }
        let side = x["side"].as_i64().unwrap();
        assert_eq!(
            *sides.entry(run).or_insert(side),
            side,
            "conversation {run} crossed the line:\n{edl}"
        );
    }
    assert!(sides.len() >= 3, "{edl}");
    // Shots are held: a quicker cut only for something more wanted (a conversation cutting
    // into a walk), a moment, someone gone or the player put there.
    for w in shots.windows(2) {
        let held = w[1]["t"].as_f64().unwrap() - w[0]["t"].as_f64().unwrap();
        let why = w[1]["why"].as_str().unwrap_or("");
        let rank = |x: &Value| crate::film::rank(x["idiom"].as_str().unwrap_or(""));
        let min = if rank(&w[1]) > rank(&w[0]) {
            crate::film::RISE_SECS
        } else {
            2.5
        };
        assert!(
            held >= min - 1e-6
                || w[1]["idiom"] == "moment"
                || why.contains("put there")
                || why.contains(" is gone")
                || why.contains("went unseen")
                || why.contains("hidden"),
            "{held:.2} s:\n{edl}"
        );
    }
    // Cues for a host: each part, the stages, the moments, the end.
    let cues = s["cues"].to_string();
    for c in [
        "\"kind\":\"part\",\"name\":\"Wolves at dawn\"",
        "\"name\":\"fire\",\"quest\":\"a_rat_in_the_cellar\"",
        "\"kind\":\"moment\",\"name\":\"the tavern burns\"",
        "\"kind\":\"moment\",\"name\":\"Sorrel gives up\"",
        "\"kind\":\"part\",\"name\":\"The Bell Road\"",
        "\"kind\":\"end\"",
    ] {
        assert!(cues.contains(c), "{c}: {cues}");
    }
    // The last shot is held, then the camera goes back to the game's.
    app.update_n(60 * 4);
    assert_eq!(views(&mut app), 0);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A film lets people leave: the director watches the wardens go for a few seconds, then turns
/// to the player, away from them, and they go unseen (with the film's camera on them the whole
/// time, they would stand where they were going for good); the quest moves on by itself.
#[test]
fn a_film_lets_people_leave_unseen() {
    let folder = Folder::new();
    folder.write("quests/leave.quest", LEAVE_QUEST);
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::StoryEvent>();
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.film",
        json!({"inline": {"title": "Leaving", "parts": [{"quest": "leave"}]}}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..60 * 40 {
        app.update_n(1);
        if app.world.resource::<crate::film::Filming>().ended {
            break;
        }
    }
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    let live = call_api(&mut app.world, "story.live", json!({})).unwrap();
    assert_eq!(
        s["ended"],
        json!(true),
        "{}\n{live:#}",
        crate::film::text(&s)
    );
    assert_eq!(quest(&mut app, "leave")["state"], "completed");
    assert!(!live["log"].to_string().contains("stand-in"), "{live:#}");
    for w in ["Warden 1", "Warden 2"] {
        assert!(
            crate::story::named(&mut app.world, w).is_none(),
            "{w} stayed"
        );
    }
    let shots = s["shots"].as_array().unwrap();
    let at = |idiom: &str| {
        shots
            .iter()
            .find(|x| x["idiom"] == idiom)
            .and_then(|x| x["t"].as_f64())
            .unwrap_or_else(|| panic!("no {idiom} shot: {shots:#?}"))
    };
    assert!(at("let_go") - at("leave") >= 3.0, "{shots:#?}");
    assert!(
        shots
            .iter()
            .any(|x| x["why"].as_str().unwrap_or("").contains("went unseen")),
        "{shots:#?}"
    );
}

/// Plays every way of `quests` live with story.sweep (the first `max_ways` of each, only a
/// covering set of them with `cover`, a tenth of a second a frame) and returns its status.
fn sweep(app: &mut App, quests: &[&str], speed: f64, max_ways: usize, cover: bool) -> Value {
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.1 });
    let r = call_api(
        &mut app.world,
        "story.sweep",
        json!({ "quests": quests, "speed": speed, "max_ways": max_ways, "cover": cover }),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(r["ways"].as_u64().unwrap_or(0) >= 1, "{r}");
    let status = |app: &mut App| call_api(&mut app.world, "story.sweep", json!({})).unwrap();
    for frame in 0.. {
        app.update_n(1);
        if frame % 30 == 0 && status(app)["playing"] != json!(true) {
            break;
        }
        assert!(
            frame < 10 * 60 * 120,
            "{}",
            crate::sweep::text(&status(app))
        );
    }
    status(app)
}

/// The fewest ways of A Rat in the Cellar that make every move, played live one after another,
/// the story put back between them (story.sweep with cover, scripting-research.md §38): each
/// ends live as the planner said; every stage and move any of the planner's ways takes is
/// played live, and the story is as it was afterwards. Every way of it is the nightly sweep's
/// (`every_way_of_the_valley_plays_live`).
#[test]
fn a_covering_sweep_of_the_rat_plays_live() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, _bag) = valley(&shipped);
    let before = quest(&mut app, "a_rat_in_the_cellar")["state"].clone();
    // The film's director watching: it films each way as it is played.
    call_api(&mut app.world, "story.film", json!({"watch": true})).unwrap();
    let s = sweep(&mut app, &["a_rat_in_the_cellar"], 20.0, 64, true);
    let text = crate::sweep::text(&s);
    assert_eq!(s["done"], json!(true), "{text}");
    let ways = s["ways"].as_array().unwrap().len();
    assert!(
        (2..=12).contains(&ways) && s["planned"].as_u64().unwrap() >= 16,
        "{text}"
    );
    assert_eq!(s["failed"], json!(0), "{text}");
    let cov = &s["coverage"]["a_rat_in_the_cellar"];
    assert_eq!(cov["stages_live"], cov["stages"], "{text}");
    assert_eq!(cov["moves_live"], cov["moves"], "{text}");
    assert!(s["heard"].as_u64().unwrap_or(0) >= 12, "{text}");
    // The story as it was: the quest where it was, nobody it brought in left standing about.
    assert_eq!(quest(&mut app, "a_rat_in_the_cellar")["state"], before);
    for n in ["Kit Fenn", "Grey coat 1", "Cellar rat"] {
        assert!(crate::story::named(&mut app.world, n).is_none(), "{n}");
    }
    // Filmed: conversations over the shoulder and the rat killed, in the director's shots.
    let film = call_api(&mut app.world, "story.film", json!({})).unwrap();
    let idioms: std::collections::BTreeSet<&str> = film["shots"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["idiom"].as_str())
        .collect();
    for i in ["talk", "scene"] {
        assert!(idioms.contains(i), "no {i} shot: {idioms:?}");
    }
    call_api(&mut app.world, "story.film", json!({"stop": true})).unwrap();
    app.update_n(2);
    let mut q = app
        .world
        .query_filtered::<Entity, With<crate::film::FilmView>>();
    assert_eq!(q.iter(&app.world).count(), 0);
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// The Valley's side jobs are offered in conversation while they aren't started (the
/// trainer's, the shepherd's and the fisherman's topics start them): played live, the first
/// move is that conversation, nobody starts the quest first, and the givers the game has in
/// its people records are brought in by the quests' own spawns here. The fewest ways of each
/// that make every move, each ending live as the planner said.
#[test]
fn the_side_jobs_are_offered_in_conversation_live() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    for q in ["first_blood", "wolves_at_the_woodline", "boat_on_the_lake"] {
        assert!(crate::live::offered_in_talk(&shipped, q), "{q}");
    }
    assert!(!crate::live::offered_in_talk(
        &shipped,
        "a_rat_in_the_cellar"
    ));
    let (mut app, _player, _bag) = valley(&shipped);
    let s = sweep(
        &mut app,
        &["first_blood", "wolves_at_the_woodline", "boat_on_the_lake"],
        20.0,
        64,
        true,
    );
    let text = crate::sweep::text(&s);
    println!("{text}");
    assert_eq!(s["done"], json!(true), "{text}");
    assert_eq!(s["failed"], json!(0), "{text}");
    for (q, c) in s["coverage"].as_object().unwrap() {
        assert_eq!(c["stages_live"], c["stages"], "{q}: {text}");
        assert_eq!(c["moves_live"], c["moves"], "{q}: {text}");
    }
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// Every way of every quest of the Valley played live (the nightly sweep: `cargo test -p
/// engine_script --lib every_way_of_the_valley -- --ignored`).
#[test]
#[ignore]
fn every_way_of_the_valley_plays_live() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, _bag) = valley(&shipped);
    let s = sweep(&mut app, &VALLEY_QUESTS, 20.0, 256, false);
    let text = crate::sweep::text(&s);
    println!("{text}");
    assert_eq!(s["done"], json!(true), "{text}");
    assert_eq!(s["failed"], json!(0), "{text}");
}

/// A covering set of ways: the fewest that make every move, shorter ones first on a tie, in
/// the planner's order; ways making no move keep the first.
#[test]
fn a_covering_set_of_ways_makes_every_move() {
    let w = |m: &[&str]| m.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let ways = vec![
        w(&["a", "b"]),
        w(&["a", "c"]),
        w(&["a", "b", "c", "d"]),
        w(&["a", "e"]),
        w(&["a", "b", "c"]),
    ];
    assert_eq!(crate::sweep::covering(&ways), vec![2, 3]);
    // A tie on new moves goes to the shorter way.
    let ways = vec![
        w(&["a", "b", "c", "d"]),
        w(&["a", "b", "c", "e"]),
        w(&["a", "e"]),
    ];
    assert_eq!(crate::sweep::covering(&ways), vec![0, 2]);
    assert_eq!(crate::sweep::covering(&[w(&["a"]), w(&["a"])]), vec![0]);
    assert_eq!(crate::sweep::covering(&[w(&[]), w(&[])]), vec![0]);
    assert!(crate::sweep::covering(&[]).is_empty());
}

/// A body made of parts (NPC AI's fighters, generated models) is as tall as its highest part
/// and as wide as its farthest, with a hand's margin, for the film's director to keep its
/// cameras out of it and its rays from passing through it.
#[test]
fn a_body_of_parts_is_as_tall_and_wide_as_its_parts() {
    let mut world = World::new();
    let feet = DVec3::new(3.0, 1.0, 4.0);
    let e = world.spawn(Transform::from_translation(feet)).id();
    for p in [
        DVec3::new(3.0, 2.6, 4.0),
        DVec3::new(3.3, 1.9, 4.0),
        DVec3::new(3.0, 1.4, 4.1),
    ] {
        world.spawn((GlobalTransform(DAffine3::from_translation(p)), ChildOf(e)));
    }
    let (h, r) = crate::film::parts_size(&world, e, feet).unwrap();
    assert!((h - 1.8).abs() < 1e-6, "{h}");
    assert!((r - 0.42).abs() < 1e-6, "{r}");
    // No parts: no body of parts (a capsule stand-in or a bare position).
    let bare = world.spawn(Transform::from_translation(feet)).id();
    assert!(crate::film::parts_size(&world, bare, feet).is_none());
}

const INN_YARN: &str = r#"title: Start
---
Innkeeper: Welcome to the Drowned Lamp, {$name}. #line:a0000001
Innkeeper: You owe me [plural value={$debt} one="% mark" other="% marks" /]. #line:a0000002
Innkeeper: The rat is still in the cellar. #line:a0000003
-> Ask about the rat #line:a0000004
    Innkeeper: Big as a cat. #line:a0000005
-> Leave #line:a0000006
===
"#;

/// A German table for [`INN_YARN`], made when the third line said something else.
fn inn_german() -> String {
    use crate::lines::lock_of;
    let rows = [
        (
            "a0000001",
            "{$name}, willkommen in der Ertrunkenen Lampe.",
            "",
            "Welcome to the Drowned Lamp, {$name}.",
        ),
        (
            "a0000002",
            "Du schuldest mir [plural value={$debt} one=\"% Münze\" other=\"% Münzen\" /].",
            "",
            "You owe me [plural value={$debt} one=\"% mark\" other=\"% marks\" /].",
        ),
        // Translated when the line was shorter.
        (
            "a0000003",
            "Die Ratte ist im Keller.",
            "",
            "The rat is in the cellar.",
        ),
        ("a0000004", "Nach der Ratte fragen", "", "Ask about the rat"),
        ("a0000006", "Gehen", "stand_in", "Leave"),
        ("name:Innkeeper", "Wirt", "", "Innkeeper"),
    ];
    let mut csv = String::from("language,id,text,status,source,lock\n");
    for (id, text, status, source) in rows {
        csv += &format!(
            "de,{id},{},{status},{},{}\n",
            crate::lines::field(text),
            crate::lines::field(source),
            lock_of(source)
        );
    }
    csv
}

/// The game's lines in another language: a conversation in German by its lines' ids, the
/// values in each put where the translator moved them, the plural by German's rule, the
/// speaker's name translated, a line whose text changed since still shown (and counted
/// stale), a line with no translation as written (counted missing); the speech contract
/// gets the German words with the line's id unchanged. The pseudo-language keeps the values
/// and makes every text longer and bracketed; as written again, the English.
#[test]
fn a_conversation_is_shown_in_the_language_chosen_by_its_line_ids() {
    let folder = Folder::new();
    folder.write("dialogue/inn.yarn", INN_YARN);
    folder.write("strings/de.csv", &inn_german());
    let mut app = app_in(&folder.0);
    app.add_message::<engine_world::SpokenLine>();
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"name": "Ada", "debt": 1}}),
    )
    .unwrap();
    // How far the table is: six lines, a name and Goodbye.
    let r = call_api(&mut app.world, "story.strings", json!({"lang": "de"})).unwrap();
    let c = &r["coverage"];
    assert_eq!(c["count"], json!(8), "{r:#}");
    assert_eq!(c["translated"], json!(4), "{r:#}");
    assert_eq!(c["stand_in"], json!(1), "{r:#}");
    assert_eq!(c["stale"], json!(1), "{r:#}");
    assert_eq!(c["missing"], json!(2), "{r:#}");
    assert_eq!(c["problems"], json!([]), "{r:#}");
    let langs = call_api(&mut app.world, "story.language", json!({"lang": "de"})).unwrap();
    assert_eq!(langs["lang"], json!("de"), "{langs:#}");
    assert_eq!(langs["languages"], json!(["de", "qps"]), "{langs:#}");
    let talk = |app: &mut App, debt: i64| -> (Vec<String>, Value) {
        call_api(
            &mut app.world,
            "story.facts",
            json!({"set": {"debt": debt}}),
        )
        .unwrap();
        let id = call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/inn", "headless": true}),
        )
        .unwrap()["id"]
            .as_u64()
            .unwrap();
        let now = story_last(app, id);
        let lines = now["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["text"].as_str().unwrap().to_string())
            .collect();
        call_api(
            &mut app.world,
            "story.choose",
            json!({"index": 1, "id": id}),
        )
        .unwrap();
        app.update_n(2);
        (lines, story_last(app, id))
    };
    let (lines, end) = talk(&mut app, 1);
    assert_eq!(
        lines,
        vec![
            "Ada, willkommen in der Ertrunkenen Lampe.",
            "Du schuldest mir 1 Münze.",
            "Die Ratte ist im Keller.",
        ]
    );
    assert_eq!(
        end["text"],
        json!("Big as a cat."),
        "no translation: as written"
    );
    let lang = call_api(&mut app.world, "story.language", json!({})).unwrap();
    let t = &lang["tally"];
    assert_eq!(t["stale"], json!(1), "{lang:#}");
    assert_eq!(t["missing"], json!(1), "{lang:#}");
    assert_eq!(t["missed"][0][0], json!("a0000005"), "{lang:#}");
    // The options as the screen shows them.
    let id = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/inn", "headless": true}),
    )
    .unwrap()["id"]
        .as_u64()
        .unwrap();
    assert_eq!(
        story_last(&mut app, id)["options"],
        json!(["Nach der Ratte fragen", "Gehen"])
    );
    // The speech contract: the German words, the name shown, the line's id as it was.
    {
        let said = app
            .world
            .resource::<bevy_ecs::message::Messages<engine_world::SpokenLine>>();
        let spoken: Vec<_> = said.get_cursor().read(said).cloned().collect();
        let first = spoken
            .iter()
            .find(|l| l.text.starts_with("Ada, willkommen"))
            .unwrap_or_else(|| panic!("{spoken:?}"));
        assert_eq!(first.speaker_name, "Wirt");
        assert_eq!(first.line_id, "dialogue/inn.yarn:Start:a0000001");
    }
    call_api(&mut app.world, "story.stop", json!({"id": id})).unwrap();
    app.update_n(1);
    let (lines, _) = talk(&mut app, 3);
    assert_eq!(lines[1], "Du schuldest mir 3 Münzen.");
    // Stale translations not shown: that line as written.
    call_api(&mut app.world, "story.language", json!({"stale": false})).unwrap();
    let (lines, _) = talk(&mut app, 1);
    assert_eq!(lines[2], "The rat is still in the cellar.");
    // The pseudo-language: every text accented, longer, in brackets; the values as they are.
    call_api(&mut app.world, "story.language", json!({"lang": "qps"})).unwrap();
    let (lines, _) = talk(&mut app, 2);
    assert!(
        lines[0].starts_with("[Ŵéļçömé ţö ţĥé Ďŕöŵñéď Ļåmp, Ada."),
        "{lines:?}"
    );
    assert!(lines[0].ends_with("~]"), "{lines:?}");
    assert!(lines[0].chars().count() > "Welcome to the Drowned Lamp, Ada.".len() + 10);
    assert!(lines[1].contains("2 måŕķš"), "{lines:?}");
    // As written again.
    call_api(&mut app.world, "story.language", json!({"lang": ""})).unwrap();
    let (lines, _) = talk(&mut app, 1);
    assert_eq!(
        lines,
        vec![
            "Welcome to the Drowned Lamp, Ada.",
            "You owe me 1 mark.",
            "The rat is still in the cellar.",
        ]
    );
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A language's table written as it should be now, keeping every translation: new lines
/// added untranslated, a line rewritten since marked stale with what it said when it was
/// translated (until the translator clears the mark), a line taken out of the story taken
/// out of the table, and a translation's values checked against the line's.
#[test]
fn a_translation_table_is_kept_up_with_the_story() {
    use crate::translate::{load_rows, read_table};
    let folder = Folder::new();
    folder.write("dialogue/inn.yarn", INN_YARN);
    folder.write("strings/de.csv", &inn_german());
    let mut app = app_in(&folder.0);
    app.update_n(1);
    let r = call_api(
        &mut app.world,
        "story.strings",
        json!({"lang": "de", "write": true}),
    )
    .unwrap();
    assert_eq!(
        r["written"]["added"],
        json!(["a0000005", "story:goodbye"]),
        "{r:#}"
    );
    assert_eq!(r["written"]["stale"], json!(["a0000003"]), "{r:#}");
    let rows = load_rows(&folder.0, "de").unwrap();
    let row = |id: &str| rows.iter().find(|r| r.id == id).unwrap().clone();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[0].id, "a0000001", "in the story's order");
    let stale = row("a0000003");
    assert_eq!(stale.status, "stale");
    assert_eq!(stale.was, "The rat is in the cellar.");
    assert_eq!(stale.source, "The rat is still in the cellar.");
    assert_eq!(stale.text, "Die Ratte ist im Keller.", "kept");
    assert_eq!(row("a0000005").status, "new");
    assert_eq!(row("a0000006").status, "stand_in");
    assert!(row("a0000001").comment.contains("keep {$name} as written"));
    assert_eq!(row("a0000001").speaker, "Innkeeper");
    // The translator updates the stale line and clears its mark; the writer rewrites the
    // first line and takes the option's answer out.
    let path = folder.0.join("strings/de.csv");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut table = read_table(&text).unwrap();
    for r in &mut table {
        if r.id == "a0000003" {
            r.text = "Die Ratte ist noch im Keller.".into();
            r.status.clear();
        }
    }
    std::fs::write(&path, crate::translate::table_csv(&table)).unwrap();
    folder.write(
        "dialogue/inn.yarn",
        &INN_YARN
            .replace(
                "Welcome to the Drowned Lamp",
                "Welcome back to the Drowned Lamp",
            )
            .replace("    Innkeeper: Big as a cat. #line:a0000005\n", ""),
    );
    let r = call_api(
        &mut app.world,
        "story.strings",
        json!({"lang": "de", "write": true, "rows": true}),
    )
    .unwrap();
    assert_eq!(r["written"]["stale"], json!(["a0000001"]), "{r:#}");
    assert_eq!(r["written"]["removed"], json!(["a0000005"]), "{r:#}");
    let rows = load_rows(&folder.0, "de").unwrap();
    let row = |id: &str| rows.iter().find(|r| r.id == id).unwrap().clone();
    assert_eq!(row("a0000003").status, "", "the translator's word stands");
    assert_eq!(row("a0000001").was, "Welcome to the Drowned Lamp, {$name}.");
    let c = &r["coverage"];
    assert_eq!(
        (
            c["translated"].clone(),
            c["stale"].clone(),
            c["missing"].clone()
        ),
        (json!(4), json!(1), json!(1)),
        "{r:#}"
    );
    // A translation that loses a value, or names one the line doesn't have.
    let mut table = rows.clone();
    for r in &mut table {
        if r.id == "a0000001" {
            r.text = "Willkommen zurück, {$nam}.".into();
        }
    }
    std::fs::write(&path, crate::translate::table_csv(&table)).unwrap();
    let r = call_api(&mut app.world, "story.strings", json!({"lang": "de"})).unwrap();
    let problems: Vec<String> = r["coverage"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p[1].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        problems,
        vec![
            "{$nam} isn't in the line as written: the game can't fill it in",
            "the translation leaves out {$name}, which the game fills in",
        ]
    );
    let all = call_api(&mut app.world, "story.strings", json!({})).unwrap();
    assert_eq!(all["languages"][0]["lang"], json!("de"), "{all:#}");
}

/// The journal in the language chosen: a quest's name, its stage's entry and objective from
/// the table, its roles still filled in; changing the language sends the journal the quest
/// again.
#[test]
fn the_journal_is_shown_in_the_language_chosen() {
    let folder = Folder::new();
    folder.write(
        "quests/rat.quest",
        r#"{"id": "rat", "title": "A Rat in the Cellar", "summary": "A job.",
            "roles": [{"id": "keeper", "name": "Innkeeper", "optional": true}],
            "stages": [{"id": "job", "log": "The {keeper} has a job for me.",
                        "objectives": [{"text": "Ask the {keeper} for work", "done_when": "$asked"}]}]}"#,
    );
    let lock = crate::lines::lock_of;
    folder.write(
        "strings/de.csv",
        &format!(
            "id,text,lock\nquest:rat:title,Eine Ratte im Keller,{}\nquest:rat:job:log,Der {{keeper}} hat Arbeit für mich.,{}\nquest:rat:job:0,Den {{keeper}} nach Arbeit fragen,{}\n",
            lock("A Rat in the Cellar"),
            lock("The {keeper} has a job for me."),
            lock("Ask the {keeper} for work"),
        ),
    );
    let mut app = app_in(&folder.0);
    let added: std::sync::Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    {
        let added = added.clone();
        app.register_api("quest.add", "test", "{}", move |_, args| {
            added.lock().unwrap().push(args.clone());
            Ok(json!({}))
        });
    }
    app.world
        .spawn((Name::new("Innkeeper"), Transform::default()));
    app.update_n(2);
    call_api(&mut app.world, "story.quests", json!({"start": "rat"})).unwrap();
    app.update_n(2);
    let last = |added: &std::sync::Arc<std::sync::Mutex<Vec<Value>>>| {
        added.lock().unwrap().last().cloned().unwrap()
    };
    let q = last(&added);
    assert_eq!(q["title"], json!("A Rat in the Cellar"), "{q:#}");
    let n = added.lock().unwrap().len();
    call_api(&mut app.world, "story.language", json!({"lang": "de"})).unwrap();
    app.update_n(2);
    assert!(added.lock().unwrap().len() > n, "sent again");
    let q = last(&added);
    assert_eq!(q["title"], json!("Eine Ratte im Keller"), "{q:#}");
    assert_eq!(
        q["summary"],
        json!("Der Innkeeper hat Arbeit für mich."),
        "{q:#}"
    );
    assert_eq!(
        q["objectives"][0]["text"],
        json!("Den Innkeeper nach Arbeit fragen"),
        "{q:#}"
    );
}

// ------------------------------------------------------------------------------- mods

/// A mod's `dialogue/inn.yarn`: the greeting node rewritten (its own line, the rat's answer
/// changed), and a node of its own.
const KINDER_INN: &str = r#"title: Start
---
Innkeeper: Welcome back, {$name}. Your room is ready. #line:b0000001
-> Ask about the rat #line:a0000004
    Innkeeper: Gone. A cat moved in. #line:b0000002
-> Leave #line:a0000006
===
title: Rumours
---
Innkeeper: They say the ferry runs again. #line:b0000003
===
"#;

/// The lines a conversation says before its first choice (`node`: its start).
fn lines_of(app: &mut App, path: &str, node: Option<&str>) -> Vec<String> {
    let mut args = json!({"path": path, "headless": true});
    if let Some(n) = node {
        args["node"] = json!(n);
    }
    let id = call_api(&mut app.world, "story.start", args).unwrap_or_else(|e| panic!("{e}"))["id"]
        .as_u64()
        .unwrap();
    let now = story_last(app, id);
    call_api(&mut app.world, "story.stop", json!({"id": id})).ok();
    now["lines"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|l| l["text"].as_str().unwrap_or("").to_string())
        .collect()
}

/// A plugins folder with `load_order.txt` and each mod's story files (`mod/path`).
fn plugins(order: &str, files: &[(&str, &str)]) -> Folder {
    let p = Folder::new();
    p.write("load_order.txt", order);
    for (path, text) in files {
        p.write(path, text);
    }
    p
}

fn mods_status(app: &mut App, plugins: &Folder) -> Value {
    call_api(
        &mut app.world,
        "story.mods",
        json!({"plugins": plugins.0.display().to_string()}),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// A mod's story laid over the game's in load order: its node replaces the game's node of that
/// title and a node of its own is added, a file of its own joins the game's, and switched off in
/// the load order it's gone again.
#[test]
fn a_mod_changes_a_conversation_by_node_and_adds_its_own() {
    let folder = Folder::new();
    folder.write("dialogue/inn.yarn", INN_YARN);
    let mods = plugins(
        "# The mods, last loaded wins\nkinder_inn.json\n",
        &[
            ("kinder_inn.json", "[]"),
            ("kinder_inn/dialogue/inn.yarn", KINDER_INN),
            (
                "kinder_inn/dialogue/miller.yarn",
                "title: Start\n---\nMiller: Everyone owes me.\n-> Leave\n===\n",
            ),
        ],
    );
    let mut app = app_in(&folder.0);
    app.update_n(1);
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"name": "Ada", "debt": 1}}),
    )
    .unwrap();
    assert_eq!(
        lines_of(&mut app, "dialogue/inn", None),
        vec![
            "Welcome to the Drowned Lamp, Ada.",
            "You owe me 1 mark.",
            "The rat is still in the cellar."
        ],
        "no mods yet"
    );
    let r = mods_status(&mut app, &mods);
    assert_eq!(
        r["load_order"],
        json!([{"name": "kinder_inn", "on": true, "story": true,
                "dir": mods.0.join("kinder_inn").display().to_string()}]),
        "{r:#}"
    );
    let m = &r["mods"][0];
    assert_eq!(m["adds"], json!(["dialogue/miller.yarn"]), "{r:#}");
    assert_eq!(
        m["changes"],
        json!([
            {"file": "dialogue/inn.yarn", "key": "Start", "kind": "changes"},
            {"file": "dialogue/inn.yarn", "key": "Rumours", "kind": "adds"},
        ]),
        "{r:#}"
    );
    assert_eq!(r["conflicts"], json!([]));
    assert_eq!(
        lines_of(&mut app, "dialogue/inn", None),
        vec!["Welcome back, Ada. Your room is ready."]
    );
    assert_eq!(
        lines_of(&mut app, "dialogue/inn", Some("Rumours")),
        vec!["They say the ferry runs again."]
    );
    assert_eq!(
        lines_of(&mut app, "dialogue/miller", None),
        vec!["Everyone owes me."]
    );
    assert_eq!(
        crate::story::find_files(&folder.0, "dialogue", "yarn"),
        vec!["dialogue/inn.yarn", "dialogue/miller.yarn"]
    );
    // The line table reads the mod's lines too.
    let (rows, problems) = crate::lines::line_table(&folder.0, None);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(rows.iter().any(|r| r.id == "b0000003"));
    // Switched off in the load order: the game's own again, without asking.
    mods.write("load_order.txt", "# kinder_inn.json\n");
    app.update_n(30);
    assert_eq!(
        lines_of(&mut app, "dialogue/inn", None)[0],
        "Welcome to the Drowned Lamp, Ada."
    );
    assert_eq!(
        crate::story::find_files(&folder.0, "dialogue", "yarn"),
        vec!["dialogue/inn.yarn"]
    );
    let r = mods_status(&mut app, &mods);
    assert_eq!(r["load_order"][0]["on"], json!(false), "{r:#}");
    assert_eq!(r["mods"], json!([]), "{r:#}");
    assert!(errors(&mut app).is_empty(), "{:?}", errors(&mut app));
}

/// A mod changes a quest field by field and its stages by id (one changed, one added); a later
/// mod takes the added stage out again, so the report names the winner and the one overridden.
#[test]
fn a_mods_quest_changes_merge_by_field_and_stage() {
    let folder = Folder::new();
    folder.write("quests/errand.quest", REPORT_QUEST);
    let mods = plugins(
        "longer_errand.json\n# short_errand.json\n",
        &[
            (
                "longer_errand/quests/errand.quest",
                r#"{"title": "A Longer Errand", "stages": [
                {"id": "a", "next": [{"to": "c", "when": "$went"}]},
                {"id": "c", "next": [{"to": "b", "when": "$back"}],
                 "objectives": [{"text": "Come back", "done_when": "$back"}]}
            ]}"#,
            ),
            (
                "short_errand/quests/errand.quest",
                r#"{"stages": [{"id": "c", "delete": true},
                           {"id": "a", "next": [{"to": "b", "when": "$went"}]}]}"#,
            ),
        ],
    );
    let mut app = app_in(&folder.0);
    app.update_n(1);
    let r = mods_status(&mut app, &mods);
    app.update_n(20);
    let def = |app: &App| {
        let book = app.world.resource::<crate::story::QuestBook>();
        assert!(book.problems.is_empty(), "{:?}", book.problems);
        book.def("errand").unwrap().clone()
    };
    let d = def(&app);
    assert_eq!(d.title, "A Longer Errand");
    assert_eq!(
        d.stages.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["a", "b", "c"]
    );
    assert_eq!(
        d.stages[0].objectives[0].text, "Go",
        "a field it didn't change is kept"
    );
    assert_eq!(d.stages[0].next[0].to, vec!["c"]);
    assert_eq!(
        r["mods"][0]["changes"],
        json!([
            {"file": "quests/errand.quest", "key": "stages.a.next", "kind": "changes"},
            {"file": "quests/errand.quest", "key": "stages.c", "kind": "adds"},
            {"file": "quests/errand.quest", "key": "title", "kind": "changes"},
        ]),
        "{r:#}"
    );
    // The second mod on: the stage it takes out is gone, and its change wins.
    mods.write("load_order.txt", "longer_errand.json\nshort_errand.json\n");
    let r = mods_status(&mut app, &mods);
    app.update_n(20);
    let d = def(&app);
    assert_eq!(
        d.stages.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    assert_eq!(d.stages[0].next[0].to, vec!["b"]);
    assert_eq!(
        r["mods"][1]["changes"],
        json!([
            {"file": "quests/errand.quest", "key": "stages.c", "kind": "deletes"},
            {"file": "quests/errand.quest", "key": "stages.a.next", "kind": "reverts"},
        ]),
        "{r:#}"
    );
    assert_eq!(
        r["conflicts"],
        json!([
            {"file": "quests/errand.quest", "key": "stages.a.next",
             "winner": "short_errand", "overridden": ["longer_errand"]},
            {"file": "quests/errand.quest", "key": "stages.c",
             "winner": "short_errand", "overridden": ["longer_errand"]},
        ]),
        "{r:#}"
    );
}

/// Two mods changing one node: the last loaded wins and the other is named as overridden; a
/// mod whose node is the same as what it replaces is "same" (and no conflict), and one that puts
/// back the game's own after others changed it is "reverts" (Oblivion's unclean edits).
#[test]
fn mods_changing_one_node_name_the_winner_and_the_same_and_the_reverted() {
    let folder = Folder::new();
    folder.write("dialogue/inn.yarn", INN_YARN);
    let greet = |line: &str| format!("title: Start\n---\nInnkeeper: {line}\n===\n");
    let mods = plugins(
        "a.json\nb.json\nsame.json\nback.json\n",
        &[
            ("a/dialogue/inn.yarn", &greet("From a.")),
            ("b/dialogue/inn.yarn", &greet("From b.")),
            // The same as b's, spaced differently.
            (
                "same/dialogue/inn.yarn",
                "title: Start\n---\n  Innkeeper: From b.\n\n===\n",
            ),
            ("back/dialogue/inn.yarn", INN_YARN),
        ],
    );
    let mut app = app_in(&folder.0);
    app.update_n(1);
    let r = mods_status(&mut app, &mods);
    let kinds: Vec<Value> = r["mods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| json!([m["name"], m["changes"][0]["kind"]]))
        .collect();
    assert_eq!(
        kinds,
        vec![
            json!(["a", "changes"]),
            json!(["b", "changes"]),
            json!(["same", "same"]),
            json!(["back", "reverts"]),
        ],
        "{r:#}"
    );
    assert_eq!(
        r["conflicts"],
        json!([{"file": "dialogue/inn.yarn", "key": "Start",
                "winner": "back", "overridden": ["a", "b"]}]),
        "{r:#}"
    );
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"name": "Ada", "debt": 2}}),
    )
    .unwrap();
    assert_eq!(
        lines_of(&mut app, "dialogue/inn", None)[0],
        "Welcome to the Drowned Lamp, Ada."
    );
}

/// A mod's translation rows change the table by line id: the conversation shows them, and
/// writing the game's table keeps the game's own rows.
#[test]
fn a_mods_translation_rows_change_the_table_by_line_id() {
    use crate::translate::{load_rows, read_table, table_csv};
    let folder = Folder::new();
    folder.write("dialogue/inn.yarn", INN_YARN);
    folder.write("strings/de.csv", &inn_german());
    let mut row = read_table(&inn_german())
        .unwrap()
        .into_iter()
        .find(|r| r.id == "a0000003")
        .unwrap();
    row.text = "Die Ratte ist noch im Keller.".into();
    let mods = plugins(
        "german_fix.json\n",
        &[("german_fix/strings/de.csv", &table_csv(&[row]))],
    );
    let mut app = app_in(&folder.0);
    app.update_n(1);
    let r = mods_status(&mut app, &mods);
    assert_eq!(
        r["mods"][0]["changes"],
        json!([{"file": "strings/de.csv", "key": "a0000003", "kind": "changes"}]),
        "{r:#}"
    );
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"name": "Ada", "debt": 1}}),
    )
    .unwrap();
    call_api(&mut app.world, "story.language", json!({"lang": "de"})).unwrap();
    app.update_n(2);
    assert_eq!(
        lines_of(&mut app, "dialogue/inn", None)[2],
        "Die Ratte ist noch im Keller."
    );
    assert_eq!(load_rows(&folder.0, "de").unwrap().len(), 6);
    call_api(
        &mut app.world,
        "story.strings",
        json!({"lang": "de", "write": true}),
    )
    .unwrap();
    let own = std::fs::read_to_string(folder.0.join("strings/de.csv")).unwrap();
    assert!(own.contains("Die Ratte ist im Keller."), "{own}");
    assert!(!own.contains("noch"), "{own}");
}

/// The merges themselves: a `mod: delete` node, places by id from a bare list, a broken mod
/// file reported and skipped, anything else replaced whole.
#[test]
fn story_files_merge_by_what_they_hold() {
    use crate::mods::merge;
    let game = |t: &str| ("game".to_string(), t.to_string());
    let m = |n: &str, t: &str| (n.to_string(), t.to_string());
    let y = merge(
        "dialogue/x.yarn",
        &[
            game("title: A\n---\nX: a\n===\ntitle: B\n---\nX: b\n==="),
            m(
                "cut",
                "title: A\nmod: delete\n---\n===\ntitle: C\n---\nX: c\n===\n",
            ),
        ],
    );
    assert_eq!(
        y.text,
        "title: B\n---\nX: b\n===\n\ntitle: C\n---\nX: c\n===\n"
    );
    assert_eq!(
        y.changes
            .iter()
            .map(|c| (c.key.as_str(), c.kind))
            .collect::<Vec<_>>(),
        vec![("A", "deletes"), ("C", "adds")]
    );
    // A node group: the node of that title and condition is the one replaced; the file's tags
    // and comments before it stay.
    let g = merge(
        "dialogue/g.yarn",
        &[
            game(
                "// Greetings\n#status:stand_in\n\ntitle: Hi\nwhen: $a\n---\nX: a\n===\n\n\
                 title: Hi\nwhen: $b\n---\nX: b\n===\n",
            ),
            m(
                "kind",
                "#status:final\ntitle: Hi\nwhen:  $b\n---\nX: hello\n===\n",
            ),
        ],
    );
    assert_eq!(
        g.text,
        "// Greetings\n#status:stand_in\n\ntitle: Hi\nwhen: $a\n---\nX: a\n===\n\n\
         title: Hi\nwhen:  $b\n---\nX: hello\n===\n"
    );
    assert_eq!(g.changes[0].key, "Hi when $b");
    let p = merge(
        "places/town.places",
        &[
            game("// the town\n[{\"id\": \"well\", \"name\": \"the well\", \"radius\": 2}]"),
            m(
                "wells",
                r#"{"places": [{"id": "well", "radius": 4}, {"id": "pump", "name": "the pump"}]}"#,
            ),
            m("broken", "{ not json"),
        ],
    );
    let v: Value = serde_json::from_str(&p.text).unwrap();
    assert_eq!(
        v,
        json!({"places": [{"id": "well", "name": "the well", "radius": 4},
                          {"id": "pump", "name": "the pump"}]})
    );
    assert_eq!(p.errors.len(), 1);
    assert!(
        p.errors[0].starts_with("broken: places/town.places:"),
        "{:?}",
        p.errors
    );
    let s = merge("scripts/a.luau", &[game("return 1"), m("x", "return 2")]);
    assert_eq!(s.text, "return 2");
    assert_eq!(s.changes[0].kind, "changes");
}

// ------------------------------------------------------------------ cameras kept to the room

/// A world of solid boxes for the physics queries (the script tests have no physics backend):
/// each box is an entity and its corners.
struct Boxes(Vec<(Entity, DVec3, DVec3)>);

/// Where along a ray from `o` (direction `d`) it enters the box `lo`..`hi` (0 inside it).
fn ray_box(o: DVec3, d: DVec3, lo: DVec3, hi: DVec3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0_f64, f64::MAX);
    for i in 0..3 {
        if d[i].abs() < 1e-12 {
            if o[i] < lo[i] || o[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[i] - o[i]) / d[i], (hi[i] - o[i]) / d[i]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

impl Boxes {
    fn first(&self, o: DVec3, d: Vec3, max: f32, f: &QueryFilter, grow: f64) -> Option<Hit> {
        self.0
            .iter()
            .filter(|(e, _, _)| !f.exclude.contains(e))
            .filter_map(|(e, lo, hi)| {
                let g = DVec3::splat(grow);
                let t = ray_box(o, d.as_dvec3(), *lo - g, *hi + g)?;
                (t <= f64::from(max)).then_some((*e, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, t)| Hit {
                entity,
                point: o + d.as_dvec3() * t,
                normal: Vec3::Y,
                distance: t as f32,
                surface: engine_world::SurfaceId::DEFAULT,
            })
    }
}

impl PhysicsQuery for Boxes {
    fn raycast(&self, o: DVec3, d: Vec3, max: f32, f: &QueryFilter) -> Option<Hit> {
        self.first(o, d, max, f, 0.0)
    }
    fn shapecast(
        &self,
        shape: &ColliderShape,
        o: DVec3,
        _: Quat,
        d: Vec3,
        max: f32,
        f: &QueryFilter,
    ) -> Option<Hit> {
        let r = match shape {
            ColliderShape::Sphere { radius } => f64::from(*radius),
            _ => 0.0,
        };
        self.first(o, d, max, f, r)
    }
    fn overlap(&self, _: &ColliderShape, _: DVec3, _: Quat, _: &QueryFilter, _: &mut Vec<Entity>) {}
    fn closest_point(&self, p: DVec3, max: f32, f: &QueryFilter) -> Option<Hit> {
        self.0
            .iter()
            .filter(|(e, _, _)| !f.exclude.contains(e))
            .map(|(e, lo, hi)| {
                let out = (*lo - p).max(p - *hi).max(DVec3::ZERO).length();
                let depth = (p - *lo).min(*hi - p).min_element();
                (*e, if out > 0.0 { out } else { -depth })
            })
            .filter(|(_, d)| *d <= f64::from(max))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, d)| Hit {
                entity,
                point: p,
                normal: Vec3::Y,
                distance: d as f32,
                surface: engine_world::SurfaceId::DEFAULT,
            })
    }
}

use engine_world::physics::{ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter};

/// The common room of [`walled_room`]: 6.4 m by 4.4 m, 2.8 m to its ceiling.
const COMMON_LO: DVec3 = DVec3::new(-2.2, 0.0, -2.2);
const COMMON_HI: DVec3 = DVec3::new(4.2, 2.8, 2.2);

/// A roofed room ("inn.common", [`COMMON_LO`]..[`COMMON_HI`]) with solid walls, floor and
/// ceiling round it 0.3 m thick, a bar in the middle (1.1 m high) and a house next door with
/// a room but no colliders: in the world's `Indoors` and its physics queries.
fn walled_room(world: &mut World) -> Vec<(Entity, DVec3, DVec3)> {
    use bevy_ecs::system::RunSystemOnce;
    use engine_world::interior::{Room, RoomBox, gather_indoors_system};
    let (lo, hi, t) = (COMMON_LO, COMMON_HI, 0.3);
    let slabs = [
        (
            DVec3::new(lo.x - t, lo.y - t, lo.z - t),
            DVec3::new(lo.x, hi.y + t, hi.z + t),
        ),
        (
            DVec3::new(hi.x, lo.y - t, lo.z - t),
            DVec3::new(hi.x + t, hi.y + t, hi.z + t),
        ),
        (
            DVec3::new(lo.x, lo.y - t, lo.z - t),
            DVec3::new(hi.x, hi.y + t, lo.z),
        ),
        (
            DVec3::new(lo.x, lo.y - t, hi.z),
            DVec3::new(hi.x, hi.y + t, hi.z + t),
        ),
        (
            DVec3::new(lo.x, lo.y - t, lo.z),
            DVec3::new(hi.x, lo.y, hi.z),
        ),
        (
            DVec3::new(lo.x, hi.y, lo.z),
            DVec3::new(hi.x, hi.y + t, hi.z),
        ),
        (DVec3::new(0.9, 0.0, -0.6), DVec3::new(1.6, 1.1, 0.6)),
    ];
    let boxes: Vec<(Entity, DVec3, DVec3)> = slabs
        .iter()
        .enumerate()
        .map(|(i, (a, b))| (world.spawn(Name::new(format!("Slab {i}"))).id(), *a, *b))
        .collect();
    world.insert_resource(PhysicsQueries(Arc::new(Boxes(boxes.clone()))));
    for (name, c, h) in [
        ("inn.common", (lo + hi) * 0.5, (hi - lo) * 0.5),
        (
            "smithy",
            DVec3::new(1.0, 1.5, 9.0),
            DVec3::new(3.0, 1.5, 2.0),
        ),
    ] {
        world.spawn((
            Transform::default(),
            GlobalTransform::default(),
            Room {
                name: name.into(),
                boxes: vec![RoomBox {
                    center: c.as_vec3(),
                    half_extents: h.as_vec3(),
                }],
                ..Default::default()
            },
        ));
    }
    world.init_resource::<engine_world::Indoors>();
    world.init_resource::<engine_world::FocusPoints>();
    world.run_system_once(gather_indoors_system).unwrap();
    boxes
}

/// Inside the common room, as far in from its walls, floor and ceiling as a camera is kept.
fn kept_in_common(p: DVec3) -> bool {
    use crate::camera_fit::{FLOOR_M, SIDE_M, TOP_M};
    let e = 1e-6;
    p.x >= COMMON_LO.x + SIDE_M - e
        && p.x <= COMMON_HI.x - SIDE_M + e
        && p.z >= COMMON_LO.z + SIDE_M - e
        && p.z <= COMMON_HI.z - SIDE_M + e
        && p.y >= COMMON_LO.y + FLOOR_M - e
        && p.y <= COMMON_HI.y - TOP_M + e
}

/// A camera is kept in its subject's room, in from its walls and under its ceiling; in front of
/// a wall between; in front of the bar it begins against; out of a room with no walls to stop
/// it; left alone where nothing is in the way; and too near its subject, it doesn't fit.
#[test]
fn a_camera_is_kept_in_the_room_and_in_front_of_walls() {
    use crate::camera_fit::{CLEAR_M, MIN_ARM_M, PROBE_M, fit};
    let mut world = World::new();
    let slabs = walled_room(&mut world);
    let head = DVec3::new(-0.5, 1.5, 0.0);
    // Where nothing is in the way: as wanted.
    let open = fit(&world, head, DVec3::new(-0.6, 1.7, -1.5), &[]);
    assert_eq!(open.from, DVec3::new(-0.6, 1.7, -1.5));
    assert!(
        open.fits && open.pulled == 0.0 && open.room == "inn.common",
        "{open:?}"
    );
    // Out through the wall and up through the roof: back in the room.
    for want in [
        DVec3::new(-1.0, 1.7, 6.0),
        DVec3::new(-6.0, 1.7, 0.0),
        DVec3::new(-1.0, 6.0, -1.0),
        DVec3::new(9.0, 4.0, -5.0),
    ] {
        let f = fit(&world, head, want, &[]);
        assert!(kept_in_common(f.from), "{want} -> {f:?}");
        assert!(f.fits && f.pulled > 0.0, "{want} -> {f:?}");
    }
    // Through the bar from beside it: in front of the bar, the ball's width off it.
    let f = fit(
        &world,
        DVec3::new(0.0, 0.9, 0.0),
        DVec3::new(3.5, 0.9, 0.0),
        &[],
    );
    assert!(f.from.x <= 0.9 - PROBE_M + 1e-6, "{f:?}");
    // Over it: skims its top.
    let f = fit(
        &world,
        DVec3::new(0.0, 1.5, 0.0),
        DVec3::new(3.5, 1.0, 0.0),
        &[],
    );
    assert!(f.from.x > 0.9 && f.from.y >= 1.1 + PROBE_M - 0.03, "{f:?}");
    // Beginning against the bar (a two-shot's middle just over it): a ray instead, which
    // passes over it, and the ball's width short of what it hits.
    let f = fit(
        &world,
        DVec3::new(1.2, 1.25, 0.0),
        DVec3::new(1.2, 1.25, -1.6),
        &[],
    );
    assert!(f.fits && f.pulled == 0.0, "{f:?}");
    let f = fit(
        &world,
        DVec3::new(1.2, 1.25, 0.0),
        DVec3::new(1.2, 0.2, 0.0),
        &[],
    );
    assert!(!f.fits, "into the bar: {f:?}");
    // Outdoors, toward the house next door that has no colliders: stopped before its room.
    let yard = DVec3::new(1.0, 1.5, 5.0);
    let f = fit(&world, yard, DVec3::new(1.0, 1.7, 10.0), &[]);
    assert!(f.from.z < 7.0 - 0.3 && f.room.is_empty(), "{f:?}");
    // Too near its subject (pressed against a wall behind them): doesn't fit, but is the
    // nearest place, in the room.
    let f = fit(
        &world,
        DVec3::new(-1.9, 1.5, 0.0),
        DVec3::new(-4.0, 1.5, 0.0),
        &[],
    );
    assert!(!f.fits && kept_in_common(f.from), "{f:?}");
    assert!(
        f.from.distance(DVec3::new(-1.9, 1.5, 0.0)) < MIN_ARM_M,
        "{f:?}"
    );
    // Every place a fit gives that fits is clear of every slab.
    for want in [DVec3::new(3.0, 2.0, 1.5), DVec3::new(-3.0, 0.1, -3.0)] {
        let f = fit(&world, head, want, &[]);
        let near = slabs
            .iter()
            .map(|(_, lo, hi)| (*lo - f.from).max(f.from - *hi).max(DVec3::ZERO).length())
            .fold(f64::MAX, f64::min);
        assert!(
            !f.fits || near >= CLEAR_M,
            "{want} -> {f:?} ({near} m from a slab)"
        );
    }
}

const ROOM_JOB: &str = r#"{
  "id": "job",
  "title": "Job",
  "roles": [{ "id": "keeper", "tag": "innkeeper" }],
  "stages": [
    { "id": "ask", "objectives": [{ "text": "Ask {keeper} for work", "at": "@keeper", "done_when": "$job_taken" }],
      "next": [{ "to": "done" }] },
    { "id": "done", "complete": true }
  ]
}"#;

/// A conversation filmed in a small walled room (the RPG's common room, where the film's camera
/// looked down at the bar and the grey coats' at the roof): every shot the director takes, and
/// every frame the camera follows, is in the room, in from its walls and under its ceiling,
/// clear of the walls and the bar; the conversation is still filmed over the shoulder and in a
/// two-shot. The two are capsule stand-ins, centred on their positions: the player glides over
/// to her with their feet on the floor (they sank to the waist, a glide taking where feet go
/// for where the body's middle goes).
#[test]
fn a_conversation_in_a_small_room_is_filmed_from_inside_it() {
    use engine_render::{MeshRenderer, Shape, StandardMaterial};
    let body = || {
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::default(),
        )
    };
    let folder = Folder::new();
    folder.write("quests/job.quest", ROOM_JOB);
    folder.write(
        "dialogue/shared/talk.yarn",
        &CHORES_TALK.replace("quest_stage(\"chores\")", "quest_stage(\"job\")"),
    );
    let mut app = app_in(&folder.0);
    let slabs = walled_room(&mut app.world);
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(-1.5, 0.9, 0.0),
            engine_world::Interactor,
            body(),
        ))
        .id();
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(2.6, 0.9, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
        body(),
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.film",
        json!({"inline": {"title": "In the common room", "parts": [{"quest": "job"}],
                          "director": {"min_shot": 1.0}}}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let clear_of_slabs = |p: DVec3| {
        slabs
            .iter()
            .all(|(_, lo, hi)| (*lo - p).max(p - *hi).max(DVec3::ZERO).length() >= 0.1)
    };
    let mut frames = 0;
    let mut walked = 0.0_f64;
    for _ in 0..60 * 60 {
        app.update_n(1);
        let feet = crate::quest_world::feet_of(&app.world, player).unwrap();
        assert!(feet.y.abs() < 0.02, "the player's feet at {feet}");
        walked = walked.max(feet.x + 1.5);
        let f = app.world.resource::<crate::film::Filming>();
        if let Some(s) = f.shot_now() {
            frames += 1;
            let at = DVec3::from_array(s.from);
            assert!(
                kept_in_common(at) && clear_of_slabs(at),
                "the camera left the room at {:.1}: {s:?}",
                f.clock
            );
        }
        if f.ended {
            break;
        }
    }
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    assert_eq!(s["ended"], json!(true), "{}", crate::film::text(&s));
    assert!(s["failure"].is_null(), "{}", crate::film::text(&s));
    assert_eq!(quest(&mut app, "job")["state"], "completed");
    assert!(frames > 30, "filmed {frames} frames");
    assert!(walked > 1.0, "the player walked over to her ({walked} m)");
    let shots = s["shots"].as_array().unwrap();
    for shot in shots {
        let from: [f64; 3] = serde_json::from_value(shot["from"].clone()).unwrap();
        assert!(kept_in_common(DVec3::from_array(from)), "{shot:#}");
        assert_eq!(shot["room"], "inn.common", "{shot:#}");
    }
    let two_shot = shots.iter().any(|x| x["idiom"] == "talk" && x["who"] == "");
    let over_shoulder = shots.iter().any(|x| x["idiom"] == "talk" && x["who"] != "");
    assert!(two_shot && over_shoulder, "{shots:#?}");
    // Nothing fitting was ever only the nearest place.
    assert!(
        !s["log"].to_string().contains("no place fits the camera"),
        "{}",
        crate::film::text(&s)
    );
}

/// The cellar under the common room of [`two_floors`]: 2.4 m to the common room's floor.
const CELLAR_LO: DVec3 = DVec3::new(-2.2, -2.7, -2.2);
const CELLAR_HI: DVec3 = DVec3::new(4.2, -0.3, 2.2);

/// Roofed rooms (name, inside's low and high corners) with solid walls, floor and ceiling round
/// each 0.3 m thick: in the world's `Indoors` and its physics queries.
fn boxed_rooms(world: &mut World, rooms: &[(&str, DVec3, DVec3)]) -> Vec<(Entity, DVec3, DVec3)> {
    use bevy_ecs::system::RunSystemOnce;
    use engine_world::interior::{Room, RoomBox, gather_indoors_system};
    let t = 0.3;
    let mut slabs = Vec::new();
    for (_, lo, hi) in rooms {
        let (lo, hi) = (*lo, *hi);
        slabs.extend([
            (
                DVec3::new(lo.x - t, lo.y - t, lo.z - t),
                DVec3::new(lo.x, hi.y + t, hi.z + t),
            ),
            (
                DVec3::new(hi.x, lo.y - t, lo.z - t),
                DVec3::new(hi.x + t, hi.y + t, hi.z + t),
            ),
            (
                DVec3::new(lo.x, lo.y - t, lo.z - t),
                DVec3::new(hi.x, hi.y + t, lo.z),
            ),
            (
                DVec3::new(lo.x, lo.y - t, hi.z),
                DVec3::new(hi.x, hi.y + t, hi.z + t),
            ),
            (
                DVec3::new(lo.x, lo.y - t, lo.z),
                DVec3::new(hi.x, lo.y, hi.z),
            ),
            (
                DVec3::new(lo.x, hi.y, lo.z),
                DVec3::new(hi.x, hi.y + t, hi.z),
            ),
        ]);
    }
    let boxes: Vec<(Entity, DVec3, DVec3)> = slabs
        .iter()
        .enumerate()
        .map(|(i, (a, b))| (world.spawn(Name::new(format!("Slab {i}"))).id(), *a, *b))
        .collect();
    world.insert_resource(PhysicsQueries(Arc::new(Boxes(boxes.clone()))));
    for (name, lo, hi) in rooms {
        world.spawn((
            Transform::default(),
            GlobalTransform::default(),
            Room {
                name: (*name).into(),
                boxes: vec![RoomBox {
                    center: ((*lo + *hi) * 0.5).as_vec3(),
                    half_extents: ((*hi - *lo) * 0.5).as_vec3(),
                }],
                ..Default::default()
            },
        ));
    }
    world.init_resource::<engine_world::Indoors>();
    world.init_resource::<engine_world::FocusPoints>();
    world.run_system_once(gather_indoors_system).unwrap();
    boxes
}

/// The common room ([`COMMON_LO`]) over its cellar ([`CELLAR_LO`]), "inn.common" and
/// "inn.cellar", walled.
fn two_floors(world: &mut World) -> Vec<(Entity, DVec3, DVec3)> {
    boxed_rooms(
        world,
        &[
            ("inn.common", COMMON_LO, COMMON_HI),
            ("inn.cellar", CELLAR_LO, CELLAR_HI),
        ],
    )
}

/// `p` is inside the box `lo..hi`, as far in from its walls, floor and ceiling as a camera is
/// kept.
fn kept_in(p: DVec3, lo: DVec3, hi: DVec3) -> bool {
    use crate::camera_fit::{FLOOR_M, SIDE_M, TOP_M};
    let e = 1e-6;
    p.x >= lo.x + SIDE_M - e
        && p.x <= hi.x - SIDE_M + e
        && p.z >= lo.z + SIDE_M - e
        && p.z <= hi.z - SIDE_M + e
        && p.y >= lo.y + FLOOR_M - e
        && p.y <= hi.y - TOP_M + e
}

/// A capsule stand-in, as the editor's (centred on its position, 0.9 m over its feet).
fn stand_in() -> engine_render::MeshRenderer {
    engine_render::MeshRenderer::new(
        engine_render::Shape::Capsule {
            radius: 0.3,
            height: 1.2,
            segments: 0,
        },
        engine_render::StandardMaterial::default(),
    )
}

const STAIRS_YARN: &str = "title: Stairs
---
_: Is it dead? I heard the casks go over.
Player: Dead. Big as a cat, and twice as rude.
_: Then bring it up here, and mind the third step. It gives.
Player: Hold the lamp over the hole, would you?
_: There. Slowly now.
Player: Coming up.
===
";

/// A scene played between two floors (the RPG's film had the player in the cellar under the
/// bar while the innkeeper spoke, and its two-shot's camera stood where it looked): each of the
/// two is filmed alone, in their own room, as they speak, seen from the other's side of the
/// floor (she from below, the player from above); never both in one shot, never over a
/// shoulder through the floor; every camera has a place that fits; the shot list says how each
/// was taken, its lens, what it was kept in sight of and where the player's feet were.
#[test]
fn a_conversation_between_two_floors_is_filmed_one_at_a_time() {
    let folder = Folder::new();
    folder.write("dialogue/shared/stairs.yarn", STAIRS_YARN);
    let mut app = app_in(&folder.0);
    two_floors(&mut app.world);
    // The player at the foot of the cellar steps, she in the common room over them.
    app.world.spawn((
        Name::new("Player"),
        Transform::from_xyz(-1.0, CELLAR_LO.y + 0.9, 0.0),
        engine_world::Interactor,
        stand_in(),
    ));
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(1.5, 0.9, 0.5),
        stand_in(),
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.film",
        json!({"watch": true, "director": {"min_shot": 1.0}}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    call_api(
        &mut app.world,
        "story.scene",
        json!({"path": "dialogue/shared/stairs", "node": "Stairs", "owner": "Keeper"}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let in_room = |who: &str, from: DVec3| {
        if who == "Keeper" || who.is_empty() {
            kept_in(from, COMMON_LO, COMMON_HI)
        } else {
            kept_in(from, CELLAR_LO, CELLAR_HI)
        }
    };
    for _ in 0..60 * 40 {
        app.update_n(1);
        let f = app.world.resource::<crate::film::Filming>();
        if let Some(s) = f.shot_now()
            && matches!(s.idiom, "talk" | "scene")
        {
            assert!(
                in_room(&s.who, DVec3::from_array(s.from)),
                "the camera on {:?} left their room at {:.1}: {s:?}",
                s.who,
                f.clock
            );
        }
        let talking = app
            .world
            .get_resource::<crate::story::StoryRuns>()
            .is_some_and(|r| r.current().is_some());
        if !talking && f.clock > 3.0 {
            break;
        }
    }
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    let shots: Vec<&Value> = s["shots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["idiom"] == "scene")
        .collect();
    assert!(shots.len() >= 4, "{}", crate::film::text(&s));
    let mut whom = std::collections::HashSet::new();
    for shot in &shots {
        // Never both in the shot, nor over a shoulder: each alone.
        assert_eq!(shot["take"], "single", "{shot:#}");
        assert_eq!(shot["fits"], true, "{shot:#}");
        let who = shot["who"].as_str().unwrap();
        let room = if who == "Keeper" || who.is_empty() {
            "inn.common"
        } else {
            "inn.cellar"
        };
        assert_eq!(shot["room"], room, "{shot:#}");
        let from = DVec3::from_array(serde_json::from_value(shot["from"].clone()).unwrap());
        let at = DVec3::from_array(serde_json::from_value(shot["at"].clone()).unwrap());
        assert!(from.distance(at) > 1.0, "{shot:#}");
        // Seen the way the other sees them: she from below, the player from above.
        if room == "inn.common" {
            assert!(from.y < at.y - 0.3, "from below: {shot:#}");
        } else {
            assert!(from.y > at.y + 0.3, "from above: {shot:#}");
        }
        let feet: [f64; 3] = serde_json::from_value(shot["feet"].clone()).unwrap();
        assert!((feet[1] - CELLAR_LO.y).abs() < 0.05, "{shot:#}");
        let anchor: [f64; 3] = serde_json::from_value(shot["anchor"].clone()).unwrap();
        assert!(
            in_room(who, DVec3::from_array(anchor) - DVec3::Y * 0.3),
            "{shot:#}"
        );
        assert!(
            shot["why"].as_str().unwrap().contains("two floors"),
            "{shot:#}"
        );
        let fov = shot["fov"].as_f64().unwrap();
        assert!((45.0..=crate::film::WIDEST_FOV).contains(&fov), "{shot:#}");
        whom.insert(room);
    }
    assert_eq!(whom.len(), 2, "both filmed: {shots:#?}");
    let text = crate::film::text(&s);
    assert!(text.contains("on two floors"), "{text}");
    assert!(!text.contains("no place fits the camera"), "{text}");
}

/// A closet, 2 m by 2 m, 2.4 m high.
const CLOSET_LO: DVec3 = DVec3::new(-1.0, 0.0, -1.0);
const CLOSET_HI: DVec3 = DVec3::new(1.0, 2.4, 1.0);

/// A conversation in a closet, where a two-shot's camera has nowhere to stand a metre from
/// the two: it is taken another way that fits (over the shoulder, or of her alone), never only
/// the nearest place; a camera moved in by the walls takes a wider lens, no wider than
/// [`crate::film::WIDEST_FOV`].
#[test]
fn a_conversation_with_no_room_for_a_two_shot_is_taken_another_way() {
    let folder = Folder::new();
    folder.write("dialogue/shared/stairs.yarn", STAIRS_YARN);
    let mut app = app_in(&folder.0);
    boxed_rooms(&mut app.world, &[("inn.closet", CLOSET_LO, CLOSET_HI)]);
    app.world.spawn((
        Name::new("Player"),
        Transform::from_xyz(-0.6, 0.9, 0.0),
        engine_world::Interactor,
        stand_in(),
    ));
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(0.6, 0.9, 0.0),
        stand_in(),
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.film",
        json!({"watch": true, "director": {"min_shot": 1.0}}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    call_api(
        &mut app.world,
        "story.scene",
        json!({"path": "dialogue/shared/stairs", "node": "Stairs", "owner": "Keeper"}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..60 * 40 {
        app.update_n(1);
        let f = app.world.resource::<crate::film::Filming>();
        if let Some(s) = f.shot_now() {
            assert!(
                kept_in(DVec3::from_array(s.from), CLOSET_LO, CLOSET_HI),
                "{s:?}"
            );
            assert!(s.fov <= crate::film::WIDEST_FOV + 1e-6, "{s:?}");
        }
        let talking = app
            .world
            .get_resource::<crate::story::StoryRuns>()
            .is_some_and(|r| r.current().is_some());
        if !talking && f.clock > 3.0 {
            break;
        }
    }
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    let text = crate::film::text(&s);
    let shots = s["shots"].as_array().unwrap();
    let opening = shots
        .iter()
        .find(|x| x["idiom"] == "scene" && x["who"] == "")
        .unwrap_or_else(|| panic!("{text}"));
    assert_ne!(opening["take"], "asked", "{opening:#}");
    assert_eq!(opening["fits"], true, "{opening:#}");
    assert!(
        shots.iter().all(|x| x["fits"] == true),
        "{shots:#?}\n{text}"
    );
    assert!(
        shots.iter().any(|x| x["fov"].as_f64().unwrap() > 50.0),
        "a wider lens somewhere: {shots:#?}"
    );
    assert!(!text.contains("no place fits the camera"), "{text}");
}

/// The lens a camera moved in takes: as wide as keeps its subject's size, up to the widest.
#[test]
fn a_camera_moved_in_takes_a_wider_lens() {
    use crate::film::{WIDEST_FOV, lens_for};
    assert_eq!(lens_for(45.0, 4.0, 4.0), 45.0);
    assert_eq!(lens_for(45.0, 4.0, 5.0), 45.0);
    let l = lens_for(45.0, 4.0, 3.0);
    let half = |deg: f64| (deg.to_radians() * 0.5).tan();
    assert!((3.0 * half(l) - 4.0 * half(45.0)).abs() < 1e-9, "{l}");
    assert_eq!(lens_for(45.0, 4.0, 1.0), WIDEST_FOV);
}

/// The composer turns a camera to put people where they go in the frame (research §46): two
/// people each on a third, eyes on the upper third, from as far off as the toric space says;
/// someone facing across the frame on the third away from where they look; and a camera that
/// can't put them all where asked says how far off they are.
#[test]
fn a_shot_puts_its_people_on_the_thirds() {
    use crate::film::{ASPECT, Across, Mark, THIRD, compose};
    let fov: f64 = 45.0;
    let tx = (fov.to_radians() * 0.5).tan() * ASPECT;
    let eyes = |x: f64| DVec3::new(x, 1.6, 0.0);
    let mark = |at: DVec3, x: Across| Mark {
        what: "eyes".into(),
        at,
        x,
        y: THIRD,
        weight: 1.0,
    };
    // Two 1.4 m apart, seen from as far off as puts them on the thirds.
    let reach = 0.7 / (tx * THIRD).atan().tan();
    let from = DVec3::new(0.3, 1.75, reach);
    let marks = [
        mark(eyes(-0.7), Across::Spread(THIRD)),
        mark(eyes(0.7), Across::Spread(THIRD)),
    ];
    let (f, placed, miss) = compose(from, fov, ASPECT, &marks).unwrap();
    assert!(miss < 0.03, "{placed:?} off by {miss}");
    for (p, x) in placed.iter().zip([-THIRD, THIRD]) {
        assert!(
            (p.got[0] - x).abs() < 0.04 && (p.got[1] - THIRD).abs() < 0.04,
            "{placed:?}"
        );
    }
    assert!(f.y < 0.0, "looks a little down to put their eyes high: {f}");
    // Someone alone looking to the frame's right (along +x) is put on its left third.
    let from = DVec3::new(0.0, 1.7, 3.0);
    let (_, placed, miss) = compose(
        from,
        fov,
        ASPECT,
        &[mark(eyes(0.0), Across::Facing(DVec3::X, THIRD))],
    )
    .unwrap();
    assert!(miss < 0.01, "{placed:?}");
    assert!((placed[0].got[0] + THIRD).abs() < 0.01, "{placed:?}");
    // Facing the camera: in the middle.
    let (_, placed, _) = compose(
        from,
        fov,
        ASPECT,
        &[mark(eyes(0.0), Across::Facing(DVec3::Z, THIRD))],
    )
    .unwrap();
    assert!(placed[0].got[0].abs() < 0.01, "{placed:?}");
    // Two who can't both be on the thirds (too far apart for where the camera is): as near as
    // it goes, and it says how far off.
    let (_, placed, miss) = compose(
        DVec3::new(0.0, 1.7, 1.0),
        fov,
        ASPECT,
        &[
            mark(eyes(-2.0), Across::Spread(THIRD)),
            mark(eyes(2.0), Across::Spread(THIRD)),
        ],
    )
    .unwrap();
    assert!(miss > 0.5, "{placed:?} off by {miss}");
}

/// Over the shoulder from the toric space: the place a given distance behind the listener from
/// which the listener and the speaker are a given angle apart, on the asked side of the line
/// between them.
#[test]
fn an_over_the_shoulder_camera_sees_the_two_as_far_apart_as_asked() {
    use crate::film::toric_flat;
    let (a, b) = (DVec3::new(1.0, 0.0, 2.0), DVec3::new(2.2, 0.0, 2.9));
    for (alpha_deg, near) in [(37.6, 0.9), (41.7, 1.2), (25.0, 0.7)] {
        for side in [DVec3::new(-0.6, 0.0, 0.8), DVec3::new(0.6, 0.0, -0.8)] {
            let alpha = f64::to_radians(alpha_deg);
            let c = toric_flat(a, b, alpha, near, side).unwrap();
            assert!((c.distance(a) - near).abs() < 1e-6, "{c} from {a}");
            let seen = (a - c).angle_between(b - c);
            assert!(
                (seen - alpha).abs() < 1e-6,
                "{} not {alpha_deg}",
                seen.to_degrees()
            );
            let ab = (b - a).normalize();
            assert!((c - a).dot(ab) < 0.0, "behind the listener: {c}");
            let n = DVec3::new(-ab.z, 0.0, ab.x);
            assert!(
                (c - a).dot(n).signum() == side.dot(n).signum(),
                "on the asked side: {c}"
            );
        }
    }
    // Atop each other: no line between them.
    assert!(toric_flat(a, a, 0.6, 1.0, DVec3::X).is_none());
}

/// The 30° rule: a cut to the same subject is a jump cut unless the camera moves round them
/// at least 30° or shows them clearly bigger or smaller; a cut to someone else never is.
#[test]
fn a_cut_to_the_same_subject_must_move_or_change_size() {
    use crate::film::{jumps, recut};
    let anchor = DVec3::new(0.0, 1.4, 0.0);
    let round = |deg: f64, d: f64| {
        let a = deg.to_radians();
        anchor + DVec3::new(a.sin(), 0.0, a.cos()) * d
    };
    let was = round(0.0, 3.0);
    let near = recut(was, anchor, 45.0, round(20.0, 3.0), anchor, 45.0);
    assert!(jumps(near), "{near:?}");
    let turned = recut(was, anchor, 45.0, round(40.0, 3.0), anchor, 45.0);
    assert!(!jumps(turned), "{turned:?}");
    let closer = recut(was, anchor, 45.0, round(15.0, 1.8), anchor, 45.0);
    assert!(!jumps(closer), "{closer:?}");
    // The same place through a much wider lens: a change of size.
    let wider = recut(was, anchor, 45.0, was, anchor, 70.0);
    assert!(!jumps(wider), "{wider:?}");
    let other = recut(
        was,
        anchor,
        45.0,
        round(5.0, 3.0),
        anchor + DVec3::X * 1.5,
        45.0,
    );
    assert!(other.is_none() && !jumps(other));
}

/// A conversation filmed in the open is composed as a camera operator would: the two-shot has
/// the two on the frame's thirds with their eyes on the upper third; over the shoulder, the
/// speaker is on one third and the listener's head out toward the other edge; every shot of it
/// has the speaker's eyes on the upper third; and no cut is a jump cut. The shot list says where
/// each landed.
#[test]
fn a_conversation_is_composed_on_the_thirds() {
    use crate::film::THIRD;
    let folder = Folder::new();
    folder.write("quests/job.quest", ROOM_JOB);
    folder.write(
        "dialogue/shared/talk.yarn",
        &CHORES_TALK.replace("quest_stage(\"chores\")", "quest_stage(\"job\")"),
    );
    let mut app = app_in(&folder.0);
    app.world.spawn((
        Name::new("Player"),
        Transform::from_xyz(-1.5, 0.9, 0.0),
        engine_world::Interactor,
        stand_in(),
    ));
    app.world.spawn((
        Name::new("Keeper"),
        Transform::from_xyz(2.6, 0.9, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
        stand_in(),
    ));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.film",
        json!({"inline": {"title": "In the yard", "parts": [{"quest": "job"}],
                          "director": {"min_shot": 1.0}}}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..60 * 60 {
        app.update_n(1);
        if app.world.resource::<crate::film::Filming>().ended {
            break;
        }
    }
    let s = call_api(&mut app.world, "story.film", json!({})).unwrap();
    assert_eq!(s["ended"], json!(true), "{}", crate::film::text(&s));
    let shots = s["shots"].as_array().unwrap();
    let got = |p: &Value, i: usize| p["got"][i].as_f64().unwrap();
    let want = |p: &Value, i: usize| p["want"][i].as_f64();
    let (mut two, mut over) = (0, 0);
    for shot in shots.iter().filter(|x| x["idiom"] == "talk") {
        let placed = shot["placed"].as_array().unwrap();
        assert!(!placed.is_empty(), "{shot:#}");
        // Whoever is first is the one the shot is of: eyes on the upper third.
        assert!((got(&placed[0], 1) - THIRD).abs() < 0.08, "{shot:#}");
        match (
            shot["who"].as_str().unwrap(),
            shot["take"].as_str().unwrap(),
        ) {
            ("", "asked") => {
                two += 1;
                assert_eq!(placed.len(), 2, "{shot:#}");
                for p in placed {
                    let x = want(p, 0).unwrap();
                    assert!((x.abs() - THIRD).abs() < 0.01, "{shot:#}");
                    assert!((got(p, 0) - x).abs() < 0.08, "{shot:#}");
                    assert!((got(p, 1) - THIRD).abs() < 0.08, "{shot:#}");
                }
                assert!(got(&placed[0], 0) * got(&placed[1], 0) < 0.0, "{shot:#}");
            }
            (_, "asked" | "over") if placed.len() == 2 => {
                over += 1;
                let x = want(&placed[0], 0).unwrap();
                assert!((got(&placed[0], 0) - x).abs() < 0.1, "{shot:#}");
                assert!(got(&placed[0], 0).abs() > 0.2, "on a third: {shot:#}");
                assert!(
                    got(&placed[1], 0) * got(&placed[0], 0) < 0.0 && got(&placed[1], 0).abs() > 0.4,
                    "the listener's head toward the other edge: {shot:#}"
                );
            }
            _ => {}
        }
    }
    assert!(two > 0 && over > 0, "{shots:#?}");
    for shot in shots {
        if let Some([turned, size]) = shot["recut"]
            .as_array()
            .map(|a| [a[0].as_f64().unwrap(), a[1].as_f64().unwrap()])
        {
            assert!(
                turned >= crate::film::JUMP_TURN_DEG || size >= crate::film::JUMP_SIZE,
                "a jump cut: {shot:#}"
            );
        }
    }
}

/// A scene walks the NPC module's people by a hold order (a move order is let go on arrival and
/// they drift back to their post while the scene plays: the innkeeper out of the cellar in the
/// fire), and lets them go once no scene plays.
#[test]
fn a_scene_holds_those_it_walks_until_it_is_over() {
    let folder = Folder::new();
    folder.write(
        "dialogue/fire.yarn",
        r#"title: Fire
---
<<run Innkeeper Cellar>>
Innkeeper: Down, quick! Mind the steps!
<<wait_for out_of_the_cellar>>
Innkeeper: Out, then.
===
"#,
    );
    let mut app = app_in(&folder.0);
    let orders: std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>> = Default::default();
    {
        let orders = orders.clone();
        app.register_api("npc.order", "test", "{}", move |_, args| {
            orders.lock().unwrap().push(args.clone());
            Ok(json!({"ordered": 1}))
        });
    }
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    let keeper = app
        .world
        .spawn((Name::new("Innkeeper"), Transform::from_xyz(1.0, 0.0, 0.0)))
        .id();
    app.world
        .spawn((Name::new("Cellar"), Transform::from_xyz(4.0, -2.5, 1.0)));
    app.update_n(2);
    call_api(
        &mut app.world,
        "story.scene",
        json!({"path": "dialogue/fire", "node": "Fire", "owner": "Innkeeper"}),
    )
    .unwrap();
    app.update_n(30);
    let given = orders.lock().unwrap().clone();
    assert_eq!(given.len(), 1, "{given:?}");
    assert_eq!(given[0]["ids"], json!(keeper.to_bits()));
    assert_eq!(
        given[0]["order"]["hold"],
        json!([4.0, -2.5, 1.0]),
        "{given:?}"
    );
    assert!(app.world.get::<crate::scenes::SceneHeld>(keeper).is_some());
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"out_of_the_cellar": true}}),
    )
    .unwrap();
    for _ in 0..600 {
        app.update_n(1);
        if app.world.get::<crate::scenes::SceneHeld>(keeper).is_none() {
            break;
        }
    }
    let given = orders.lock().unwrap().clone();
    assert_eq!(given.len(), 2, "let go once the scene is over: {given:?}");
    assert_eq!(given[1]["order"], json!("clear"), "{given:?}");
}

// ------------------------------------------------------------------- the law (bounty.rs)

/// A small town for the law tests: the market in the region "Brookfield", its lockup cell, the
/// player, a merchant and the watchman, and the RPG's sheet faked (chits, one stolen bolt of
/// cloth worth 30) with what pay, take and confiscate were asked.
struct LawTown {
    app: App,
    _folder: Folder,
    player: Entity,
    guard: Entity,
    merchant: Entity,
    calls: Arc<std::sync::Mutex<Vec<(String, Value)>>>,
}

fn law_town(chits: u64) -> LawTown {
    let folder = Folder::new();
    folder.write(
        "dialogue/shared/law.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/law.yarn"),
    );
    folder.write(
        "places/town.places",
        r#"[
  { "id": "market", "name": "the market", "kind": "town", "region": "Brookfield", "at": [0, 0, 0], "radius": 30 },
  { "id": "market.lockup", "name": "the Brookfield lockup", "kind": "cell", "region": "Brookfield", "at": [20, 0, 0], "radius": 2, "door": "the lockup door" },
  { "id": "market.lockup.post", "name": "the lockup's guard post", "kind": "guard_post", "region": "Brookfield", "at": [17, 0, 2], "radius": 0.5 },
  { "id": "market.shrine", "name": "the market shrine", "kind": "shrine", "region": "Brookfield", "at": [-10, 0, 0], "radius": 2 },
  { "id": "market.inn", "name": "the Wheel inn", "kind": "inn", "region": "Brookfield", "at": [-5, 0, 8], "radius": 3 },
  { "id": "hill", "name": "the hill farms", "kind": "farm", "region": "Hillside", "at": [200, 0, 0], "radius": 30 }
]"#,
    );
    let mut app = app_in(&folder.0);
    if app
        .world
        .get_resource::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .is_none()
    {
        app.add_message::<engine_world::StoryEvent>();
    }
    let calls: Arc<std::sync::Mutex<Vec<(String, Value)>>> = Default::default();
    let sheet = Arc::new(std::sync::Mutex::new(json!({
        "belongings": {"chits": chits, "stacks": [
            {"item": "bread", "name": "Bread", "count": 2, "value_chits": 2, "stolen_from": null},
            {"item": "bolt_of_cloth", "name": "Bolt of cloth", "count": 1, "value_chits": 30,
             "stolen_from": "npc.merchant"}
        ]}
    })));
    {
        let sheet = sheet.clone();
        app.register_api("rpg.describe", "test", "{}", move |_, _| {
            Ok(sheet.lock().unwrap().clone())
        });
    }
    {
        let (sheet, calls) = (sheet.clone(), calls.clone());
        app.register_api("rpg.pay", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("pay".into(), args.clone()));
            let mut s = sheet.lock().unwrap();
            let have = s["belongings"]["chits"].as_u64().unwrap_or(0);
            let want = args["amount"].as_u64().unwrap_or(0);
            if want > have {
                return Ok(json!({"ok": false, "why": "You haven't the chits."}));
            }
            s["belongings"]["chits"] = json!(have - want);
            Ok(json!({"ok": true}))
        });
    }
    {
        let (sheet, calls) = (sheet.clone(), calls.clone());
        app.register_api("rpg.confiscate", "test", "{}", move |_, args| {
            calls
                .lock()
                .unwrap()
                .push(("confiscate".into(), args.clone()));
            let mut s = sheet.lock().unwrap();
            let kept: Vec<Value> = s["belongings"]["stacks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|st| st["stolen_from"].is_null())
                .cloned()
                .collect();
            s["belongings"]["stacks"] = json!(kept);
            Ok(json!({"ok": true}))
        });
    }
    {
        // The RPG's jail: its clock moves on the days, a skill's progress lost a day.
        let calls = calls.clone();
        app.register_api("rpg.jail", "test", "{}", move |w, args| {
            calls.lock().unwrap().push(("jail".into(), args.clone()));
            let days = args["days"].as_f64().unwrap_or(1.0);
            crate::quest_world::wait_hours(w, days * 24.0);
            Ok(json!({"ok": true, "days": days, "lost": [{"skill": "sword", "xp": 12}]}))
        });
    }
    {
        // The game's doors: what was asked, and the door as it then is.
        let calls = calls.clone();
        app.register_api("game.door", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("door".into(), args.clone()));
            Ok(json!({"open": args["open"], "locked": args["locked"]}))
        });
    }
    let player = app
        .world
        .spawn((
            Name::new("Player"),
            Transform::from_xyz(2.0, 0.0, 1.0),
            engine_world::Interactor,
        ))
        .id();
    let guard = app
        .world
        .spawn((
            Name::new("Watchman Aldo"),
            Transform::from_xyz(3.0, 0.0, 1.0),
        ))
        .id();
    let merchant = app
        .world
        .spawn((
            Name::new("Merchant Ilse"),
            Transform::from_xyz(0.0, 0.0, 3.0),
        ))
        .id();
    app.update_n(3);
    LawTown {
        app,
        _folder: folder,
        player,
        guard,
        merchant,
        calls,
    }
}

/// NPC AI's (or the RPG's) story event.
fn tell(app: &mut App, kind: &str, actor: Entity, target: Option<Entity>, item: &str, place: &str) {
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target,
            item: item.into(),
            place: place.into(),
            amount: 1.0,
        });
}

fn law(app: &mut App) -> Value {
    call_api(&mut app.world, "story.law", json!({})).unwrap()
}

/// Frames until the newest conversation shows options (their text).
fn options_shown(app: &mut App) -> Vec<String> {
    for _ in 0..900 {
        app.update_n(1);
        let now = story_now(app);
        if now["waiting"] == "options" {
            return now["options"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| o.as_str().unwrap_or_default().to_string())
                .collect();
        }
    }
    panic!("no options: {} (law: {})", story_now(app), law(app));
}

fn happened(app: &App, kind: &str) -> Vec<crate::quest_world::StoryEvent> {
    app.world
        .resource::<crate::quest_world::StoryWorld>()
        .log
        .iter()
        .filter(|e| e.kind == kind)
        .cloned()
        .collect()
}

/// A theft nobody saw is no crime; seen by two, it is charged once (its fine and half the
/// goods' worth) in the region it was done in. The watchman who stops the player says so in
/// their conversation, and paying takes the chits and the goods and settles it with the
/// villagers.
#[test]
fn a_theft_seen_is_charged_once_and_paying_the_watchman_settles_it() {
    let LawTown {
        mut app,
        player,
        guard,
        merchant,
        calls,
        _folder: _keep,
        ..
    } = law_town(100);
    tell(&mut app, "crime", player, None, "item.bolt_of_cloth", "");
    app.update_n(3);
    assert_eq!(law(&mut app)["regions"], json!({}), "nobody saw it");
    let other = app.world.spawn(Name::new("Old Bertil")).id();
    tell(
        &mut app,
        "witnessed",
        player,
        Some(merchant),
        "theft",
        "market",
    );
    tell(
        &mut app,
        "witnessed",
        player,
        Some(other),
        "theft",
        "market",
    );
    app.update_n(3);
    let l = law(&mut app);
    let town = &l["regions"]["Brookfield"];
    assert_eq!(
        town["bounty"],
        json!(crate::bounty::THEFT + 15),
        "the fine and half the cloth's 30: {l}"
    );
    assert_eq!(town["charges"].as_array().unwrap().len(), 1, "{l}");
    assert_eq!(town["charges"][0]["goods"], "Bolt of cloth");
    assert_eq!(town["charges"][0]["witness"], "Merchant Ilse");

    tell(&mut app, "accost", player, Some(guard), "theft", "market");
    let options = options_shown(&mut app);
    let now = story_now(&mut app);
    assert_eq!(now["speaker"], "Watchman Aldo", "{now}");
    assert_eq!(
        options,
        vec![
            "I'll pay. (25 chits)",
            "I'll come quietly. (a day)",
            "It's a misunderstanding. Let me go, this once.",
            "Run."
        ],
        "{now}"
    );
    assert!(
        law(&mut app)["stop"]["guard"] == "Watchman Aldo",
        "{}",
        law(&mut app)
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    app.update_n(10);
    let asked = calls.lock().unwrap().clone();
    assert_eq!(
        asked[0],
        ("pay".to_string(), json!({"amount": 25})),
        "{asked:?}"
    );
    assert_eq!(asked[1].0, "confiscate", "{asked:?}");
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0, "{l}");
    assert_eq!(l["regions"]["Brookfield"]["history"][0]["how"], "paid");
    assert_eq!(l["stop"], Value::Null);
    let settled = happened(&app, "settled");
    assert_eq!(settled.len(), 1, "NPC AI is told: {settled:?}");
    assert_eq!(settled[0].actor, "Player");
    assert_eq!(settled[0].target, "Watchman Aldo");
    assert_eq!(settled[0].item, "paid");
    assert_eq!(settled[0].amount, 25.0);
}

/// The lines said over heads this frame ("speaker: text"), added to `heard` when new.
fn hear(app: &App, heard: &mut Vec<String>) {
    if let Some(b) = app.world.get_resource::<crate::story::StoryBarks>() {
        for l in &b.lines {
            let said = format!("{}: {}", l.speaker, l.text);
            if !heard.contains(&said) {
                heard.push(said);
            }
        }
    }
}

/// Frames (at most `n`) until the law's walk to the lockup is on `leg`, moving the player with
/// `walk` each frame and listening.
fn until_leg(
    app: &mut App,
    leg: &str,
    n: usize,
    heard: &mut Vec<String>,
    mut walk: impl FnMut(&mut App),
) {
    for _ in 0..n {
        walk(app);
        app.update_n(1);
        hear(app, heard);
        if law(app)["escort"]["leg"] == leg {
            return;
        }
    }
    panic!("never {leg}: {} heard {heard:?}", law(app));
}

fn doors(calls: &Arc<std::sync::Mutex<Vec<(String, Value)>>>) -> Vec<Value> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.0 == "door")
        .map(|c| c.1.clone())
        .collect()
}

/// An assault the watchman stops the player for at once is charged then (without the chits,
/// paying isn't offered). Going quietly, he walks them to the region's lockup: he waits and
/// says "keep up" when they fall behind, opens the cell's door at it, shuts and locks it once
/// they are in, and when the days have passed on the clock (the stolen goods taken back, the
/// game's jail taking its toll) opens it again.
#[test]
fn going_quietly_the_watchman_walks_the_player_to_the_lockup_and_locks_them_in() {
    let LawTown {
        mut app,
        player,
        guard,
        calls,
        _folder: _keep,
        ..
    } = law_town(10);
    let before = crate::quest_world::game_hours(&app.world);
    tell(&mut app, "accost", player, Some(guard), "assault", "market");
    let options = options_shown(&mut app);
    assert_eq!(
        law(&mut app)["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::ASSAULT)
    );
    assert_eq!(
        options,
        vec!["I'll come quietly. (a day)", "Run."],
        "10 chits can't pay 40, and 40 is too much to be let off... {}",
        story_now(&mut app)
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let mut heard = Vec::new();
    // He sets off; the player stands there, so he waits for them.
    until_leg(&mut app, "waiting", 600, &mut heard, |_| {});
    let l = law(&mut app);
    assert_eq!(l["stop"], Value::Null, "{l}");
    assert_eq!(l["escort"]["cell"], "the Brookfield lockup", "{l}");
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 40, "not served yet");
    assert!(
        calls.lock().unwrap().iter().any(|c| c.0 == "confiscate"),
        "the goods are taken when they are taken in"
    );
    let arrested = happened(&app, "settled");
    assert_eq!(arrested.len(), 1, "{arrested:?}");
    assert_eq!(arrested[0].item, "arrested", "the cry is called off");
    let g = app.world.get::<Transform>(guard).unwrap().translation;
    assert!(g.x > 6.0, "he set off toward the cell: {g:?}");
    for _ in 0..60 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    assert!(
        heard
            .iter()
            .any(|h| h.starts_with("Watchman Aldo: Keep up.")),
        "{heard:?}"
    );
    // They follow two meters behind him; at the cell he opens it.
    let follow = |app: &mut App| {
        let g = app.world.get::<Transform>(guard).unwrap().translation;
        app.world.get_mut::<Transform>(player).unwrap().translation = g - DVec3::X * 2.0;
    };
    until_leg(&mut app, "leading", 30, &mut heard, follow);
    until_leg(&mut app, "atcell", 900, &mut heard, follow);
    for _ in 0..60 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    assert_eq!(
        doors(&calls),
        vec![json!({"name": "the lockup door", "open": true, "locked": false})]
    );
    assert!(
        heard.iter().any(|h| h == "Watchman Aldo: In you go."),
        "{heard:?}"
    );
    let g = app.world.get::<Transform>(guard).unwrap().translation;
    assert!(
        (g - DVec3::new(17.0, 0.0, 2.0)).length() < 0.5,
        "he waits at the guard post, clear of the door: {g:?}"
    );
    // In: the door shuts and locks, and he says how long.
    until_leg(&mut app, "locked", 30, &mut heard, |app| {
        app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(20.0, 0.0, 0.0);
    });
    assert_eq!(
        doors(&calls)[1],
        json!({"name": "the lockup door", "open": false, "locked": true})
    );
    assert!(
        crate::quest_world::game_hours(&app.world) - before < 1.0,
        "the days haven't passed yet"
    );
    // Served: the door opens and he stands by it while he lets them out, then goes.
    until_leg(&mut app, "released", 200, &mut heard, |_| {});
    assert_eq!(
        law(&mut app)["regions"]["Brookfield"]["bounty"],
        0,
        "served"
    );
    let g = app.world.get::<Transform>(guard).unwrap().translation;
    assert!(
        (g - DVec3::new(17.0, 0.0, 2.0)).length() < 0.5,
        "still at his post by the door: {g:?}"
    );
    for _ in 0..300 {
        app.update_n(1);
        hear(&app, &mut heard);
        if law(&mut app)["escort"].is_null() {
            break;
        }
    }
    for _ in 0..90 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    let l = law(&mut app);
    assert_eq!(l["escort"], Value::Null, "{l}");
    let h = &l["regions"]["Brookfield"]["history"][0];
    assert_eq!(h["how"], "jailed", "{l}");
    assert_eq!(h["days"], 1);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0);
    let waited = crate::quest_world::game_hours(&app.world) - before;
    assert!(waited >= 24.0, "a day passed: {waited}");
    assert!(waited < 48.0, "the day passed once, not twice: {waited}");
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.0 == "jail" && c.1["days"] == 1),
        "the game's jail took its toll"
    );
    assert!(l.to_string().contains("progress lost in sword"), "{l}");
    assert_eq!(
        doors(&calls)[2],
        json!({"name": "the lockup door", "open": true, "locked": false}),
        "let out"
    );
    assert!(
        heard
            .iter()
            .any(|h| h.starts_with("Watchman Aldo: That's a day for you")),
        "{heard:?}"
    );
    assert!(
        heard
            .iter()
            .any(|h| h.starts_with("Watchman Aldo: Up. Your time's served")),
        "{heard:?}"
    );
    let settled = happened(&app, "settled");
    assert_eq!(settled.last().unwrap().item, "jailed", "{settled:?}");
    let at = app.world.get::<Transform>(player).unwrap().translation;
    assert!(
        (at.x - 20.0).abs() < 0.5 && at.z.abs() < 0.5,
        "in the cell: {at:?}"
    );
    assert_eq!(crate::bounty::jail_days(40), 1);
    assert_eq!(crate::bounty::jail_days(51), 2);
    assert_eq!(crate::bounty::jail_days(5000), crate::bounty::MOST_DAYS);
}

/// Running off on the way to the lockup is running from the watch: more owed, the guards told
/// and the player wanted, the watchman shouting after them; nothing is served.
#[test]
fn running_off_on_the_way_to_the_lockup_is_running_from_the_watch() {
    let LawTown {
        mut app,
        player,
        guard,
        calls,
        _folder: _keep,
        ..
    } = law_town(10);
    tell(&mut app, "accost", player, Some(guard), "assault", "market");
    options_shown(&mut app);
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let mut heard = Vec::new();
    until_leg(&mut app, "leading", 300, &mut heard, |_| {});
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(-30.0, 0.0, 0.0);
    for _ in 0..90 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    let l = law(&mut app);
    assert_eq!(l["escort"], Value::Null, "{l}");
    assert_eq!(
        l["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::ASSAULT + crate::bounty::FLED),
        "{l}"
    );
    assert_eq!(happened(&app, "resisted").len(), 1);
    assert_eq!(happened(&app, "wanted").len(), 1);
    assert!(
        heard
            .iter()
            .any(|h| h == "Watchman Aldo: Stop! Stop, I said!"),
        "{heard:?}"
    );
    assert!(
        !calls.lock().unwrap().iter().any(|c| c.0 == "jail"),
        "nothing served"
    );
    assert!(doors(&calls).is_empty(), "never got to the door");
}

/// The player stands at `at` (metres) and the clock moves on `hours`.
fn stay(app: &mut App, player: Entity, at: DVec3, hours: f64) {
    app.world.get_mut::<Transform>(player).unwrap().translation = at;
    app.update_n(2);
    crate::quest_world::wait_hours(&mut app.world, hours);
    app.update_n(3);
}

/// What the newest conversation said, once it is done (at most `n` frames).
fn lines_until_done(app: &mut App, n: usize) -> Vec<String> {
    for _ in 0..n {
        app.update_n(1);
        if story_now(app).is_null() {
            break;
        }
    }
    app.update_n(2);
    let state = call_api(&mut app.world, "story.state", json!({})).unwrap();
    let all = state["all"].as_array().unwrap();
    all.last().unwrap()["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Word of a crime fades (Kingdom Come 2's wanted status): not while the player stays in the
/// region, however long, but once they have been away its days (trespass 2) it is forgotten,
/// and NPC AI is told to forget the face. A pardon clears a region outright.
#[test]
fn word_of_a_crime_fades_while_the_player_stays_away_and_a_pardon_clears_a_region() {
    let LawTown {
        mut app,
        player,
        guard,
        _folder: _keep,
        ..
    } = law_town(100);
    tell(&mut app, "hue", player, Some(guard), "trespass", "market");
    app.update_n(2);
    tell(&mut app, "lost", player, None, "", "");
    app.update_n(3);
    let town = DVec3::new(2.0, 0.0, 1.0);
    let hill = DVec3::new(200.0, 0.0, 0.0);
    stay(&mut app, player, town, 72.0);
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::TRESPASS),
        "three days in the town: still owed: {l}"
    );
    stay(&mut app, player, hill, 24.0);
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::TRESPASS),
        "a day away: still owed: {l}"
    );
    let fades = l["regions"]["Brookfield"]["fades_in_h"].as_f64().unwrap();
    assert!((20.0..=25.0).contains(&fades), "a day to go: {l}");
    assert!(happened(&app, "settled").is_empty());
    stay(&mut app, player, hill, 30.0);
    let l = law(&mut app);
    let town_law = &l["regions"]["Brookfield"];
    assert_eq!(town_law["bounty"], 0, "faded: {l}");
    assert_eq!(town_law["charges"], json!([]));
    assert_eq!(town_law["history"][0]["how"], "forgotten");
    assert_eq!(town_law["history"][0]["crimes"], json!(["trespass"]));
    let settled = happened(&app, "settled");
    assert_eq!(settled.len(), 1, "{settled:?}");
    assert_eq!(settled[0].item, "forgotten");
    assert!(
        l["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap().contains("has faded")),
        "{l}"
    );

    // A pardon: the bounty is gone at once, wherever the player is.
    tell(
        &mut app,
        "witnessed",
        player,
        Some(guard),
        "assault",
        "market",
    );
    app.update_n(2);
    assert_eq!(
        law(&mut app)["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::ASSAULT)
    );
    let r = call_api(
        &mut app.world,
        "story.law",
        json!({"act": "pardon", "region": "Brookfield"}),
    )
    .unwrap();
    assert_eq!(r["pardoned"], json!(crate::bounty::ASSAULT));
    app.update_n(2);
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0, "{l}");
    assert_eq!(
        l["regions"]["Brookfield"]["history"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["how"],
        "pardoned"
    );
    assert_eq!(happened(&app, "settled").last().unwrap().item, "pardoned");
}

/// A watchman who finds the player at a shrine can't take them: he says so (law.yarn
/// `Sanctuary`), and they can confess and abjure the region: the stolen goods and the chits
/// owed are forfeit and the bounty is gone, they have a day to get out, and once out they are
/// barred: NPC AI is told they are wanted there for coming back. Seen back, that is a crime
/// of its own (`returned`), and settling it lifts the bar.
#[test]
fn a_watchman_cannot_take_them_from_a_shrine_and_confessing_bars_them_from_the_region() {
    let LawTown {
        mut app,
        player,
        guard,
        merchant,
        calls,
        _folder: _keep,
        ..
    } = law_town(100);
    let shrine = DVec3::new(-10.0, 0.0, 0.5);
    app.world.get_mut::<Transform>(player).unwrap().translation = shrine;
    app.update_n(2);
    tell(
        &mut app,
        "witnessed",
        player,
        Some(merchant),
        "theft",
        "market",
    );
    tell(&mut app, "accost", player, Some(guard), "theft", "market");
    let options = options_shown(&mut app);
    let now = story_now(&mut app);
    assert_eq!(
        options,
        vec![
            "I'll come out.",
            "I confess. I'll leave Brookfield and not come back.",
            "I'm staying where I am."
        ],
        "{now}"
    );
    let l = law(&mut app);
    assert_eq!(l["stop"]["sanctuary"], true, "{l}");
    assert!(
        l["notes"].as_array().unwrap().iter().any(|n| n
            .as_str()
            .unwrap()
            .contains("in sanctuary at the market shrine")),
        "{l}"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 2})).unwrap();
    let said = lines_until_done(&mut app, 900);
    assert!(
        said.iter().any(|t| t
            == "Then you go with less than you came with. 10 chits stay here, and whatever you took."),
        "{said:?}"
    );
    assert!(
        said.iter().any(|t| t
            == "You've a day to be out of Brookfield. Come back inside 7 days and the watch will know you."),
        "{said:?}"
    );
    let asked = calls.lock().unwrap().clone();
    assert!(asked.iter().any(|c| c.0 == "confiscate"), "{asked:?}");
    assert!(
        asked.contains(&("pay".to_string(), json!({"amount": crate::bounty::THEFT}))),
        "{asked:?}"
    );
    let l = law(&mut app);
    let town = &l["regions"]["Brookfield"];
    assert_eq!(town["bounty"], 0, "{l}");
    assert_eq!(town["history"][0]["how"], "abjured");
    assert_eq!(town["history"][0]["chits"], json!(crate::bounty::THEFT));
    assert!(town["barred_h"].as_f64().unwrap() > 24.0 * 6.0, "{l}");
    assert!(town["leave_h"].as_f64().unwrap() > 20.0, "{l}");
    assert_eq!(happened(&app, "settled").last().unwrap().item, "abjured");
    let returned = |app: &App| {
        happened(app, "wanted")
            .iter()
            .filter(|w| w.item == "returned")
            .count()
    };
    assert_eq!(returned(&app), 0, "the watch lets them go on their way out");

    // Out of the region, the bar holds: NPC AI's guards will know them.
    stay(&mut app, player, DVec3::new(200.0, 0.0, 0.0), 2.0);
    assert_eq!(returned(&app), 1, "{}", law(&mut app));
    assert_eq!(law(&mut app)["regions"]["Brookfield"]["leave_h"], 0.0);

    // Back before their time, a guard knows them: a crime of its own.
    stay(&mut app, player, DVec3::new(2.0, 0.0, 1.0), 1.0);
    tell(
        &mut app,
        "recognised",
        player,
        Some(guard),
        "returned",
        "market",
    );
    app.update_n(2);
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::RETURNED),
        "{l}"
    );
    tell(
        &mut app,
        "accost",
        player,
        Some(guard),
        "returned",
        "market",
    );
    let options = options_shown(&mut app);
    let now = story_now(&mut app);
    assert_eq!(options[0], "I'll pay. (60 chits)", "{now}");
    assert_eq!(
        law(&mut app)["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::RETURNED),
        "charged once"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    app.update_n(10);
    let l = law(&mut app);
    let town = &l["regions"]["Brookfield"];
    assert_eq!(town["bounty"], 0, "{l}");
    assert_eq!(
        town["banned_until"], 0.0,
        "paying for coming back lifts the bar: {l}"
    );
}

/// A bar runs out after its days, and the watch forgets the face.
#[test]
fn a_bar_on_a_region_runs_out() {
    let LawTown {
        mut app,
        player,
        merchant,
        _folder: _keep,
        ..
    } = law_town(100);
    tell(
        &mut app,
        "witnessed",
        player,
        Some(merchant),
        "assault",
        "market",
    );
    tell(&mut app, "lost", player, None, "", "");
    app.update_n(3);
    let r = call_api(&mut app.world, "story.law", json!({"act": "abjure"})).unwrap();
    assert_eq!(r["forfeit"], json!(crate::bounty::ASSAULT), "{r}");
    stay(&mut app, player, DVec3::new(200.0, 0.0, 0.0), 2.0);
    let l = law(&mut app);
    assert!(
        l["regions"]["Brookfield"]["banned_until"].as_f64().unwrap() > 0.0,
        "{l}"
    );
    stay(&mut app, player, DVec3::new(200.0, 0.0, 0.0), 24.0 * 7.0);
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["banned_until"], 0.0, "{l}");
    assert!(
        l["notes"].as_array().unwrap().iter().any(|n| n
            .as_str()
            .unwrap()
            .contains("the bar on Brookfield has run out")),
        "{l}"
    );
    assert_eq!(happened(&app, "settled").last().unwrap().item, "forgotten");
}

/// What the newest conversation has said so far.
fn said(app: &mut App) -> Vec<String> {
    let state = call_api(&mut app.world, "story.state", json!({})).unwrap();
    state["all"]
        .as_array()
        .and_then(|a| a.last())
        .and_then(|r| r["lines"].as_array())
        .map(|ls| {
            ls.iter()
                .map(|l| l["text"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The clock moved on to `hour` (game hours since midnight) today or tomorrow.
fn night_at(app: &mut App, hour: f64) {
    let h = crate::quest_world::game_hours(&app.world);
    crate::quest_world::wait_hours(&mut app.world, (hour - h).rem_euclid(24.0));
    app.update_n(2);
}

fn hour_of_day(app: &App) -> f64 {
    crate::quest_world::game_hours(&app.world).rem_euclid(24.0)
}

/// After dark NPC AI's watchman asks who goes there (`challenge`): law.yarn's `WhoGoesThere`,
/// and once NPC AI's own wait runs out the law holds him where he stands (his errand). Out
/// without a light (his own lantern not counted) he says so; a word that passes the check lets
/// them pass (`answered`, and he is let go), and he waves them on if he asks again tonight. Another watchman hears where they lodge
/// in the region, and a third takes a few chits.
#[test]
fn the_night_watch_asks_who_goes_there_and_a_lodging_a_word_or_a_coin_lets_them_pass() {
    let LawTown {
        mut app,
        player,
        guard,
        calls,
        _folder: _keep,
        ..
    } = law_town(100);
    {
        let calls = calls.clone();
        app.register_api("npc.errand", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("errand".into(), args.clone()));
            Ok(json!({"ok": true}))
        });
    }
    let errands = |calls: &Arc<std::sync::Mutex<Vec<(String, Value)>>>| -> Vec<Value> {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.0 == "errand")
            .map(|c| c.1.clone())
            .collect()
    };
    night_at(&mut app, 22.0);
    // His lantern, in his hand: about 10 lx on them a pace off, all of the light there is.
    app.world.spawn((
        Transform::from_xyz(0.28, 0.85, -0.25),
        engine_render::PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 220.0,
            range: 9.0,
            radius: 0.05,
        },
        ChildOf(guard),
    ));
    app.world
        .entity_mut(player)
        .insert(engine_world::LightOnBody { lux: 10.0 });
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec![
            "Only me, out late. I mean no harm.",
            "Here, for your trouble. (5 chits)",
            "That's no business of yours."
        ],
        "nowhere to lodge here: {}",
        story_now(&mut app)
    );
    let lines = said(&mut app);
    assert!(
        lines.iter().any(|l| l.starts_with("Who goes there?")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("without a light")),
        "his own lantern doesn't count: {lines:?}"
    );
    let l = law(&mut app);
    assert_eq!(l["asked"]["guard"], "Watchman Aldo", "{l}");
    assert_eq!(l["asked"]["dark"], true, "{l}");
    assert!(
        errands(&calls).is_empty(),
        "NPC AI's own question holds him, lantern up"
    );
    // Its wait for an answer runs out while the talk goes on: the law holds him there.
    tell(&mut app, "unanswered", player, Some(guard), "", "");
    app.update_n(2);
    let held = errands(&calls);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(held[0]["task"], "go_to");
    assert_eq!(held[0]["name"], crate::bounty::night::NIGHT_ERRAND);
    assert!(law(&mut app)["asked"].is_object(), "still asking");
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": true}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("Hm. Get along home")),
        "{lines:?}"
    );
    app.update_n(3);
    let answered = happened(&app, "answered");
    assert_eq!(answered.len(), 1, "{answered:?}");
    assert_eq!(answered[0].actor, "Player");
    assert_eq!(answered[0].target, "Watchman Aldo");
    let l = law(&mut app);
    assert_eq!(l["asked"], Value::Null, "{l}");
    assert_eq!(
        errands(&calls).last().unwrap()["off"],
        true,
        "back to his round"
    );
    assert_eq!(l["regions"], json!({}), "nothing owed for a question");

    // Asked again tonight by the same watchman: he waves them on, no talk.
    let mut heard = Vec::new();
    tell(&mut app, "challenge", player, Some(guard), "", "");
    for _ in 0..30 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    assert_eq!(happened(&app, "answered").len(), 2);
    assert!(
        heard
            .iter()
            .any(|h| h == "Watchman Aldo: You again? Get along home, I said."),
        "{heard:?}"
    );
    assert_eq!(law(&mut app)["asked"], Value::Null, "no talk");

    // Another, by a lamp: where they lodge in Brookfield is answer enough.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"lodging": "market.inn"}}),
    )
    .unwrap();
    app.world
        .entity_mut(player)
        .insert(engine_world::LightOnBody { lux: 30.0 });
    let bram = app
        .world
        .spawn((
            Name::new("Watchman Bram"),
            Transform::from_xyz(2.0, 0.0, 2.5),
        ))
        .id();
    tell(&mut app, "challenge", player, Some(bram), "", "");
    let options = options_shown(&mut app);
    assert_eq!(
        options[0], "A friend. I lodge at the Wheel inn.",
        "{options:?}"
    );
    assert_eq!(law(&mut app)["asked"]["dark"], false);
    assert!(
        !said(&mut app).iter().any(|l| l.contains("without a light")),
        "lit"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("the Wheel inn, is it.")),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(happened(&app, "answered").len(), 3);

    // A third, lodging out on the hill farms (not his region): a few chits.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"lodging": "hill"}}),
    )
    .unwrap();
    let cole = app
        .world
        .spawn((
            Name::new("Watchman Cole"),
            Transform::from_xyz(1.0, 0.0, 2.0),
        ))
        .id();
    tell(&mut app, "challenge", player, Some(cole), "", "");
    let options = options_shown(&mut app);
    assert_eq!(
        options[1], "Here, for your trouble. (5 chits)",
        "{options:?}"
    );
    assert!(!options[0].starts_with("A friend"), "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 2})).unwrap();
    lines_until_done(&mut app, 300);
    app.update_n(3);
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.0 == "pay" && c.1 == json!({"amount": 5, "to": "Watchman Cole"})),
        "{:?}",
        calls.lock().unwrap()
    );
    assert_eq!(happened(&app, "answered").len(), 4);
    assert_eq!(happened(&app, "settled").len(), 0, "no hue to settle");
}

/// Answered badly the night watchman holds them till morning: he walks them to the lockup as
/// for the days, but nothing is owed and no hue called off, and the game's jail takes no toll.
/// At first light their pack is turned out: the stolen cloth is taken back and charged as a
/// theft he saw, and he asks for it there and then.
#[test]
fn held_till_morning_the_watch_turns_out_their_pack_and_asks_for_what_was_stolen() {
    let LawTown {
        mut app,
        player,
        guard,
        calls,
        _folder: _keep,
        ..
    } = law_town(100);
    night_at(&mut app, 22.0);
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let options = options_shown(&mut app);
    assert_eq!(options[2], "That's no business of yours.", "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 3})).unwrap();
    let mut heard = Vec::new();
    let follow = |app: &mut App| {
        let g = app.world.get::<Transform>(guard).unwrap().translation;
        app.world.get_mut::<Transform>(player).unwrap().translation = g - DVec3::X * 2.0;
    };
    until_leg(&mut app, "leading", 300, &mut heard, follow);
    let l = law(&mut app);
    assert_eq!(l["escort"]["night"], true, "{l}");
    assert_eq!(l["escort"]["owed"], 0, "{l}");
    assert_eq!(l["asked"], Value::Null, "{l}");
    assert!(happened(&app, "settled").is_empty(), "no hue to call off");
    assert!(
        !calls.lock().unwrap().iter().any(|c| c.0 == "confiscate"),
        "nothing taken yet"
    );
    until_leg(&mut app, "atcell", 900, &mut heard, follow);
    until_leg(&mut app, "locked", 60, &mut heard, |app| {
        app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(20.0, 0.0, 0.0);
    });
    // First light: the cloth found, he asks for it.
    let options = options_shown(&mut app);
    for _ in 0..5 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    assert!(
        heard
            .iter()
            .any(|h| h.starts_with("Watchman Aldo: There. You're out at first light")),
        "{heard:?}"
    );
    let hour = hour_of_day(&app);
    assert!(
        (hour - crate::bounty::night::MORNING_H).abs() < 0.1,
        "{hour}"
    );
    let lines = said(&mut app);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("and Bolt of cloth isn't yours")),
        "{lines:?}"
    );
    assert_eq!(
        options,
        vec![
            "I'll pay. (25 chits)",
            "I'll come quietly. (a day)",
            "It's a misunderstanding. Let me go, this once.",
            "Run."
        ]
    );
    let l = law(&mut app);
    let c = &l["regions"]["Brookfield"]["charges"][0];
    assert_eq!(c["crime"], "theft", "{l}");
    assert_eq!(c["witness"], "Watchman Aldo");
    assert_eq!(c["goods"], "Bolt of cloth");
    assert_eq!(l["stop"]["crime"], "theft");
    assert!(calls.lock().unwrap().iter().any(|c| c.0 == "confiscate"));
    assert!(
        !calls.lock().unwrap().iter().any(|c| c.0 == "jail"),
        "a night's hold is no sentence"
    );
    assert_eq!(
        doors(&calls),
        vec![
            json!({"name": "the lockup door", "open": true, "locked": false}),
            json!({"name": "the lockup door", "open": false, "locked": true}),
            json!({"name": "the lockup door", "open": true, "locked": false}),
        ]
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    lines_until_done(&mut app, 300);
    app.update_n(3);
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0, "{l}");
    assert_eq!(l["regions"]["Brookfield"]["history"][0]["how"], "paid");
    assert_eq!(happened(&app, "settled").last().unwrap().item, "paid");
}

/// Walking off from the watch's question is remembered in the region ("You again", and the
/// word is a harder check). Held where they are (already at the lockup), the night passes and,
/// with nothing on them, they go free at first light with nothing owed.
#[test]
fn walking_off_from_the_watch_is_remembered_and_an_innocent_goes_free_at_first_light() {
    let LawTown {
        mut app,
        player,
        guard,
        calls,
        _folder: _keep,
        ..
    } = law_town(100);
    call_api(&mut app.world, "rpg.confiscate", json!({})).unwrap();
    night_at(&mut app, 23.0);
    tell(&mut app, "evaded", player, Some(guard), "", "");
    app.update_n(3);
    assert_eq!(law(&mut app)["regions"]["Brookfield"]["evaded"], 1);
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(19.5, 0.0, 0.0);
    app.world.get_mut::<Transform>(guard).unwrap().translation = DVec3::new(18.0, 0.0, 0.5);
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let options = options_shown(&mut app);
    let lines = said(&mut app);
    assert!(
        lines
            .iter()
            .any(|l| l
                == "You again. Word is you walked off from the watch in Brookfield. Not tonight."),
        "{lines:?}"
    );
    assert_eq!(options.len(), 3, "{options:?}");
    let mut heard = Vec::new();
    call_api(&mut app.world, "story.choose", json!({"index": 3})).unwrap();
    for _ in 0..60 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    assert!(
        heard
            .iter()
            .any(|h| h.starts_with("Watchman Aldo: Morning. Nobody's had a word")),
        "{heard:?} {}",
        law(&mut app)
    );
    let hour = hour_of_day(&app);
    assert!(
        (hour - crate::bounty::night::MORNING_H).abs() < 0.1,
        "{hour}"
    );
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0, "{l}");
    assert!(
        l["regions"]["Brookfield"]["charges"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        l["regions"]["Brookfield"]["history"]
            .as_array()
            .unwrap()
            .is_empty(),
        "nothing to settle"
    );
    assert_eq!(l["stop"], Value::Null);
    assert_eq!(l["escort"], Value::Null);
    assert!(happened(&app, "settled").is_empty());
    assert_eq!(
        doors(&calls),
        vec![
            json!({"name": "the lockup door", "open": false, "locked": true}),
            json!({"name": "the lockup door", "open": true, "locked": false}),
        ]
    );
    let at = app.world.get::<Transform>(player).unwrap().translation;
    assert!((at.x - 20.0).abs() < 0.5, "kept in the cell: {at:?}");
}

/// A small bounty can be talked out of once in a region (a check); the next time the watchman
/// won't hear it, and running costs more and settles nothing. What is owed is saved with the
/// story, and a hue lost leaves it owed.
#[test]
fn a_watchman_lets_a_trespasser_off_once_and_a_runaway_owes_more() {
    let LawTown {
        mut app,
        player,
        guard,
        _folder: _keep,
        ..
    } = law_town(100);
    tell(&mut app, "hue", player, Some(guard), "trespass", "market");
    tell(
        &mut app,
        "accost",
        player,
        Some(guard),
        "trespass",
        "market",
    );
    let options = options_shown(&mut app);
    assert_eq!(options.len(), 4, "{options:?}");
    assert!(
        options[2].starts_with("It's a misunderstanding"),
        "{options:?}"
    );
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 3, "pass": true}),
    )
    .unwrap();
    app.update_n(20);
    let l = law(&mut app);
    let town = &l["regions"]["Brookfield"];
    assert_eq!(town["bounty"], 0, "{l}");
    assert_eq!(town["let_off"], true);
    assert_eq!(town["history"][0]["how"], "let off");

    // Again: no talking out of it, so the player runs.
    tell(&mut app, "hue", player, Some(guard), "trespass", "market");
    tell(
        &mut app,
        "accost",
        player,
        Some(guard),
        "trespass",
        "market",
    );
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec!["I'll pay. (5 chits)", "I'll come quietly. (a day)", "Run."]
    );
    call_api(&mut app.world, "story.choose", json!({"index": 3})).unwrap();
    app.update_n(20);
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["bounty"],
        json!(crate::bounty::TRESPASS + crate::bounty::FLED),
        "{l}"
    );
    assert_eq!(l["stop"], Value::Null);
    assert_eq!(
        happened(&app, "settled").len(),
        1,
        "running settles nothing"
    );
    assert_eq!(happened(&app, "resisted").len(), 1);
    let wanted = happened(&app, "wanted");
    assert_eq!(wanted.len(), 1, "running makes them wanted");
    assert_eq!(wanted[0].item, "fled");
    assert_eq!(wanted[0].amount, 25.0);

    // Got away: still owed, and owed after a save and a load.
    tell(&mut app, "lost", player, None, "trespass", "market");
    app.update_n(3);
    assert_eq!(happened(&app, "wanted").len(), 2, "got away: still wanted");

    // Recognised by the same watchman later: the hue raised anew is for the crime already owed.
    tell(
        &mut app,
        "recognised",
        player,
        Some(guard),
        "trespass",
        "market",
    );
    tell(&mut app, "hue", player, Some(guard), "trespass", "market");
    app.update_n(3);
    assert_eq!(law(&mut app)["regions"]["Brookfield"]["bounty"], 25);
    tell(&mut app, "lost", player, None, "trespass", "market");
    app.update_n(3);
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    call_api(&mut app.world, "story.law", json!({})).unwrap();
    crate::bounty::console(&mut app.world, &["Brookfield", "0"]).unwrap();
    assert_eq!(law(&mut app)["regions"]["Brookfield"]["bounty"], 0);
    call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], json!(25), "{l}");
    assert_eq!(l["regions"]["Brookfield"]["let_off"], true);
    let text = crate::bounty::console(&mut app.world, &[]).unwrap();
    assert!(text.contains("Brookfield: 25 chits owed"), "{text}");
    assert!(text.contains("fled 20 chits"), "{text}");
}

// ------------------------------------------------------------------ the fence (bounty/fence.rs)

/// The fence's tests: fence.yarn in the town, a fence (Imke) and a victim (Old Bertil) there,
/// and the RPG faked over the law town's: the sheet's stacks as given; `rpg.confiscate` by
/// owner; `rpg.give`; `rpg.trade` with a fence selling every stolen stack (a chit a worth of
/// two, as a fence pays); `entity.set` noted.
fn fence_town(stacks: Value) -> (LawTown, Entity, Entity, Arc<std::sync::Mutex<Value>>) {
    let mut t = law_town(20);
    t._folder.write(
        "dialogue/shared/fence.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/fence.yarn"),
    );
    let sheet = Arc::new(std::sync::Mutex::new(
        json!({"belongings": {"chits": 20, "stacks": stacks}}),
    ));
    let app = &mut t.app;
    {
        let sheet = sheet.clone();
        app.register_api("rpg.describe", "test", "{}", move |_, _| {
            Ok(sheet.lock().unwrap().clone())
        });
    }
    {
        let (sheet, calls) = (sheet.clone(), t.calls.clone());
        app.register_api("rpg.confiscate", "test", "{}", move |_, args| {
            calls
                .lock()
                .unwrap()
                .push(("confiscate".into(), args.clone()));
            let mut s = sheet.lock().unwrap();
            let owner = args["owner"].clone();
            let kept: Vec<Value> = s["belongings"]["stacks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|st| {
                    st["stolen_from"].is_null() || (!owner.is_null() && st["stolen_from"] != owner)
                })
                .cloned()
                .collect();
            s["belongings"]["stacks"] = json!(kept);
            Ok(json!({"ok": true}))
        });
    }
    {
        let (sheet, calls) = (sheet.clone(), t.calls.clone());
        app.register_api("rpg.give", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("give".into(), args.clone()));
            let mut s = sheet.lock().unwrap();
            let have = s["belongings"]["chits"].as_u64().unwrap_or(0);
            s["belongings"]["chits"] = json!(have + args["count"].as_u64().unwrap_or(0));
            Ok(json!({"ok": true}))
        });
    }
    let fence_flag = Arc::new(std::sync::Mutex::new(false));
    {
        let (calls, flag) = (t.calls.clone(), fence_flag.clone());
        app.register_api("entity.set", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("set".into(), args.clone()));
            if let Some(f) = args["components"]["Merchant"]["fence"].as_bool() {
                *flag.lock().unwrap() = f;
            }
            Ok(json!({}))
        });
    }
    {
        let (sheet, calls, flag) = (sheet.clone(), t.calls.clone(), fence_flag.clone());
        app.register_api("rpg.trade", "test", "{}", move |_, args| {
            let fence = *flag.lock().unwrap();
            calls.lock().unwrap().push((
                "trade".into(),
                json!({"merchant": args["merchant"], "fence": fence}),
            ));
            if fence {
                let mut s = sheet.lock().unwrap();
                let stacks = s["belongings"]["stacks"].as_array().unwrap().clone();
                let paid: u64 = stacks
                    .iter()
                    .filter(|st| !st["stolen_from"].is_null())
                    .map(|st| st["value_chits"].as_u64().unwrap_or(0) / 2)
                    .sum();
                let kept: Vec<Value> = stacks
                    .into_iter()
                    .filter(|st| st["stolen_from"].is_null())
                    .collect();
                s["belongings"]["stacks"] = json!(kept);
                let have = s["belongings"]["chits"].as_u64().unwrap_or(0);
                s["belongings"]["chits"] = json!(have + paid);
            }
            Ok(json!({"ok": true}))
        });
    }
    let imke = app
        .world
        .spawn((
            Name::new("Imke Dunmore"),
            Transform::from_xyz(5.0, 0.0, -2.0),
            crate::quest_world::Talk {
                tags: vec!["caravan_master".into()],
                ..Default::default()
            },
        ))
        .id();
    let bertil = app
        .world
        .spawn((
            Name::new("Old Bertil"),
            Transform::from_xyz(-3.0, 0.0, -4.0),
        ))
        .id();
    app.update_n(2);
    (t, imke, bertil, sheet)
}

fn talk_to(app: &mut App, node: &str, owner: &str) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/fence.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

fn calls_of(calls: &Arc<std::sync::Mutex<Vec<(String, Value)>>>, kind: &str) -> Vec<Value> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.0 == kind)
        .map(|c| c.1.clone())
        .collect()
}

/// A fence denies it to a stranger, and a failed word makes her wary for a day; one of the
/// trade she knows. She won't touch goods still hot where they were taken (a theft lifted in
/// her region inside its fade days) until she trusts them, and says when they'll have cooled;
/// once cool she is the RPG's fence for one trade, and what goes counts toward her trust. Then
/// she takes hot goods too.
#[test]
fn a_fence_must_know_you_first_and_wont_touch_hot_goods_till_she_trusts_you() {
    let (t, _imke, _bertil, sheet) = fence_town(json!([
        {"item": "bread", "name": "Bread", "count": 2, "value_chits": 2, "stolen_from": null},
        {"item": "bolt_of_cloth", "name": "Bolt of cloth", "count": 1, "value_chits": 30,
         "stolen_from": "npc.merchant"},
        {"item": "copper_pot", "name": "Copper pot", "count": 1, "value_chits": 40,
         "stolen_from": "Old Bertil"}
    ]));
    let LawTown {
        mut app,
        player,
        calls,
        _folder: _keep,
        ..
    } = t;
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"skill_pickpocket": 10}}),
    )
    .unwrap();
    // Lifted here in Brookfield, unseen: no charge, but hot for 3 days (worth 30).
    tell(&mut app, "crime", player, None, "item.bolt_of_cloth", "");
    app.update_n(2);
    let l = law(&mut app);
    assert_eq!(l["lifted"][0]["region"], "Brookfield", "{l}");
    assert!(l["regions"]["Brookfield"].is_null() || l["regions"]["Brookfield"]["bounty"] == 0);

    // A stranger: no thief's hands, and the word fails.
    talk_to(&mut app, "FenceAsk", "Imke Dunmore");
    assert_eq!(
        options_shown(&mut app),
        vec!["Nobody. I've eyes.", "Never mind."],
        "no thief's skill to show"
    );
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": false}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.contains("Honest freight")),
        "{lines:?}"
    );
    let l = law(&mut app);
    let f = &l["fences"][0];
    assert_eq!(f["name"], "Imke Dunmore", "{l}");
    assert_eq!(f["known"], false, "{l}");
    assert!(f["wary_h"].as_f64().unwrap() > 23.0, "wary for a day: {l}");

    // A day on, with a thief's hands: she knows them.
    crate::quest_world::wait_hours(&mut app.world, 25.0);
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"skill_pickpocket": 30}}),
    )
    .unwrap();
    app.update_n(2);
    talk_to(&mut app, "FenceAsk", "Imke Dunmore");
    let options = options_shown(&mut app);
    assert_eq!(
        options[0], "A thief knows a fence the way a dog knows a butcher.",
        "{options:?}"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("still hot where you took it")),
        "her terms: {lines:?}"
    );
    assert_eq!(law(&mut app)["fences"][0]["known"], true);

    // The cloth is still hot here (25 h of its 3 days): not in her house.
    talk_to(&mut app, "FenceSell", "Imke Dunmore");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Not with that on you. Bolt of cloth:")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("come back in 2 days")),
        "{lines:?}"
    );
    assert!(calls_of(&calls, "trade").is_empty(), "no trade");
    let l = law(&mut app);
    assert!(
        l["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "Imke Dunmore won't touch Bolt of cloth: hot in Brookfield"),
        "{l}"
    );

    // Two days more and it has cooled: she buys, as the RPG's fence for that trade only.
    crate::quest_world::wait_hours(&mut app.world, 48.0);
    app.update_n(2);
    assert_eq!(law(&mut app)["lifted"], json!([]), "forgotten once cold");
    talk_to(&mut app, "FenceSell", "Imke Dunmore");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l == "Let's see it, then."),
        "{lines:?}"
    );
    let trades = calls_of(&calls, "trade");
    assert_eq!(trades.len(), 1, "{trades:?}");
    assert_eq!(trades[0]["merchant"], "Imke Dunmore");
    assert_eq!(trades[0]["fence"], true, "a fence while trading");
    let sets = calls_of(&calls, "set");
    assert_eq!(
        sets.last().unwrap()["components"]["Merchant"]["fence"],
        false,
        "an honest trader again after: {sets:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("You're steady")),
        "70 chits' worth fenced: trusted: {lines:?}"
    );
    let l = law(&mut app);
    assert_eq!(l["fences"][0]["worth"], 70, "{l}");
    assert_eq!(l["fences"][0]["trusted"], true, "{l}");
    assert_eq!(sheet.lock().unwrap()["belongings"]["chits"], 55);

    // Trusted, she takes a fresh theft too, and sits on it.
    sheet.lock().unwrap()["belongings"]["stacks"]
        .as_array_mut()
        .unwrap()
        .push(
            json!({"item": "silver_cup", "name": "Silver cup", "count": 1,
                     "value_chits": 24, "stolen_from": "Merchant Ilse"}),
        );
    tell(&mut app, "crime", player, None, "item.silver_cup", "");
    app.update_n(2);
    talk_to(&mut app, "FenceSell", "Imke Dunmore");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l == "Silver cup. Still warm, that. I'll sit on it till they forget."),
        "{lines:?}"
    );
    assert_eq!(calls_of(&calls, "trade").len(), 2);
    assert!(
        !lines.iter().any(|l| l.starts_with("You're steady")),
        "said once"
    );
}

/// Goods given back to their owner (Jonathan Wild's trade): a quarter of their worth as a
/// reward, or nothing, and the theft still charged for them drops what they were worth. Not
/// offered to an owner who saw them taken. NPC AI's watchman waiting at a shrine's door is
/// noted.
#[test]
fn stolen_goods_given_back_to_their_owner_earn_a_reward_and_cut_the_charge() {
    let (t, _imke, bertil, sheet) = fence_town(json!([
        {"item": "copper_pot", "name": "Copper pot", "count": 1, "value_chits": 40,
         "stolen_from": "Old Bertil"},
        {"item": "bolt_of_cloth", "name": "Bolt of cloth", "count": 1, "value_chits": 30,
         "stolen_from": "Merchant Ilse"}
    ]));
    let LawTown {
        mut app,
        player,
        guard,
        merchant,
        calls,
        _folder: _keep,
        ..
    } = t;
    // The pot, seen taken by Ilse: theft 10 and half of 40.
    tell(&mut app, "crime", player, None, "item.copper_pot", "");
    tell(
        &mut app,
        "witnessed",
        player,
        Some(merchant),
        "theft",
        "market",
    );
    app.update_n(2);
    assert_eq!(law(&mut app)["regions"]["Brookfield"]["bounty"], 30);
    // Settled for now; the cloth, seen taken by its owner, Ilse herself.
    crate::bounty::act(&mut app.world, "let_off").ok();
    sheet.lock().unwrap()["belongings"]["stacks"] = json!([
        {"item": "copper_pot", "name": "Copper pot", "count": 1, "value_chits": 40,
         "stolen_from": "Old Bertil"},
        {"item": "bolt_of_cloth", "name": "Bolt of cloth", "count": 1, "value_chits": 30,
         "stolen_from": "Merchant Ilse"}
    ]);
    {
        let mut law = app.world.resource_mut::<crate::bounty::Law>();
        let r = law.regions.get_mut("Brookfield").unwrap();
        r.bounty = 30;
        r.charges = vec![
            crate::bounty::Charge {
                crime: "theft".into(),
                chits: 30,
                place: "market".into(),
                witness: "Merchant Ilse".into(),
                goods: "Copper pot".into(),
                hours: 0.0,
                ..Default::default()
            },
            crate::bounty::Charge {
                crime: "theft".into(),
                chits: 25,
                place: "market".into(),
                witness: "Merchant Ilse".into(),
                goods: "Bolt of cloth".into(),
                hours: 0.0,
                ..Default::default()
            },
        ];
        r.bounty = 55;
    }
    let ilse = crate::bounty::fence::returnable(&mut app.world, merchant);
    assert!(ilse.is_empty(), "she saw it taken: {ilse:?}");
    let pot = crate::bounty::fence::returnable(&mut app.world, bertil);
    assert_eq!(pot.len(), 1, "{pot:?}");

    talk_to(&mut app, "GiveBack", "Old Bertil");
    let options = options_shown(&mut app);
    assert_eq!(
        options[0],
        "By the road. Someone must have dropped it. There's a reward, I hope. (10 chits)"
    );
    assert!(
        said(&mut app)
            .iter()
            .any(|l| l == "Copper pot! That's mine. Where did you find it?")
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("There is. Here")),
        "{lines:?}"
    );
    let taken = calls_of(&calls, "confiscate");
    assert_eq!(taken.last().unwrap()["owner"], "Old Bertil", "{taken:?}");
    let given = calls_of(&calls, "give");
    assert_eq!(given, vec![json!({"item": "chit", "count": 10})]);
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["bounty"], 35,
        "the pot's 20 dropped: {l}"
    );
    assert!(
        l["notes"].as_array().unwrap().iter().any(|n| n
            == "gave Copper pot back to Old Bertil for a reward of 10 chits; the theft owed drops 20 chits"),
        "{l}"
    );
    let stacks = sheet.lock().unwrap()["belongings"]["stacks"].clone();
    assert_eq!(
        stacks.as_array().unwrap().len(),
        1,
        "the cloth kept: {stacks}"
    );

    // NPC AI's watchman waits outside the shrine.
    tell(
        &mut app,
        "sanctuary",
        player,
        Some(guard),
        "theft",
        "market.shrine",
    );
    app.update_n(2);
    let l = law(&mut app);
    assert!(
        l["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "Watchman Aldo waits outside the market shrine for them to come out"),
        "{l}"
    );
}

// ------------------------------------------------------------- the town's dead (bounty/dead.rs)

/// NPC AI's `Resident` as the law reads it (through the registry, by name).
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct DeadResident {
    id: String,
    home: String,
    groups: Vec<String>,
}

/// The dead's tests: the law town with dead.yarn and the shared talk, NPC AI's `Resident`
/// registered, and four residents: Hal the smith and Maud of one household (home
/// `town.ward`), Old Bertil of another, and Father Anselm, the priest, by the market shrine.
/// (town, hal, maud, bertil)
fn dead_town(chits: u64) -> (LawTown, Entity, Entity, Entity) {
    let mut t = law_town(chits);
    t._folder.write(
        "dialogue/shared/dead.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/dead.yarn"),
    );
    t._folder.write(
        "dialogue/shared/talk.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/talk.yarn"),
    );
    let app = &mut t.app;
    if app
        .world
        .get_resource::<Messages<engine_world::Died>>()
        .is_none()
    {
        app.add_message::<engine_world::Died>();
    }
    app.register_component_named::<DeadResident>("Resident", "NPC AI's resident (a test's).");
    let mut folk = |name: &str, id: &str, home: &str, groups: &[&str], at: DVec3| {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(at),
                crate::quest_world::Talk::default(),
                DeadResident {
                    id: id.into(),
                    home: home.into(),
                    groups: groups.iter().map(|g| g.to_string()).collect(),
                },
            ))
            .id()
    };
    let hal = folk(
        "Hal",
        "npc.hal",
        "town.ward",
        &["trade.smith"],
        DVec3::new(4.0, 0.0, 3.0),
    );
    let maud = folk(
        "Maud",
        "npc.maud",
        "town.ward",
        &[],
        DVec3::new(6.0, 0.0, 4.0),
    );
    let bertil = folk(
        "Old Bertil",
        "npc.bertil",
        "town.mill",
        &[],
        DVec3::new(-2.0, 0.0, 5.0),
    );
    folk(
        "Father Anselm",
        "npc.priest",
        "town.manse",
        &["trade.priest"],
        DVec3::new(-9.0, 0.0, 1.5),
    );
    t.app.update_n(2);
    (t, hal, maud, bertil)
}

/// `who` dies at `by`'s hand (engine_world's `Died`).
fn kill(app: &mut App, who: Entity, by: Entity) {
    app.world
        .resource_mut::<Messages<engine_world::Died>>()
        .write(engine_world::Died {
            entity: who,
            killer: Some(by),
            cause: engine_world::DamageKind::Slash,
            point: DVec3::ZERO,
        });
}

fn noted(l: &Value, text: &str) -> bool {
    l["notes"].as_array().is_some_and(|ns| {
        ns.iter()
            .any(|n| n.as_str().is_some_and(|n| n.contains(text)))
    })
}

/// Killing a resident is murder: charged as the murder of them (the wergild's 200 chits, and
/// word of it never fades). At the watch's stop no coin pays the watch for a life and there's
/// no talking out of it: the slayer pays the wergild to the household, before the watch, or
/// goes to the lockup for the longest. Paid, the murder is answered: a witness naming them
/// later charges nothing, and the watch lets them be.
#[test]
fn a_murder_is_charged_as_murder_and_the_wergild_paid_to_the_household_answers_it() {
    let (
        LawTown {
            mut app,
            player,
            guard,
            calls,
            _folder: _keep,
            ..
        },
        hal,
        maud,
        bertil,
    ) = dead_town(300);
    kill(&mut app, hal, player);
    app.update_n(2);
    tell(&mut app, "found_dead", hal, Some(maud), "murder", "market");
    tell(
        &mut app,
        "witnessed",
        player,
        Some(maud),
        "murder",
        "market",
    );
    app.update_n(3);
    let l = law(&mut app);
    let town = &l["regions"]["Brookfield"];
    assert_eq!(town["bounty"], json!(crate::bounty::dead::WERGILD), "{l}");
    assert_eq!(town["charges"].as_array().unwrap().len(), 1, "{l}");
    assert_eq!(town["charges"][0]["crime"], "murder");
    assert_eq!(town["charges"][0]["slain"], "Hal");
    assert_eq!(
        town["fades_in_h"],
        Value::Null,
        "word of a murder never fades: {l}"
    );
    assert!(crate::bounty::fade_days("murder", 200).is_infinite());
    let d = &l["dead"][0];
    assert_eq!(d["who"], "Hal", "{l}");
    assert_eq!(d["finder"], "Maud");
    assert_eq!(d["verdict"], "murder");
    assert_eq!(d["by_player"], true);
    assert!(noted(&l, "killed Hal"), "{l}");
    assert!(noted(&l, "Hal found dead by Maud: murder"), "{l}");
    assert!(noted(&l, "murder of Hal, seen by Maud: 200 chits"), "{l}");

    // The watchman stops them.
    tell(&mut app, "accost", player, Some(guard), "murder", "market");
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec![
            "I'll pay the wergild to Hal's household. (200 chits)",
            "I'll come quietly. (7 days)",
            "Run."
        ],
        "no paying the watch, no talking out of it: {}",
        story_now(&mut app)
    );
    let lines = said(&mut app);
    assert!(
        lines.contains(&"Stand where you are. Hal lies dead, and you're named for it.".into()),
        "{lines:?}"
    );
    assert!(
        lines.contains(
            &"No coin pays the watch for a life. Hal's wergild is owed to the household: 200 \
              chits, paid here, before me. Or it's 7 days in the lockup."
                .into()
        ),
        "{lines:?}"
    );
    let refused = call_api(&mut app.world, "story.law", json!({"act": "pay"})).unwrap();
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(
        refused["why"]
            .as_str()
            .unwrap()
            .contains("No coin pays the watch"),
        "{refused}"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert!(
        lines.contains(
            &"Paid to the household, before the watch. The law's done with you for it. They \
              may not be."
                .into()
        ),
        "{lines:?}"
    );
    assert_eq!(
        calls_of(&calls, "pay"),
        vec![json!({"amount": 200, "to": "Maud"})],
        "paid to Maud, the household's"
    );
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0, "{l}");
    assert_eq!(l["regions"]["Brookfield"]["history"][0]["how"], "wergild");
    assert_eq!(l["stop"], Value::Null);
    assert_eq!(l["dead"][0]["wergild"], 200);
    assert_eq!(l["dead"][0]["paid_to"], "Maud");
    assert!(
        noted(
            &l,
            "paid Hal's wergild, 200 chits, to Maud: the murder is answered"
        ),
        "{l}"
    );

    // Named later by another who saw it: nothing more is charged, and the watch lets them be.
    tell(
        &mut app,
        "witnessed",
        player,
        Some(bertil),
        "murder",
        "market",
    );
    app.update_n(3);
    assert_eq!(law(&mut app)["regions"]["Brookfield"]["bounty"], 0);
    tell(&mut app, "accost", player, Some(guard), "murder", "market");
    app.update_n(3);
    let l = law(&mut app);
    assert_eq!(l["stop"], Value::Null, "{l}");
    assert_eq!(l["regions"]["Brookfield"]["charges"], json!([]), "{l}");
    assert!(
        noted(&l, "Watchman Aldo lets them be: the wergild is paid"),
        "{l}"
    );
    let settled = happened(&app, "settled");
    assert_eq!(
        settled.iter().map(|s| s.item.as_str()).collect::<Vec<_>>(),
        vec!["wergild", "answered"],
        "NPC AI is told: {settled:?}"
    );
}

/// NPC AI's villagers find the dead (`found_dead`), the watch views the body (`viewed`), a
/// witness names the killer (`named`) and the household mourns (`mourn`): the law remembers it
/// all, and one of the household won't talk while they mourn. The body is taken away to be
/// buried the morning after: despawned, a grave dug beside the shrine (the region has no
/// churchyard), and the priest says the burial words over it.
#[test]
fn the_dead_are_mourned_and_buried_the_morning_after_beside_the_shrine() {
    let (
        LawTown {
            mut app,
            player,
            guard,
            _folder: _keep,
            ..
        },
        hal,
        maud,
        bertil,
    ) = dead_town(50);
    let cutpurse = app
        .world
        .spawn((Name::new("Cutpurse"), Transform::from_xyz(5.0, 0.0, 6.0)))
        .id();
    kill(&mut app, hal, cutpurse);
    app.update_n(2);
    tell(
        &mut app,
        "found_dead",
        hal,
        Some(bertil),
        "murder",
        "market",
    );
    tell(
        &mut app,
        "report_dead",
        hal,
        Some(guard),
        "murder",
        "market",
    );
    tell(&mut app, "viewed", hal, Some(guard), "murder", "market");
    tell(
        &mut app,
        "named",
        cutpurse,
        Some(guard),
        "murder",
        "npc.bertil",
    );
    tell(&mut app, "mourn", hal, Some(maud), "murder", "npc.hal");
    app.update_n(3);
    let l = law(&mut app);
    assert_eq!(l["regions"], json!({}), "not theirs to answer for: {l}");
    let d = &l["dead"][0];
    assert_eq!(d["who"], "Hal", "{l}");
    assert_eq!(d["id"], "npc.hal");
    assert_eq!(d["homes"], json!(["home:town.ward"]));
    assert_eq!(d["finder"], "Old Bertil");
    assert_eq!(d["viewer"], "Watchman Aldo");
    assert_eq!(d["killer"], "Cutpurse");
    assert_eq!(d["named_by"], "Old Bertil");
    assert_eq!(d["by_player"], false);
    assert_eq!(d["kin"][0][0], "Maud");
    for text in [
        "Hal found dead by Old Bertil: murder",
        "word of Hal's death taken to Watchman Aldo",
        "Watchman Aldo views the body of Hal: murder",
        "Old Bertil names Cutpurse as Hal's killer",
        "Maud mourns Hal",
    ] {
        assert!(noted(&l, text), "{text}: {l}");
    }
    assert!(!noted(&l, "killed Hal"), "{l}");

    // Maud mourns: not today.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/talk.yarn", "node": "Talk", "owner": "Maud"}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        lines_until_done(&mut app, 120),
        vec!["Not today. We lost Hal."]
    );

    // The morning after, at the burial hour: the body taken away, the grave dug beside the
    // shrine and the priest's words said over it.
    let l = law(&mut app);
    let bury_in = l["dead"][0]["bury_in_h"].as_f64().unwrap();
    assert!(bury_in >= crate::bounty::dead::LIE_H - 0.1, "{l}");
    let at = l["hours"].as_f64().unwrap() + bury_in;
    assert!(
        (at.rem_euclid(24.0) - crate::bounty::dead::BURY_HOUR).abs() < 1e-6,
        "at the burial hour: {at}"
    );
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(-7.5, 0.0, 2.0);
    crate::quest_world::wait_hours(&mut app.world, bury_in + 0.05);
    let mut heard = Vec::new();
    for _ in 0..60 {
        app.update_n(1);
        hear(&app, &mut heard);
    }
    assert!(app.world.get_entity(hal).is_err(), "taken away");
    let l = law(&mut app);
    assert!(noted(&l, "Hal buried at the market shrine"), "{l}");
    assert_eq!(l["dead"][0]["grave"], "the market shrine");
    let at: Vec<f64> = serde_json::from_value(l["dead"][0]["grave_at"].clone()).unwrap();
    assert!((at[0] + 6.4).abs() < 1e-6 && at[2].abs() < 1e-6, "{at:?}");
    let grave = crate::story::named(&mut app.world, "Grave of Hal").expect("a grave");
    let g = app.world.get::<Transform>(grave).unwrap().translation;
    assert!(g.distance(DVec3::new(-6.4, 0.0, 0.0)) < 1e-6, "{g:?}");
    assert!(
        heard.contains(&"Father Anselm: We give you back to the earth, Hal. Rest now.".into()),
        "{heard:?}"
    );

    // Maud mourns through the burial and a day past it, then talks again.
    let talk = |app: &mut App| {
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/talk.yarn", "node": "Talk", "owner": "Maud"}),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        app.update_n(3);
        said(app)
    };
    assert_eq!(talk(&mut app), vec!["Not today. We lost Hal."]);
    crate::quest_world::wait_hours(&mut app.world, crate::bounty::dead::MOURN_H + 0.5);
    app.update_n(3);
    let lines = talk(&mut app);
    assert!(
        !lines.is_empty() && !lines[0].starts_with("Not today"),
        "{lines:?}"
    );
}

// ------------------------------------------------- what the town thinks of you (standing.rs)

/// The RPG faked for the reward tests: each call it is asked, and what it gives back (a
/// standing call the standing now; the Brass Circuit takes no members).
type Calls = Arc<std::sync::Mutex<Vec<(String, Value)>>>;

fn rpg_rewards(app: &mut App) -> Calls {
    let calls: Calls = Default::default();
    for api in [
        "rpg.grant_xp",
        "rpg.give",
        "rpg.deed",
        "rpg.standing",
        "rpg.join",
    ] {
        let calls = calls.clone();
        app.register_api(api, "test", "{}", move |_, args| {
            calls.lock().unwrap().push((api.to_string(), args.clone()));
            Ok(match api {
                "rpg.standing" => json!({"key": args["key"], "points": 15, "tier": "Known"}),
                "rpg.join" if args["faction"] == "brass_circuit" => {
                    json!({"ok": false, "why": "The Brass Circuit takes no members"})
                }
                _ => json!({"ok": true}),
            })
        });
    }
    calls
}

const CELLAR_QUEST: &str = r#"{
  "id": "cellar",
  "title": "The Cellar",
  "roles": [{ "id": "keeper", "tag": "innkeeper", "optional": true }],
  "start": "down",
  "stages": [
    {
      "id": "down",
      "do": [{ "reward": { "standing": { "the Valley": 2 } } }],
      "objectives": [{ "text": "Go down", "done_when": "$down" }],
      "next": [{ "to": "fled", "when": "$ran" }, { "to": "done", "when": "$down" }]
    },
    { "id": "done", "complete": true },
    { "id": "fled", "fail": true, "rewards": { "deed": { "kind": "trespass", "to": "@keeper" } } }
  ],
  "rewards": {
    "xp": 50, "chits": 10, "items": { "rope": 2 },
    "deed": { "kind": "help", "to": "@keeper", "text": "Cleared the cellar" },
    "standing": { "thieves_guild": 5 },
    "join": "thieves_guild"
  }
}"#;

/// A quest pays what it promises when it ends (Round 48): its `rewards` (experience, chits,
/// items, a good deed for the one it was done for, standing, a guild), once; a stage's
/// `reward` step pays as the stage starts; an ending stage's own rewards replace the quest's,
/// and a quest failed pays only those. What was paid is kept on the run (and saved) and told
/// as `rewarded`. A part the RPG refuses says why, and `<<reward>>` pays from a conversation.
#[test]
fn a_quest_pays_its_rewards_once_when_it_ends() {
    let folder = Folder::new();
    folder.write("quests/cellar.quest", CELLAR_QUEST);
    folder.write(
        "dialogue/guild.yarn",
        "title: Start\n---\nAda: The Circuit, then?\n<<reward join brass_circuit>>\n\
         <<if ok()>>\nAda: Welcome.\n<<else>>\nAda: {why()}\n<<endif>>\n===\n",
    );
    let mut app = app_in(&folder.0);
    let calls = rpg_rewards(&mut app);
    app.world.spawn((
        Name::new("Player"),
        Transform::default(),
        engine_world::Interactor,
    ));
    app.world.spawn((
        Name::new("Ada"),
        Transform::from_xyz(3.0, 0.0, 0.0),
        crate::quest_world::Talk {
            tags: vec!["innkeeper".into()],
            ..Default::default()
        },
    ));
    app.update_n(2);
    console(&mut app, "startquest cellar");
    app.update_n(3);
    // The first stage's own step.
    assert_eq!(
        calls_of(&calls, "rpg.standing"),
        vec![json!({"key": "the Valley", "add": 2.0})]
    );
    assert_eq!(
        quest(&mut app, "cellar")["paid"],
        json!(["+2 standing with the Valley (now Known)"])
    );
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"down": true}}),
    )
    .unwrap();
    app.update_n(5);
    let q = quest(&mut app, "cellar");
    assert_eq!(q["state"], "completed", "{q}");
    assert_eq!(
        q["paid"],
        json!([
            "+2 standing with the Valley (now Known)",
            "50 xp",
            "10 chits",
            "rope \u{d7}2",
            "a deed: help, for Ada",
            "+5 standing with thieves_guild (now Known)",
            "joined thieves_guild"
        ]),
        "{q}"
    );
    assert_eq!(
        calls_of(&calls, "rpg.grant_xp"),
        vec![json!({"amount": 50, "why": "The Cellar"})]
    );
    assert_eq!(
        calls_of(&calls, "rpg.give"),
        vec![
            json!({"item": "chit", "count": 10}),
            json!({"item": "rope", "count": 2})
        ]
    );
    assert_eq!(
        calls_of(&calls, "rpg.deed"),
        vec![json!({"kind": "help", "to": "Ada", "text": "Cleared the cellar"})]
    );
    assert_eq!(
        calls_of(&calls, "rpg.join"),
        vec![json!({"faction": "thieves_guild"})]
    );
    let told = happened(&app, "rewarded");
    assert_eq!(told.len(), 2, "the stage's step and the ending");
    assert_eq!(told[1].target, "cellar");
    assert!(told[1].item.contains("50 xp"), "{}", told[1].item);
    // Paid once: more frames, a save and a load pay nothing again.
    let n = calls.lock().unwrap().len();
    app.update_n(10);
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
    app.update_n(10);
    assert_eq!(calls.lock().unwrap().len(), n);
    assert_eq!(
        quest(&mut app, "cellar")["paid"].as_array().unwrap().len(),
        7
    );

    // Failed: only the fail stage's own (a trespass on Ada), not the quest's.
    console(&mut app, "resetquest cellar");
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"ran": true, "down": null}}),
    )
    .unwrap();
    calls.lock().unwrap().clear();
    console(&mut app, "startquest cellar");
    app.update_n(6);
    let q = quest(&mut app, "cellar");
    assert_eq!(q["state"], "failed", "{q}");
    assert_eq!(
        calls_of(&calls, "rpg.deed"),
        vec![json!({"kind": "trespass", "to": "Ada"})]
    );
    assert!(calls_of(&calls, "rpg.grant_xp").is_empty());
    assert_eq!(
        q["paid"],
        json!([
            "+2 standing with the Valley (now Known)",
            "a deed: trespass, for Ada"
        ])
    );

    // From a conversation: a part refused says why.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/guild.yarn", "node": "Start", "owner": "Ada"}),
    )
    .unwrap();
    assert_eq!(
        lines_until_done(&mut app, 60),
        vec![
            "The Circuit, then?",
            "joined brass_circuit (not paid: The Brass Circuit takes no members)"
        ]
    );
}

/// A test town where people think of the player as the RPG's reputation would have them:
/// standing.yarn, talk.yarn and jobs.yarn, a shepherd, and the watchman a watchman by tag.
fn regard_town() -> (LawTown, Entity) {
    let mut t = law_town(100);
    for f in ["standing", "talk", "jobs"] {
        let src = match f {
            "standing" => include_str!("../../../assets/rpg/scripts/dialogue/shared/standing.yarn"),
            "talk" => include_str!("../../../assets/rpg/scripts/dialogue/shared/talk.yarn"),
            _ => include_str!("../../../assets/rpg/scripts/dialogue/shared/jobs.yarn"),
        };
        t._folder.write(&format!("dialogue/shared/{f}.yarn"), src);
    }
    t._folder.write(
        "dialogue/ask.yarn",
        "title: Ask\n---\n_: Yes?\n-> Lend me a hand. #check:persuade:8\n    _: Fine.\n===\n",
    );
    let guard = t.guard;
    t.app
        .world
        .entity_mut(guard)
        .insert(crate::quest_world::Talk {
            tags: vec!["watch".into()],
            ..Default::default()
        });
    let shepherd = t
        .app
        .world
        .spawn((
            Name::new("Shepherd"),
            Transform::from_xyz(1.0, 0.0, 2.0),
            crate::quest_world::Talk {
                tags: vec!["shepherd".into()],
                ..Default::default()
            },
        ))
        .id();
    t.app.update_n(2);
    (t, shepherd)
}

fn think(app: &mut App, who: Entity, of: Entity, tier: engine_world::RegardTier, fears: bool) {
    let value = match tier.index() {
        -2 => -60,
        -1 => -24,
        0 => 0,
        1 => 15,
        2 => 40,
        3 => 70,
        _ => 95,
    };
    app.world.entity_mut(who).insert(engine_world::Regard {
        of,
        value,
        tier,
        fears,
    });
}

/// The greeting someone gives the player (talk.yarn's Talk: the best Greeting, then topics).
fn greeting(app: &mut App, owner: &str) -> (String, Vec<String>) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/talk.yarn", "node": "Talk", "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..120 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    let lines = said(app);
    let topics = story_now(app)["options"]
        .as_array()
        .map(|o| {
            o.iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    // Goodbye, so the next talk starts clean.
    if !story_now(app).is_null() {
        let n = story_now(app)["options"].as_array().map_or(1, Vec::len);
        call_api(&mut app.world, "story.choose", json!({"index": n})).unwrap();
        app.update_n(3);
    }
    (lines.first().cloned().unwrap_or_default(), topics)
}

/// People greet the player by what they think of them (the RPG's Regard, Round 48): a stranger
/// plainly, the distrusted and hated curtly, the watch with a warning, the respected and above
/// warmly, and one who knows they killed sends them off. Jobs aren't offered by one who thinks
/// ill of them; a skill check counts the regard; a watchman who respects them lets a small
/// matter go on their word.
#[test]
fn people_greet_and_deal_with_the_player_by_what_they_think_of_them() {
    use engine_world::RegardTier as T;
    let (
        LawTown {
            mut app,
            player,
            guard,
            merchant,
            _folder: _keep,
            ..
        },
        shepherd,
    ) = regard_town();
    // By day (the night's own greeting is as specific as the cold ones).
    night_at(&mut app, 10.0);
    let plain = [
        "Morning.",
        "You're Ostrow's hand, aren't you?",
        "Something you need?",
    ];
    let (first, _) = greeting(&mut app, "Merchant Ilse");
    assert!(plain.contains(&first.as_str()), "a stranger: {first}");
    for (tier, fears, want) in [
        (
            T::Distrusted,
            false,
            &["What do you want?", "Make it quick. I've work."][..],
        ),
        (
            T::Hated,
            false,
            &[
                "You. Say what you want and get out of my sight.",
                "I know what you are. Be quick about it.",
            ][..],
        ),
        (
            T::Unknown,
            true,
            &[
                "Stay back! I've done nothing to you!",
                "Don't. Please. Just go.",
            ][..],
        ),
        (
            T::Respected,
            false,
            &["Good to see you.", "Ah, it's you. What can I do for you?"][..],
        ),
        (
            T::Honoured,
            false,
            &[
                "Well met! It's good to have you back.",
                "There's a face I'm glad of. What do you need?",
            ][..],
        ),
        (
            T::Revered,
            false,
            &["Well met, friend! The Valley owes you, and I don't forget it."][..],
        ),
    ] {
        think(&mut app, merchant, player, tier, fears);
        let (first, topics) = greeting(&mut app, "Merchant Ilse");
        assert!(want.contains(&first.as_str()), "{tier:?}: {first}");
        if fears {
            assert!(topics.is_empty(), "sent off: {topics:?}");
        }
        if tier.ill() {
            assert!(
                topics.contains(&"What would it take to set things right between us?".into()),
                "{topics:?}"
            );
        }
    }
    // One who thinks of someone else: not them.
    think(&mut app, merchant, shepherd, T::Hated, false);
    let (first, _) = greeting(&mut app, "Merchant Ilse");
    assert!(plain.contains(&first.as_str()), "{first}");

    // The watch.
    think(&mut app, guard, player, T::Distrusted, false);
    let (first, _) = greeting(&mut app, "Watchman Aldo");
    assert_eq!(
        first,
        "I've my eye on you. Walk on, and keep your hands to yourself."
    );

    // Work: not for one they think ill of.
    let (_, topics) = greeting(&mut app, "Shepherd");
    assert!(topics.contains(&"You look worried.".into()), "{topics:?}");
    think(&mut app, shepherd, player, T::Distrusted, false);
    let (first, topics) = greeting(&mut app, "Shepherd");
    assert!(first == "What do you want?" || first.starts_with("Make it quick"));
    assert!(!topics.contains(&"You look worried.".into()), "{topics:?}");
    assert!(topics.contains(&"Any work going?".into()), "{topics:?}");

    // A check counts it.
    think(&mut app, merchant, player, T::Distrusted, false);
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/ask.yarn", "node": "Ask", "owner": "Merchant Ilse"}),
    )
    .unwrap();
    options_shown(&mut app);
    let checks = story_now(&mut app)["checks"].clone();
    assert_eq!(
        checks[0]["bonuses"],
        json!([[-1.0, "Merchant Ilse distrusts you"]]),
        "{checks}"
    );
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": true}),
    )
    .unwrap();
    app.update_n(5);

    // A watchman who thinks well of them lets a trespass go on their word.
    think(&mut app, guard, player, T::Respected, false);
    tell(&mut app, "hue", player, Some(guard), "trespass", "market");
    tell(
        &mut app,
        "accost",
        player,
        Some(guard),
        "trespass",
        "market",
    );
    let options = options_shown(&mut app);
    assert_eq!(options[2], "You know me, Watchman Aldo.", "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 3})).unwrap();
    app.update_n(20);
    let l = law(&mut app);
    assert_eq!(l["regions"]["Brookfield"]["bounty"], 0, "{l}");
    assert_eq!(l["regions"]["Brookfield"]["history"][0]["how"], "let off");
    assert!(
        said(&mut app).contains(
            &"I do. That's the only reason you're walking away. Give it back and go.".into()
        ),
        "{:?}",
        said(&mut app)
    );
}

/// The Tangle (Round 48): one of the thieves' guild is known to the fence at once ("The Tangle
/// sent me"), and from its second rank she takes their hot goods too; a fence who trusts a
/// thief can put a word in (`<<reward join thieves_guild>>`). Goods given back asking nothing
/// are a good deed the owner knows of.
#[test]
fn the_tangle_opens_the_fence_and_goods_given_back_are_a_good_deed() {
    let (
        LawTown {
            mut app,
            _folder: _keep,
            ..
        },
        _imke,
        _bertil,
        sheet,
    ) = fence_town(json!([]));
    let calls = rpg_rewards(&mut app);
    // Not of the Tangle: no such word.
    talk_to(&mut app, "FenceAsk", "Imke Dunmore");
    let options = options_shown(&mut app);
    assert!(
        !options.iter().any(|o| o.starts_with("The Tangle")),
        "{options:?}"
    );
    call_api(&mut app.world, "story.stop", json!({})).ok();
    app.update_n(3);
    // An Outside Hand: known at once, but not trusted with hot goods yet.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"rank_thieves_guild": 1}}),
    )
    .unwrap();
    talk_to(&mut app, "FenceAsk", "Imke Dunmore");
    let options = options_shown(&mut app);
    let k = options
        .iter()
        .position(|o| o == "The Tangle sent me.")
        .unwrap_or_else(|| panic!("{options:?}"));
    call_api(&mut app.world, "story.choose", json!({"index": k + 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert!(
        lines.contains(&"Did it now. Then you're one of ours, and I'll not ask again.".into()),
        "{lines:?}"
    );
    let l = law(&mut app);
    assert_eq!(l["fences"][0]["known"], true, "{l}");
    let trusted = |app: &mut App| {
        let o = crate::story::named(&mut app.world, "Imke Dunmore");
        crate::bounty::info(&mut app.world, "fence_trusted", o)
    };
    assert_eq!(trusted(&mut app), json!(false));
    // A Thread: trusted.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"rank_thieves_guild": 2}}),
    )
    .unwrap();
    assert_eq!(trusted(&mut app), json!(true));

    // Not of the Tangle, but trusted: she puts a word in.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"rank_thieves_guild": null}}),
    )
    .unwrap();
    app.world
        .resource_mut::<crate::bounty::Law>()
        .fences
        .entry("Imke Dunmore".into())
        .or_default()
        .worth = crate::bounty::fence::TRUSTED;
    talk_to(&mut app, "TangleAsk", "Imke Dunmore");
    let options = options_shown(&mut app);
    assert_eq!(options, vec!["Put the word in.", "Not for me."]);
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "Done. You're an Outside Hand now. Don't make me sorry for it."
    );
    assert_eq!(
        calls_of(&calls, "rpg.join"),
        vec![json!({"faction": "thieves_guild"})]
    );

    // Old Bertil's pot given back, asking nothing: a good deed he knows of.
    sheet.lock().unwrap()["belongings"]["stacks"] = json!([
        {"item": "copper_pot", "name": "Copper pot", "count": 1, "value_chits": 40,
         "stolen_from": "Old Bertil"}
    ]);
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/fence.yarn", "node": "GiveBack", "owner": "Old Bertil"}),
    )
    .unwrap();
    let options = options_shown(&mut app);
    assert!(options[1].starts_with("In the wrong hands"), "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 2})).unwrap();
    lines_until_done(&mut app, 120);
    let deeds = calls_of(&calls, "rpg.deed");
    assert_eq!(deeds.len(), 1, "{deeds:?}");
    assert_eq!(deeds[0]["kind"], "gift");
    assert_eq!(deeds[0]["to"], "Old Bertil");
    assert_eq!(deeds[0]["known_by"], 1);
}

/// Everyone's pockets, as the RPG's `rpg.describe` gives them, by entity bits (the player's
/// under 0).
type Pockets = Arc<std::sync::Mutex<std::collections::BTreeMap<u64, Value>>>;

/// The law town robbed: a robber (Wat) near the watch with what they took in their pockets,
/// the RPG's pockets per person (describe, confiscate, pay and give by `who`), NPC AI's errands
/// and orders noted, and the robber's file, the shared talk and the quest.
fn robbed_town() -> (LawTown, Entity, Calls, Pockets) {
    let mut t = law_town(100);
    t._folder.write(
        "dialogue/shared/robbed.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/robbed.yarn"),
    );
    t._folder.write(
        "dialogue/shared/talk.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/talk.yarn"),
    );
    t._folder.write(
        "quests/robbed_on_the_road.quest",
        include_str!("../../../assets/rpg/scripts/quests/robbed_on_the_road.quest"),
    );
    let guard = t.guard;
    t.app
        .world
        .entity_mut(guard)
        .insert(crate::quest_world::Talk {
            tags: vec!["watch".into()],
            ..Default::default()
        });
    let wat = t
        .app
        .world
        .spawn((Name::new("Wat"), Transform::from_xyz(40.0, 0.0, 0.0)))
        .id();
    let pockets: Pockets = Default::default();
    {
        let mut p = pockets.lock().unwrap();
        p.insert(0, json!({"chits": 100, "stacks": []}));
        p.insert(
            wat.to_bits(),
            json!({"chits": 46, "stacks": [
                {"item": "pitchfork", "name": "Pitchfork", "count": 1, "value_chits": 30,
                 "stolen_from": "Player"},
                {"item": "knife", "name": "Knife", "count": 1, "value_chits": 8,
                 "stolen_from": null}
            ]}),
        );
    }
    let calls: Calls = Default::default();
    let key = |args: &Value| args["who"].as_u64().unwrap_or(0);
    {
        let p = pockets.clone();
        t.app
            .register_api("rpg.describe", "test", "{}", move |_, args| {
                let p = p.lock().unwrap();
                Ok(json!({"belongings": p.get(&key(&args)).cloned().unwrap_or(json!({}))}))
            });
    }
    {
        let (p, calls) = (pockets.clone(), calls.clone());
        t.app.register_api("rpg.pay", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("rpg.pay".into(), args.clone()));
            let mut p = p.lock().unwrap();
            let b = p
                .entry(key(&args))
                .or_insert(json!({"chits": 0, "stacks": []}));
            let have = b["chits"].as_u64().unwrap_or(0);
            let want = args["amount"].as_u64().unwrap_or(0);
            if want > have {
                return Ok(json!({"ok": false, "why": "You haven't the chits."}));
            }
            b["chits"] = json!(have - want);
            Ok(json!({"ok": true}))
        });
    }
    {
        let (p, calls) = (pockets.clone(), calls.clone());
        t.app
            .register_api("rpg.give", "test", "{}", move |_, args| {
                calls
                    .lock()
                    .unwrap()
                    .push(("rpg.give".into(), args.clone()));
                let mut p = p.lock().unwrap();
                let b = p
                    .entry(key(&args))
                    .or_insert(json!({"chits": 0, "stacks": []}));
                let n = args["count"].as_u64().unwrap_or(1);
                if args["item"] == "chit" {
                    b["chits"] = json!(b["chits"].as_u64().unwrap_or(0) + n);
                } else {
                    b["stacks"].as_array_mut().unwrap().push(
                        json!({"item": args["item"], "name": args["item"], "count": n,
                           "value_chits": 0, "stolen_from": null}),
                    );
                }
                Ok(json!({"ok": true}))
            });
    }
    {
        let (p, calls) = (pockets.clone(), calls.clone());
        t.app
            .register_api("rpg.confiscate", "test", "{}", move |_, args| {
                calls
                    .lock()
                    .unwrap()
                    .push(("rpg.confiscate".into(), args.clone()));
                let mut p = p.lock().unwrap();
                let b = p
                    .entry(key(&args))
                    .or_insert(json!({"chits": 0, "stacks": []}));
                let owner = args["owner"].as_str().unwrap_or_default().to_string();
                let (taken, kept): (Vec<Value>, Vec<Value>) = b["stacks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .cloned()
                    .partition(|s| s["stolen_from"] == json!(owner));
                b["stacks"] = json!(kept);
                Ok(json!({"ok": true, "taken": taken}))
            });
    }
    for api in ["npc.errand", "npc.order"] {
        let calls = calls.clone();
        t.app.register_api(api, "test", "{}", move |_, args| {
            calls.lock().unwrap().push((api.into(), args.clone()));
            Ok(json!({"ok": true}))
        });
    }
    call_api(&mut t.app.world, "story.quests", json!({})).unwrap();
    t.app.update_n(2);
    (t, wat, calls, pockets)
}

/// The RPG's word that the player was robbed (and, before it, put down).
fn rob(app: &mut App, robber: Entity, player: Entity, item: &str, chits: u64) {
    let mut m = app
        .world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>();
    m.write(engine_world::StoryEvent {
        kind: "defeated".into(),
        actor: Some(robber),
        target: Some(player),
        item: "outcome.robbed".into(),
        place: "market".into(),
        amount: 0.0,
    });
    m.write(engine_world::StoryEvent {
        kind: "robbed".into(),
        actor: Some(robber),
        target: Some(player),
        item: format!("item.{item}"),
        place: "market".into(),
        amount: chits as f64,
    });
}

fn quest_now(app: &mut App, id: &str) -> Value {
    let all = call_api(&mut app.world, "story.quests", json!({})).unwrap();
    all.as_array()
        .and_then(|a| a.iter().find(|q| q["id"] == id).cloned())
        .unwrap_or(Value::Null)
}

/// Robbed on the road (Round 49): the law keeps the robbery and a quest starts to get it back,
/// the robber marked. The robber greets the one they put down (worse the second time), can be
/// made to give it back, or sells back what they took for its worth; what goes from their
/// pockets otherwise (lifted back) is back too.
#[test]
fn a_robbery_starts_a_quest_and_the_robber_gives_it_back_or_sells_it() {
    let (
        LawTown {
            mut app,
            player,
            _folder: _keep,
            ..
        },
        wat,
        calls,
        pockets,
    ) = robbed_town();
    night_at(&mut app, 10.0);
    rob(&mut app, wat, player, "pitchfork", 40);
    app.update_n(4);
    let l = law(&mut app);
    let r = &l["robbed"][0];
    assert_eq!(r["by"], "Wat", "{l}");
    assert_eq!(r["what"], "your purse (40 chits) and the pitchfork", "{l}");
    assert_eq!(r["worth"], 30, "{l}");
    assert_eq!(r["owed"], 70, "{l}");
    assert_eq!(r["state"], "not told to the watch", "{l}");
    assert!(noted(&l, "put down by Wat"), "{l}");
    assert!(
        noted(
            &l,
            "robbed by Wat at the market: your purse (40 chits) and the pitchfork"
        ),
        "{l}"
    );
    // The quest to get it back, the robber marked.
    let q = quest_now(&mut app, "robbed_on_the_road");
    assert_eq!(q["state"], "active", "{q}");
    assert_eq!(q["roles"]["robber"], "Wat", "{q}");
    assert_eq!(q["objectives"][0]["at"], "@robber", "{q}");

    // The robber remembers: once, then twice.
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"beaten_by_wat": 1}}),
    )
    .unwrap();
    let (hello, topics) = greeting(&mut app, "Wat");
    assert!(
        [
            "Well, look who's up. Head still ringing?",
            "You again? Thought you'd have learnt to keep off my road."
        ]
        .contains(&hello.as_str()),
        "{hello}"
    );
    assert!(
        topics.contains(&"Give back what you took.".to_string()),
        "{topics:?}"
    );
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"beaten_by_wat": 2}}),
    )
    .unwrap();
    let (hello, _) = greeting(&mut app, "Wat");
    assert!(
        [
            "You again? That's twice I've put you on your back. Some never learn.",
            "Back for more? You've a hard head, I'll give you that."
        ]
        .contains(&hello.as_str()),
        "{hello}"
    );

    // Made to give it back: the watch named.
    let give = |app: &mut App| {
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/robbed.yarn", "node": "GiveItBack", "owner": "Wat"}),
        )
        .unwrap();
    };
    give(&mut app);
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec![
            "Give it back, or the watch hears your name.",
            "I'll buy it back. (30 chits)",
            "Then I'll take it off you.",
            "Never mind."
        ]
    );
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": true}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert!(
        lines.contains(&"What, your purse (40 chits) and the pitchfork? Finders keepers.".into()),
        "{lines:?}"
    );
    assert_eq!(
        lines.last().unwrap(),
        "All right! All right. Take it, and we never met."
    );
    let p = pockets.lock().unwrap().clone();
    assert_eq!(p[&wat.to_bits()]["chits"], 6, "{p:?}");
    assert_eq!(p[&0]["chits"], 140, "{p:?}");
    assert!(p[&0]["stacks"].to_string().contains("pitchfork"), "{p:?}");
    let l = law(&mut app);
    assert_eq!(l["robbed"][0]["how"], "given", "{l}");
    assert!(noted(&l, "Wat gave back 40 chits and the pitchfork"), "{l}");
    app.update_n(6);
    // Done once, and ready for the next robbery (it comes back).
    let q = quest_now(&mut app, "robbed_on_the_road");
    assert_eq!(
        (q["state"].as_str(), q["times"].as_u64()),
        (Some("inactive"), Some(1)),
        "{q}"
    );

    // Robbed again: bought back for its worth this time, and they keep the purse.
    pockets.lock().unwrap().insert(
        wat.to_bits(),
        json!({"chits": 25, "stacks": [
            {"item": "lantern", "name": "Lantern", "count": 1, "value_chits": 12,
             "stolen_from": "Player"}
        ]}),
    );
    rob(&mut app, wat, player, "lantern", 25);
    app.update_n(4);
    assert_eq!(quest_now(&mut app, "robbed_on_the_road")["state"], "active");
    give(&mut app);
    let options = options_shown(&mut app);
    assert_eq!(options[1], "I'll buy it back. (12 chits)", "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 2})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "Pleasure doing business. Mind the road."
    );
    let p = pockets.lock().unwrap().clone();
    assert_eq!(p[&0]["chits"], 128, "paid 12: {p:?}");
    assert!(p[&0]["stacks"].to_string().contains("lantern"), "{p:?}");
    assert_eq!(
        p[&wat.to_bits()]["chits"],
        37,
        "Wat keeps the purse and the 12: {p:?}"
    );
    let l = law(&mut app);
    assert_eq!(l["robbed"][1]["how"], "bought", "{l}");
    assert!(
        noted(
            &l,
            "bought the lantern back from Wat for 12 chits; they keep your 25 chits"
        ),
        "{l}"
    );

    // Robbed a third time: lifted back off them, the law sees it gone from their pockets.
    pockets.lock().unwrap().insert(
        wat.to_bits(),
        json!({"chits": 10, "stacks": [
            {"item": "rope", "name": "Rope", "count": 1, "value_chits": 4,
             "stolen_from": "Player"}
        ]}),
    );
    rob(&mut app, wat, player, "rope", 10);
    app.update_n(80);
    let l = law(&mut app);
    assert_eq!(l["robbed"][2]["how"], "", "{l}");
    pockets
        .lock()
        .unwrap()
        .insert(wat.to_bits(), json!({"chits": 0, "stacks": []}));
    app.update_n(80);
    let l = law(&mut app);
    assert_eq!(l["robbed"][2]["how"], "got_back", "{l}");
    assert!(
        noted(&l, "got back your purse (10 chits) and the rope off Wat"),
        "{l}"
    );
    assert!(calls_of(&calls, "npc.order").is_empty());
}

/// Told of a robbery, a watchman goes for a robber near enough, takes them for robbery (his
/// words over his head), takes what was the player's off them and walks them to the lockup; the
/// goods are collected from the watch. A robber not taken in the days allowed, and the region
/// answers for the robbery (the Statute of Winchester's hundred).
#[test]
fn told_the_watch_takes_the_robber_and_the_region_answers_for_one_not_taken() {
    let (
        LawTown {
            mut app,
            player,
            guard,
            _folder: _keep,
            ..
        },
        wat,
        calls,
        pockets,
    ) = robbed_town();
    night_at(&mut app, 10.0);
    rob(&mut app, wat, player, "pitchfork", 40);
    app.update_n(4);
    let report = |app: &mut App| {
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/law.yarn", "node": "Robbed", "owner": "Watchman Aldo"}),
        )
        .unwrap();
    };
    report(&mut app);
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec![
            "Wat. They took my purse (40 chits) and the pitchfork.",
            "Never mind."
        ]
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "Wat? They've not gone far. Wait here."
    );
    let errands = calls_of(&calls, "npc.errand");
    assert_eq!(
        errands[0],
        json!({"who": guard.to_bits(), "task": "ask", "whom": wat.to_bits(), "run": true,
               "name": "law.robber"})
    );
    let l = law(&mut app);
    assert_eq!(l["fetching"], "Watchman Aldo goes for Wat", "{l}");
    // He reaches them: the taking.
    tell(&mut app, "ask", guard, Some(wat), "law.robber", "");
    app.update_n(6);
    let heard = said(&mut app);
    assert!(
        heard.contains(&"Wat! In the Seal's name, you're taken, for robbery on the road.".into()),
        "{heard:?}"
    );
    let p = pockets.lock().unwrap().clone();
    assert_eq!(p[&wat.to_bits()]["chits"], 6, "{p:?}");
    assert_eq!(
        p[&wat.to_bits()]["stacks"].as_array().unwrap().len(),
        1,
        "only the knife left: {p:?}"
    );
    let errands = calls_of(&calls, "npc.errand");
    assert_eq!(errands[1]["who"], wat.to_bits());
    assert_eq!(errands[1]["name"], "law.robber_cell");
    assert_eq!(errands[1]["at"], json!([20.0, 0.0, 0.0]));
    assert_eq!(errands[2]["task"], "follow");
    let l = law(&mut app);
    assert_eq!(
        l["fetching"], "Watchman Aldo walks Wat to the lockup",
        "{l}"
    );
    assert!(
        noted(
            &l,
            "Watchman Aldo takes Wat for robbery: 40 chits and the pitchfork held for you; to the Brookfield lockup"
        ),
        "{l}"
    );
    tell(&mut app, "arrive", wat, None, "law.robber_cell", "");
    app.update_n(3);
    let l = law(&mut app);
    assert!(l["fetching"].is_null(), "{l}");
    assert!(
        noted(&l, "Wat is held in the Brookfield lockup for robbery"),
        "{l}"
    );
    assert_eq!(
        calls_of(&calls, "npc.errand").last().unwrap(),
        &json!({"who": guard.to_bits(), "off": true})
    );
    // Collected from the watch.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/talk.yarn", "node": "Talk", "owner": "Watchman Aldo"}),
    )
    .unwrap();
    let topics = options_shown(&mut app);
    let k = topics
        .iter()
        .position(|t| t == "Did you get my things back?")
        .unwrap_or_else(|| panic!("{topics:?}"));
    call_api(&mut app.world, "story.choose", json!({"index": k + 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert!(
        lines.contains(
            &"We did. 40 chits and the pitchfork, as they were found on them. Count them.".into()
        ),
        "{lines:?}"
    );
    let p = pockets.lock().unwrap().clone();
    assert_eq!(p[&0]["chits"], 140, "{p:?}");
    let l = law(&mut app);
    assert_eq!(l["robbed"][0]["how"], "collected", "{l}");
    assert_eq!(l["robbed"][0]["state"], "collected from the watch", "{l}");

    // A robber the watch can't reach: the hue raised, and the region answers in 3 days.
    let nell = app
        .world
        .spawn((
            Name::new("Cutpurse Nell"),
            Transform::from_xyz(900.0, 0.0, 0.0),
        ))
        .id();
    pockets.lock().unwrap().insert(
        nell.to_bits(),
        json!({"chits": 20, "stacks": [
            {"item": "boots", "name": "Good boots", "count": 1, "value_chits": 25,
             "stolen_from": "Player"}
        ]}),
    );
    rob(&mut app, nell, player, "boots", 20);
    app.update_n(4);
    report(&mut app);
    options_shown(&mut app);
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        &lines[lines.len() - 2..],
        &[
            "Then the hue's raised, town to town. If they're taken, you'll have yours back.",
            "And if they're not taken in 3 days, Brookfield answers for it. That's the law."
        ]
    );
    let l = law(&mut app);
    assert!(l["fetching"].is_null(), "{l}");
    assert_eq!(
        l["robbed"][1]["state"], "told Watchman Aldo; Brookfield answers in 3 d",
        "{l}"
    );
    stay(&mut app, player, DVec3::new(2.0, 0.0, 1.0), 73.0);
    let l = law(&mut app);
    assert!(
        noted(
            &l,
            "Cutpurse Nell not taken in 3 days: Brookfield answers for the robbery (45 chits)"
        ),
        "{l}"
    );
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/law.yarn", "node": "Answers", "owner": "Watchman Aldo"}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(lines.last().unwrap(), "45 chits, for what was taken.");
    let p = pockets.lock().unwrap().clone();
    assert_eq!(p[&0]["chits"], 185, "{p:?}");
    let l = law(&mut app);
    assert_eq!(l["robbed"][1]["how"], "answered", "{l}");
    assert!(
        noted(
            &l,
            "Brookfield answers for the robbery by Cutpurse Nell: 45 chits paid"
        ),
        "{l}"
    );
}

// ------------------------------------------------------------------------------- bouts

/// NPC AI's fighter health as the type registry has it (a stand-in of the same name).
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct NpcVitals {
    health: f32,
    max_health: f32,
    downed: bool,
}

/// The RPG's mark on a foe (a stand-in of the same name).
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Foe(String);

/// The law town with an arena (a ring 10 m round [40, 0, 0]), its trainer, a bout fighter
/// with NPC AI's health, the referee's calls, and NPC AI's orders noted. Frames are 0.1 s.
fn arena_town() -> (LawTown, Entity, Entity) {
    let mut t = law_town(100);
    t._folder.write(
        "dialogue/shared/bout.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/bout.yarn"),
    );
    t._folder.write(
        "places/arena.places",
        r#"[{ "id": "arena", "name": "the arena", "kind": "arena", "region": "Brookfield", "at": [40, 0, 0], "radius": 12 }]"#,
    );
    let app = &mut t.app;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.1 });
    if !app
        .world
        .contains_resource::<bevy_ecs::message::Messages<engine_world::DamageEvent>>()
    {
        app.add_message::<engine_world::DamageEvent>();
    }
    if !app
        .world
        .contains_resource::<bevy_ecs::message::Messages<engine_world::Died>>()
    {
        app.add_message::<engine_world::Died>();
    }
    if !app
        .world
        .contains_resource::<bevy_ecs::message::Messages<engine_world::MindEffect>>()
    {
        app.add_message::<engine_world::MindEffect>();
    }
    app.register_component::<NpcVitals>("test: NPC AI's health");
    app.register_component::<Foe>("test: the RPG's foe kind");
    {
        let calls = t.calls.clone();
        app.register_api("npc.order", "test", "{}", move |_, args| {
            calls
                .lock()
                .unwrap()
                .push(("npc.order".into(), args.clone()));
            Ok(json!({"ok": true}))
        });
    }
    let trainer = app
        .world
        .spawn((
            Name::new("Arena trainer"),
            Transform::from_xyz(40.0, 0.0, 8.0),
            crate::quest_world::Talk {
                tags: vec!["trainer".into()],
                ..Default::default()
            },
        ))
        .id();
    let fighter = app
        .world
        .spawn((
            Name::new("Bout fighter 1"),
            Transform::from_xyz(42.0, 0.0, 0.0),
            NpcVitals {
                health: 100.0,
                max_health: 100.0,
                downed: false,
            },
        ))
        .id();
    // The place files are looked at again every half second.
    app.update_n(8);
    (t, trainer, fighter)
}

fn bout_state(app: &mut App) -> Value {
    call_api(&mut app.world, "story.bout", json!({})).unwrap()
}

fn blow(app: &mut App, from: Entity, to: Entity, kind: engine_world::DamageKind, amount: f32) {
    app.world.write_message(engine_world::DamageEvent {
        target: to,
        amount,
        kind,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: Some(from),
    });
}

fn health_to(app: &mut App, e: Entity, h: f32) {
    app.world.get_mut::<NpcVitals>(e).unwrap().health = h;
}

fn place_at(app: &mut App, e: Entity, at: DVec3) {
    app.world.get_mut::<Transform>(e).unwrap().translation = at;
}

/// `n` frames, listening to what is said over heads.
fn frames(app: &mut App, n: usize, heard: &mut Vec<String>) {
    for _ in 0..n {
        app.update_n(1);
        hear(app, heard);
    }
}

fn heard_any(heard: &[String], texts: &[&str]) -> bool {
    heard.iter().any(|h| texts.iter().any(|t| h.ends_with(t)))
}

/// Into the ring, through the call: the bout fought.
fn to_the_call(app: &mut App, player: Entity, heard: &mut Vec<String>) {
    place_at(app, player, DVec3::new(38.0, 0.0, 0.0));
    frames(app, 2, heard);
    assert_eq!(
        bout_state(app)["now"]["phase"],
        "ready",
        "{}",
        bout_state(app)
    );
    frames(app, 32, heard);
    assert_eq!(
        bout_state(app)["now"]["phase"],
        "fight",
        "{}",
        bout_state(app)
    );
}

/// A fist fight refereed (Skyrim's brawl, Kingdom Come's tourney): the opponent marked a
/// duellist for the RPG and held at their mark till the player is in the ring; the call, then
/// "Fight!" and NPC AI's fighter set on the player; the beaten fighter yields before a blow
/// like the hardest one could kill them, calmed, held and kneeling, and the bout is the
/// player's. A blow at them after the call is a foul that loses it; a lost bout is fought
/// again with the opponent rested.
#[test]
fn a_fist_fight_is_called_when_the_beaten_fighter_yields() {
    let (mut t, _trainer, fighter) = arena_town();
    let (app, player) = (&mut t.app, t.player);
    let mut heard = Vec::new();
    let out = call_api(
        &mut app.world,
        "story.bout",
        json!({"id": "first_blood_1", "with": "Bout fighter 1", "rules": "fists",
               "referee": "Arena trainer", "at": [40, 0, 0], "place": "arena"}),
    )
    .unwrap();
    assert_eq!(out["ok"], true, "{out}");
    frames(app, 2, &mut heard);
    let s = bout_state(app);
    assert_eq!(s["now"]["phase"], "waiting", "{s}");
    assert_eq!(app.world.get::<Foe>(fighter).unwrap().0, "duellist");
    let orders = calls_of(&t.calls, "npc.order");
    assert_eq!(
        orders[0],
        json!({"ids": fighter.to_bits(), "order": {"hold": [42.0, 0.0, 0.0]}})
    );
    assert_eq!(fact(app, "bout_first_blood_1_won"), json!(false));

    to_the_call(app, player, &mut heard);
    assert!(
        heard_any(
            &heard,
            &[
                "To your marks. No killing in my ring.",
                "Fighters, to your marks. On my word, and not before."
            ]
        ),
        "{heard:?}"
    );
    assert!(heard_any(&heard, &["Fight!", "Go!"]), "{heard:?}");
    let orders = calls_of(&t.calls, "npc.order");
    assert_eq!(
        orders.last().unwrap(),
        &json!({"ids": fighter.to_bits(), "order": {"attack": player.to_bits()}})
    );

    // Blows: the hardest 20, so a fighter under 25 (a quarter, and 1.25 of 20) yields.
    blow(app, player, fighter, engine_world::DamageKind::Blunt, 20.0);
    health_to(app, fighter, 60.0);
    frames(app, 1, &mut heard);
    blow(app, fighter, player, engine_world::DamageKind::Slash, 8.0);
    blow(app, player, fighter, engine_world::DamageKind::Blunt, 12.0);
    health_to(app, fighter, 26.0);
    frames(app, 1, &mut heard);
    assert_eq!(
        bout_state(app)["now"]["phase"],
        "fight",
        "{}",
        bout_state(app)
    );
    blow(app, player, fighter, engine_world::DamageKind::Blunt, 10.0);
    health_to(app, fighter, 24.0);
    frames(app, 3, &mut heard);
    let s = bout_state(app);
    assert_eq!(s["now"]["phase"], "over", "{s}");
    assert_eq!(s["now"]["how"], "yielded", "{s}");
    assert_eq!(s["records"][0]["won"], true, "{s}");
    assert_eq!(s["records"][0]["blows"], 3, "{s}");
    assert_eq!(s["records"][0]["taken"], 1, "{s}");
    // The win is theirs once the ring is cleared.
    assert_eq!(fact(app, "bout_first_blood_1_won"), json!(false));
    assert_eq!(fact(app, "bout_first_blood_1_lost"), json!(false));
    let kneels = app
        .world
        .get::<engine_world::animation::AnimationParams>(fighter)
        .map(|p| p.get("surrender"));
    assert_eq!(kneels, Some(1.0));
    let orders = calls_of(&t.calls, "npc.order");
    assert_eq!(
        orders.last().unwrap(),
        &json!({"ids": fighter.to_bits(), "order": {"hold": [42.0, 0.0, 0.0]}})
    );
    assert!(
        heard_any(&heard, &["Enough! Enough, I yield!", "Hold! I yield!"]),
        "{heard:?}"
    );
    assert!(
        heard_any(
            &heard,
            &[
                "That's it! Bout fighter 1 yields. The bout is yours.",
                "Enough! Hold off, they've yielded. Yours."
            ]
        ),
        "{heard:?}"
    );
    let info = |app: &mut App, what: &str| crate::bout::info(&mut app.world, what, "");
    assert_eq!(info(app, "won"), json!(true));
    assert_eq!(info(app, "can_again"), json!(false));

    // Struck after the call: a foul, and the bout lost.
    frames(app, 13, &mut heard);
    blow(app, player, fighter, engine_world::DamageKind::Blunt, 5.0);
    frames(app, 2, &mut heard);
    let s = bout_state(app);
    assert_eq!(s["now"]["how"], "foul_yielded", "{s}");
    assert_eq!(s["records"].as_array().unwrap().len(), 1, "{s}");
    assert_eq!(s["records"][0]["won"], false, "{s}");
    assert_eq!(s["fouls"], 1, "{s}");
    assert_eq!(fact(app, "bout_first_blood_1_won"), json!(false));
    assert_eq!(fact(app, "bout_first_blood_1_lost"), json!(true));
    assert!(
        heard_any(
            &heard,
            &["They'd yielded! Foul! You've thrown the bout away, and my good opinion with it."]
        ),
        "{heard:?}"
    );

    // Fought again: the opponent rested and up off their knees.
    assert_eq!(info(app, "can_again"), json!(true));
    let out = call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    assert_eq!(out["ok"], true, "{out}");
    frames(app, 2, &mut heard);
    let s = bout_state(app);
    assert_eq!(s["now"]["phase"], "ready", "{s}");
    assert_eq!(s["now"]["try"], 2, "{s}");
    assert_eq!(app.world.get::<NpcVitals>(fighter).unwrap().health, 100.0);
    let kneels = app
        .world
        .get::<engine_world::animation::AnimationParams>(fighter)
        .map(|p| p.get("surrender"));
    assert_eq!(kneels, Some(0.0));
    assert_eq!(fact(app, "bout_first_blood_1_lost"), json!(false));
    // Won clean: the ring cleared five seconds after the call.
    frames(app, 32, &mut heard);
    assert_eq!(bout_state(app)["now"]["phase"], "fight");
    blow(app, player, fighter, engine_world::DamageKind::Blunt, 10.0);
    health_to(app, fighter, 20.0);
    frames(app, 2, &mut heard);
    assert_eq!(bout_state(app)["now"]["how"], "yielded");
    frames(app, 45, &mut heard);
    assert_eq!(fact(app, "bout_first_blood_1_won"), json!(false));
    frames(app, 10, &mut heard);
    assert_eq!(fact(app, "bout_first_blood_1_won"), json!(true));
}

/// What loses a bout, and what wins one: a blade in a fist fight, a blow before the call, the
/// first cut either way in a first-blood bout, leaving the ring, the RPG putting the player
/// down, giving up; and a fighter killed ends it with no winner.
#[test]
fn bouts_are_lost_by_fouls_cuts_and_leaving_and_won_by_first_blood() {
    let (mut t, _trainer, fighter) = arena_town();
    let (app, player) = (&mut t.app, t.player);
    let mut heard = Vec::new();
    let start = |app: &mut App, id: &str, rules: &str| {
        let out = call_api(
            &mut app.world,
            "story.bout",
            json!({"id": id, "with": "Bout fighter 1", "rules": rules,
                   "referee": "Arena trainer", "at": [40, 0, 0]}),
        )
        .unwrap();
        assert_eq!(out["ok"], true, "{out}");
    };
    let how = |app: &mut App| bout_state(app)["now"]["how"].clone();
    use engine_world::DamageKind::{Blunt, Magic, Slash};

    // Steel in a fist fight.
    start(app, "fists", "fists");
    to_the_call(app, player, &mut heard);
    blow(app, player, fighter, Slash, 15.0);
    frames(app, 2, &mut heard);
    assert_eq!(how(app), "foul_blade");
    assert!(
        heard_any(
            &heard,
            &["Steel in a fist fight? Foul! The bout's forfeit."]
        ),
        "{heard:?}"
    );
    // A blow before the call.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    frames(app, 2, &mut heard);
    place_at(app, player, DVec3::new(38.0, 0.0, 0.0));
    frames(app, 2, &mut heard);
    blow(app, player, fighter, Blunt, 5.0);
    frames(app, 2, &mut heard);
    assert_eq!(how(app), "foul_early");
    // A spell in a fist fight.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    to_the_call(app, player, &mut heard);
    blow(app, player, fighter, Magic, 5.0);
    frames(app, 2, &mut heard);
    assert_eq!(how(app), "foul_spell");
    assert_eq!(bout_state(app)["fouls"], 3);

    // First blood: the opponent's cut first loses it, the player's wins it; blunt blows don't.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    start(app, "blades", "first_blood");
    to_the_call(app, player, &mut heard);
    blow(app, player, fighter, Blunt, 5.0);
    frames(app, 1, &mut heard);
    assert_eq!(bout_state(app)["now"]["phase"], "fight");
    blow(app, fighter, player, Slash, 8.0);
    frames(app, 2, &mut heard);
    assert_eq!(how(app), "cut");
    assert_eq!(fact(app, "bout_blades_lost"), json!(true));
    assert!(
        heard_any(&heard, &["Blood! First blood to Bout fighter 1. Hold!"]),
        "{heard:?}"
    );
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    to_the_call(app, player, &mut heard);
    blow(app, player, fighter, Slash, 9.0);
    frames(app, 2, &mut heard);
    assert_eq!(how(app), "first_blood");
    frames(app, 55, &mut heard);
    assert_eq!(fact(app, "bout_blades_won"), json!(true));
    assert_eq!(bout_state(app)["records"].as_array().unwrap().len(), 5);

    // Anything goes: leaving the ring forfeits.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    start(app, "anything", "yield");
    to_the_call(app, player, &mut heard);
    blow(app, player, fighter, Magic, 5.0);
    frames(app, 1, &mut heard);
    assert_eq!(
        bout_state(app)["now"]["phase"],
        "fight",
        "spells are allowed"
    );
    place_at(app, player, DVec3::new(55.0, 0.0, 0.0));
    frames(app, 34, &mut heard);
    assert_eq!(how(app), "left");
    // Put down by the opponent: the RPG's lost bout.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    to_the_call(app, player, &mut heard);
    tell(
        app,
        "defeated",
        fighter,
        Some(player),
        "outcome.bout",
        "arena",
    );
    frames(app, 2, &mut heard);
    assert_eq!(how(app), "beaten");
    // Giving up.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    to_the_call(app, player, &mut heard);
    let out = call_api(&mut app.world, "story.bout", json!({"act": "yield"})).unwrap();
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(how(app), "gave_up");
    // Killed: no one wins, and it can't be fought again.
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    to_the_call(app, player, &mut heard);
    app.world.write_message(engine_world::Died {
        entity: fighter,
        killer: Some(player),
        cause: Slash,
        point: DVec3::ZERO,
    });
    app.world.get_mut::<NpcVitals>(fighter).unwrap().downed = true;
    frames(app, 2, &mut heard);
    let s = bout_state(app);
    assert_eq!(
        s["records"].as_array().unwrap().last().unwrap()["how"],
        "killed",
        "{s}"
    );
    assert_eq!(
        s["records"].as_array().unwrap().last().unwrap()["won"],
        Value::Null,
        "{s}"
    );
    assert_eq!(fact(app, "bout_anything_won"), json!(false));
    assert_eq!(fact(app, "bout_anything_lost"), json!(false));
    assert_eq!(
        crate::bout::info(&mut app.world, "can_again", ""),
        json!(false)
    );
    assert!(
        heard_any(&heard, &["Dead? In my ring? There's no winning that."]),
        "{heard:?}"
    );
}

/// First Blood as shipped, refereed: each stage's row starts its bout, a won bout moves the
/// quest on (the fighter taken away, the next brought in), a lost one is fought again by
/// asking the trainer, and a fighter killed in the ring fails it. The bouts are kept in the
/// story's save, and the law's fences, dead and robberies with them.
#[test]
fn first_blood_is_refereed_bout_by_bout() {
    let (mut t, trainer, fighter0) = arena_town();
    t._folder.write(
        "quests/first_blood.quest",
        include_str!("../../../assets/rpg/scripts/quests/first_blood.quest"),
    );
    t._folder.write(
        "dialogue/shared/jobs.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/jobs.yarn"),
    );
    let (app, player) = (&mut t.app, t.player);
    app.world.despawn(fighter0);
    let _ = trainer;
    let mut heard = Vec::new();
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "first_blood", None).unwrap();
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"first_blood_signed": true}}),
    )
    .unwrap();
    frames(app, 4, &mut heard);
    let stage = |app: &mut App| {
        let q = call_api(&mut app.world, "story.quests", json!({})).unwrap();
        q.as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == "first_blood")
            .map(|q| q["active"].clone())
            .unwrap_or(Value::Null)
    };
    assert_eq!(stage(app), json!(["fists"]));
    let s = bout_state(app);
    assert_eq!(s["now"]["id"], "first_blood_1", "{s}");
    assert_eq!(s["now"]["rules"], "fists", "{s}");
    assert_eq!(s["now"]["referee"], "Arena trainer", "{s}");
    assert_eq!(s["now"]["centre"], json!([40.0, 0.0, 0.0]), "{s}");
    // NPC AI's fighter, as the game would have it.
    let f1 = crate::story::named(&mut app.world, "Bout fighter 1").unwrap();
    app.world.entity_mut(f1).insert(NpcVitals {
        health: 100.0,
        max_health: 100.0,
        downed: false,
    });
    to_the_call(app, player, &mut heard);
    blow(app, player, f1, engine_world::DamageKind::Blunt, 15.0);
    health_to(app, f1, 20.0);
    frames(app, 4, &mut heard);
    assert_eq!(stage(app), json!(["fists"]), "not till the ring is cleared");
    frames(app, 55, &mut heard);
    assert_eq!(stage(app), json!(["blades"]));
    assert!(crate::story::named(&mut app.world, "Bout fighter 1").is_none());

    // Blades: cut first, lost; the trainer sends them in again; first blood wins it.
    let f2 = crate::story::named(&mut app.world, "Bout fighter 2").unwrap();
    app.world.entity_mut(f2).insert(NpcVitals {
        health: 100.0,
        max_health: 100.0,
        downed: false,
    });
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    frames(app, 2, &mut heard);
    assert_eq!(bout_state(app)["now"]["id"], "first_blood_2");
    to_the_call(app, player, &mut heard);
    blow(app, f2, player, engine_world::DamageKind::Slash, 10.0);
    frames(app, 2, &mut heard);
    assert_eq!(bout_state(app)["now"]["how"], "cut");
    assert_eq!(stage(app), json!(["blades"]));
    place_at(app, player, DVec3::new(2.0, 0.0, 1.0));
    frames(app, 30, &mut heard);
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/jobs.yarn", "node": "BoutAgain", "owner": "Arena trainer"}),
    )
    .unwrap();
    let lines = lines_until_done(app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "Again? Get your breath back, then into the ring."
    );
    let s = bout_state(app);
    assert_eq!(s["now"]["try"], 2, "{s}");
    to_the_call(app, player, &mut heard);
    blow(app, player, f2, engine_world::DamageKind::Slash, 10.0);
    frames(app, 60, &mut heard);
    assert_eq!(stage(app), json!(["anything"]));

    // Saved and loaded: the bouts fought, and the law's robberies, kept.
    app.world
        .resource_mut::<crate::bounty::Law>()
        .robbed
        .push(crate::bounty::robbed::Robbery {
            by: "Wat".into(),
            ..Default::default()
        });
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    app.world
        .resource_mut::<crate::bout::Bouts>()
        .records
        .clear();
    app.world
        .resource_mut::<crate::bounty::Law>()
        .robbed
        .clear();
    call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
    let s = bout_state(app);
    assert_eq!(s["records"].as_array().unwrap().len(), 3, "{s}");
    assert_eq!(s["now"], Value::Null, "a bout broken off by a load");
    assert_eq!(app.world.resource::<crate::bounty::Law>().robbed.len(), 1);
    // The third bout's row ran before the load: fought again by asking.
    assert_eq!(
        crate::bout::info(&mut app.world, "can_again", ""),
        json!(true)
    );
    call_api(&mut app.world, "story.bout", json!({"act": "again"})).unwrap();
    frames(app, 2, &mut heard);
    assert_eq!(bout_state(app)["now"]["id"], "first_blood_3");

    // Killed in the ring: the quest fails.
    let f3 = crate::story::named(&mut app.world, "Bout fighter 3").unwrap();
    app.world.write_message(engine_world::Died {
        entity: f3,
        killer: Some(player),
        cause: engine_world::DamageKind::Slash,
        point: DVec3::ZERO,
    });
    frames(app, 4, &mut heard);
    let q = call_api(&mut app.world, "story.quests", json!({})).unwrap();
    let fb = q
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "first_blood")
        .cloned()
        .unwrap();
    assert_eq!(fb["state"], "failed", "{fb}");
}

// ------------------------------------------------------------------ disguises (disguise.rs)

/// The regard town with disguise.yarn, a priest, a villager, and Halfbell's lockup post.
fn disguise_town() -> (LawTown, Entity, Entity) {
    let (mut t, shepherd) = regard_town();
    t._folder.write(
        "dialogue/shared/disguise.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/disguise.yarn"),
    );
    t._folder.write(
        "places/halfbell.places",
        r#"[{ "id": "halfbell.lockup.post", "name": "the lockup's guard post", "kind": "guard_post", "region": "Brookfield", "at": [6, 0, 2], "radius": 0.5 }]"#,
    );
    let priest = t
        .app
        .world
        .spawn((
            Name::new("Brother Anselm"),
            Transform::from_xyz(-1.0, 0.0, 2.0),
            crate::quest_world::Talk {
                tags: vec!["priest".into()],
                ..Default::default()
            },
        ))
        .id();
    // The place files are looked at again every half second.
    t.app.update_n(8);
    (t, shepherd, priest)
}

fn guises(app: &mut App) -> Value {
    call_api(&mut app.world, "story.disguise", json!({})).unwrap()
}

fn wear(app: &mut App, what: &str, quality: f64) {
    call_api(
        &mut app.world,
        "story.disguise",
        json!({"as": what, "quality": quality}),
    )
    .unwrap();
    app.update_n(2);
}

/// The lines the newest run said, once it has said at least one.
fn scene_lines(app: &mut App, n: usize) -> Vec<String> {
    for _ in 0..n {
        app.update_n(1);
        let s = said(app);
        if !s.is_empty() {
            return s;
        }
    }
    said(app)
}

/// In a disguise nobody has seen through, the player is a stranger: one who distrusts them
/// answers the coat instead (a watch coat: "Yes, watchman?"), the watch takes them for one of
/// their own and, at night, waves them on without the question; a priest's habit is "Father"
/// to the laity and "Brother" to a priest. Taken off, they are known again; every wearing is
/// kept, and the game (NPC AI) is told what is worn.
#[test]
fn people_talk_to_the_coat_not_the_face() {
    use engine_world::RegardTier as T;
    let (
        LawTown {
            mut app,
            player,
            guard,
            merchant,
            _folder: _keep,
            ..
        },
        shepherd,
        _priest,
    ) = disguise_town();
    night_at(&mut app, 10.0);
    think(&mut app, merchant, player, T::Distrusted, false);
    let cold = ["What do you want?", "Make it quick. I've work."];
    let (first, _) = greeting(&mut app, "Merchant Ilse");
    assert!(cold.contains(&first.as_str()), "{first}");

    wear(&mut app, "watch", 0.6);
    let g = guises(&mut app);
    assert_eq!(g["on"]["what"], "watch", "{g}");
    assert_eq!(g["chances"], 3, "{g}");
    assert!(
        happened(&app, "disguise")
            .iter()
            .any(|e| e.item == "watch" && e.actor == "Player"),
        "NPC AI told"
    );
    assert_eq!(
        call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"]["disguised"],
        "watch"
    );
    assert!(crate::standing::regard_of(&mut app.world, merchant).is_none());
    let deference = [
        "Yes, watchman? Is there trouble?",
        "I've done nothing, I swear it. What can I do for you, sir?",
    ];
    for who in ["Merchant Ilse", "Shepherd"] {
        let (first, _) = greeting(&mut app, who);
        assert!(deference.contains(&first.as_str()), "{who}: {first}");
    }
    let brother = [
        "Evening, brother. Quiet on your end?",
        "Which house are you out of? Never mind. We're all short-handed. What is it?",
    ];
    let (first, _) = greeting(&mut app, "Watchman Aldo");
    assert!(brother.contains(&first.as_str()), "{first}");
    assert!(crate::disguise::one_of_us(&app.world, guard));
    assert!(!crate::disguise::one_of_us(&app.world, shepherd));

    // The night's question: one of their own is waved on.
    night_at(&mut app, 23.0);
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let lines = scene_lines(&mut app, 60);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("one of ours") || l.contains("Evening, brother. Cold")),
        "{lines:?}"
    );
    let l = law(&mut app);
    assert_eq!(l["asked"], Value::Null, "no question: {l}");
    assert!(
        l["notes"].as_array().unwrap().iter().any(|n| n
            .as_str()
            .unwrap()
            .contains("takes them for one of the watch")),
        "{l}"
    );
    // NPC AI's watchman lets them by unasked: his word to a brother, once a night.
    tell(&mut app, "passed_as", player, Some(shepherd), "watch", "");
    tell(&mut app, "passed_as", player, Some(guard), "watch", "");
    app.update_n(2);
    tell(&mut app, "passed_as", player, Some(guard), "watch", "");
    app.update_n(2);
    let notes = guises(&mut app)["notes"].clone();
    let let_by: Vec<&Value> = notes
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| {
            n.as_str()
                .unwrap()
                .contains("took them for one of the watch")
        })
        .collect();
    assert_eq!(let_by.len(), 1, "{notes}");
    assert!(let_by[0].as_str().unwrap().starts_with("Watchman Aldo"));
    night_at(&mut app, 10.0);

    // A priest's habit.
    wear(&mut app, "priest", 0.8);
    let (first, _) = greeting(&mut app, "Merchant Ilse");
    assert!(
        [
            "Your blessing, Father.",
            "Good day to you, Father. Come to bless the road?"
        ]
        .contains(&first.as_str()),
        "{first}"
    );
    let (first, _) = greeting(&mut app, "Brother Anselm");
    assert_eq!(
        first,
        "Brother. You're not of our house, are you? Welcome, all the same."
    );

    // Off: known again.
    call_api(&mut app.world, "story.disguise", json!({"act": "off"})).unwrap();
    app.update_n(2);
    let (first, _) = greeting(&mut app, "Merchant Ilse");
    assert!(cold.contains(&first.as_str()), "{first}");
    let g = guises(&mut app);
    assert_eq!(g["on"], Value::Null, "{g}");
    let how: Vec<&str> = g["record"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["how"].as_str().unwrap())
        .collect();
    assert_eq!(how, vec!["changed", "taken off"], "{g}");
    assert!(!happened(&app, "undisguise").is_empty());
    assert_eq!(
        call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"]["disguised"],
        ""
    );
}

/// NPC AI's half-sure villager asks "Do I know you?": a lie talks them past it (a good disguise
/// counts in the check), three times to a wearing; a failed lie, or a fourth, and they see
/// through it. Seen through in the watch's colours is impersonating the watch, charged once,
/// and the watch told the face; NPC AI's own `unmasked` sees through it too, and a crime done
/// in it (`disguise_blown`) ends it.
#[test]
fn do_i_know_you_three_lies_hold_then_the_coat_is_seen_through() {
    let (
        LawTown {
            mut app,
            player,
            guard,
            merchant,
            _folder: _keep,
            ..
        },
        shepherd,
        _priest,
    ) = disguise_town();
    night_at(&mut app, 10.0);
    wear(&mut app, "watch", 0.9);
    // Talking to the shepherd when Ilse grows half sure: her question waits for the talk.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/talk.yarn", "node": "Talk", "owner": "Shepherd"}),
    )
    .unwrap();
    let topics = options_shown(&mut app);
    tell(&mut app, "suspicious", player, Some(merchant), "watch", "");
    app.update_n(3);
    assert_eq!(story_now(&mut app)["owner"], "Shepherd");
    assert_eq!(guises(&mut app)["asked"], Value::Null);
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": topics.len()}),
    )
    .unwrap();
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec![
            "You've mistaken me for someone.",
            "(Say nothing, and walk on.)"
        ]
    );
    let now = story_now(&mut app);
    assert_eq!(now["speaker"], "Merchant Ilse", "{now}");
    assert_eq!(
        now["text"],
        "Wait. You're not our watchman. Look at me. Do I know you?"
    );
    assert_eq!(
        now["checks"][0]["bonuses"],
        json!([[2.0, "A good watch disguise"]]),
        "{now}"
    );
    assert_eq!(guises(&mut app)["suspect"], json!(["Merchant Ilse"]));
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": true}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "Must have. Sorry. You've one of those faces."
    );
    assert!(
        happened(&app, "talked_past")
            .iter()
            .any(|e| e.target == "Merchant Ilse"),
        "NPC AI told"
    );
    let g = guises(&mut app);
    assert_eq!(g["chances"], 2, "{g}");
    assert_eq!(g["talked"], json!(["Merchant Ilse"]), "{g}");
    assert_eq!(g["suspect"], json!([]), "{g}");
    let (first, _) = greeting(&mut app, "Merchant Ilse");
    assert!(
        [
            "Sorry about before. You've one of those faces.",
            "No offence meant earlier. I took you for someone else."
        ]
        .contains(&first.as_str()),
        "{first}"
    );

    // The watchman asks; the lie fails: seen through, impersonating the watch.
    tell(&mut app, "suspicious", player, Some(guard), "watch", "");
    options_shown(&mut app);
    assert_eq!(
        story_now(&mut app)["text"],
        "Hold up. Which house are you out of? I don't know your face."
    );
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": false}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "No. I know you, and that's not your coat. Watch!"
    );
    assert!(
        happened(&app, "seen_through")
            .iter()
            .any(|e| e.target == "Watchman Aldo"),
        "NPC AI told"
    );
    let g = guises(&mut app);
    assert_eq!(g["seen"], json!(["Watchman Aldo"]), "{g}");
    assert_eq!(g["charged"], true, "{g}");
    let l = law(&mut app);
    let town = &l["regions"]["Brookfield"];
    assert_eq!(town["bounty"], json!(crate::bounty::IMPERSONATION), "{l}");
    assert_eq!(town["charges"][0]["crime"], "impersonation", "{l}");
    assert_eq!(town["charges"][0]["witness"], "Watchman Aldo", "{l}");
    assert!(
        happened(&app, "wanted")
            .iter()
            .any(|e| e.item == "impersonation"),
        "the watch told the face"
    );
    assert_eq!(
        call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"]["disguise_seen"],
        true
    );
    let (first, _) = greeting(&mut app, "Watchman Aldo");
    assert_eq!(
        first,
        "That's a watch coat, and you're no watchman. Where did you get it?"
    );
    // Stopped for it (NPC AI's watchman, who knows the face now; NPC AI names only four
    // crimes, so its word says "theft").
    tell(&mut app, "accost", player, Some(guard), "theft", "");
    let options = options_shown(&mut app);
    assert!(
        said(&mut app).contains(
            &"Take that coat off. You're no watchman, and wearing ours is a crime of its own."
                .to_string()
        ),
        "{:?}",
        said(&mut app)
    );
    assert_eq!(options[0], "I'll pay. (10 chits)", "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    lines_until_done(&mut app, 120);
    // The rest still don't know the face.
    assert!(crate::disguise::stranger_to(&app.world, shepherd));
    assert!(!crate::disguise::stranger_to(&app.world, guard));

    // Two more lies hold; a fourth nobody believes.
    for who in ["Shepherd", "Brother Anselm"] {
        let e = crate::story::named(&mut app.world, who).unwrap();
        tell(&mut app, "suspicious", player, Some(e), "watch", "");
        options_shown(&mut app);
        call_api(
            &mut app.world,
            "story.choose",
            json!({"index": 1, "pass": true}),
        )
        .unwrap();
        let lines = lines_until_done(&mut app, 120);
        assert_eq!(
            lines.last().unwrap(),
            "Must have. Sorry. You've one of those faces.",
            "{who}: a lie failed with one is no lie to the next"
        );
    }
    let g = guises(&mut app);
    assert_eq!(g["chances"], 0, "{g} {}", law(&mut app));
    let bertil = app
        .world
        .spawn((Name::new("Old Bertil"), Transform::from_xyz(1.0, 0.0, -1.0)))
        .id();
    tell(&mut app, "suspicious", player, Some(bertil), "watch", "");
    let options = options_shown(&mut app);
    assert_eq!(
        options,
        vec![
            "You've mistaken me for someone.",
            "(Say nothing, and walk on.)"
        ]
    );
    assert_eq!(story_now(&mut app)["checks"], json!([]), "no check left");
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "That's what you told the last one. I know you."
    );
    let g = guises(&mut app);
    assert_eq!(g["seen"], json!(["Watchman Aldo", "Old Bertil"]), "{g}");
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["charges"],
        json!([]),
        "paid, and charged once a wearing: {l}"
    );

    // NPC AI sure on its own; then a crime in it.
    tell(&mut app, "unmasked", player, Some(merchant), "watch", "");
    app.update_n(2);
    assert!(
        guises(&mut app)["seen"]
            .as_array()
            .unwrap()
            .contains(&json!("Merchant Ilse"))
    );
    tell(&mut app, "disguise_blown", player, None, "watch", "");
    app.update_n(2);
    let g = guises(&mut app);
    assert_eq!(g["on"], Value::Null, "{g}");
    let last = g["record"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["how"], "blown: seen in a crime", "{g}");
    assert_eq!(last["seen"].as_array().unwrap().len(), 3, "{g}");
    assert_eq!(last["talked"].as_array().unwrap().len(), 3, "{g}");
}

/// A Borrowed Coat as shipped: Imke's coat goes on, the watchman at the lockup takes them for
/// one of the watch and hands over the ledger on a lie, the coat comes off and the ledger goes
/// to Imke. What is worn is kept over a save (and NPC AI told again). Seen through before the
/// ledger is out, the quest fails and the watch charges the impersonation.
#[test]
fn a_borrowed_coat_fetches_the_ledger_unless_the_coat_is_seen_through() {
    for caught in [false, true] {
        let (mut t, _shepherd, _priest) = disguise_town();
        t._folder.write(
            "quests/borrowed_coat.quest",
            include_str!("../../../assets/rpg/scripts/quests/borrowed_coat.quest"),
        );
        let (app, player, merchant) = (&mut t.app, t.player, t.merchant);
        app.world.spawn((
            Name::new("Imke Dunmore"),
            Transform::from_xyz(5.0, 0.0, -2.0),
            crate::quest_world::Talk {
                tags: vec!["caravan_master".into()],
                ..Default::default()
            },
        ));
        night_at(app, 10.0);
        call_api(&mut app.world, "story.quests", json!({})).unwrap();
        crate::story::start_quest(&mut app.world, "borrowed_coat", None).unwrap();
        app.update_n(4);
        assert_eq!(stages(app, "borrowed_coat"), vec!["coat"]);
        let harl = crate::story::named(&mut app.world, "Corran Pike").expect("the watchman");
        assert!(crate::bounty::is_watch(&app.world, harl));
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/disguise.yarn", "node": "PutOnCoat", "owner": "Imke Dunmore"}),
        )
        .unwrap();
        let lines = lines_until_done(app, 120);
        assert_eq!(
            lines.last().unwrap(),
            "Suits you. Stand up straight, and don't smile at anyone."
        );
        app.update_n(4);
        assert_eq!(stages(app, "borrowed_coat"), vec!["ledger"]);
        if caught {
            tell(app, "unmasked", player, Some(merchant), "watch", "");
            app.update_n(6);
            let q = call_api(&mut app.world, "story.quests", json!({})).unwrap();
            let bc = q
                .as_array()
                .unwrap()
                .iter()
                .find(|q| q["id"] == "borrowed_coat")
                .cloned()
                .unwrap();
            assert_eq!(bc["state"], "failed", "{bc}");
            let l = law(app);
            assert_eq!(
                l["regions"]["Brookfield"]["charges"][0]["crime"], "impersonation",
                "{l}"
            );
            continue;
        }
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/disguise.yarn", "node": "AskLedger", "owner": "Corran Pike"}),
        )
        .unwrap();
        options_shown(app);
        assert_eq!(
            story_now(app)["text"],
            "The reeve? Since when does the reeve read?"
        );
        call_api(
            &mut app.world,
            "story.choose",
            json!({"index": 1, "pass": true}),
        )
        .unwrap();
        lines_until_done(app, 120);
        app.update_n(4);
        assert_eq!(stages(app, "borrowed_coat"), vec!["back"]);

        // Saved and loaded: the coat still on, and NPC AI told so again.
        let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
        assert_eq!(
            saved["guises"]["on"]["what"], "watch",
            "{}",
            saved["guises"]
        );
        app.world
            .insert_resource(crate::disguise::Guises::default());
        let told = happened(app, "disguise").len();
        call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
        app.update_n(3);
        assert_eq!(guises(app)["on"]["what"], "watch");
        assert!(happened(app, "disguise").len() > told, "NPC AI told again");

        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/disguise.yarn", "node": "CoatBack", "owner": "Imke Dunmore"}),
        )
        .unwrap();
        let lines = lines_until_done(app, 120);
        assert_eq!(
            lines.last().unwrap(),
            "Not in that coat, you fool. Not in my yard. Take it off first."
        );
        call_api(&mut app.world, "story.disguise", json!({"act": "off"})).unwrap();
        call_api(
            &mut app.world,
            "story.start",
            json!({"path": "dialogue/shared/disguise.yarn", "node": "CoatBack", "owner": "Imke Dunmore"}),
        )
        .unwrap();
        let lines = lines_until_done(app, 120);
        assert_eq!(
            lines.last().unwrap(),
            "Here, for your trouble. And I'll have my coat back."
        );
        app.update_n(6);
        let q = call_api(&mut app.world, "story.quests", json!({})).unwrap();
        let bc = q
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == "borrowed_coat")
            .cloned()
            .unwrap();
        assert_eq!(bc["state"], "completed", "{bc}");
        assert_eq!(law(app)["regions"], json!({}), "nothing charged");
    }
}

// ------------------------------------------------------------- witnesses who see wrong (case.rs)

/// NPC AI's resident, as far as a case asks: the household they belong to.
#[derive(Component, serde::Serialize, serde::Deserialize, Default, Clone)]
#[serde(default)]
struct Resident {
    home: String,
}

/// The regard town with case.yarn, Named at Dusk, Ilse's stall and the widow's step 31 m apart
/// in Brookfield, the grudges, and the Valley's folk: Agnes on her step, Maud and her child Pip
/// of the smithy, Edda of the mill. The player stands off, clear of the stall.
fn case_town() -> LawTown {
    let (mut t, _shepherd) = regard_town();
    t._folder.write(
        "dialogue/shared/case.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/case.yarn"),
    );
    t._folder.write(
        "quests/named_at_dusk.quest",
        include_str!("../../../assets/rpg/scripts/quests/named_at_dusk.quest"),
    );
    t._folder.write(
        "places/case.places",
        r#"{
  "places": [
    { "id": "village.cloth_stall", "name": "Ilse's cloth stall", "kind": "stall", "region": "Brookfield", "at": [1, 0, 1], "radius": 2 },
    { "id": "village.widows_step", "name": "the widow's step", "kind": "door", "region": "Brookfield", "at": [-20, 0, 24], "radius": 1.5 }
  ],
  "grudges": [
    { "who": "Agnes", "against": "Pip", "why": "put a stone through my shutter, and laughed about it" },
    { "who": "Maud", "against": "Edda", "why": "never paid for the hinges" }
  ]
}"#,
    );
    t.app
        .register_component::<Resident>("NPC AI's resident (test)");
    let folk = [
        ("Agnes", [-20.0, 0.0, 24.0], ""),
        ("Maud", [4.0, 0.0, 4.0], "market.smithy"),
        ("Pip", [5.0, 0.0, 5.0], "market.smithy"),
        ("Edda", [-3.0, 0.0, -3.0], "market.mill"),
    ];
    for (name, at, home) in folk {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    let player = t.player;
    crate::quest_world::put_feet(&mut t.app.world, player, DVec3::new(10.0, 0.0, -10.0));
    t.app.update_n(8);
    t
}

fn cases(app: &mut App) -> Value {
    call_api(&mut app.world, "story.case", json!({})).unwrap()
}

fn feet_of(app: &mut App, name: &str) -> DVec3 {
    let e = crate::story::named(&mut app.world, name).unwrap();
    app.world.get::<Transform>(e).unwrap().translation
}

/// The light and the clock a case is told by: the sun at 35 degrees north, a face known only
/// within 15 m and in 15 lux (the Rule of 15), and the reeve's court at noon at least six
/// hours after a naming.
#[test]
fn the_rule_of_15_and_the_noon_court() {
    use crate::case::{Account, court_after, hour_words, lux_at};
    assert!(lux_at(12.0, 172.0) > 50_000.0, "midsummer noon");
    let dusk = lux_at(18.4, 80.0);
    assert!((3.0..15.0).contains(&dusk), "dusk at the equinox: {dusk}");
    assert!(lux_at(23.0, 80.0) < 0.01, "a moonless night");
    assert_eq!(hour_words(18.4), "half past six in the evening");
    assert_eq!(hour_words(23.9), "twelve o'clock at night");
    assert_eq!(hour_words(9.8), "a quarter to ten in the morning");
    assert_eq!(court_after(5.0), 12.0);
    assert_eq!(court_after(10.0), 36.0);
    assert_eq!(court_after(30.0), 36.0);
    let near = Account {
        from_m: 8.0,
        lux: 200.0,
        facing: true,
        ..Default::default()
    };
    assert!(near.face_seen());
    assert_eq!(near.broken(), 0);
    let far = Account {
        from_m: 31.1,
        lux: 6.2,
        facing: true,
        ..Default::default()
    };
    assert!(!far.face_seen());
    assert_eq!(far.broken(), 2);
    let behind = Account {
        facing: false,
        ..near
    };
    assert!(!behind.face_seen());
}

/// Named at Dusk as shipped: the case opens with Pip held on Agnes's word (31 m off, about 6
/// lux at half past six: a figure, named for a grudge). Maud and Pip say so; Agnes, asked,
/// tells where she stood; shaken (the check counts how much of the rule her account breaks),
/// she won't swear to it, and the watchman lets Pip go. The stall's flour and print put it to
/// Edda, who owns up and goes to the watch; the court sentences her, rightly.
#[test]
fn a_witness_who_saw_a_figure_at_dusk_names_the_wrong_one_until_shaken() {
    let LawTown {
        mut app,
        player,
        _folder: _keep,
        ..
    } = case_town();
    // NPC AI's errands, as asked: the held kept in the cell, and let out.
    let errands: Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    {
        let errands = errands.clone();
        app.register_api("npc.errand", "test", "{}", move |_, args| {
            errands.lock().unwrap().push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    night_at(&mut app, 10.0);
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "named_at_dusk", None).unwrap();
    app.update_n(4);
    assert_eq!(stages(&app, "named_at_dusk"), vec!["held"]);
    let pip_e = crate::story::named(&mut app.world, "Pip").unwrap();
    {
        let asked = errands.lock().unwrap().clone();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(asked[0]["who"], json!(pip_e.to_bits()), "{asked:?}");
        assert_eq!(asked[0]["task"], "go_to", "{asked:?}");
        assert_eq!(asked[0]["at"], json!([20.0, 0.0, 0.0]), "{asked:?}");
    }
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["id"], "ilse_cloth", "{c}");
    assert_eq!(c["state"], "named", "{c}");
    assert_eq!(c["named"], "Pip", "{c}");
    assert_eq!(c["named_by"], "Agnes", "{c}");
    assert_eq!(c["held"], true, "{c}");
    assert_eq!(c["region"], "Brookfield", "{c}");
    let a = &c["accounts"][0];
    assert!((a["from_m"].as_f64().unwrap() - 31.1).abs() < 0.11, "{a}");
    let lux = a["lux"].as_f64().unwrap();
    assert!((3.0..15.0).contains(&lux), "{a}");
    assert_eq!(a["from_name"], "the widow's step", "{a}");
    let due = crate::case::info(&mut app.world, "due", None, "Maud");
    assert!(
        (due.as_f64().unwrap() - 26.0).abs() < 0.2,
        "noon tomorrow: {due}"
    );
    assert_eq!(
        crate::case::info(&mut app.world, "broken", None, "Agnes"),
        json!(2)
    );
    // Held in Brookfield's lockup, and NPC AI told who named them.
    let pip = feet_of(&mut app, "Pip");
    assert!(pip.distance(DVec3::new(20.0, 0.0, 0.0)) < 0.1, "{pip}");
    let accused = happened(&app, "accused");
    assert_eq!(accused.last().unwrap().actor, "Pip");
    assert_eq!(accused.last().unwrap().item, "theft");

    // The household, the held, the witness.
    let (first, topics) = greeting(&mut app, "Maud");
    assert!(
        [
            "They've taken Pip. Agnes swears to it. My child was home by the fire all evening.",
            "Pip is in the lockup for something they never touched. The reeve sits at noon."
        ]
        .contains(&first.as_str()),
        "{first}"
    );
    assert!(topics.iter().any(|t| t == "What happened?"), "{topics:?}");
    let (first, _) = greeting(&mut app, "Pip");
    assert!(
        first.starts_with("I never touched it!") || first.starts_with("Have you come"),
        "{first}"
    );
    let (first, topics) = greeting(&mut app, "Agnes");
    assert!(
        first == "You'll have heard. I saw Pip run off with a bolt of red cloth, plain as day."
            || first == "That Pip. I always said it'd come to this.",
        "{first}"
    );
    assert!(
        topics
            .iter()
            .any(|t| t == "About a bolt of red cloth. What did you see?"),
        "{topics:?}"
    );

    // Asked where she stood.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/case.yarn", "node": "CaseAsk", "owner": "Agnes"}),
    )
    .unwrap();
    options_shown(&mut app);
    assert_eq!(
        story_now(&mut app)["text"],
        "A slight thing in a pale shawl, running with something red. It was Pip, plain as day."
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    for want in [
        "At the widow's step, where I always sit of an evening.",
        "About half past six in the evening. The bell had gone for vespers.",
        "And it's like them. Pip put a stone through my shutter, and laughed about it.",
    ] {
        assert!(lines.iter().any(|l| l == want), "{want}: {lines:?}");
    }
    app.update_n(4);
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["case_ilse_cloth_asked"], true, "{facts}");

    // Shaken: easier for every part of the rule her account breaks.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/case.yarn", "node": "CaseDoubt", "owner": "Agnes"}),
    )
    .unwrap();
    options_shown(&mut app);
    let bonuses = story_now(&mut app)["checks"][0]["bonuses"].clone();
    let whys: Vec<String> = bonuses
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b[1].as_str().unwrap().to_string())
        .collect();
    assert!(whys.contains(&"31 m off".to_string()), "{bonuses}");
    assert!(
        whys.iter().any(|w| w.ends_with(" lux") && w != "15 lux"),
        "{bonuses}"
    );
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": 1, "pass": true}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert!(
        lines
            .iter()
            .any(|l| l == "Tell the watch what you like. I'll not swear to it."),
        "{lines:?}"
    );
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["accounts"][0]["withdrawn"], true, "{c}");

    // The watchman lets Pip go: nobody swears to it now.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/case.yarn", "node": "CaseWatchHeld", "owner": "Watchman Aldo"}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines,
        vec![
            "Agnes won't swear to it now? Hm. That's all I had.",
            "Then they go home. I'll not keep anyone on nothing."
        ]
    );
    app.update_n(4);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "cleared", "{c}");
    assert_eq!(c["held"], false, "{c}");
    assert_eq!(c["let_go"], json!(["Pip"]), "{c}");
    let pip = feet_of(&mut app, "Pip");
    assert!(
        pip.distance(DVec3::new(17.8, 0.0, 2.8)) < 0.1,
        "out by the post: {pip}"
    );
    assert_eq!(happened(&app, "released").last().unwrap().actor, "Pip");
    {
        let asked = errands.lock().unwrap().clone();
        let last = asked.last().unwrap();
        assert_eq!(last["who"], json!(pip_e.to_bits()), "{asked:?}");
        assert_eq!(last["off"], true, "let out: {asked:?}");
    }
    assert_eq!(stages(&app, "named_at_dusk"), vec!["freed"]);

    // At the stall: the flour and the print.
    assert_eq!(c["clues"][0]["found"], false, "{c}");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(2.0, 0.0, 2.0));
    app.update_n(12);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["clues"][0]["found"], true, "{c}");
    assert_eq!(c["clues"][1]["found"], true, "{c}");
    assert_eq!(
        crate::case::info(&mut app.world, "caught_out", None, "Edda"),
        json!(true)
    );
    let (_, topics) = greeting(&mut app, "Edda");
    assert!(
        topics
            .iter()
            .any(|t| t == "There was flour on Ilse's board last night."),
        "{topics:?}"
    );
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/case.yarn", "node": "CaseCaught", "owner": "Edda"}),
    )
    .unwrap();
    options_shown(&mut app);
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    options_shown(&mut app);
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "... All right. I'll not have another in the stocks for me."
    );
    app.update_n(6);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "settled", "{c}");
    assert_eq!(c["confessed"], "Edda", "{c}");
    assert_eq!(c["named"], "Edda", "{c}");
    assert_eq!(c["held"], true, "held for the court's sentence: {c}");
    let q = call_api(&mut app.world, "story.quests", json!({})).unwrap();
    let nd = q
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "named_at_dusk")
        .cloned()
        .unwrap();
    assert_eq!(nd["state"], "completed", "{nd}");

    // The court passes sentence on the one who did it.
    wait_until_court(&mut app);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "settled", "{c}");
    assert_eq!(c["wrong"], false, "{c}");
    assert_eq!(c["held"], false, "{c}");
    assert_eq!(
        c["outcome"], "Edda put in the stocks and fined the worth for the theft",
        "{c}"
    );
    assert_eq!(happened(&app, "punished").last().unwrap().actor, "Edda");
}

/// The clock moved on past the next noon court.
fn wait_until_court(app: &mut App) {
    let due = app
        .world
        .resource::<crate::case::Cases>()
        .cases
        .iter()
        .filter(|c| c.held)
        .map(|c| c.due_h)
        .fold(f64::INFINITY, f64::min);
    let now = crate::quest_world::game_hours(&app.world);
    assert!(due.is_finite() && due > now, "due {due}, now {now}");
    crate::quest_world::wait_hours(&mut app.world, due - now + 0.1);
    app.update_n(12);
}

/// Left alone, the court at noon puts the wrong child in the stocks: the quest fails, NPC AI
/// hears it, and the case keeps that the one punished didn't do it. Kept over a save.
#[test]
fn left_alone_the_noon_court_punishes_whoever_was_named() {
    let LawTown {
        mut app,
        _folder: _keep,
        ..
    } = case_town();
    night_at(&mut app, 10.0);
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "named_at_dusk", None).unwrap();
    app.update_n(4);
    let due = crate::case::info(&mut app.world, "due", None, "Maud");
    assert!((due.as_f64().unwrap() - 26.0).abs() < 0.2, "{due}");
    // Saved and loaded before the court.
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    assert_eq!(
        saved["cases"]["cases"][0]["named"], "Pip",
        "{}",
        saved["cases"]
    );
    app.world.insert_resource(crate::case::Cases::default());
    call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
    app.update_n(3);
    assert_eq!(cases(&mut app)["cases"][0]["held"], true);
    // Not before noon.
    crate::quest_world::wait_hours(&mut app.world, 20.0);
    app.update_n(12);
    assert_eq!(cases(&mut app)["cases"][0]["state"], "named");
    wait_until_court(&mut app);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "punished", "{c}");
    assert_eq!(c["wrong"], true, "{c}");
    assert_eq!(
        c["outcome"], "Pip put in the stocks and fined the worth for the theft",
        "{c}"
    );
    assert_eq!(happened(&app, "punished").last().unwrap().actor, "Pip");
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["case_ilse_cloth"], "punished", "{facts}");
    assert_eq!(facts["case_ilse_cloth_wrong"], true, "{facts}");
    app.update_n(4);
    let q = call_api(&mut app.world, "story.quests", json!({})).unwrap();
    let nd = q
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "named_at_dusk")
        .cloned()
        .unwrap();
    assert_eq!(nd["state"], "failed", "{nd}");
}

/// The player's own theft at night that none of NPC AI's witnesses saw: whoever glimpsed a
/// shape in the dark names the one they bear a grudge against, and that one is held. Owning up
/// to the watchman lets them go and charges the player. A theft the watch saw makes no case.
#[test]
fn a_theft_in_the_dark_is_put_on_someone_else_until_the_player_owns_up() {
    let LawTown {
        mut app,
        player,
        merchant,
        guard,
        _folder: _keep,
        ..
    } = case_town();
    night_at(&mut app, 23.0);
    // Maud is home; Agnes on her step, 32 m off, facing the stall; the watchman looking away.
    let maud = crate::story::named(&mut app.world, "Maud").unwrap();
    crate::quest_world::put_feet(&mut app.world, maud, DVec3::new(80.0, 0.0, 80.0));
    crate::quest_world::put_feet(&mut app.world, guard, DVec3::new(12.0, 0.0, -12.0));
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(2.0, 0.0, 1.0));
    app.update_n(2);
    tell(
        &mut app,
        "crime",
        player,
        Some(merchant),
        "item.bolt_of_cloth",
        "",
    );
    app.update_n(30);
    assert_eq!(
        cases(&mut app)["cases"],
        json!([]),
        "NPC AI's witnesses get their seconds"
    );
    app.update_n(70);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["id"], "unseen_1", "{c}");
    assert_eq!(c["culprit"], "player", "{c}");
    assert_eq!(c["live"], true, "{c}");
    assert_eq!(c["victim"], "Merchant Ilse", "{c}");
    assert_eq!(c["place_name"], "Ilse's cloth stall", "{c}");
    assert_eq!(c["what"], "bolt of cloth", "{c}");
    let agnes = c["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["who"] == "Agnes")
        .cloned()
        .unwrap_or_else(|| panic!("{c}"));
    assert_eq!(agnes["saw"], "a shape in the dark", "{agnes}");
    assert_eq!(agnes["names"], "Pip", "{agnes}");
    assert!(agnes["lux"].as_f64().unwrap() < 1.0, "{agnes}");
    assert!(
        c["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["who"] != "Watchman Aldo" && a["who"] != "Maud"),
        "turned away, or not there: {c}"
    );
    assert_eq!(c["named"], "Pip", "{c}");
    assert_eq!(c["held"], true, "{c}");
    assert_eq!(
        crate::case::info(&mut app.world, "mine", None, "Watchman Aldo"),
        json!(true)
    );

    // Owning up.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/case.yarn", "node": "CaseOwnUp", "owner": "Watchman Aldo"}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 120);
    assert_eq!(
        lines.last().unwrap(),
        "They go home, and you answer for it."
    );
    app.update_n(4);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "settled", "{c}");
    assert_eq!(c["held"], false, "{c}");
    assert_eq!(c["outcome"], "you owned up to the theft", "{c}");
    let l = law(&mut app);
    assert_eq!(
        l["regions"]["Brookfield"]["charges"][0]["crime"], "theft",
        "{l}"
    );
    assert_eq!(happened(&app, "released").last().unwrap().actor, "Pip");

    // Seen by NPC AI's witness: the law's, not a case.
    tell(&mut app, "crime", player, Some(merchant), "item.bread", "");
    app.update_n(2);
    tell(&mut app, "witnessed", player, Some(guard), "theft", "");
    app.update_n(100);
    assert_eq!(cases(&mut app)["cases"].as_array().unwrap().len(), 1);
}

// ------------------------------------------------------------------- word gets round (rumour.rs)

/// The case town with word.yarn, What They Say and the West End's folk round the green, the
/// lane and the Brand house (NPC AI's residents' households), the reeve Aldous Penn, and the
/// grudges Gerda Lowe and Rolf Brisk bear Corwen.
fn word_town() -> LawTown {
    let mut t = case_town();
    t._folder.write(
        "dialogue/shared/word.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/word.yarn"),
    );
    t._folder.write(
        "quests/what_they_say.quest",
        include_str!("../../../assets/rpg/scripts/quests/what_they_say.quest"),
    );
    t._folder.write(
        "places/westend.places",
        r#"{
  "places": [
    { "id": "westend.green", "name": "the West End green", "kind": "green", "region": "Brookfield", "at": [-30, 0, 30], "radius": 6 }
  ]
}"#,
    );
    // The green, the lane 12 m off, and the Brand house further.
    let folk: [(&str, [f64; 3], &str, &[&str]); 12] = [
        ("Gerda Lowe", [-30.0, 0.0, 30.0], "westend.lowe", &[]),
        ("Hild Saddler", [-28.0, 0.0, 31.0], "westend.saddler", &[]),
        ("Merrit Penn", [-31.0, 0.0, 33.0], "westend.penn", &[]),
        ("Ama Brisk", [-27.0, 0.0, 28.0], "westend.brisk", &[]),
        ("Rolf Brisk", [-40.0, 0.0, 22.0], "westend.brisk", &[]),
        ("Orm Saddler", [-42.0, 0.0, 24.0], "westend.saddler", &[]),
        ("Cobb Marsh", [-39.0, 0.0, 25.0], "westend.marsh", &[]),
        ("Una Vell", [-43.0, 0.0, 21.0], "westend.vell", &[]),
        (
            "Aldous Penn",
            [-50.0, 0.0, 40.0],
            "westend.penn",
            &["reeve"],
        ),
        (
            "Harl Brand",
            [-60.0, 0.0, 50.0],
            "westend.brand",
            &["watch"],
        ),
        ("Edda Brand", [-61.0, 0.0, 51.0], "westend.brand", &[]),
        ("Corwen", [-62.0, 0.0, 49.0], "westend.brand", &["fiddler"]),
    ];
    for (name, at, home, tags) in folk {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk {
                tags: tags.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(8);
    t
}

fn rumours(app: &mut App) -> Value {
    call_api(&mut app.world, "story.rumour", json!({})).unwrap()
}

fn word_of(app: &mut App, id: &str) -> Value {
    rumours(app)["rumours"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|r| r["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

/// `hours` of game time, the words passed on as it goes.
fn pass_hours(app: &mut App, hours: f64) {
    call_api(
        &mut app.world,
        "story.rumour",
        json!({"act": "pass", "hours": hours}),
    )
    .unwrap();
    app.update_n(3);
}

/// Talks with `owner` from `node` of word.yarn up to its options: the lines said.
fn word_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/word.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    options_shown(app);
    said(app)
}

/// Picks the option starting `start` (its check forced to `pass`), and the lines to the end.
fn word_choose(app: &mut App, start: &str, pass: Option<bool>) -> Vec<String> {
    let options = story_now(app)["options"].clone();
    let i = options
        .as_array()
        .unwrap()
        .iter()
        .position(|o| o.as_str().unwrap_or_default().starts_with(start))
        .unwrap_or_else(|| panic!("{start}: {options}"));
    let mut args = json!({"index": i + 1});
    if let Some(p) = pass {
        args["pass"] = json!(p);
    }
    call_api(&mut app.world, "story.choose", args).unwrap();
    lines_until_done(app, 200)
}

fn holder<'a>(w: &'a Value, who: &str) -> &'a Value {
    w["heard"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["who"] == who)
        .unwrap_or_else(|| panic!("{who} hasn't heard: {w}"))
}

/// What the story does with a telling, by itself: a count grows to the next round number, a
/// level drops detail, each version knows who told it, and good report leaves out the
/// spiteful and anyone who had it through a spiteful teller the reeve was shown.
#[test]
fn a_word_levels_and_sharpens_and_good_report_leaves_out_spite() {
    use crate::rumour::{Heard, Rumour, count_words, phrase, roll, sharpened, telling};
    assert_eq!(sharpened(3.0), 5.0);
    assert_eq!(sharpened(5.0), 8.0);
    assert_eq!(sharpened(8.0), 12.0);
    assert_eq!(sharpened(12.0), 20.0);
    assert_eq!(sharpened(100.0), 150.0);
    assert_eq!(count_words(5.0), "five");
    assert_eq!(count_words(50.0), "fifty");
    assert_eq!(count_words(150.0), "150");
    assert_eq!(roll(&["a", "b"], 7), roll(&["a", "b"], 7));
    assert_ne!(roll(&["a", "b"], 7), roll(&["a", "b"], 8));
    assert_ne!(roll(&["ab"], 7), roll(&["a", "b"], 7));
    let mut r = Rumour {
        id: "tin".into(),
        about: "Corwen".into(),
        levels: vec![
            "sold {amount} pots on {where} {when}".into(),
            "sold {amount} pots on {where}".into(),
            "{hard}".into(),
        ],
        hard: vec!["is a cheat".into(), "has cheated half the Valley".into()],
        place_name: "the green".into(),
        when_h: 10.0,
        ..Default::default()
    };
    let h = |who: &str, via: &str, level: usize, sharp: usize, amount: f64, spite: &str| Heard {
        who: who.into(),
        via: via.into(),
        subject: "Corwen".into(),
        level,
        sharp,
        amount,
        spite: spite.into(),
        interest: 1.0,
        ..Default::default()
    };
    r.heard = vec![
        h("Gerda", "", 0, 0, 3.0, "kept the fee"),
        h("Hild", "Gerda", 1, 1, 5.0, ""),
        h("Ama", "Hild", 2, 1, 5.0, ""),
        h("Rolf", "Ama", 2, 2, 5.0, "fiddles till midnight"),
        h("Una", "Rolf", 2, 2, 5.0, ""),
        h("Cobb", "talk", 2, 0, 3.0, ""),
    ];
    assert_eq!(
        telling(&r, &r.heard[0], 12.0),
        "Corwen sold three pots on the green today, about ten o'clock in the morning"
    );
    assert_eq!(
        telling(&r, &r.heard[0], 30.0),
        "Corwen sold three pots on the green yesterday, about ten o'clock in the morning"
    );
    assert_eq!(phrase(&r, &r.heard[1], 12.0), "sold five pots on the green");
    assert_eq!(phrase(&r, &r.heard[2], 12.0), "has cheated half the Valley");
    assert_eq!(r.chain("Una"), vec!["Una", "Rolf", "Ama", "Hild", "Gerda"]);
    assert_eq!(r.hops("Una"), 4);
    assert_eq!(r.hops("Cobb"), 1, "the talk going round: someone told them");
    // Gerda and Rolf bear him a grudge: their word is spite. The rest is good report.
    assert_eq!(r.reports("Corwen"), 4);
    assert_eq!(r.most_said(), ("Corwen".to_string(), 4));
    // Asked, Hild says Gerda told her: the player knows Gerda passed it on, and why.
    r.heard[1].asked = true;
    assert_eq!(r.spiteful_traced(), vec!["Gerda".to_string()]);
    r.exposed.push("Gerda".into());
    // Everything that came through Gerda is off the count: only Cobb, from the talk, is left.
    assert_eq!(r.reports("Corwen"), 1);
    assert!(r.spiteful_traced().is_empty());
}

/// What They Say: Gerda Lowe puts it about that Corwen sells tin for copper. Passed on each
/// quarter hour round the green, the lane and the households, it loses its when and where,
/// its three pots grow to five, the kin of the Brand house won't have it, and once five of
/// good report say it the reeve has Corwen held on common fame; left alone, the noon court
/// pillories him for what nobody did.
#[test]
fn word_goes_round_until_common_fame_and_the_court_pillories_an_innocent() {
    let LawTown {
        mut app,
        _folder: _keep,
        ..
    } = word_town();
    night_at(&mut app, 14.0);
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "what_they_say", None).unwrap();
    app.update_n(4);
    assert_eq!(stages(&app, "what_they_say"), vec!["word"]);
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(w["heard"].as_array().unwrap().len(), 1, "{w}");
    assert_eq!(holder(&w, "Gerda Lowe")["via"], "", "she started it");
    assert_eq!(
        holder(&w, "Gerda Lowe")["spite"],
        "kept the fee for my Bee's naming and never played a note"
    );
    assert_eq!(w["place_name"], "the West End green", "{w}");

    // Two hours: the green has it, and a little changed.
    pass_hours(&mut app, 2.0);
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(holder(&w, "Hild Saddler")["via"], "Gerda Lowe", "{w}");
    assert_eq!(
        holder(&w, "Hild Saddler")["level"],
        1,
        "the when went first: {w}"
    );
    let ama = holder(&w, "Ama Brisk");
    assert_eq!(ama["via"], "Hild Saddler", "{w}");
    assert_eq!(ama["amount"], 5.0, "three pots grew to five: {w}");
    assert_eq!(w["fame"], "", "not yet common fame: {w}");
    let told = rumours(&mut app)["told"].clone();
    assert!(
        told.as_array()
            .unwrap()
            .iter()
            .any(|t| t["hearer"] == "Ama Brisk"
                && t["text"] == "Corwen sold five pots of tin for copper"
                && t["sharpened"] == true),
        "{told}"
    );

    // Four hours: the lane has it too; Rolf's word is spite, the rest good report: common fame.
    pass_hours(&mut app, 2.0);
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(
        holder(&w, "Rolf Brisk")["spite"],
        "fiddles under our window till midnight"
    );
    assert_eq!(w["fame"], "Corwen", "{w}");
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["rumour_corwen_tin_fame"], "Corwen", "{facts}");
    assert_eq!(facts["rumour_corwen_tin"], "going", "{facts}");
    let fame = happened(&app, "fame");
    assert_eq!(fame.last().unwrap().actor, "Corwen");
    assert_eq!(fame.last().unwrap().item, "lie");
    // The reeve has him held for the noon court.
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["id"], "fame_corwen_tin", "{c}");
    assert_eq!(c["named"], "Corwen", "{c}");
    assert_eq!(c["named_by"], "common fame", "{c}");
    assert_eq!(c["held"], true, "{c}");
    assert_eq!(c["no_crime"], true, "{c}");
    let corwen = feet_of(&mut app, "Corwen");
    assert!(
        corwen.distance(DVec3::new(20.0, 0.0, 0.0)) < 0.1,
        "{corwen}"
    );
    // His household won't hear it said of him, and says so.
    let (first, _) = greeting(&mut app, "Edda Brand");
    assert!(
        first.contains("common fame") || first.contains("Nobody saw anything"),
        "{first}"
    );
    let (first, _) = greeting(&mut app, "Corwen");
    assert!(
        first.starts_with("Tin, they say!") || first.starts_with("Have you come from the reeve?"),
        "{first}"
    );

    // Next day the Brand house has it, and sets others right.
    pass_hours(&mut app, 16.0);
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(holder(&w, "Harl Brand")["right"], true, "{w}");
    assert_eq!(holder(&w, "Harl Brand")["right_by"], "Harl Brand", "{w}");

    // Left alone, the court sits at noon and pillories him for what never happened.
    wait_until_court(&mut app);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "punished", "{c}");
    assert_eq!(c["wrong"], true, "{c}");
    assert_eq!(
        c["outcome"], "Corwen put in the pillory, the wares burnt before them for the false sale",
        "{c}"
    );
    app.update_n(4);
    let q = quest(&mut app, "what_they_say");
    assert_eq!(q["state"], "failed", "{q}");
}

/// The player asks who told whom back to Gerda Lowe, who had it from nobody and has a grudge,
/// and shows the reeve: report from the spiteful counts for nothing, so there is no common
/// fame left and Corwen goes home. Setting a hearer right is easier the further they are from
/// the source and once a spiteful teller behind them is known.
#[test]
fn the_player_traces_the_word_to_spite_and_the_reeve_lets_corwen_go() {
    let LawTown {
        mut app,
        _folder: _keep,
        ..
    } = word_town();
    night_at(&mut app, 14.0);
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "what_they_say", None).unwrap();
    app.update_n(4);
    pass_hours(&mut app, 4.0);
    assert_eq!(word_of(&mut app, "corwen_tin")["fame"], "Corwen");

    // Corwen asks for help.
    let lines = word_talk(&mut app, "Corwen", "CorwenTroubled");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("There's a word going round that my copper's tin")),
        "{lines:?}"
    );
    word_choose(&mut app, "I'll find out where it started.", None);

    // Ama heard it from Hild.
    let (_, topics) = greeting(&mut app, "Ama Brisk");
    assert!(topics.iter().any(|t| t == "Heard anything?"), "{topics:?}");
    let lines = word_talk(&mut app, "Ama Brisk", "WordTalk");
    assert!(
        lines.contains(&"They're saying Corwen sold five pots of tin for copper.".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(
            &"Everyone says so. It's common fame now, and the reeve's heard.".to_string()
        ),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "Who told you that?", None);
    assert!(
        lines.contains(&"Hild Saddler did.".to_string()),
        "{lines:?}"
    );
    // The player has it now, as Ama told it.
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(holder(&w, "player")["via"], "Ama Brisk", "{w}");
    assert_eq!(holder(&w, "Ama Brisk")["asked"], true, "{w}");

    // Hild heard it from Gerda.
    word_talk(&mut app, "Hild Saddler", "WordTalk");
    let lines = word_choose(&mut app, "Who told you that?", None);
    assert!(lines.contains(&"Gerda Lowe did.".to_string()), "{lines:?}");
    // That's enough to know Gerda passed it on, and she has a grudge.
    assert_eq!(
        crate::rumour::info(&mut app.world, "exposable", None, ""),
        json!("Gerda Lowe")
    );

    // Gerda had it from nobody.
    let lines = word_talk(&mut app, "Gerda Lowe", "WordTalk");
    assert!(
        lines.contains(
            &"I'll tell you what I know. Corwen sold three pots of tin washed with copper for good copper, on the green today, about ten o'clock in the morning."
                .to_string()
        ),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "Who told you that?", None);
    for want in [
        "Nobody told me. I know what I know.",
        "And I'll say it to anyone: Corwen kept the fee for my Bee's naming and never played a note.",
    ] {
        assert!(lines.iter().any(|l| l == want), "{want}: {lines:?}");
    }
    app.update_n(4);
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["rumour_corwen_tin_source"], "Gerda Lowe", "{facts}");

    // Setting Una right: third-hand talk or further, and from a spiteful mouth once shown.
    word_talk(&mut app, "Una Vell", "WordTalk");
    let bonuses = story_now(&mut app)["checks"][0]["bonuses"].clone();
    assert!(bonuses.to_string().contains("-hand talk"), "{bonuses}");
    let lines = word_choose(&mut app, "That's not how it was.", Some(true));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Isn't it? ... Well. I only had it from")),
        "{lines:?}"
    );
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(holder(&w, "Una Vell")["right"], true, "{w}");
    assert_eq!(holder(&w, "Una Vell")["right_by"], "player", "{w}");

    // The reeve.
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "About what they're saying of Corwen."),
        "{topics:?}"
    );
    let lines = word_talk(&mut app, "Aldous Penn", "WordReeve");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Half the West End says it")),
        "{lines:?}"
    );
    let lines = word_choose(
        &mut app,
        "It started with Gerda Lowe, who told me why",
        None,
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Spite, is it. The canon's plain")),
        "{lines:?}"
    );
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["held"], false, "{c}");
    assert_eq!(c["state"], "cleared", "{c}");
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(w["exposed"], json!(["Gerda Lowe"]), "{w}");
    assert_eq!(w["fame"], "", "{w}");
    app.update_n(6);
    let q = quest(&mut app, "what_they_say");
    assert_eq!(q["state"], "completed", "{q}");
    // The word's still about: the player can pass it on, to the dark end of it.
    let lines = {
        let (_, topics) = greeting(&mut app, "Watchman Aldo");
        topics
    };
    assert!(
        lines
            .iter()
            .any(|t| t.starts_with("Have you heard? Corwen sold five pots")),
        "{lines:?}"
    );
}

/// Words the world starts: NPC AI's villager who learnt of a crime, a bout won before those
/// round the ring, and a telling near the player, said aloud and overheard; the player passes
/// it on; and a save keeps every version.
#[test]
fn the_world_starts_words_and_the_player_overhears_and_passes_them_on() {
    let LawTown {
        mut app,
        player,
        _folder: _keep,
        ..
    } = word_town();
    night_at(&mut app, 11.0);
    let hild = crate::story::named(&mut app.world, "Hild Saddler").unwrap();
    let cobb = crate::story::named(&mut app.world, "Cobb Marsh").unwrap();
    // NPC AI: Hild saw the player thieve; Cobb was told in a talk.
    for (who, first) in [(hild, 1.0), (cobb, 0.0)] {
        app.world.write_message(engine_world::StoryEvent {
            kind: "word".into(),
            actor: Some(player),
            target: Some(who),
            item: "theft".into(),
            place: "westend.green".into(),
            amount: first,
        });
    }
    app.update_n(3);
    let all = rumours(&mut app)["rumours"].clone();
    let w = all
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "theft")
        .cloned()
        .unwrap_or_else(|| panic!("{all}"));
    assert_eq!(w["about"], "player", "{w}");
    assert_eq!(holder(&w, "Hild Saddler")["via"], "", "{w}");
    assert_eq!(holder(&w, "Cobb Marsh")["via"], "talk", "{w}");
    assert_eq!(w["crime"], "", "NPC AI's hue does the law's part: {w}");
    // They greet the player with it.
    let (first, _) = greeting(&mut app, "Hild Saddler");
    assert!(
        first
            == "They're saying the outlander was seen thieving at the West End green, today, about eleven o'clock in the morning. That's you, isn't it?"
            || first.starts_with("Is it true what they say? That the outlander was seen thieving"),
        "{first}"
    );

    // A bout won: those round the ring saw it.
    let corwen = crate::story::named(&mut app.world, "Corwen").unwrap();
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-29.0, 0.0, 29.0));
    app.world.write_message(engine_world::StoryEvent {
        kind: "bout_over".into(),
        actor: Some(player),
        target: Some(corwen),
        item: "bout.yielded".into(),
        place: String::new(),
        amount: 1.0,
    });
    app.update_n(3);
    let all = rumours(&mut app)["rumours"].clone();
    let b = all
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "bout_won")
        .cloned()
        .unwrap_or_else(|| panic!("{all}"));
    assert_eq!(b["victim"], "Corwen", "{b}");
    assert_eq!(b["good"], 1, "{b}");
    holder(&b, "Gerda Lowe");
    holder(&b, "player");

    // A telling near the player is said aloud, and the player has it from the teller.
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "what_they_say", None).unwrap();
    app.update_n(4);
    // A quarter hour at a time, as play goes (a wait's talk isn't overheard).
    for _ in 0..4 {
        pass_hours(&mut app, 0.25);
    }
    let w = word_of(&mut app, "corwen_tin");
    let me = holder(&w, "player");
    assert_eq!(me["overheard"], true, "{w}");
    let barks = app
        .world
        .resource::<crate::story::StoryBarks>()
        .lines
        .clone();
    assert!(
        barks.iter().any(|l| l.text.contains("Corwen")),
        "{:?}",
        barks.iter().map(|l| l.text.clone()).collect::<Vec<_>>()
    );

    // Passed on: the watchman hears it from the player.
    let (_, topics) = greeting(&mut app, "Watchman Aldo");
    let tell = topics
        .iter()
        .find(|t| t.starts_with("Have you heard? Corwen"))
        .cloned()
        .unwrap_or_else(|| panic!("{topics:?}"));
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/word.yarn", "node": "WordTell", "owner": "Watchman Aldo"}),
    )
    .unwrap();
    lines_until_done(&mut app, 120);
    let w = word_of(&mut app, "corwen_tin");
    assert_eq!(holder(&w, "Watchman Aldo")["via"], "player", "{tell}: {w}");

    // Saved and loaded: every version and who told it.
    let saved = crate::quest_play::save_state(&app.world);
    app.world.insert_resource(crate::rumour::Rumours::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let w2 = word_of(&mut app, "corwen_tin");
    assert_eq!(w2["heard"], w["heard"]);
}

// ------------------------------------------------------------- clearing a name (purge.rs)

/// The word town with purge.yarn, Every Word Unsaid and St Wenna's shrine by the green.
fn purge_town() -> LawTown {
    let mut t = word_town();
    t._folder.write(
        "dialogue/shared/purge.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/purge.yarn"),
    );
    t._folder.write(
        "quests/every_word_unsaid.quest",
        include_str!("../../../assets/rpg/scripts/quests/every_word_unsaid.quest"),
    );
    t._folder.write(
        "places/shrine.places",
        r#"{
  "places": [
    { "id": "westend.shrine", "name": "St Wenna's shrine", "kind": "shrine", "region": "Brookfield", "at": [-45, 0, 45], "radius": 4 }
  ]
}"#,
    );
    t.app.update_n(20);
    t
}

fn purges(app: &mut App) -> Value {
    call_api(&mut app.world, "story.purge", json!({})).unwrap()
}

/// Talks with `owner` from `node` of purge.yarn up to its options or its end: the lines said.
fn purge_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/purge.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..200 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    // That conversation's lines (a bark said meanwhile is a run of its own).
    let id = run["id"].as_u64().unwrap_or_else(|| panic!("{run}"));
    let r = call_api(&mut app.world, "story.state", json!({"id": id})).unwrap();
    r["lines"]
        .as_array()
        .map(|ls| {
            ls.iter()
                .map(|l| l["text"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// `frames` frames, and every line said over a head meanwhile (speaker, text), in order.
fn barks_for(app: &mut App, frames: usize) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for _ in 0..frames {
        app.update_n(1);
        let b = call_api(&mut app.world, "story.state", json!({})).unwrap()["barks"].clone();
        for x in b.as_array().cloned().unwrap_or_default() {
            let pair = (
                x["speaker"].as_str().unwrap_or_default().to_string(),
                x["text"].as_str().unwrap_or_default().to_string(),
            );
            if !pair.1.is_empty() && !out.contains(&pair) {
                out.push(pair);
            }
        }
    }
    out
}

/// On to the next `hour` o'clock, the words going round as it passes.
fn pass_to(app: &mut App, hour: f64) {
    let h = crate::quest_world::game_hours(&app.world);
    pass_hours(app, (hour - h).rem_euclid(24.0));
}

fn ask_to_swear(app: &mut App, who: &str) -> (String, Vec<String>) {
    let lines = purge_talk(app, who, "PurgeAsk");
    let p = purges(app)["purges"]
        .as_array()
        .unwrap()
        .last()
        .cloned()
        .unwrap();
    let why = p["helpers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["who"] == who)
        .map(|h| h["why"].as_str().unwrap_or_default().to_string())
        .unwrap_or_default();
    (why, lines)
}

/// What They Say, the other way out: held on common fame, Corwen may purge himself. Not his
/// own house, not Gerda who started it, not Rolf who bears him a grudge, not the reeve who
/// judges it, and not those who believe it till they are set right. Four who will swear come
/// to St Wenna's shrine at ten; the oaths are said over their heads, the reeve lets him go and
/// the word is unsaid. Then Gerda, traced as its source, is put to penance and unsays it there.
#[test]
fn four_neighbours_swear_with_corwen_at_the_shrine_and_gerda_does_penance() {
    let LawTown {
        mut app,
        _folder: _keep,
        ..
    } = purge_town();
    night_at(&mut app, 14.0);
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "what_they_say", None).unwrap();
    app.update_n(4);
    pass_hours(&mut app, 4.0);
    assert_eq!(cases(&mut app)["cases"][0]["held"], true);

    // Held on common fame: put to purgation, four oath-helpers at the shrine at ten.
    let p = purges(&mut app)["purges"][0].clone();
    assert_eq!(p["id"], "fame_corwen_tin", "{p}");
    assert_eq!(p["who"], "Corwen", "{p}");
    assert_eq!(p["need"], 4, "{p}");
    assert_eq!(p["state"], "open", "{p}");
    assert_eq!(p["place_name"], "St Wenna's shrine", "{p}");
    assert_eq!(p["charge"], "false sale of tin as copper", "{p}");
    let due = p["due_h"].as_f64().unwrap();
    assert!((due.rem_euclid(24.0) - 10.0).abs() < 1e-6, "{due}");

    // The reeve says how.
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics.iter().any(|t| t == "About Corwen's purgation."),
        "{topics:?}"
    );
    let lines = purge_talk(&mut app, "Aldous Penn", "ReevePurge");
    assert!(
        lines.contains(
            &"Their own oath that they didn't, and four neighbours of good report who swear they believe it. At St Wenna's shrine, at ten o'clock in the morning."
                .to_string()
        ),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "Who can swear?", None);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Those who know Corwen.")),
        "{lines:?}"
    );

    // Who won't, and why.
    for (who, why, line) in [
        (
            "Edda Brand",
            "kin",
            "I'm of Corwen's own house. The reeve won't take my oath, and right not to.",
        ),
        (
            "Gerda Lowe",
            "accuser",
            "Swear for Corwen? I'm the one saying it.",
        ),
        (
            "Rolf Brisk",
            "spite",
            "Swear for Corwen, who fiddles under our window till midnight? Ask someone else.",
        ),
        (
            "Aldous Penn",
            "judge",
            "I sit in judgement of it. Find others.",
        ),
    ] {
        let (w, lines) = ask_to_swear(&mut app, who);
        assert_eq!(w, why, "{who}: {lines:?}");
        assert!(lines.contains(&line.to_string()), "{who}: {lines:?}");
    }
    // Hild heard it said and won't swear against it.
    let (w, lines) = ask_to_swear(&mut app, "Hild Saddler");
    assert_eq!(w, "believes", "{lines:?}");
    assert!(
        lines.contains(&"I'll not swear to what I've heard said of Corwen.".to_string()),
        "{lines:?}"
    );
    // Set right (word.yarn), she can be asked again, and will.
    word_talk(&mut app, "Hild Saddler", "WordTalk");
    word_choose(&mut app, "That's not how it was.", Some(true));
    let (_, topics) = greeting(&mut app, "Hild Saddler");
    assert!(
        topics.iter().any(|t| t == "Will you swear for Corwen?"),
        "{topics:?}"
    );
    let (w, lines) = ask_to_swear(&mut app, "Hild Saddler");
    assert_eq!(w, "known", "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("I will.") || l.starts_with("I'll swear.")),
        "{lines:?}"
    );
    // Three more, set right first where they believe it.
    for who in ["Merrit Penn", "Cobb Marsh", "Una Vell"] {
        let (w, _) = ask_to_swear(&mut app, who);
        if w == "believes" {
            call_api(
                &mut app.world,
                "story.rumour",
                json!({"act": "right", "who": who}),
            )
            .unwrap();
            let (w, lines) = ask_to_swear(&mut app, who);
            assert_eq!(w, "known", "{who}: {lines:?}");
        } else {
            assert_eq!(w, "known", "{who}");
        }
    }
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["purge_fame_corwen_tin_agreed"], 4, "{facts}");
    let lines = purge_talk(&mut app, "Corwen", "PurgeAccused");
    assert!(
        lines.contains(&"So far four will swear, and the reeve wants four.".to_string()),
        "{lines:?}"
    );
    // Gerda traced as the source (as word.yarn's asking would).
    call_api(
        &mut app.world,
        "story.rumour",
        json!({"act": "asked", "who": "Gerda Lowe"}),
    )
    .unwrap();

    // Ten o'clock: the oaths, over each head.
    pass_to(&mut app, 10.02);
    let said = barks_for(&mut app, 700);
    assert_eq!(
        said[0],
        (
            "Corwen".to_string(),
            "I did not do it: the false sale of tin as copper. So help me God, and these holy things."
                .to_string()
        ),
        "{said:?}"
    );
    let swore: Vec<&str> = said
        .iter()
        .filter(|(_, t)| {
            t == "I believe in my conscience that Corwen swears true."
                || t == "I know Corwen. The oath is clean, and I swear to it."
        })
        .map(|(w, _)| w.as_str())
        .collect();
    assert_eq!(swore.len(), 4, "{said:?}");
    for who in ["Hild Saddler", "Merrit Penn", "Cobb Marsh", "Una Vell"] {
        assert!(swore.contains(&who), "{who}: {said:?}");
    }
    assert_eq!(
        said.last().unwrap(),
        &(
            "Aldous Penn".to_string(),
            "With Corwen, four have sworn. That is purgation. Let nobody say it again.".to_string()
        ),
        "{said:?}"
    );
    app.update_n(10);
    let p = purges(&mut app)["purges"][0].clone();
    assert_eq!(p["state"], "purged", "{p}");
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["held"], false, "{c}");
    assert_eq!(c["outcome"], "Corwen let go: purged by oath", "{c}");
    // Nobody of good report says it now.
    let w = word_of(&mut app, "corwen_tin");
    for h in w["heard"].as_array().unwrap() {
        assert!(h["who"] == "player" || h["right"] == true, "{w}");
    }
    assert_eq!(happened(&app, "purged").last().unwrap().item, "false_wares");
    let q = quest(&mut app, "what_they_say");
    assert_eq!(q["state"], "completed", "{q}");
    assert!(
        app.world.resource::<crate::story::QuestBook>().runs["what_they_say"]
            .passed
            .contains(&"purged".to_string())
    );

    // Gerda answers for it.
    app.update_n(10);
    let q = quest(&mut app, "every_word_unsaid");
    assert_eq!(q["state"], "active", "{q}");
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "Gerda Lowe should answer for what was said."),
        "{topics:?}"
    );
    let lines = purge_talk(&mut app, "Aldous Penn", "ReeveSue");
    assert!(
        lines.contains(
            &"Gerda Lowe does penance at St Wenna's shrine, at nine o'clock in the morning: in a white sheet, barefoot, a candle in hand, before the whole parish, and every word unsaid."
                .to_string()
        ),
        "{lines:?}"
    );
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["penance_corwen_tin"], "due", "{facts}");
    pass_to(&mut app, 9.02);
    let said = barks_for(&mut app, 300);
    assert!(
        said.contains(&(
            "Gerda Lowe".to_string(),
            "I said Corwen sold three pots of tin washed with copper for good copper, on the green. I said it falsely, and I ask pardon of Corwen before you all."
                .to_string()
        )),
        "{said:?}"
    );
    assert!(
        said.contains(&(
            "Corwen".to_string(),
            "Then it's unsaid. I forgive it.".to_string()
        )),
        "{said:?}"
    );
    app.update_n(10);
    let facts = call_api(&mut app.world, "story.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["penance_corwen_tin"], "done", "{facts}");
    let q = quest(&mut app, "every_word_unsaid");
    assert_eq!(q["state"], "completed", "{q}");
}

/// Too few come: the reeve says so over his head, Corwen goes back to the cell having failed of
/// purgation, the talk can't let him off now (spite shown after does nothing), and the noon
/// court sentences him as if it were proved. A save between asking and swearing keeps who
/// agreed.
#[test]
fn too_few_swear_and_corwen_answers_at_noon_as_if_it_were_proved() {
    let LawTown {
        mut app,
        _folder: _keep,
        ..
    } = purge_town();
    night_at(&mut app, 14.0);
    call_api(&mut app.world, "story.quests", json!({})).unwrap();
    crate::story::start_quest(&mut app.world, "what_they_say", None).unwrap();
    app.update_n(4);
    pass_hours(&mut app, 4.0);
    for who in ["Merrit Penn", "Cobb Marsh"] {
        call_api(
            &mut app.world,
            "story.rumour",
            json!({"act": "right", "who": who}),
        )
        .unwrap();
        let (w, _) = ask_to_swear(&mut app, who);
        assert_eq!(w, "known", "{who}");
    }
    // Kept over a save.
    let saved = crate::quest_play::save_state(&app.world);
    app.world.insert_resource(crate::purge::Purges::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    app.update_n(2);
    let p = purges(&mut app)["purges"][0].clone();
    assert_eq!(p["helpers"].as_array().unwrap().len(), 2, "{p}");

    pass_to(&mut app, 10.02);
    let said = barks_for(&mut app, 500);
    assert_eq!(
        said.last().unwrap(),
        &(
            "Aldous Penn".to_string(),
            "The law asks four, and two swore. Corwen has failed of purgation, and answers at noon as if it were proved."
                .to_string()
        ),
        "{said:?}"
    );
    app.update_n(6);
    let p = purges(&mut app)["purges"][0].clone();
    assert_eq!(p["state"], "failed", "{p}");
    assert_eq!(p["outcome"], "two of four swore", "{p}");
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["held"], true, "{c}");
    assert_eq!(c["failed_purgation"], true, "{c}");
    assert_eq!(happened(&app, "purge_failed").len(), 1);
    // The word set right everywhere now changes nothing: he answers at noon.
    crate::rumour::unsay(&mut app.world, "corwen_tin", "test");
    app.update_n(6);
    assert_eq!(cases(&mut app)["cases"][0]["held"], true);
    wait_until_court(&mut app);
    let c = cases(&mut app)["cases"][0].clone();
    assert_eq!(c["state"], "punished", "{c}");
}

/// The player of ill fame (common fame says the outlander took Rolf's hens, and the watch
/// has charged it) asks the reeve to purge themselves: those who think well of them and don't
/// believe it will swear, a stranger won't, nor Rolf who bears a grudge. Sworn, the charge is
/// struck off.
#[test]
fn the_player_purges_themselves_with_those_who_think_well_of_them() {
    use engine_world::RegardTier;
    let LawTown {
        mut app,
        _folder: _keep,
        player,
        ..
    } = purge_town();
    night_at(&mut app, 14.0);
    call_api(
        &mut app.world,
        "story.rumour",
        json!({"act": "start", "id": "outlander_hens", "title": "The outlander's hens",
               "about": "player", "by": "Rolf Brisk", "lie": true, "crime": "theft",
               "what": "hens", "place": "westend.green", "hour": 13, "amount": 2, "fame_n": 3,
               "levels": ["took {amount} of Rolf's hens off the green {when}",
                          "took {amount} of Rolf's hens", "{hard}"],
               "hard": ["is a thief"],
               "grudges": [{"who": "Rolf Brisk", "against": "player",
                            "why": "looked at my hens"}]}),
    )
    .unwrap();
    for _ in 0..12 {
        if word_of(&mut app, "outlander_hens")["fame"] == "player" {
            break;
        }
        pass_hours(&mut app, 1.0);
    }
    assert_eq!(word_of(&mut app, "outlander_hens")["fame"], "player");
    let l = law(&mut app);
    let charges = l["regions"]["Brookfield"]["charges"].clone();
    assert!(
        charges
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["crime"] == "theft"),
        "{l}"
    );
    // Who thinks well of the player.
    for who in ["Hild Saddler", "Merrit Penn", "Cobb Marsh", "Una Vell"] {
        let e = crate::story::named(&mut app.world, who).unwrap();
        think(&mut app, e, player, RegardTier::Respected, false);
    }

    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "I'd purge myself of what they say of me."),
        "{topics:?}"
    );
    let lines = purge_talk(&mut app, "Aldous Penn", "ReeveMyPurge");
    assert!(
        lines.contains(
            &"Then find four who know you and think well of you, to swear with you. At St Wenna's shrine, at ten o'clock in the morning."
                .to_string()
        ),
        "{lines:?}"
    );
    let p = purges(&mut app)["purges"][0].clone();
    assert_eq!(p["who"], "player", "{p}");
    assert_eq!(p["crime"], "theft", "{p}");

    let ask = |app: &mut App, who: &str| -> (String, Vec<String>) {
        let lines = purge_talk(app, who, "PurgeAskMe");
        let p = purges(app)["purges"][0].clone();
        let why = p["helpers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["who"] == who)
            .map(|h| h["why"].as_str().unwrap_or_default().to_string())
            .unwrap_or_default();
        (why, lines)
    };
    let (w, lines) = ask(&mut app, "Rolf Brisk");
    assert_eq!(w, "accuser", "{lines:?}");
    assert_eq!(lines, vec!["Swear with you? I'm the one who says it."]);
    let (w, lines) = ask(&mut app, "Orm Saddler");
    assert!(w == "stranger" || w == "believes", "{w}: {lines:?}");
    for who in ["Hild Saddler", "Merrit Penn", "Cobb Marsh", "Una Vell"] {
        let (mut w, mut lines) = ask(&mut app, who);
        if w == "believes" {
            call_api(
                &mut app.world,
                "story.rumour",
                json!({"act": "right", "who": who}),
            )
            .unwrap();
            (w, lines) = ask(&mut app, who);
        }
        assert_eq!(w, "known", "{who}: {lines:?}");
        assert!(
            lines.contains(
                &"I will. You've done right by me, and I'll say so before the reeve.".to_string()
            ),
            "{lines:?}"
        );
    }
    pass_to(&mut app, 10.02);
    let said = barks_for(&mut app, 700);
    assert!(
        said.iter().any(|(_, t)| t
            == "I did not do it: the theft. So help me God, and these holy things."),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(_, t)| t
            == "With the outlander, four have sworn. That is purgation. Let nobody say it again."),
        "{said:?}"
    );
    app.update_n(6);
    assert_eq!(purges(&mut app)["purges"][0]["state"], "purged");
    let l = law(&mut app);
    assert!(
        !l["regions"]["Brookfield"]["charges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["crime"] == "theft"),
        "{l}"
    );
}

// ------------------------------------------------------------- companions' talk (companion.rs)

/// The lines of the conversation `story.start` returned (a bark said meanwhile is its own run).
fn run_lines(app: &mut App, run: &Value) -> Vec<String> {
    let id = run["id"].as_u64().unwrap_or_else(|| panic!("{run}"));
    let r = call_api(&mut app.world, "story.state", json!({"id": id})).unwrap();
    r["lines"]
        .as_array()
        .map(|ls| {
            ls.iter()
                .map(|l| l["text"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The RPG's party as the story sees it (`rpg.hire_terms`, `rpg.recruit`, `rpg.party`,
/// `rpg.approve`, `rpg.pay_wage`, `rpg.dismiss`), standing in for engine_rpg's: Hob Garrow
/// asks 10 chits a day, likes drink and minds deceit; each change is told as the RPG tells it.
fn stand_in_party(app: &mut App, player: Entity, chits: u64) -> Arc<std::sync::Mutex<Value>> {
    use bevy_ecs::message::Messages;
    let party = Arc::new(std::sync::Mutex::new(
        json!({"members": [], "chits": chits, "paid": 0}),
    ));
    fn tier(a: i64) -> &'static str {
        match a {
            a if a < -20 => "Wary",
            a if a < 25 => "Neutral",
            a if a < 50 => "Friendly",
            a if a < 80 => "Loyal",
            _ => "Devoted",
        }
    }
    fn told(world: &mut World, kind: &str, actor: Entity, target: Entity, item: &str, n: f64) {
        world
            .resource_mut::<Messages<engine_world::StoryEvent>>()
            .write(engine_world::StoryEvent {
                kind: kind.into(),
                actor: Some(actor),
                target: Some(target),
                item: item.into(),
                place: String::new(),
                amount: n,
            });
    }
    fn who(world: &mut World, args: &Value) -> Result<(Entity, String), String> {
        let e = match &args["who"] {
            Value::Number(n) => Entity::from_bits(n.as_u64().unwrap()),
            Value::String(s) => crate::story::named(world, s).ok_or("nobody")?,
            _ => return Err("who?".into()),
        };
        Ok((e, crate::case::name_of(world, e)))
    }
    {
        let party = party.clone();
        app.register_api("rpg.hire_terms", "test", "{}", move |world, args| {
            let (_, name) = who(world, &args)?;
            if name != "Hob Garrow" {
                return Ok(json!({"can": false, "why": "They won't travel with you."}));
            }
            let p = party.lock().unwrap();
            let in_party = p["members"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["name"] == name);
            let room = 1 - p["members"].as_array().unwrap().len().min(1);
            let can = !in_party && room > 0 && p["chits"].as_u64().unwrap() >= 10;
            Ok(
                json!({"kind": "follower", "wage": 10, "style": "tank", "in_party": in_party,
                      "room_left": room, "can": can, "why": ""}),
            )
        });
    }
    {
        let party = party.clone();
        app.register_api("rpg.recruit", "test", "{}", move |world, args| {
            let (e, name) = who(world, &args)?;
            let days = args["days"].as_u64().unwrap_or(1);
            {
                let mut p = party.lock().unwrap();
                let have = p["chits"].as_u64().unwrap();
                if have < 10 * days {
                    return Err(format!(
                        "They ask {} chits, and you have {have}.",
                        10 * days
                    ));
                }
                p["chits"] = json!(have - 10 * days);
                p["members"].as_array_mut().unwrap().push(json!({
                    "name": name, "kind": "follower", "wage": 10, "approval": 0,
                    "tier": "Neutral", "days_paid": days as f64, "due": false}));
            }
            told(world, "companion_joins", player, e, "", days as f64);
            Ok(json!({"ok": true, "name": name}))
        });
    }
    {
        let party = party.clone();
        app.register_api("rpg.party", "test", "{}", move |_, _| {
            let p = party.lock().unwrap();
            Ok(json!({"members": p["members"], "room": 1}))
        });
    }
    {
        let party = party.clone();
        app.register_api("rpg.approve", "test", "{}", move |world, args| {
            let (e, name) = who(world, &args)?;
            let deed = args["deed"].as_str().unwrap_or("story").to_string();
            let delta = args["delta"].as_i64().unwrap_or(match deed.as_str() {
                "deceit" => -6,
                "drink" => 4,
                _ => 0,
            });
            {
                let mut p = party.lock().unwrap();
                let Some(m) = p["members"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|m| m["name"] == name)
                else {
                    return Err("They aren't with you.".into());
                };
                let a = (m["approval"].as_i64().unwrap() + delta).clamp(-100, 100);
                m["approval"] = json!(a);
                m["tier"] = json!(tier(a));
            }
            if delta != 0 {
                told(world, "approval", player, e, &deed, delta as f64);
            }
            Ok(json!({"ok": true}))
        });
    }
    {
        let party = party.clone();
        app.register_api("rpg.pay_wage", "test", "{}", move |_, args| {
            let mut p = party.lock().unwrap();
            let days = args["days"].as_u64().unwrap_or(1);
            p["paid"] = json!(p["paid"].as_u64().unwrap() + days);
            Ok(json!({"ok": true, "chits": 10 * days}))
        });
    }
    {
        let party = party.clone();
        app.register_api("rpg.dismiss", "test", "{}", move |world, args| {
            let (e, name) = who(world, &args)?;
            party.lock().unwrap()["members"]
                .as_array_mut()
                .unwrap()
                .retain(|m| m["name"] != name);
            told(world, "companion_parts", player, e, "dismissed", 0.0);
            Ok(json!({"ok": true}))
        });
    }
    party
}

/// Hob Garrow is hired in talk for three days' wage and says so over his head; with the party
/// he greets and answers by his approval. A lie told in front of him is deceit, which he minds,
/// and he says so; drink he likes, but one reaction in twenty seconds is enough unless it is a
/// big one. His wage falling due is said, and so is parting.
#[test]
fn hob_is_hired_in_talk_and_says_what_he_makes_of_a_lie() {
    let (
        LawTown {
            mut app,
            _folder: _keep,
            player,
            ..
        },
        _shepherd,
    ) = regard_town();
    _keep.write(
        "dialogue/shared/companion.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/companion.yarn"),
    );
    _keep.write(
        "dialogue/lie.yarn",
        "title: Lie\n---\n_: Who are you?\n-> A pilgrim, nobody. #check:lie:5\n    _: Go on, then.\n===\n",
    );
    app.world.spawn((
        Name::new("Hob Garrow"),
        Transform::from_xyz(2.0, 0.0, 1.0),
        crate::quest_world::Talk::default(),
    ));
    let party = stand_in_party(&mut app, player, 40);
    app.update_n(20);

    let (_, topics) = greeting(&mut app, "Hob Garrow");
    assert!(
        topics.iter().any(|t| t == "Would you travel with me?"),
        "{topics:?}"
    );
    let (_, topics) = greeting(&mut app, "Shepherd");
    assert!(
        !topics.iter().any(|t| t == "Would you travel with me?"),
        "{topics:?}"
    );
    let hire = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/companion.yarn", "node": "Hire", "owner": "Hob Garrow"}),
    )
    .unwrap();
    options_shown(&mut app);
    assert!(
        said(&mut app).contains(
            &"10 chits a day, paid before we set out. I keep watch, I carry, and I fight."
                .to_string()
        ),
        "{:?}",
        said(&mut app)
    );
    word_choose(&mut app, "Come along. Three days, paid now.", None);
    let lines = run_lines(&mut app, &hire);
    assert!(
        lines.contains(&"Then I'll get my things. Lead on.".to_string()),
        "{lines:?}"
    );
    assert_eq!(party.lock().unwrap()["chits"], 10);
    let heard = barks_for(&mut app, 20);
    assert!(
        heard.iter().any(|(w, t)| w == "Hob Garrow"
            && (t == "Paid and packed. Lead on."
                || t == "Right. I'll walk behind; shout if you want me in front.")),
        "{heard:?}"
    );

    // With the party: a member's greeting and topics.
    let (first, topics) = greeting(&mut app, "Hob Garrow");
    assert!(first == "Yes?" || first == "Orders?", "{first}");
    for t in [
        "How are we, you and I?",
        "About your wage.",
        "It's time we parted.",
    ] {
        assert!(topics.iter().any(|x| x == t), "{t}: {topics:?}");
    }
    assert!(!topics.iter().any(|t| t == "Would you travel with me?"));

    // A lie in front of him: deceit, which he minds.
    app.update_n(90);
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/lie.yarn", "node": "Lie", "owner": "Shepherd"}),
    )
    .unwrap();
    options_shown(&mut app);
    word_choose(&mut app, "A pilgrim, nobody.", Some(true));
    assert_eq!(party.lock().unwrap()["members"][0]["approval"], -6);
    let heard = barks_for(&mut app, 20);
    assert!(
        heard.iter().any(|(w, t)| w == "Hob Garrow"
            && (t == "Lies come easy to you. I'll remember that."
                || t == "Is that how you talk to me, too?")),
        "{heard:?}"
    );
    // Drink he likes, but he's just spoken: nothing said. A big change is said at once.
    call_api(
        &mut app.world,
        "rpg.approve",
        json!({"who": "Hob Garrow", "deed": "drink"}),
    )
    .unwrap();
    let heard = barks_for(&mut app, 20);
    assert!(
        !heard
            .iter()
            .any(|(_, t)| t.contains("Pour me one") || t.contains("I'll sing")),
        "{heard:?}"
    );
    call_api(
        &mut app.world,
        "rpg.approve",
        json!({"who": "Hob Garrow", "deed": "drink", "delta": 12}),
    )
    .unwrap();
    let heard = barks_for(&mut app, 20);
    assert!(
        heard.iter().any(|(w, t)| w == "Hob Garrow"
            && (t == "Now you're talking. Pour me one." || t == "Ha! One more and I'll sing.")),
        "{heard:?}"
    );
    let (_, _) = greeting(&mut app, "Hob Garrow");
    let how = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/companion.yarn", "node": "HowAreWe", "owner": "Hob Garrow"}),
    )
    .unwrap();
    lines_until_done(&mut app, 200);
    let lines = run_lines(&mut app, &how);
    assert!(
        lines.contains(&"You pay, I walk. That's how we are.".to_string()),
        "{lines:?}"
    );

    // His wage falls due.
    let hob = crate::story::named(&mut app.world, "Hob Garrow").unwrap();
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "wage_due".into(),
            actor: Some(player),
            target: Some(hob),
            item: String::new(),
            place: String::new(),
            amount: 10.0,
        });
    let heard = barks_for(&mut app, 20);
    assert!(
        heard.contains(&(
            "Hob Garrow".to_string(),
            "That's my days paid out. 10 chits for another, or I'm off home tomorrow.".to_string()
        )),
        "{heard:?}"
    );

    // Parting.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/companion.yarn", "node": "PartWays", "owner": "Hob Garrow"}),
    )
    .unwrap();
    options_shown(&mut app);
    word_choose(&mut app, "Yes. Go home.", None);
    assert_eq!(party.lock().unwrap()["members"], json!([]));
    let heard = barks_for(&mut app, 20);
    assert!(
        heard.iter().any(|(w, t)| w == "Hob Garrow"
            && (t == "Fair enough. You know where to find me."
                || t == "Home, then. Mind the road.")),
        "{heard:?}"
    );
    let st = call_api(&mut app.world, "story.companion", json!({})).unwrap();
    assert_eq!(st["said"]["Hob Garrow"]["what"], "dismissed", "{st}");
}

// ------------------------------------------------------------------------ on the road (road.rs)

/// The word town with way.yarn, Who Sold My Road, the market square's signpost where the player
/// stands, Halfbell and the Burnt Mill down the road, and the road's folk: Kit Fenn of the
/// Chartered Road (who knows the way and sells its letter) and Ewan Dray the carter.
fn road_town() -> LawTown {
    let mut t = word_town();
    t._folder.write(
        "dialogue/shared/way.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/way.yarn"),
    );
    t._folder.write(
        "quests/sold_on_the_road.quest",
        include_str!("../../../assets/rpg/scripts/quests/sold_on_the_road.quest"),
    );
    t._folder.write(
        "places/road.places",
        r#"{
  "places": [
    { "id": "village", "name": "the market square", "kind": "town", "region": "Brookfield", "at": [10, 0, -10], "radius": 6 },
    { "id": "halfbell", "name": "Halfbell", "kind": "town", "region": "the Bell Road", "at": [300, 0, -300], "radius": 20 },
    { "id": "burnt_mill", "name": "the Burnt Mill", "kind": "ruin", "region": "the Bell Foothills", "at": [400, 0, -400], "radius": 20 }
  ],
  "road": {
    "ways": [
      { "to": "halfbell", "by": ["Kit Fenn", "Merrit Penn"], "coin": 2, "words": "South past the farm, the water on your left. Two hours." },
      { "to": "burnt_mill", "by": ["Kit Fenn"], "coin": 3, "words": "Through Halfbell and up to the falls." }
    ],
    "carts": [
      { "master": "Ewan Dray", "from": "village", "to": "halfbell", "leaves": 15.0, "fee": 6 },
      { "master": "Ewan Dray", "from": "halfbell", "to": "village", "leaves": 7.0, "fee": 6 }
    ],
    "letters": [
      { "seller": "Kit Fenn", "name": "the Road's letter", "fee": 15, "days": 7, "covers": ["Brookfield", "the Bell Road"], "pays_at": ["Kit Fenn"] }
    ],
    "askers": [
      { "who": "Cobb Marsh", "roads": ["halfbell", "burnt_mill"], "sells": true, "band": "Highwayman", "why": "owes the band for dice" },
      { "who": "Hild Saddler", "roads": ["halfbell"], "sells": false }
    ]
  }
}"#,
    );
    for (name, at) in [
        ("Kit Fenn", [8.0, 0.0, -8.0]),
        ("Ewan Dray", [12.0, 0.0, -8.0]),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident {
                home: "halfbell.bunks".into(),
            },
        ));
    }
    t.app.update_n(20);
    t
}

/// The RPG's travel (G12) as the story sees it, standing in for engine_rpg's: signposts at the
/// market square, Halfbell and the Burnt Mill; `rpg.waystations`, `rpg.discover`, `rpg.travel`
/// (from the signpost the player stands by; waylaid where forced, or where a story's ambush
/// waits, told as the RPG tells it), `rpg.ambush` (unless `ambush` is false), `rpg.give`.
fn stand_in_roads(app: &mut App, player: Entity, ambush: bool) -> Arc<std::sync::Mutex<Value>> {
    use bevy_ecs::message::Messages;
    let roads = Arc::new(std::sync::Mutex::new(json!({
        "known": ["village"], "ambush": null, "trips": [], "given": 0
    })));
    const POSTS: [(&str, &str, &str, [f64; 3]); 3] = [
        (
            "village",
            "the market square",
            "Brookfield",
            [10.0, 0.0, -10.0],
        ),
        (
            "halfbell",
            "Halfbell",
            "the Bell Road",
            [300.0, 0.0, -300.0],
        ),
        (
            "burnt_mill",
            "the Burnt Mill",
            "the Bell Foothills",
            [400.0, 0.0, -400.0],
        ),
    ];
    fn here(world: &World, player: Entity) -> Option<&'static str> {
        let at = crate::quest_world::pos_of(world, player)?;
        POSTS
            .iter()
            .find(|p| (DVec3::from(p.3) - at).length() <= 12.0)
            .map(|p| p.0)
    }
    {
        let roads = roads.clone();
        app.register_api("rpg.waystations", "test", "{}", move |world, _| {
            let r = roads.lock().unwrap();
            let h = here(world, player);
            let list: Vec<Value> = POSTS
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    json!({"id": p.0, "name": p.1, "region": p.2, "road_km": i as f64 * 8.0,
                           "known": r["known"].as_array().unwrap().iter().any(|k| k == p.0),
                           "here": h == Some(p.0)})
                })
                .collect();
            Ok(json!({"from": h, "waystations": list}))
        });
    }
    {
        let roads = roads.clone();
        app.register_api("rpg.discover", "test", "{}", move |_, args| {
            let mut r = roads.lock().unwrap();
            let id = args["id"].clone();
            let known = r["known"].as_array_mut().unwrap();
            let new = !known.contains(&id);
            if new {
                known.push(id);
            }
            Ok(json!({"ok": true, "new": new}))
        });
    }
    {
        let roads = roads.clone();
        app.register_api("rpg.travel", "test", "{}", move |world, args| {
            let to = args["to"].as_str().unwrap_or_default().to_string();
            let from = here(world, player).ok_or("Find a signpost to set out from.")?;
            let force = {
                let mut r = roads.lock().unwrap();
                if !r["known"].as_array().unwrap().iter().any(|k| k == &to) {
                    return Err(format!("You haven't found the way to {to} yet."));
                }
                r["trips"].as_array_mut().unwrap().push(args.clone());
                // A story's ambush on that road takes the trip, even a safe one; then it's spent.
                let armed = r["ambush"]["to"] == to;
                if armed {
                    let k = r["ambush"]["kind"].clone();
                    r["ambush"] = Value::Null;
                    k.as_str().map(str::to_string)
                } else {
                    args["waylaid"].as_str().map(str::to_string)
                }
            };
            let tell = |world: &mut World, kind: &str, item: &str| {
                world
                    .resource_mut::<Messages<engine_world::StoryEvent>>()
                    .write(engine_world::StoryEvent {
                        kind: kind.into(),
                        actor: Some(player),
                        target: Some(player),
                        item: item.into(),
                        place: to.clone(),
                        amount: 1.0,
                    });
            };
            let post = POSTS.iter().find(|p| p.0 == to).unwrap().3;
            let start = POSTS.iter().find(|p| p.0 == from).unwrap().3;
            tell(world, "travel", "");
            if let Some(k) = &force {
                tell(world, "waylaid", k);
                let mid = DVec3::from(start).lerp(DVec3::from(post), 0.6);
                crate::quest_world::put_feet(world, player, mid);
            } else {
                crate::quest_world::put_feet(world, player, DVec3::from(post));
            }
            Ok(json!({"from": from, "to": to, "waylaid": force}))
        });
    }
    if ambush {
        let roads = roads.clone();
        app.register_api("rpg.ambush", "test", "{}", move |_, args| {
            let mut r = roads.lock().unwrap();
            if args["clear"] == true {
                r["ambush"] = Value::Null;
            } else if args["to"].is_string() {
                r["ambush"] =
                    json!({"to": args["to"], "kind": args["kind"], "along": args["along"]});
            }
            Ok(json!({"armed": !r["ambush"].is_null(), "to": r["ambush"]["to"]}))
        });
    }
    {
        let roads = roads.clone();
        app.register_api("rpg.give", "test", "{}", move |_, args| {
            let mut r = roads.lock().unwrap();
            if args["item"] == "chit" {
                let n = r["given"].as_u64().unwrap() + args["count"].as_u64().unwrap_or(1);
                r["given"] = json!(n);
            }
            Ok(json!({"ok": true}))
        });
    }
    roads
}

fn road(app: &mut App) -> Value {
    call_api(&mut app.world, "story.road", json!({})).unwrap()
}

/// Talks with `owner` from `node` of way.yarn up to its options or its end: that talk's lines.
fn way_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/way.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..200 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    run_lines(app, &run)
}

/// Asked the way to Halfbell, Gerda Lowe doesn't know it and names Kit Fenn, who tells it for
/// two chits (the player a stranger to him): Halfbell is known. Ewan Dray takes a seat's fee for
/// his three o'clock cart, the player waits for it by the signpost and sets out with it, safe
/// from what waits by chance; a cart missed keeps the fee. Kit Fenn's letter, bought, pays a
/// robbery done on a road it covers, once, and the robbery is ended by it.
#[test]
fn the_way_asked_a_seat_on_the_cart_and_the_roads_letter() {
    let LawTown {
        mut app,
        _folder,
        player,
        calls,
        ..
    } = road_town();
    let roads = stand_in_roads(&mut app, player, true);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -10.0));
    app.update_n(4);

    let lines = way_talk(&mut app, "Gerda Lowe", "AskWay");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Halfbell? Never been") && l.contains("Ask Kit Fenn")),
        "{lines:?}"
    );
    let lines = way_talk(&mut app, "Kit Fenn", "AskWay");
    assert!(lines.iter().any(|l| l.contains("2 chits")), "{lines:?}");
    let lines = word_choose(&mut app, "Here.", None);
    assert!(
        lines.iter().any(|l| l.contains("South past the farm")),
        "{lines:?}"
    );
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|(k, a)| k == "pay" && a["amount"] == 2 && a["to"] == "Kit Fenn"),
        "paid the way"
    );
    let known = roads.lock().unwrap()["known"].clone();
    assert!(
        known.as_array().unwrap().iter().any(|k| k == "halfbell"),
        "{known}"
    );
    let r = road(&mut app);
    assert_eq!(r["ways"][0]["who"], "Kit Fenn", "{r}");
    assert_eq!(r["ways"][0]["to_name"], "Halfbell", "{r}");
    // Now the first road the player hasn't found is the mill's: Gerda can't help with that one.
    let lines = way_talk(&mut app, "Kit Fenn", "AskWay");
    assert!(lines.iter().any(|l| l.contains("3 chits")), "{lines:?}");
    word_choose(&mut app, "I'll find it myself", None);

    // A seat on the cart.
    let h = crate::quest_world::game_hours(&app.world);
    crate::quest_world::wait_hours(&mut app.world, (9.0 - h).rem_euclid(24.0));
    app.update_n(3);
    let lines = way_talk(&mut app, "Ewan Dray", "CartPassage");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("three o'clock in the afternoon for Halfbell")),
        "{lines:?}"
    );
    word_choose(&mut app, "I'll take a seat", None);
    let r = road(&mut app);
    assert_eq!(r["bookings"][0]["state"], "booked", "{r}");
    assert_eq!(r["bookings"][0]["fee"], 6, "{r}");
    let leaves = r["bookings"][0]["leaves_h"].as_f64().unwrap();
    // Waiting for it: the hours pass to just before, and nothing goes yet.
    let r = call_api(&mut app.world, "story.road", json!({"act": "wait"})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    app.update_n(4);
    let now = crate::quest_world::game_hours(&app.world);
    assert!(now < leaves && leaves - now < 0.1, "{now} {leaves}");
    assert_eq!(road(&mut app)["bookings"][0]["state"], "booked");
    crate::quest_world::wait_hours(&mut app.world, 0.1);
    app.update_n(4);
    let r = road(&mut app);
    assert_eq!(r["bookings"][0]["state"], "gone", "{r}");
    let trip = roads.lock().unwrap()["trips"][0].clone();
    assert_eq!(trip["to"], "halfbell", "{trip}");
    assert_eq!(trip["safe"], true, "{trip}");
    assert!(trip["waylaid"].is_null(), "nothing waits by chance: {trip}");

    // The cart back at seven: missed, the fee kept.
    let feet = crate::quest_world::pos_of(&app.world, player).unwrap();
    let dray = crate::story::named(&mut app.world, "Ewan Dray").unwrap();
    crate::quest_world::put_feet(&mut app.world, dray, feet + DVec3::new(40.0, 0.0, 0.0));
    call_api(
        &mut app.world,
        "story.road",
        json!({"act": "book", "master": "Ewan Dray"}),
    )
    .unwrap();
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(150.0, 0.0, -150.0));
    let leaves = road(&mut app)["bookings"][1]["leaves_h"].as_f64().unwrap();
    let now = crate::quest_world::game_hours(&app.world);
    crate::quest_world::wait_hours(&mut app.world, leaves - now + 0.6);
    app.update_n(4);
    let r = road(&mut app);
    assert_eq!(r["bookings"][1]["state"], "missed", "{r}");
    assert_eq!(roads.lock().unwrap()["trips"].as_array().unwrap().len(), 1);

    // The Road's letter, and a robbery under it.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -10.0));
    app.update_n(2);
    let lines = way_talk(&mut app, "Kit Fenn", "RoadLetter");
    assert!(
        lines.iter().any(|l| l.contains("15 chits, good 7 days")),
        "{lines:?}"
    );
    word_choose(&mut app, "I'll buy one", None);
    let r = road(&mut app);
    assert_eq!(r["letters"][0]["state"], "", "{r}");
    let robber = app
        .world
        .spawn((
            Name::new("Highwayman 1"),
            Transform::from_xyz(300.0, 0.0, -290.0),
        ))
        .id();
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "robbed".into(),
            actor: Some(robber),
            target: Some(player),
            item: String::new(),
            place: "halfbell".into(),
            amount: 20.0,
        });
    app.update_n(4);
    let r = road(&mut app);
    assert_eq!(r["letters"][0]["state"], "owed", "{r}");
    assert_eq!(r["letters"][0]["owed"], 20, "{r}");
    let lines = way_talk(&mut app, "Kit Fenn", "LetterClaim");
    assert!(
        lines.iter().any(|l| l.contains("20 chits, then")),
        "{lines:?}"
    );
    lines_until_done(&mut app, 200);
    let r = road(&mut app);
    assert_eq!(r["letters"][0]["state"], "paid", "{r}");
    assert_eq!(roads.lock().unwrap()["given"], 20);
    let l = law(&mut app);
    assert_eq!(l["robbed"][0]["how"], "letter", "{l}");
    // Spent: nothing more is owed on it.
    let r = call_api(
        &mut app.world,
        "story.road",
        json!({"act": "claim", "who": "Kit Fenn"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false, "{r}");
}

/// Cobb Marsh asks where the player is bound when they pass, and sells it: told "Halfbell", the
/// band waits on that road (the RPG's ambush). Hild Saddler asks too, and only likes to know.
/// Waylaid on the road to Halfbell, the road was sold: Who Sold My Road starts, both of them
/// suspects. A highwayman, frightened, names Cobb Marsh; told, the reeve holds him for the court
/// on the robber's word, and the court punishes the one who did it.
#[test]
fn a_road_sold_is_waited_on_and_a_robber_names_who_sold_it() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = road_town();
    let roads = stand_in_roads(&mut app, player, true);
    roads.lock().unwrap()["known"] = json!(["village", "halfbell"]);
    // Passing Cobb Marsh: he asks.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-36.0, 0.0, 24.0));
    let options = options_shown(&mut app);
    assert!(
        options.iter().any(|o| o.starts_with("Halfbell.")),
        "{options:?}"
    );
    assert!(
        !options.iter().any(|o| o.starts_with("The Burnt Mill")),
        "{options:?}"
    );
    let lines = said(&mut app);
    assert!(
        lines.iter().any(|l| l.contains("Where are you bound?")),
        "{lines:?}"
    );
    word_choose(&mut app, "Halfbell.", None);
    let r = road(&mut app);
    assert_eq!(r["told"][0]["who"], "Cobb Marsh", "{r}");
    assert_eq!(r["sold"][0]["state"], "armed", "{r}");
    assert_eq!(roads.lock().unwrap()["ambush"]["to"], "halfbell");
    // Hild Saddler asks as well, and keeps it to herself.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-26.0, 0.0, 33.0));
    options_shown(&mut app);
    word_choose(&mut app, "Halfbell.", None);
    let r = road(&mut app);
    assert_eq!(r["told"][1]["who"], "Hild Saddler", "{r}");
    assert_eq!(r["sold"].as_array().unwrap().len(), 1, "{r}");
    // Neither asks again today.
    app.update_n(30);
    assert!(story_now(&mut app).is_null(), "{}", story_now(&mut app));

    // Off to Halfbell from the market square's signpost: they were waiting.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -10.0));
    app.update_n(2);
    call_api(&mut app.world, "rpg.travel", json!({"to": "halfbell"})).unwrap();
    app.update_n(6);
    let r = road(&mut app);
    assert_eq!(r["sold"][0]["state"], "sprung", "{r}");
    assert_eq!(
        r["sold"][0]["suspects"],
        json!(["Cobb Marsh", "Hild Saddler"]),
        "{r}"
    );
    app.update_n(10);
    let q = quest_now(&mut app, "sold_on_the_road");
    assert_eq!(q["active"], json!(["waiting"]), "{q}");
    assert_eq!(q["roles_text"]["road"], "Halfbell", "{q}");
    assert_eq!(
        q["roles_text"]["suspects"], "Cobb Marsh and Hild Saddler",
        "{q}"
    );

    // Robbed by the first of them: the loss is the road's.
    let robber = app
        .world
        .spawn((
            Name::new("Highwayman 1"),
            Transform::from_xyz(184.0, 0.0, -184.0),
            crate::quest_world::Talk::default(),
        ))
        .id();
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "robbed".into(),
            actor: Some(robber),
            target: Some(player),
            item: String::new(),
            place: String::new(),
            amount: 12.0,
        });
    app.update_n(4);
    assert_eq!(road(&mut app)["sold"][0]["loss"], 12);
    // A frightened highwayman names him.
    let lines = way_talk(&mut app, "Highwayman 1", "WhoToldYou");
    assert!(
        lines.iter().any(|l| l.contains("Nobody told me")),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "Somebody did", Some(true));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Cobb Marsh. Sold us your road")),
        "{lines:?}"
    );
    let r = road(&mut app);
    assert_eq!(r["sold"][0]["state"], "named", "{r}");
    assert_eq!(r["sold"][0]["named_by"], "Highwayman 1", "{r}");
    app.update_n(6);
    assert_eq!(
        quest_now(&mut app, "sold_on_the_road")["active"],
        json!(["named"])
    );
    // To the reeve: held for the court on the robber's word.
    let lines = way_talk(&mut app, "Aldous Penn", "Informer");
    assert!(
        lines.iter().any(|l| l.contains("An approver's word")),
        "{lines:?}"
    );
    let r = road(&mut app);
    assert_eq!(r["sold"][0]["state"], "held", "{r}");
    let c = cases(&mut app);
    let case = c["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "sold_halfbell_1")
        .cloned()
        .unwrap_or_else(|| panic!("{c}"));
    assert_eq!(case["named"], "Cobb Marsh", "{case}");
    assert_eq!(case["named_by"], "Highwayman 1", "{case}");
    assert_eq!(case["held"], true, "{case}");
    app.update_n(6);
    let done = happened(&app, "quest_done");
    assert!(
        done.iter()
            .any(|e| format!("{e:?}").contains("sold_on_the_road")),
        "{done:?}"
    );
    wait_until_court(&mut app);
    let c = cases(&mut app);
    let case = c["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "sold_halfbell_1")
        .cloned()
        .unwrap();
    assert_eq!(case["state"], "punished", "{case}");
    assert_eq!(case["wrong"], false, "{case}");
    assert!(
        case["outcome"]
            .as_str()
            .unwrap()
            .contains("put in the stocks"),
        "{case}"
    );
}

/// Without the RPG's ambush, a road sold waits for the story's own cart: the carter's trip is
/// waylaid where the band is. Named, the informer can pay the loss instead of answering to the
/// reeve.
#[test]
fn a_road_sold_waylays_the_cart_and_the_informer_pays_the_loss() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = road_town();
    let roads = stand_in_roads(&mut app, player, false);
    roads.lock().unwrap()["known"] = json!(["village", "halfbell"]);
    let h = crate::quest_world::game_hours(&app.world);
    crate::quest_world::wait_hours(&mut app.world, (9.0 - h).rem_euclid(24.0));
    app.update_n(3);
    let r = call_api(
        &mut app.world,
        "story.road",
        json!({"act": "bound", "who": "Cobb Marsh", "to": "halfbell"}),
    )
    .unwrap();
    assert_eq!(r["sold"][0]["state"], "armed", "{r}");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -10.0));
    call_api(
        &mut app.world,
        "story.road",
        json!({"act": "book", "master": "Ewan Dray"}),
    )
    .unwrap();
    call_api(&mut app.world, "story.road", json!({"act": "wait"})).unwrap();
    app.update_n(3);
    crate::quest_world::wait_hours(&mut app.world, 0.1);
    app.update_n(6);
    let trip = roads.lock().unwrap()["trips"][0].clone();
    assert_eq!(trip["safe"], true, "{trip}");
    assert_eq!(trip["waylaid"], "bandits", "{trip}");
    let r = road(&mut app);
    assert_eq!(r["sold"][0]["state"], "sprung", "{r}");
    assert_eq!(r["bookings"][0]["state"], "gone", "{r}");
    app.world.spawn((
        Name::new("Highwayman 2"),
        Transform::from_xyz(184.0, 0.0, -184.0),
        crate::quest_world::Talk::default(),
    ));
    app.update_n(2);
    let r = call_api(
        &mut app.world,
        "story.road",
        json!({"act": "named", "who": "Highwayman 2"}),
    )
    .unwrap();
    assert_eq!(r["informer"], "Cobb Marsh", "{r}");
    // Face to face.
    let lines = way_talk(&mut app, "Cobb Marsh", "SoldMeOut");
    assert!(
        lines.iter().any(|l| l.contains("Highwayman 2 says so")),
        "{lines:?}"
    );
    word_choose(&mut app, "Pay me what I lost", None);
    let r = road(&mut app);
    assert_eq!(r["sold"][0]["state"], "paid", "{r}");
    assert_eq!(
        roads.lock().unwrap()["given"],
        1,
        "no robbery: a token chit"
    );
    // Answered: the reeve has nothing to hear, and nobody can name him twice.
    let r = call_api(
        &mut app.world,
        "story.road",
        json!({"act": "accuse", "guard": "Aldous Penn"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false, "{r}");
}

/// Ostrow sells the old paddock (the RPG's homes, G16, standing in here): bought in talk, A Roof
/// of Your Own starts; when the house on it stands, he brings bread and salt for the hearth.
#[test]
fn ostrow_sells_the_old_paddock_and_warms_the_house() {
    let (mut t, _shepherd) = regard_town();
    t._folder.write(
        "dialogue/shared/home.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/home.yarn"),
    );
    t._folder.write(
        "quests/a_roof_of_your_own.quest",
        include_str!("../../../assets/rpg/scripts/quests/a_roof_of_your_own.quest"),
    );
    let app = &mut t.app;
    app.world.spawn((
        Name::new("Ostrow"),
        Transform::from_xyz(3.0, 0.0, 3.0),
        crate::quest_world::Talk::default(),
    ));
    let bought: Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    {
        let bought = bought.clone();
        app.register_api("rpg.buy_home", "test", "{}", move |world, args| {
            bought.lock().unwrap().push(args.clone());
            crate::case::set_fact(world, "home_old_paddock", json!(1));
            Ok(json!({"ok": true}))
        });
    }
    let given: Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    {
        let given = given.clone();
        app.register_api("rpg.give", "test", "{}", move |_, args| {
            given.lock().unwrap().push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    app.update_n(20);
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/home.yarn", "node": "OldPaddock", "owner": "Ostrow"}),
    )
    .unwrap();
    options_shown(app);
    assert!(
        run_lines(app, &run)
            .iter()
            .any(|l| l.contains("Eight hundred chits")),
        "{:?}",
        run_lines(app, &run)
    );
    let lines = word_choose(app, "I'll buy it", None);
    assert!(lines.iter().any(|l| l.contains("It's yours")), "{lines:?}");
    assert_eq!(bought.lock().unwrap()[0]["home"], "old_paddock");
    app.update_n(10);
    assert_eq!(
        quest_now(app, "a_roof_of_your_own")["active"],
        json!(["bought"])
    );
    // Bought: Ostrow no longer offers it (its `when:` holds the talk back).
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/home.yarn", "node": "OldPaddock", "owner": "Ostrow"}),
    )
    .unwrap();
    app.update_n(10);
    let lines = run_lines(app, &run);
    assert!(lines.is_empty(), "{lines:?}");
    crate::case::set_fact(&mut app.world, "home_old_paddock_standing", json!(1));
    app.update_n(10);
    assert_eq!(
        quest_now(app, "a_roof_of_your_own")["active"],
        json!(["standing"])
    );
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/home.yarn", "node": "PaddockHouse", "owner": "Ostrow"}),
    )
    .unwrap();
    options_shown(app);
    word_choose(app, "Thank you, neighbour", None);
    app.update_n(10);
    let g = given.lock().unwrap().clone();
    assert!(g.iter().any(|x| x["item"] == "bread"), "{g:?}");
    assert!(g.iter().any(|x| x["item"] == "sea_salt"), "{g:?}");
    assert_eq!(quest_now(app, "a_roof_of_your_own")["state"], "completed");
}

// ------------------------------------------------------------------------ market day (fair.rs)

/// The word town with market.yarn, Short Weight and Before the Bell, the market square by the
/// West End green (its cross and pillory), the farm gate up the road, and two more of the
/// Valley's folk: Tobb Lowe, who buys on the road, and Joss Arn, who carries the farm's cheese
/// and butter down to market.
fn market_town() -> LawTown {
    let mut t = word_town();
    t._folder.write(
        "dialogue/shared/market.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/market.yarn"),
    );
    t._folder.write(
        "quests/short_weight.quest",
        include_str!("../../../assets/rpg/scripts/quests/short_weight.quest"),
    );
    t._folder.write(
        "quests/before_the_bell.quest",
        include_str!("../../../assets/rpg/scripts/quests/before_the_bell.quest"),
    );
    t._folder.write(
        "places/market.places",
        r#"{
  "places": [
    { "id": "village", "name": "the market square", "kind": "town", "region": "Brookfield", "at": [-30, 0, 25], "radius": 10 },
    { "id": "village.cross", "name": "the market cross", "kind": "cross", "region": "Brookfield", "at": [-33, 0, 20], "radius": 2 },
    { "id": "village.pillory", "name": "the pillory", "kind": "pillory", "region": "Brookfield", "at": [-37, 0, 18], "radius": 1.5 },
    { "id": "farm.gate", "name": "the farm gate", "kind": "gate", "region": "Brookfield", "at": [40, 0, -20], "radius": 3 }
  ],
  "fair": {
    "markets": [
      { "id": "valley", "name": "the market square", "place": "village", "cross": "village.cross", "pillory": "village.pillory", "steward": "Aldous Penn", "bell": 8, "close": 16, "traders": ["Hild Saddler", "Merrit Penn", "Una Vell", "Corwen", "Ama Brisk"] }
    ],
    "assize": [ { "item": "bread", "name": "a loaf", "weight": "two pounds" } ],
    "short": [ { "who": "Ama Brisk", "item": "bread", "weighs": 0.75 } ],
    "forestall": [
      { "who": "Tobb Lowe", "seller": "Joss Arn", "goods": "cheese and butter", "at": "farm.gate", "hour": 6.5, "sells": "dear", "market": "valley" }
    ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Tobb Lowe", [-45.0, 0.0, 10.0], "westend.lowe"),
        ("Joss Arn", [70.0, 0.0, -50.0], "farm.arn"),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(20);
    t
}

/// The RPG's side of a market as the story asks it, standing in for engine_rpg's: `rpg.give`
/// (chits counted), `rpg.bar` (asked, kept), `rpg.market` (a merchant in `shut` is shut until
/// eight). With `walk`, NPC AI's errands too, done at once: whoever is sent is put there.
fn stand_in_market(app: &mut App, walk: bool) -> Arc<std::sync::Mutex<Value>> {
    let m = Arc::new(std::sync::Mutex::new(json!({
        "given": 0, "bars": [], "shut": [], "errands": []
    })));
    {
        let m = m.clone();
        app.register_api("rpg.give", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            if args["item"] == "chit" {
                let n = s["given"].as_u64().unwrap() + args["count"].as_u64().unwrap_or(1);
                s["given"] = json!(n);
            }
            Ok(json!({"ok": true}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.bar", "test", "{}", move |_, args| {
            m.lock().unwrap()["bars"]
                .as_array_mut()
                .unwrap()
                .push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.market", "test", "{}", move |_, args| {
            let s = m.lock().unwrap();
            let shut = s["shut"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| *x == args["merchant"]);
            Ok(json!({"ok": true, "open": !shut, "opens": 8.0}))
        });
    }
    if walk {
        let m = m.clone();
        app.register_api("npc.errand", "test", "{}", move |world, args| {
            m.lock().unwrap()["errands"]
                .as_array_mut()
                .unwrap()
                .push(args.clone());
            if let (Some(bits), Some(at)) = (args["who"].as_u64(), args["at"].as_array()) {
                let at: Vec<f64> = at.iter().filter_map(Value::as_f64).collect();
                let e = Entity::from_bits(bits);
                crate::quest_world::put_feet(world, e, DVec3::new(at[0], at[1], at[2]));
            }
            Ok(json!({"ok": true}))
        });
    }
    m
}

fn fair(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.fair", args).unwrap()
}

/// Talks with `owner` from `node` of market.yarn up to its options or its end: its lines.
fn market_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/market.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..200 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    run_lines(app, &run)
}

/// The player buys a loaf of whoever stands nearest (the RPG's `buy`, no merchant named).
fn buy_bread(app: &mut App, player: Entity) {
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "buy".into(),
            actor: Some(player),
            target: None,
            item: "item.bread".into(),
            place: String::new(),
            amount: 1.0,
        });
    app.update_n(3);
}

/// The court called now, and what it says over heads till it rises.
fn court_now(app: &mut App) -> Vec<(String, String)> {
    let r = fair(app, json!({"act": "sit"}));
    assert_eq!(r["ok"], true, "{r}");
    court_said(app)
}

/// What is said over heads until the open plea is heard (and a moment after).
fn court_said(app: &mut App) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut after = None;
    for i in 0..4000 {
        out.extend(
            barks_for(app, 1)
                .into_iter()
                .filter(|x| !out.contains(x))
                .collect::<Vec<_>>(),
        );
        if after.is_none() && last_plea(app)["state"] == "heard" {
            after = Some(i);
        }
        if after.is_some_and(|a| i > a + 10) {
            return out;
        }
    }
    panic!("the court never rose: {} {out:?}", last_plea(app));
}

fn last_plea(app: &mut App) -> Value {
    fair(app, json!({}))["pleas"]
        .as_array()
        .and_then(|p| p.last().cloned())
        .unwrap_or(Value::Null)
}

fn quest_done_of(app: &App, id: &str) -> usize {
    happened(app, "quest_done")
        .iter()
        .filter(|e| e.target == id)
        .count()
}

/// A loaf of Ama Brisk's, bought by the green where three saw it sold, weighs three-quarters
/// of the assize on the king's beam: the steward hears the plea, the court sits at the cross
/// an hour on (two traders judging, the one pleaded against and those who saw it summoned),
/// and finds it: amerced 4 chits to the buyer, the word going round from those there. The
/// assize's ladder on each fault after: 8 chits, an hour in the pillory with the loaf hung on
/// them (jeered at, then let out), then barred from the market (the RPG asked to bar them, and
/// the shop shut to the player meanwhile).
#[test]
fn short_weight_is_weighed_pleaded_and_climbs_the_assizes_ladder() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = market_town();
    let m = stand_in_market(&mut app, true);
    night_at(&mut app, 9.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-26.0, 0.0, 27.0));
    app.update_n(2);
    buy_bread(&mut app, player);
    let f = fair(&mut app, json!({}));
    let p = &f["purchases"][0];
    assert_eq!(p["merchant"], "Ama Brisk", "{f}");
    assert_eq!(p["item"], "bread", "{f}");
    assert_eq!(p["market"], "valley", "{f}");
    let saw: Vec<&str> = p["saw"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    // Within 6 m, nearest first: Hild, then Gerda (Merrit 7.8 m off saw nothing).
    assert_eq!(saw[..2], ["Hild Saddler", "Gerda Lowe"], "{saw:?}");
    assert!(!saw.contains(&"Ama Brisk"), "{saw:?}");
    assert!(!saw.contains(&"Merrit Penn"), "{saw:?}");

    // To the steward with it: weighed, and pleaded.
    let lines = market_talk(&mut app, "Aldous Penn", "WeighIt");
    assert!(
        lines.iter().any(|l| l
            == "three-quarters of the assize. The assize says two pounds. That's short, and Ama Brisk sold it you."),
        "{lines:?}"
    );
    app.update_n(4);
    assert_eq!(
        quest_now(&mut app, "short_weight")["active"],
        json!(["weighed"])
    );
    assert_eq!(
        quest_now(&mut app, "short_weight")["roles_text"]["weighs"],
        "three-quarters of the assize"
    );
    let lines = word_choose(&mut app, "Then I've a plea against Ama Brisk", None);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("The market court sits at the cross at ")
                && l.contains("Ama Brisk is summoned")),
        "{lines:?}"
    );
    let plea = last_plea(&mut app);
    assert_eq!(plea["state"], "summoned", "{plea}");
    assert_eq!(plea["defendant"], "Ama Brisk", "{plea}");
    assert_eq!(plea["what"], "a loaf", "{plea}");
    assert_eq!(plea["judges"], json!(["Merrit Penn", "Una Vell"]), "{plea}");
    assert_eq!(plea["witnesses"][0], "Hild Saddler", "{plea}");
    assert!(plea["witnesses"].as_array().unwrap().len() <= 3, "{plea}");
    assert!(
        (plea["due_h"].as_f64().unwrap() - plea["opened_h"].as_f64().unwrap() - 1.0).abs() < 1e-6,
        "{plea}"
    );
    app.update_n(4);
    assert_eq!(
        quest_now(&mut app, "short_weight")["active"],
        json!(["pleaded"])
    );
    // Summoned: Ama, the steward, the judges and the witnesses sent to the cross.
    let cross = DVec3::new(-33.0, 0.0, 20.0);
    for who in [
        "Ama Brisk",
        "Aldous Penn",
        "Merrit Penn",
        "Una Vell",
        "Hild Saddler",
    ] {
        assert!(
            (feet_of(&mut app, who) - cross).length() < 3.0,
            "{who} at {}",
            feet_of(&mut app, who)
        );
    }
    let lines = market_talk(&mut app, "Aldous Penn", "CourtWhen");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Merrit Penn and Una Vell will judge it")),
        "{lines:?}"
    );
    lines_until_done(&mut app, 200);

    // The hour comes: the court over heads.
    crate::quest_world::put_feet(&mut app.world, player, cross + DVec3::new(3.0, 0.0, 0.0));
    crate::quest_world::wait_hours(&mut app.world, 1.01);
    let said = court_said(&mut app);
    let line = |who: &str, text: &str| (who.to_string(), text.to_string());
    let opens = said
        .iter()
        .position(|x| {
            *x == line(
                "Aldous Penn",
                "The market court sits. Ama Brisk, it's said you sold a loaf short of the assize.",
            )
        })
        .unwrap_or_else(|| panic!("{said:?}"));
    assert!(
        said.contains(&line(
            "Ama Brisk",
            "It's a lie. Full weight, every loaf I bake."
        )),
        "{said:?}"
    );
    assert!(
        said.contains(&line(
            "Aldous Penn",
            "On the king's beam: three-quarters of the assize, where the assize says two pounds."
        )),
        "{said:?}"
    );
    let saw_it: Vec<&str> = said
        .iter()
        .filter(|(_, t)| t.starts_with("I saw it sold.") || t.starts_with("I was at the stall."))
        .map(|(w, _)| w.as_str())
        .collect();
    assert!(saw_it.contains(&"Hild Saddler"), "{said:?}");
    assert!(
        said.contains(&line("Merrit Penn", "Short is short. We find it so.")),
        "{said:?}"
    );
    let rises = said
        .iter()
        .position(|x| {
            *x == line(
                "Aldous Penn",
                "Ama Brisk: a first fault, amerced 4 chits to the buyer. The court rises.",
            )
        })
        .unwrap_or_else(|| panic!("{said:?}"));
    assert!(opens < rises, "{said:?}");
    app.update_n(6);
    let plea = last_plea(&mut app);
    assert_eq!(plea["state"], "heard", "{plea}");
    assert_eq!(plea["sentence"], "amerced", "{plea}");
    assert_eq!(plea["proved"], true, "{plea}");
    assert_eq!(m.lock().unwrap()["given"], 4);
    assert_eq!(fact(&app, "fair_faults_ama_brisk"), json!(1));
    assert_eq!(quest_done_of(&app, "short_weight"), 1);
    let word = word_of(&mut app, &format!("court_{}", plea["id"].as_str().unwrap()));
    assert_eq!(word["about"], "Ama Brisk", "{word}");
    assert!(
        word["heard"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["who"] == "Una Vell"),
        "{word}"
    );

    // A second fault: owned this time, 8 chits.
    let ama = feet_of(&mut app, "Ama Brisk");
    crate::quest_world::put_feet(&mut app.world, player, ama + DVec3::new(1.0, 0.0, 0.0));
    buy_bread(&mut app, player);
    assert_eq!(fair(&mut app, json!({"act": "weigh"}))["weighed"], "short");
    assert_eq!(
        fair(&mut app, json!({"act": "plead", "kind": "short_weight"}))["ok"],
        true
    );
    let said = court_now(&mut app);
    assert!(
        said.contains(&line("Ama Brisk", "... It was short. The flour's dear.")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(w, t)| w == "Aldous Penn"
            && t == "Ama Brisk: a second fault, amerced 8 chits to the buyer. The court rises."),
        "{said:?}"
    );
    app.update_n(4);
    assert_eq!(m.lock().unwrap()["given"], 12);

    // A third: the pillory, an hour, the loaf hung on them, jeered.
    let ama = feet_of(&mut app, "Ama Brisk");
    crate::quest_world::put_feet(&mut app.world, player, ama + DVec3::new(1.0, 0.0, 0.0));
    buy_bread(&mut app, player);
    fair(&mut app, json!({"act": "weigh"}));
    fair(&mut app, json!({"act": "plead", "kind": "short_weight"}));
    let said = court_now(&mut app);
    assert!(
        said.iter().any(|(w, t)| w == "Aldous Penn"
            && t == "Ama Brisk: a third fault, an hour in the pillory with a loaf hung on them. The court rises."),
        "{said:?}"
    );
    // Bought at the cross with the whole court about it: everyone saw it sold, and still two
    // judge (traders who saw it but aren't among the three heard).
    let plea = last_plea(&mut app);
    let judges = plea["judges"].as_array().unwrap().clone();
    assert_eq!(judges.len(), 2, "{plea}");
    assert!(
        !judges
            .iter()
            .any(|j| plea["witnesses"].as_array().unwrap().contains(j)),
        "{plea}"
    );
    let jeers = barks_for(&mut app, 240);
    let jeered: Vec<&(String, String)> = jeers
        .iter()
        .filter(|(_, t)| {
            [
                "Short weight! There's your baker!",
                "Fair weight next time!",
                "Look at them. An hour's not long enough.",
            ]
            .contains(&t.as_str())
        })
        .collect();
    assert!(!jeered.is_empty(), "{said:?} {jeers:?}");
    let f = fair(&mut app, json!({}));
    assert_eq!(f["pillory"][0]["who"], "Ama Brisk", "{f}");
    assert_eq!(f["pillory"][0]["done"], false, "{f}");
    assert!(
        (feet_of(&mut app, "Ama Brisk") - DVec3::new(-37.0, 0.0, 18.0)).length() < 0.5,
        "at the pillory"
    );
    assert!(crate::fair::in_pillory(&app.world, "Ama Brisk"));
    crate::quest_world::wait_hours(&mut app.world, 1.01);
    app.update_n(3);
    assert!(!crate::fair::in_pillory(&app.world, "Ama Brisk"));
    let ama_e = crate::story::named(&mut app.world, "Ama Brisk").unwrap();
    assert!(
        m.lock().unwrap()["errands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["who"] == json!(ama_e.to_bits()) && e["off"] == true),
        "let go"
    );

    // A fourth: barred from the market a week.
    let ama = feet_of(&mut app, "Ama Brisk");
    crate::quest_world::put_feet(&mut app.world, player, ama + DVec3::new(1.0, 0.0, 0.0));
    buy_bread(&mut app, player);
    fair(&mut app, json!({"act": "weigh"}));
    fair(&mut app, json!({"act": "plead", "kind": "short_weight"}));
    let said = court_now(&mut app);
    assert!(
        said.iter().any(|(w, t)| w == "Aldous Penn"
            && t == "Ama Brisk: fault upon fault, barred from the market 7 days. The court rises."),
        "{said:?}"
    );
    app.update_n(4);
    let bars = m.lock().unwrap()["bars"].clone();
    assert_eq!(bars[0]["merchant"], "Ama Brisk", "{bars}");
    assert_eq!(bars[0]["days"], 7.0, "{bars}");
    assert!(crate::fair::barred(&app.world, "Ama Brisk"));
    assert_eq!(
        crate::fair::info(&mut app.world, "shut", Some(ama_e), ""),
        json!(true)
    );
    let lines = market_talk(&mut app, "Ama Brisk", "ShutShop");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("The market court's barred me.")),
        "{lines:?}"
    );
    lines_until_done(&mut app, 200);
    assert_eq!(fact(&app, "fair_faults_ama_brisk"), json!(4));
    assert_eq!(quest_done_of(&app, "short_weight"), 4);

    // Saved and loaded: the faults and the bar kept.
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
    app.update_n(3);
    let f = fair(&mut app, json!({}));
    assert_eq!(f["faults"]["Ama Brisk"], 4, "{f}");
    assert_eq!(f["pleas"].as_array().unwrap().len(), 4, "{f}");
    assert!(crate::fair::barred(&app.world, "Ama Brisk"));
}

/// A loaf bought where nobody saw it sold: the beam says short, but the court can't find it,
/// and the plea costs the one who brought it 3 chits (paid to the steward). The next short
/// loaf Ama Brisk makes good herself before any plea (two chits back), and a plea brought
/// after can still be agreed before the court sits: it never sits.
#[test]
fn a_plea_nobody_saw_costs_its_bringer_and_a_licence_to_agree_ends_one() {
    let LawTown {
        mut app,
        _folder,
        player,
        calls,
        ..
    } = market_town();
    let m = stand_in_market(&mut app, false);
    night_at(&mut app, 9.0);
    // A quiet corner of the square, 46 m from it, nobody else within 10 m.
    let ama_e = crate::story::named(&mut app.world, "Ama Brisk").unwrap();
    crate::quest_world::put_feet(&mut app.world, ama_e, DVec3::new(0.0, 0.0, 60.0));
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(1.0, 0.0, 61.0));
    app.update_n(2);
    buy_bread(&mut app, player);
    let f = fair(&mut app, json!({"act": "weigh"}));
    assert_eq!(f["purchases"][0]["merchant"], "Ama Brisk", "{f}");
    assert_eq!(f["purchases"][0]["saw"], json!([]), "{f}");
    assert_eq!(f["weighed"], "short", "{f}");
    assert_eq!(f["weighs"], "three-quarters of the assize", "{f}");
    let r = fair(&mut app, json!({"act": "plead", "kind": "short_weight"}));
    assert_eq!(r["ok"], true, "{r}");
    // One plea at a time.
    let again = fair(&mut app, json!({"act": "plead", "kind": "short_weight"}));
    assert_eq!(again["ok"], false, "{again}");
    let said = court_now(&mut app);
    assert!(
        said.iter().any(|(w, t)| w == "Hild Saddler"
            && t == "The beam says short, but nobody saw it sold. We can't find it."),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(w, t)| w == "Aldous Penn"
            && t == "nothing proved, and the plea costs its bringer 3 chits. The court rises."),
        "{said:?}"
    );
    app.update_n(6);
    let plea = last_plea(&mut app);
    assert_eq!(plea["sentence"], "plaintiff_amerced", "{plea}");
    assert_eq!(plea["proved"], false, "{plea}");
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|(k, a)| k == "pay" && a["amount"] == 3 && a["to"] == "Aldous Penn"),
        "the plea paid for"
    );
    assert_eq!(m.lock().unwrap()["given"], 0);
    assert_eq!(fair(&mut app, json!({}))["faults"], json!({}));
    let done = happened(&app, "quest_done");
    assert!(done.iter().any(|e| e.target == "short_weight"), "{done:?}");

    // The next: made good before any plea.
    buy_bread(&mut app, player);
    fair(&mut app, json!({"act": "weigh"}));
    let lines = market_talk(&mut app, "Ama Brisk", "ShortWord");
    assert!(
        lines.iter().any(|l| l.starts_with("Short? Flour's dear")),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "Make it good", None);
    assert!(
        lines.iter().any(|l| l.starts_with("... Two chits back")),
        "{lines:?}"
    );
    app.update_n(4);
    assert_eq!(m.lock().unwrap()["given"], 2);
    let plea = last_plea(&mut app);
    assert_eq!(plea["state"], "agreed", "{plea}");
    assert_eq!(
        plea["sentence_words"], "agreed without a plea: 2 chits back",
        "{plea}"
    );
    assert_eq!(quest_done_of(&app, "short_weight"), 2);
    // Nothing left to agree on.
    let r = fair(&mut app, json!({"act": "agree", "who": "Ama Brisk"}));
    assert_eq!(r["ok"], false, "{r}");

    // A plea brought, then agreed before the hour: the court never sits.
    buy_bread(&mut app, player);
    fair(&mut app, json!({"act": "weigh"}));
    fair(&mut app, json!({"act": "plead", "kind": "short_weight"}));
    let r = fair(&mut app, json!({"act": "agree", "who": "Ama Brisk"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["back"], 2, "{r}");
    crate::quest_world::wait_hours(&mut app.world, 1.5);
    let said = barks_for(&mut app, 200);
    assert!(
        !said
            .iter()
            .any(|(_, t)| t.starts_with("The market court sits")),
        "{said:?}"
    );
    let plea = last_plea(&mut app);
    assert_eq!(plea["state"], "agreed", "{plea}");
    assert_eq!(m.lock().unwrap()["given"], 4);
}

/// Before the bell at the farm gate, Tobb Lowe buys up all Joss Arn's cheese and butter, the
/// player watching from the lane: Before the Bell starts. Told, the steward has the court sit;
/// Joss says what they saw, and Tobb's goods are forfeit with 4 chits to the player. The bell
/// rings the market open at eight. A merchant beaten down 12 chits says so when the player
/// comes by, and tells it about; a shop shut says when it opens.
#[test]
fn a_forestaller_seen_before_the_bell_and_a_hard_bargain_remembered() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = market_town();
    let m = stand_in_market(&mut app, true);
    night_at(&mut app, 5.0);
    let gate = DVec3::new(40.0, 0.0, -20.0);
    crate::quest_world::put_feet(&mut app.world, player, gate + DVec3::new(12.0, 0.0, 6.0));
    app.update_n(2);
    // A quarter to: both sent to the gate.
    crate::quest_world::wait_hours(&mut app.world, 0.8);
    app.update_n(3);
    for who in ["Tobb Lowe", "Joss Arn"] {
        assert!((feet_of(&mut app, who) - gate).length() < 1.5, "{who}");
    }
    assert!(
        fair(&mut app, json!({}))["forestalled"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // Half past six: the deal, over heads.
    crate::quest_world::wait_hours(&mut app.world, 0.75);
    let said = barks_for(&mut app, 120);
    assert!(
        said.iter().any(|(w, t)| w == "Tobb Lowe"
            && (t.starts_with("I'll take the lot") || t.starts_with("The whole basket"))),
        "{said:?}"
    );
    assert!(said.iter().any(|(w, _)| w == "Joss Arn"), "{said:?}");
    let f = fair(&mut app, json!({}));
    let x = &f["forestalled"][0];
    assert_eq!(x["who"], "Tobb Lowe", "{f}");
    assert_eq!(x["seller"], "Joss Arn", "{f}");
    assert_eq!(x["at_name"], "the farm gate", "{f}");
    assert_eq!(x["saw"][0], "player", "{f}");
    // Off to sell dear on the square.
    let square = DVec3::new(-30.0, 0.0, 25.0);
    assert!((feet_of(&mut app, "Tobb Lowe") - square).length() < 5.0);
    app.update_n(4);
    let q = quest_now(&mut app, "before_the_bell");
    assert_eq!(q["active"], json!(["seen"]), "{q}");
    assert_eq!(q["roles_text"]["where"], "the farm gate", "{q}");
    // A second pass of the hour the same day: no second deal.
    app.update_n(10);
    assert_eq!(
        fair(&mut app, json!({}))["forestalled"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Told to the steward.
    let lines = market_talk(&mut app, "Aldous Penn", "ForestallPlea");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("The court sits at the cross at ")),
        "{lines:?}"
    );
    lines_until_done(&mut app, 200);
    let plea = last_plea(&mut app);
    assert_eq!(plea["kind"], "forestalling", "{plea}");
    assert_eq!(plea["witnesses"], json!(["Joss Arn"]), "{plea}");
    assert_eq!(
        plea["judges"],
        json!(["Hild Saddler", "Merrit Penn"]),
        "{plea}"
    );
    app.update_n(4);
    assert_eq!(
        quest_now(&mut app, "before_the_bell")["active"],
        json!(["pleaded"])
    );
    let cross = DVec3::new(-33.0, 0.0, 20.0);
    crate::quest_world::put_feet(&mut app.world, player, cross + DVec3::new(3.0, 0.0, 0.0));
    crate::quest_world::wait_hours(&mut app.world, 1.01);
    let said = court_said(&mut app);
    let has = |who: &str, text: &str| said.iter().any(|(w, t)| w == who && t == text);
    assert!(
        has(
            "Aldous Penn",
            "The market court sits. Tobb Lowe, it's said you bought up cheese and butter on the road before the bell, to sell dear."
        ),
        "{said:?}"
    );
    assert!(
        has(
            "Tobb Lowe",
            "I bought honest. Is nobody to buy on the road now?"
        ),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(w, t)| w == "Joss Arn"
            && (t.starts_with("I saw it done") || t.starts_with("Met at the farm gate"))),
        "{said:?}"
    );
    assert!(
        has(
            "Hild Saddler",
            "Bought on the road to sell dear. We find it so."
        ),
        "{said:?}"
    );
    assert!(
        has(
            "Aldous Penn",
            "Tobb Lowe: a first fault, the cheese and butter forfeit and amerced 4 chits to the one who brought it. The court rises."
        ),
        "{said:?}"
    );
    app.update_n(6);
    assert_eq!(m.lock().unwrap()["given"], 4);
    assert_eq!(quest_done_of(&app, "before_the_bell"), 1);
    assert!(!word_of(&mut app, &format!("court_{}", plea["id"].as_str().unwrap())).is_null());

    // Eight o'clock: the bell.
    let h = crate::quest_world::game_hours(&app.world);
    crate::quest_world::wait_hours(&mut app.world, (8.05 - h).rem_euclid(24.0));
    let said = barks_for(&mut app, 60);
    assert!(
        said.iter().any(|(w, t)| w == "Aldous Penn"
            && (t.starts_with("The bell!") || t.starts_with("Market's open!"))),
        "{said:?}"
    );

    // Beaten down 12 chits: the merchant remembers, and tells it.
    let ama_e = crate::story::named(&mut app.world, "Ama Brisk").unwrap();
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "haggled".into(),
            actor: Some(player),
            target: Some(ama_e),
            item: "item.bread".into(),
            place: String::new(),
            amount: 12.0,
        });
    app.update_n(3);
    let f = fair(&mut app, json!({}));
    assert_eq!(f["bargains"][0]["merchant"], "Ama Brisk", "{f}");
    assert_eq!(f["bargains"][0]["saved"], 12.0, "{f}");
    let r = rumours(&mut app);
    let word = r["rumours"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"].as_str().unwrap_or_default().starts_with("haggled_"))
        .cloned()
        .unwrap_or_else(|| panic!("{r}"));
    assert!(
        word["heard"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["who"] == "Ama Brisk"),
        "{word}"
    );
    let ama = feet_of(&mut app, "Ama Brisk");
    crate::quest_world::put_feet(&mut app.world, player, ama + DVec3::new(2.0, 0.0, 0.0));
    let said = barks_for(&mut app, 160);
    assert!(
        said.iter().any(|(w, t)| w == "Ama Brisk"
            && (t == "You again. Leave me a crust this time."
                || t == "Oh, it's you. Mind my purse.")),
        "{said:?}"
    );
    // Once a day.
    let today = (crate::quest_world::game_hours(&app.world) / 24.0).floor();
    assert_eq!(
        fair(&mut app, json!({}))["bargains"][0]["said_day"],
        json!(today as i64)
    );

    // A shop shut till eight.
    m.lock().unwrap()["shut"] = json!(["Corwen"]);
    let corwen = crate::story::named(&mut app.world, "Corwen").unwrap();
    assert_eq!(
        crate::fair::info(&mut app.world, "opens", Some(corwen), ""),
        json!("eight o'clock in the morning")
    );
    let lines = market_talk(&mut app, "Corwen", "ShutShop");
    assert!(
        lines.contains(&"Shut. Come back at eight o'clock in the morning.".to_string()),
        "{lines:?}"
    );
}

// -------------------------------------------------------------------------- the lodge (guild.rs)

/// The market town with lodge.yarn, Bog Iron and The Freedom of the Lodge, the smithy (the
/// lodge's hall), the Holm house beside it and the Brand house, and the smiths: Garr Holm and
/// Corwen its wardens, Garr's apprentice Edric (whose dirks of bog iron are kept hidden at the
/// Holm house and carried out by Tobb Lowe), and Bertil Dunmore, the farrier.
fn lodge_town() -> LawTown {
    let mut t = market_town();
    t._folder.write(
        "dialogue/shared/lodge.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/lodge.yarn"),
    );
    for q in ["bog_iron", "freedom_of_the_lodge"] {
        t._folder.write(
            &format!("quests/{q}.quest"),
            &std::fs::read_to_string(format!(
                "{}/../../assets/rpg/scripts/quests/{q}.quest",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        );
    }
    t._folder.write(
        "places/lodge.places",
        r#"{
  "places": [
    { "id": "westend.smithy", "name": "the smithy", "kind": "smithy", "region": "Brookfield", "at": [-55, 0, 45], "radius": 4 },
    { "id": "westend.holm", "name": "the Holm house", "kind": "house", "region": "Brookfield", "at": [-58, 0, 36], "radius": 3 },
    { "id": "westend.brand", "name": "the Brand house", "kind": "house", "region": "Brookfield", "at": [-64, 0, 52], "radius": 3 }
  ],
  "guild": {
    "lodges": [
      { "id": "valley_smiths", "name": "the smiths' lodge", "faction": "makers_compact", "crafts": ["smithing"], "hall": "westend.smithy", "cross": "village.cross", "wardens": ["Garr Holm", "Corwen"], "members": ["Garr Holm", "Corwen", "Bertil Dunmore"], "shops": [{ "who": "Garr Holm", "at": "westend.smithy" }, { "who": "Corwen", "at": "westend.brand" }], "test": { "item": "hatchet", "quality": "Common", "words": "a hatchet" }, "piece": { "item": "arming_sword", "quality": "Fine", "words": "an arming sword" }, "fee": 20, "vouch": 2, "retry": 5, "blank_fine": 6, "dues": 2, "dues_days": 7, "relief": 10, "relief_times": 3, "search_every": 7, "search_hour": 10 }
    ],
    "false_work": [
      { "id": "edrics_dirks", "lodge": "valley_smiths", "who": "Edric Holm", "what": "dirks of bog iron", "item": "dirk", "at": "westend.holm", "hidden": true, "sold_by": ["Tobb Lowe"], "flaw": "it bends in your hand: bog iron, not steel, and Garr Holm's mark struck on it" }
    ],
    "orders": [
      { "id": "fold_hatchet", "lodge": "valley_smiths", "who": "Joss Arn", "item": "hatchet", "quality": "Common", "count": 1, "pays": 14, "days": 3, "words": "a hatchet for the fold gate" }
    ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Garr Holm", [-55.0, 0.0, 44.0], "westend.holm"),
        ("Edric Holm", [-58.0, 0.0, 37.0], "westend.holm"),
        ("Bertil Dunmore", [-52.0, 0.0, 47.0], "halfbell.bunks"),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(20);
    t
}

/// The RPG as the lodge asks it, on top of the market's stand-ins (and NPC AI's errands done at
/// once): `rpg.pay` (counted), `rpg.join` / `rpg.standing` / `rpg.promote` (kept), `rpg.take`
/// (kept), `rpg.events` (the last `crafted`, as the RPG's log has it) and `fire.ignite`.
fn stand_in_lodge(app: &mut App) -> Arc<std::sync::Mutex<Value>> {
    let m = stand_in_market(app, true);
    {
        let mut s = m.lock().unwrap();
        for k in ["pays", "joins", "standing", "promotes", "taken", "fires"] {
            s[k] = json!([]);
        }
        s["crafted"] = json!(null);
    }
    for (api, key) in [
        ("rpg.pay", "pays"),
        ("rpg.join", "joins"),
        ("rpg.standing", "standing"),
        ("rpg.promote", "promotes"),
        ("rpg.take", "taken"),
        ("fire.ignite", "fires"),
    ] {
        let m = m.clone();
        app.register_api(api, "test", "{}", move |_, args| {
            m.lock().unwrap()[key]
                .as_array_mut()
                .unwrap()
                .push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.events", "test", "{}", move |_, _| {
            let c = m.lock().unwrap()["crafted"].clone();
            Ok(json!({"total": 1, "last": [{"t": 0, "text": "", "event": {"Crafted": c}}]}))
        });
    }
    let _ = call_api(&mut app.world, "story.fair", json!({"act": "quiet"}));
    let _ = call_api(&mut app.world, "story.guild", json!({"act": "quiet"}));
    m
}

fn guild(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.guild", args).unwrap()
}

/// The player makes something at the anvil (the RPG's `craft`, its quality in the RPG's log).
fn forge(app: &mut App, m: &Arc<std::sync::Mutex<Value>>, player: Entity, item: &str, q: &str) {
    m.lock().unwrap()["crafted"] =
        json!({"item": item, "quality": q, "craft": "smithing", "wild": false, "count": 1});
    trade(app, "craft", player, None, item);
}

fn trade(app: &mut App, kind: &str, player: Entity, with: Option<&str>, item: &str) {
    let target = with.and_then(|w| crate::story::named(&mut app.world, w));
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: kind.into(),
            actor: Some(player),
            target,
            item: format!("item.{item}"),
            place: if kind == "craft" {
                "anvil".into()
            } else {
                String::new()
            },
            amount: 1.0,
        });
    app.update_n(3);
}

/// Talks with `owner` from `node` of lodge.yarn up to its options or its end: its lines.
fn lodge_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/lodge.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..200 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    run_lines(app, &run)
}

fn rank(app: &mut App) -> Value {
    guild(app, json!({}))["members"][0]["rank"].clone()
}

/// What is said over heads until the wardens have judged the piece (and a moment after).
fn exam_said(app: &mut App) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut after = None;
    for i in 0..4000 {
        out.extend(
            barks_for(app, 1)
                .into_iter()
                .filter(|x| !out.contains(x))
                .collect::<Vec<_>>(),
        );
        let g = guild(app, json!({}));
        if after.is_none() && g["exam"].is_null() && g["last_exam"]["state"] == "done" {
            after = Some(i);
        }
        if after.is_some_and(|a| i > a + 10) {
            return out;
        }
    }
    panic!("the wardens never judged: {out:?}");
}

/// What is said over heads until the searchers are done (and a moment after).
fn search_said(app: &mut App) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut after = None;
    for i in 0..8000 {
        out.extend(
            barks_for(app, 1)
                .into_iter()
                .filter(|x| !out.contains(x))
                .collect::<Vec<_>>(),
        );
        let g = guild(app, json!({}));
        let done = g["searches"]
            .as_array()
            .and_then(|s| s.last())
            .is_some_and(|s| s["state"] == "done");
        if after.is_none() && done {
            after = Some(i);
        }
        if after.is_some_and(|a| i > a + 10) {
            return out;
        }
    }
    panic!("the search never ended: {out:?}");
}

fn said_by(said: &[(String, String)], who: &str, start: &str) -> bool {
    said.iter().any(|(w, t)| w == who && t.starts_with(start))
}

/// The ranks of the smiths' lodge, as the Makers' Compact has them: joined an apprentice; the
/// lodge's test (three questions, a missed one asking a better piece, and a failed piece a fee
/// to try again) makes a journeyman; two members who know the player vouching, the fee and the
/// oath make a member, free of the lodge; the masterpiece the two wardens judge, and keep,
/// makes a master. The RPG's faction follows (join, standing, promote).
#[test]
fn the_lodge_tests_vouches_swears_and_keeps_a_masterpiece() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lodge_town();
    let m = stand_in_lodge(&mut app);
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeJoin");
    assert!(
        lines[0].starts_with("The Makers' Compact takes anyone"),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "Then I'm an apprentice", None);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("An apprentice of the lodge.")),
        "{lines:?}"
    );
    assert_eq!(rank(&mut app), "apprentice");
    assert_eq!(
        m.lock().unwrap()["joins"],
        json!([{"faction": "makers_compact"}])
    );
    app.update_n(4);
    assert_eq!(
        quest_now(&mut app, "freedom_of_the_lodge")["active"],
        json!(["apprentice"])
    );

    // A piece before the questions: no.
    let r = guild(&mut app, json!({"act": "show", "kind": "test"}));
    assert_eq!(r["why"], "The wardens' questions first.", "{r}");
    // The three questions, one missed: the hatchet must be Fine now.
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeQuestions");
    assert!(
        lines
            .iter()
            .any(|l| l == "What colour do you strike steel at?"),
        "{lines:?}"
    );
    word_choose(&mut app, "Straw going to orange", None);
    word_choose(&mut app, "It rings when you strike it", None);
    let lines = word_choose(&mut app, "So a buyer knows the lodge stands behind", None);
    assert!(
        lines.contains(
            &"You missed 1. Then the piece must be Fine or better. Bring it when you've made it."
                .to_string()
        ),
        "{lines:?}"
    );
    // A Common hatchet, shown: the wardens gather at the smithy and fail it.
    forge(&mut app, &m, player, "hatchet", "Common");
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeShowTest");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("We'll look at it together")),
        "{lines:?}"
    );
    let smithy = DVec3::new(-55.0, 0.0, 45.0);
    let said = exam_said(&mut app);
    for who in ["Garr Holm", "Corwen"] {
        assert!((feet_of(&mut app, who) - smithy).length() < 3.0, "{who}");
    }
    assert!(
        said_by(
            &said,
            "Garr Holm",
            "The lodge's test: a hatchet of your own make"
        ),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Garr Holm", "It's sound. Rough in the finish"),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Corwen", "The file bites the edge"),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Corwen", "And you missed a question"),
        "{said:?}"
    );
    assert!(
        said_by(
            &said,
            "Garr Holm",
            "Not this time. Fine or better, and this is Common. Come back when it is, with 5 chits"
        ),
        "{said:?}"
    );
    assert_eq!(rank(&mut app), "apprentice");
    assert_eq!(fact(&app, "guild_exam"), "failed");
    // Asked again, all right: Common will do, but a try costs the lodge's fee.
    lodge_talk(&mut app, "Corwen", "LodgeQuestions");
    word_choose(&mut app, "Straw going to orange", None);
    word_choose(&mut app, "A file skates off it", None);
    let lines = word_choose(&mut app, "So a buyer knows the lodge stands behind", None);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Good answers. Now make me a hatchet, Common or better")),
        "{lines:?}"
    );
    forge(&mut app, &m, player, "hatchet", "Fine");
    let r = guild(&mut app, json!({"act": "show", "kind": "test"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["quality"], "Fine", "{r}");
    assert_eq!(m.lock().unwrap()["pays"][0]["amount"], 5);
    let said = exam_said(&mut app);
    assert!(
        said_by(&said, "Garr Holm", "True from the tang to the point"),
        "{said:?}"
    );
    assert!(
        said_by(
            &said,
            "Garr Holm",
            "That'll do. You're a journeyman of the lodge"
        ),
        "{said:?}"
    );
    assert_eq!(rank(&mut app), "journeyman");
    assert_eq!(
        m.lock().unwrap()["standing"][0],
        json!({"key": "makers_compact", "add": 22.0})
    );
    assert_eq!(m.lock().unwrap()["promotes"].as_array().unwrap().len(), 1);

    // Vouching: Corwen hardly knows the player, then does; Bertil too.
    let lines = lodge_talk(&mut app, "Corwen", "LodgeVouch");
    assert_eq!(
        lines,
        vec!["Vouch for you? I hardly know you. Come back when I do."]
    );
    for who in ["Corwen", "Bertil Dunmore"] {
        let e = crate::story::named(&mut app.world, who).unwrap();
        think(&mut app, e, player, engine_world::RegardTier::Known, false);
        let lines = lodge_talk(&mut app, who, "LodgeVouch");
        assert_eq!(
            lines,
            vec!["I've seen your work. I'll vouch for you."],
            "{who}"
        );
        lines_until_done(&mut app, 50);
    }
    assert_eq!(fact(&app, "guild_valley_smiths_vouched"), 2);
    // The fee and the oath.
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeFreedom");
    assert!(
        lines[0].starts_with("2 of the lodge to vouch for you, 20 chits, and the oath"),
        "{lines:?}"
    );
    word_choose(&mut app, "I've my vouchers. I'll pay and swear", None);
    let said = barks_for(&mut app, 600);
    assert!(said_by(&said, "Garr Holm", "Swear it, then"), "{said:?}");
    assert!(said.iter().any(|(_, t)| t == "I swear it."), "{said:?}");
    assert!(
        said_by(&said, "Corwen", "Then you're free of the lodge"),
        "{said:?}"
    );
    assert_eq!(rank(&mut app), "member");
    assert_eq!(m.lock().unwrap()["pays"][1]["amount"], 20);

    // The masterpiece: a Common sword fails; a Masterwork one is kept by the lodge.
    forge(&mut app, &m, player, "arming_sword", "Common");
    let lines = lodge_talk(&mut app, "Corwen", "LodgeMasterpiece");
    assert!(
        lines[0].starts_with("Your masterpiece: an arming sword, Fine or better"),
        "{lines:?}"
    );
    word_choose(&mut app, "Here it is", None);
    let said = exam_said(&mut app);
    assert!(
        said_by(&said, "Garr Holm", "A masterpiece, for the lodge"),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Garr Holm", "Not this time. Fine or better"),
        "{said:?}"
    );
    forge(&mut app, &m, player, "arming_sword", "Masterwork");
    assert_eq!(
        guild(&mut app, json!({"act": "show", "kind": "piece"}))["ok"],
        true
    );
    let said = exam_said(&mut app);
    assert!(
        said_by(&said, "Garr Holm", "Not a hammer mark on it"),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Corwen", "The file skates off the edge"),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Garr Holm", "The lodge accepts it"),
        "{said:?}"
    );
    assert_eq!(rank(&mut app), "master");
    assert_eq!(
        m.lock().unwrap()["taken"],
        json!([{"item": "arming_sword", "count": 1}])
    );
    assert_eq!(fact(&app, "guild_valley_smiths_rank"), "master");
    app.update_n(6);
    assert_eq!(quest_done_of(&app, "freedom_of_the_lodge"), 1);

    // Saved and loaded: the rank kept, and the sword the lodge kept stays gone.
    let saved = call_api(&mut app.world, "story.save", json!({})).unwrap();
    call_api(&mut app.world, "story.load", json!({"state": saved})).unwrap();
    app.update_n(3);
    assert_eq!(rank(&mut app), "master");
    let g = guild(&mut app, json!({}));
    assert!(
        g["made"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["item"] == "arming_sword"
                && x["quality"] == "Masterwork"
                && x["gone"] == true),
        "{g}"
    );
}

/// Work of the player's own make sold to a member before they are free is blank work: the
/// member says so, won't vouch while it's owed, and the lodge's fine refused bars its shops.
/// A member's quarterage is owed weekly; two weeks behind and the freedom is lost. The box
/// pays a member down by bad luck three times but not a fourth, and never one down by their
/// own doing. A journeyman takes a contract at the hall and is paid on delivery.
#[test]
fn blank_work_is_fined_quarterage_lapses_and_the_box_pays_three_times() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lodge_town();
    let m = stand_in_lodge(&mut app);
    forge(&mut app, &m, player, "dirk", "Common");
    trade(&mut app, "sell", player, Some("Garr Holm"), "dirk");
    let said = barks_for(&mut app, 60);
    assert!(
        said.iter().any(|(w, t)| w == "Garr Holm"
            && (t.starts_with("No mark on it") || t.starts_with("Blank work."))),
        "{said:?}"
    );
    let g = guild(&mut app, json!({}));
    assert_eq!(g["blanks"][0]["merchant"], "Garr Holm", "{g}");
    assert_eq!(g["blanks"][0]["state"], "sold", "{g}");
    assert_eq!(fact(&app, "guild_blank"), 1);
    // Garr won't vouch for one who left him to answer for blank work.
    guild(&mut app, json!({"act": "rank", "rank": "journeyman"}));
    let garr = crate::story::named(&mut app.world, "Garr Holm").unwrap();
    think(
        &mut app,
        garr,
        player,
        engine_world::RegardTier::Known,
        false,
    );
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeVouch");
    assert_eq!(
        lines,
        vec!["You sold me blank work and left me to answer for it. No."]
    );
    lines_until_done(&mut app, 50);
    // Refused: the lodge's shops barred.
    let lines = lodge_talk(&mut app, "Corwen", "BlankFine");
    assert!(
        lines[0].starts_with(
            "Blank work, sold in the valley before you were free of the lodge. 6 chits"
        ),
        "{lines:?}"
    );
    let lines = word_choose(&mut app, "I'll not pay for selling my own work", None);
    assert!(
        lines.contains(&"Then buy your nails somewhere else.".to_string()),
        "{lines:?}"
    );
    {
        let s = m.lock().unwrap();
        let bars: Vec<&str> = s["bars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["merchant"].as_str().unwrap())
            .collect();
        assert_eq!(bars, vec!["Garr Holm", "Corwen", "Bertil Dunmore"]);
        assert!(s["bars"][0]["why"].as_str().unwrap().contains("blank work"));
    }
    // A second, paid.
    forge(&mut app, &m, player, "dirk", "Fine");
    trade(&mut app, "sell", player, Some("Corwen"), "dirk");
    lodge_talk(&mut app, "Garr Holm", "BlankFine");
    let lines = word_choose(&mut app, "I'll pay it", None);
    assert!(
        lines.contains(&"Paid. Get your freedom before you sell again.".to_string()),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["pays"][0]["amount"], 6);
    assert_eq!(fact(&app, "guild_blank"), 0);

    // A contract, taken and delivered.
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeOrders");
    assert_eq!(
        lines[0],
        "Joss Arn wants a hatchet for the fold gate, Common or better. 14 chits, within 3 days."
    );
    word_choose(&mut app, "I'll take it", None);
    forge(&mut app, &m, player, "hatchet", "Common");
    let joss = crate::story::named(&mut app.world, "Joss Arn").unwrap();
    crate::quest_world::put_feet(&mut app.world, joss, DVec3::new(-50.0, 0.0, 44.0));
    let lines = lodge_talk(&mut app, "Joss Arn", "DeliverOrder");
    assert_eq!(lines, vec!["That's good work. Here, as agreed."]);
    lines_until_done(&mut app, 50);
    assert_eq!(m.lock().unwrap()["given"], 14);
    assert_eq!(fact(&app, "guild_order_fold_hatchet"), "done");

    // Free; a week on, quarterage owed; paid; two weeks more unpaid and the freedom is lost.
    guild(&mut app, json!({"act": "rank", "rank": "member"}));
    pass_hours(&mut app, 8.0 * 24.0);
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeDues");
    assert_eq!(lines[0], "2 chits. Two weeks behind and the freedom goes.");
    word_choose(&mut app, "Here.", None);
    assert_eq!(m.lock().unwrap()["pays"][1]["amount"], 2);
    pass_hours(&mut app, 15.0 * 24.0);
    assert_eq!(rank(&mut app), "journeyman");
    assert_eq!(guild(&mut app, json!({}))["members"][0]["lost"], "dues");
    let lines = lodge_talk(&mut app, "Garr Holm", "LodgeFreedom");
    assert!(
        lines[0].starts_with("You had it, and let your quarterage lapse"),
        "{lines:?}"
    );
    lines_until_done(&mut app, 50);

    // The box: three times, not a fourth; never for one's own folly.
    guild(&mut app, json!({"act": "rank", "rank": "member"}));
    for n in 0..4 {
        trade(&mut app, "defeated", player, None, "outcome.beaten");
        let lines = lodge_talk(&mut app, "Corwen", "LodgeRelief");
        if n < 3 {
            assert_eq!(
                lines[0],
                format!(
                    "We heard. The box pays 10 chits to a brother down by bad luck. {} times, it says, and not after.",
                    3 - n
                )
            );
        } else {
            assert_eq!(
                lines[0],
                "Three times the box has paid you. The rule says not a fourth."
            );
        }
        lines_until_done(&mut app, 50);
    }
    assert_eq!(m.lock().unwrap()["given"], 14 + 30);
    let mut g = guild(&mut app, json!({}));
    assert_eq!(g["members"][0]["relief_n"], 3, "{g}");
    trade(&mut app, "crime", player, None, "");
    {
        let mut world_g = app.world.resource_mut::<crate::guild::Guild>();
        world_g.members[0].relief_n = 0;
        world_g.members[0].relief_no.clear();
    }
    trade(&mut app, "defeated", player, None, "outcome.beaten");
    let lines = lodge_talk(&mut app, "Corwen", "LodgeRelief");
    assert_eq!(
        lines[0],
        "Down by your own doing, the way I heard it. The box isn't for that."
    );
    g = guild(&mut app, json!({}));
    assert_eq!(g["members"][0]["relief_owed"], 0, "{g}");
}

/// A dirk bought of Tobb Lowe bends: bog iron, Garr Holm's mark struck on it. The searchers go
/// round and miss it, hidden at the Holm house; Tobb, pressed, names Edric; told, the searchers
/// look there first. Garr stands aside at his own house and Corwen searches it, finds the
/// bundle, and the false work is burnt at the market cross with Edric made to stand by: amerced,
/// and the word goes round.
#[test]
fn the_searchers_find_false_work_when_told_and_burn_it_at_the_cross() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lodge_town();
    let m = stand_in_lodge(&mut app);
    trade(&mut app, "buy", player, Some("Tobb Lowe"), "dirk");
    assert_eq!(fact(&app, "guild_false_edrics_dirks"), "bought");
    app.update_n(4);
    assert_eq!(quest_now(&mut app, "bog_iron")["active"], json!(["bought"]));

    // The search, untold: every stop clean, the bundle missed.
    let r = guild(&mut app, json!({"act": "search"}));
    assert_eq!(r["ok"], true, "{r}");
    let said = search_said(&mut app);
    let g = guild(&mut app, json!({}));
    let s = &g["searches"][0];
    let stops: Vec<(&str, &str, &str, &str)> = s["stops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["who"].as_str().unwrap(),
                x["searcher"].as_str().unwrap(),
                x["aside"].as_str().unwrap(),
                x["state"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        stops,
        vec![
            ("Garr Holm", "Corwen", "Garr Holm", "clean"),
            ("Corwen", "Garr Holm", "Corwen", "clean"),
            ("Edric Holm", "Corwen", "Garr Holm", "hidden"),
        ]
    );
    assert!(
        said_by(&said, "Garr Holm", "This is my house. I'll stand aside."),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(w, t)| w == "Corwen"
            && (t.starts_with("The lodge's search. Lay out your work, Edric Holm")
                || t.starts_with("Searchers. Show us your work, Edric Holm"))),
        "{said:?}"
    );
    assert!(said.iter().any(|(w, _)| w == "Edric Holm"), "{said:?}");
    assert!(
        !said.iter().any(|(_, t)| t.contains("under the sacking")),
        "{said:?}"
    );
    assert_eq!(s["found"], json!([]));
    assert!(g["clean"].as_array().unwrap().contains(&json!("Corwen")));

    // Tobb, pressed, names Edric; Garr, told, won't search his own house.
    let lines = lodge_talk(&mut app, "Tobb Lowe", "BlankWho");
    assert_eq!(
        lines[0],
        "Bends? It's got Garr Holm's mark on it, look. Good work."
    );
    let lines = word_choose(&mut app, "The mark's struck over bog iron", Some(true));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("... Not Garr's. The boy's.")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "guild_false_edrics_dirks"), "named");
    app.update_n(4);
    assert_eq!(quest_now(&mut app, "bog_iron")["active"], json!(["named"]));
    let lines = lodge_talk(&mut app, "Garr Holm", "SearchTip");
    assert_eq!(lines[0], "Edric Holm? My own... You're sure.");
    assert!(
        lines[1].starts_with("I'll not search my own house. Corwen will."),
        "{lines:?}"
    );
    lines_until_done(&mut app, 50);
    assert_eq!(fact(&app, "guild_false_edrics_dirks"), "told");

    // The next search finds it; to the cross, and burnt with Edric standing by.
    guild(&mut app, json!({"act": "search"}));
    let said = search_said(&mut app);
    assert!(
        said_by(
            &said,
            "Corwen",
            "And under the sacking? A bundle of dirks of bog iron"
        ),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Corwen", "By the lodge's ordinance: false work"),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Edric Holm", "... I only wanted my own money."),
        "{said:?}"
    );
    assert!(
        said_by(&said, "Garr Holm", "Edric Holm is amerced."),
        "{said:?}"
    );
    let cross = DVec3::new(-33.0, 0.0, 20.0);
    assert!((feet_of(&mut app, "Edric Holm") - cross).length() < 3.0);
    assert_eq!(m.lock().unwrap()["fires"].as_array().unwrap().len(), 1);
    let g = guild(&mut app, json!({}));
    assert_eq!(g["searches"][1]["found"], json!(["edrics_dirks"]), "{g}");
    assert_eq!(g["faults"]["Edric Holm"], 1, "{g}");
    assert_eq!(fact(&app, "guild_false_edrics_dirks"), "burnt");
    let w = call_api(&mut app.world, "story.rumour", json!({})).unwrap();
    assert!(
        w["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "false_work" && r["about"] == "Edric Holm"),
        "{w}"
    );
    app.update_n(6);
    assert_eq!(quest_done_of(&app, "bog_iron"), 1);
}

/// Every origin reaches the main line: A Rat in the Cellar starts at once for the twelve
/// origins that don't wake at the farm (until their own openings come), and with no origin it
/// still waits for Valley Dawn.
#[test]
fn a_rat_in_the_cellar_starts_for_every_origin() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/rpg/scripts");
    let (mut app, _player, _bag) = valley(&shipped);
    app.update_n(6);
    assert_ne!(quest(&mut app, "a_rat_in_the_cellar")["state"], "active");
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"origin": "washed_out_recruit"}}),
    )
    .unwrap();
    app.update_n(6);
    assert_eq!(quest(&mut app, "a_rat_in_the_cellar")["state"], "active");
}

// ------------------------------------------------------------------- the reeve's chase (chase.rs)

/// The market town with chase.yarn and The Bloody Hand: the reeve's chase east of the farm (its
/// old stand by the brook and the woodmote oak), the townships round it (the farm, the tavern,
/// the West End and Halfbell, far off), Edda Brand its keeper, Aldous Penn its lord, and more of
/// the Valley: Wat Saddler (who poaches at dusk), Ostrow, Wenna Kell and Fenwick Marsh.
fn chase_town() -> LawTown {
    let mut t = market_town();
    t._folder.write(
        "dialogue/shared/chase.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/chase.yarn"),
    );
    t._folder.write(
        "quests/the_bloody_hand.quest",
        include_str!("../../../assets/rpg/scripts/quests/the_bloody_hand.quest"),
    );
    t._folder.write(
        "places/chase.places",
        r#"{
  "places": [
    { "id": "reeves_chase", "name": "the Reeve's Chase", "kind": "woods", "region": "Brookfield", "at": [80, 0, -70], "radius": 25 },
    { "id": "reeves_chase.stand", "name": "the old stand by the brook", "kind": "stand", "region": "Brookfield", "at": [95, 0, -85], "radius": 3 },
    { "id": "reeves_chase.oak", "name": "the woodmote oak", "kind": "court", "region": "Brookfield", "at": [45, 0, -50], "radius": 6 },
    { "id": "farm", "name": "the farm", "kind": "farm", "region": "Brookfield", "at": [55, 0, -30], "radius": 10 },
    { "id": "tavern", "name": "the tavern", "kind": "inn", "region": "Brookfield", "at": [10, 0, -40], "radius": 8 },
    { "id": "westend.saddler", "name": "the saddler's house", "kind": "house", "region": "Brookfield", "at": [-26, 0, 34], "radius": 3 },
    { "id": "halfbell", "name": "Halfbell", "kind": "town", "region": "Brookfield", "at": [400, 0, 400], "radius": 20 }
  ],
  "chase": {
    "chases": [
      { "name": "the Reeve's Chase", "id": "reeves_chase", "preserve": "the Reeve's Chase", "place": "reeves_chase", "radius": 25, "lord": "Aldous Penn", "keeper": "Edda Brand", "verderers": ["Ostrow"], "court": "reeves_chase.oak", "poor": "Una Vell", "beasts": [{ "kind": "deer", "words": "a deer", "fine": 12 }, { "kind": "boar", "words": "a boar", "fine": 8 }], "townships": [{ "name": "the farm", "place": "farm", "sends": ["Ostrow", "Joss Arn"] }, { "name": "the tavern", "place": "tavern", "sends": ["Wenna Kell"] }, { "name": "the West End", "place": "westend.saddler", "sends": ["Fenwick Marsh", "Orm Saddler"] }, { "name": "Halfbell", "place": "halfbell", "sends": ["Bertil Dunmore"] }], "inquest_n": 4, "absent_fine": 2, "fence": [[3, 9], [4, 8]], "poachers": [{ "who": "Wat Saddler", "stand": "reeves_chase.stand", "hangs": "westend.saddler", "hour": 19.5, "beast": "deer", "every": 2, "sells": 4 }] }
    ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Wat Saddler", [-25.0, 0.0, 33.0], "westend.saddler"),
        ("Ostrow", [56.0, 0.0, -31.0], "farm.house"),
        ("Wenna Kell", [10.0, 0.0, -40.0], "tavern.rooms"),
        ("Fenwick Marsh", [-38.0, 0.0, 26.0], "westend.marsh"),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(20);
    t
}

/// The RPG as the chase asks it, on top of the market's stand-ins (NPC AI's errands done at
/// once): `rpg.pay`, `rpg.take`, `rpg.lay_trail`, `rpg.jail` (kept).
fn stand_in_chase(app: &mut App) -> Arc<std::sync::Mutex<Value>> {
    let m = stand_in_market(app, true);
    for k in ["pays", "taken", "trails", "jails"] {
        m.lock().unwrap()[k] = json!([]);
    }
    for (api, key) in [
        ("rpg.pay", "pays"),
        ("rpg.take", "taken"),
        ("rpg.lay_trail", "trails"),
        ("rpg.jail", "jails"),
    ] {
        let m = m.clone();
        app.register_api(api, "test", "{}", move |_, args| {
            m.lock().unwrap()[key]
                .as_array_mut()
                .unwrap()
                .push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    let _ = call_api(&mut app.world, "story.fair", json!({"act": "quiet"}));
    let _ = call_api(&mut app.world, "story.chase", json!({"act": "quiet"}));
    m
}

fn chase(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.chase", args).unwrap()
}

fn put(app: &mut App, who: &str, at: [f64; 3]) {
    let e = crate::story::named(&mut app.world, who).unwrap();
    crate::quest_world::put_feet(&mut app.world, e, DVec3::new(at[0], at[1], at[2]));
}

fn rpg_event(app: &mut App, kind: &str, actor: Entity, item: &str, place: &str) {
    write_event(app, kind, actor, item, place);
    app.update_n(3);
}

/// An RPG StoryEvent written for the next frame, read with whatever else is written before it.
fn write_event(app: &mut App, kind: &str, actor: Entity, item: &str, place: &str) {
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            item: item.into(),
            place: place.into(),
            amount: 1.0,
            ..Default::default()
        });
}

/// What is said over heads for `frames` frames, each line once.
fn said_for(app: &mut App, frames: usize) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for _ in 0..frames {
        out.extend(
            barks_for(app, 1)
                .into_iter()
                .filter(|x| !out.contains(x))
                .collect::<Vec<_>>(),
        );
    }
    out
}

/// Taken with the manner: the keeper meets the player in the chase with a deer just killed and
/// its meat on their back (back-bear), takes the head and skin for the woodmote and asks two
/// pledges; a witness won't stand pledge, two who know the player will. The woodmote at the
/// oak amerces the player by the beast (the Charter: never life or limb for venison), paid to
/// the reeve.
#[test]
fn the_keeper_takes_a_poacher_with_the_manner_and_the_woodmote_amerces() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = chase_town();
    let m = stand_in_chase(&mut app);
    put(&mut app, "Edda Brand", [76.0, 0.0, -66.0]);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(80.0, 0.0, -70.0));
    put(&mut app, "Joss Arn", [88.0, 0.0, -62.0]);
    for who in ["Hild Saddler", "Merrit Penn", "Joss Arn"] {
        let e = crate::story::named(&mut app.world, who).unwrap();
        think(&mut app, e, player, engine_world::RegardTier::Known, false);
    }
    // Shot and carried off in one breath, the keeper close by: taken back-bear.
    write_event(
        &mut app,
        "poached",
        player,
        "species.deer",
        "the Reeve's Chase",
    );
    rpg_event(&mut app, "take", player, "item.venison", "");
    app.update_n(5);
    let c = chase(&mut app, json!({}));
    assert_eq!(c["kills"][0]["state"], "taken", "{c}");
    assert_eq!(c["kills"][0]["manner"], "back_bear", "{c}");
    assert!(
        c["kills"][0]["saw"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "Joss Arn"),
        "{c}"
    );
    let a = &c["attachments"][0];
    assert_eq!(a["how"], "back_bear", "{c}");
    assert_eq!(a["need"], 2, "{c}");
    assert_eq!(a["state"], "pledges", "{c}");
    assert!(
        m.lock().unwrap()["taken"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["item"] == "venison"),
        "the meat taken for the woodmote"
    );
    // The keeper's talk.
    for _ in 0..60 {
        app.update_n(1);
        if story_now(&mut app)["waiting"] == "options" {
            break;
        }
    }
    let lines = said(&mut app);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("That's a deer of the reeve's, and its meat on your back.")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Find 2 who'll stand pledge")),
        "{lines:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    // Pledges: the keeper won't, a witness won't, two who know the player will.
    let r = chase(&mut app, json!({"act": "pledge", "who": "Edda Brand"}));
    assert_eq!(r["why"], "officer", "{r}");
    let r = chase(&mut app, json!({"act": "pledge", "who": "Joss Arn"}));
    assert_eq!(r["why"], "witness", "{r}");
    let r = chase(&mut app, json!({"act": "pledge", "who": "Gerda Lowe"}));
    assert_eq!(r["why"], "stranger", "{r}");
    for who in ["Hild Saddler", "Merrit Penn"] {
        let r = chase(&mut app, json!({"act": "pledge", "who": who}));
        assert_eq!(r["ok"], true, "{r}");
    }
    let c = chase(&mut app, json!({}));
    assert_eq!(c["attachments"][0]["state"], "on_pledges", "{c}");
    // The woodmote, the player at the oak.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(47.0, 0.0, -48.0));
    chase(&mut app, json!({"act": "court"}));
    let said = said_for(&mut app, 600);
    let by = |who: &str, start: &str| said.iter().any(|(w, t)| w == who && t.starts_with(start));
    assert!(
        by("Aldous Penn", "The woodmote of the reeve's chase sits."),
        "{said:?}"
    );
    assert!(
        by(
            "Edda Brand",
            "Attached: you, taken with the manner, a deer carried off on the back."
        ),
        "{said:?}"
    );
    assert!(
        by(
            "Aldous Penn",
            "No one loses life or limb for venison. 12 chits to the reeve."
        ),
        "{said:?}"
    );
    assert!(by("Aldous Penn", "Paid. The woodmote rises."), "{said:?}");
    let c = chase(&mut app, json!({}));
    assert_eq!(c["attachments"][0]["verdict"], "amerced", "{c}");
    assert_eq!(c["attachments"][0]["fine"], 12, "{c}");
    assert_eq!(c["offences"]["player"], 1, "{c}");
    let pays = m.lock().unwrap()["pays"].clone();
    assert!(
        pays.as_array()
            .unwrap()
            .iter()
            .any(|p| p["amount"] == 12 && p["to"] == "Aldous Penn"),
        "{pays}"
    );
    assert_eq!(fact(&app, "chase_judged_player"), json!("amerced"));
}

/// The poacher at dusk: Wat Saddler goes to the old stand and takes a deer, a blood trail laid
/// to the Saddlers' door; the player follows it there and tells the keeper, who finds the
/// gralloch. At the inquest the townships come (Halfbell, far off, sends nobody and is
/// amerced), the keeper says what the player told, and Wat is named and attached, his
/// household standing pledge. The woodmote amerces him; The Bloody Hand ends.
#[test]
fn a_poacher_at_dusk_is_followed_by_the_blood_trail_and_named_at_the_inquest() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = chase_town();
    let m = stand_in_chase(&mut app);
    // The keeper asks.
    let run = call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/chase.yarn", "node": "ChaseTrouble", "owner": "Edda Brand"}),
    )
    .unwrap();
    app.update_n(30);
    let lines = run_lines(&mut app, &run);
    assert!(
        lines[0].starts_with("Somebody's taking the reeve's deer at dusk."),
        "{lines:?}"
    );
    app.update_n(10);
    assert_eq!(quest_now(&mut app, "the_bloody_hand")["state"], "active");
    // Dusk: Wat goes out.
    pass_hours(&mut app, 19.6);
    chase(&mut app, json!({"act": "poach", "who": "Wat Saddler"}));
    app.update_n(10);
    let c = chase(&mut app, json!({}));
    let kill = c["kills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["who"] == "Wat Saddler")
        .cloned()
        .unwrap_or_else(|| panic!("no kill: {c}"));
    assert_eq!(kill["beast"], "deer", "{c}");
    let trails = m.lock().unwrap()["trails"].clone();
    assert_eq!(trails[0]["species"], "deer", "{trails}");
    assert_eq!(trails[0]["blood"], true, "{trails}");
    // The player follows the blood to the Saddlers' door.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-26.5, 0.0, 35.5));
    let said = said_for(&mut app, 60);
    assert!(
        said.iter()
            .any(|(_, t)| t.starts_with("The blood stops at this door.")),
        "{said:?}"
    );
    assert_eq!(fact(&app, "chase_trail_wat_saddler"), json!(true));
    // Told: the keeper goes and finds it.
    let r = chase(&mut app, json!({"act": "tell", "who": "Wat Saddler"}));
    assert_eq!(r["how"], "trail", "{r}");
    let said = said_for(&mut app, 120);
    assert!(
        said.iter().any(|(w, t)| w == "Edda Brand"
            && t.starts_with("Here's a deer, shot and gutted where it fell.")),
        "{said:?}"
    );
    // The inquest, where it lay.
    chase(&mut app, json!({"act": "inquest"}));
    let said = said_for(&mut app, 900);
    let by = |who: &str, start: &str| said.iter().any(|(w, t)| w == who && t.starts_with(start));
    assert!(
        by("Edda Brand", "There was a deer of the reeve's found"),
        "{said:?}"
    );
    assert!(
        by("Ostrow", "We know nothing of it.") || by("Ostrow", "Nothing seen"),
        "{said:?}"
    );
    assert!(
        by(
            "Edda Brand",
            "And it's told me the blood runs from the stand to Wat Saddler's door."
        ),
        "{said:?}"
    );
    assert!(
        by("Edda Brand", "Halfbell sent nobody. Amerced 2 chits"),
        "{said:?}"
    );
    assert!(
        by(
            "Aldous Penn",
            "Then it's Wat Saddler attached for the woodmote."
        ),
        "{said:?}"
    );
    assert!(
        by("Edda Brand", "The flesh to the sick at Una Vell's."),
        "{said:?}"
    );
    assert_eq!(fact(&app, "chase_amerced_halfbell"), json!(2));
    let c = chase(&mut app, json!({}));
    let a = c["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["who"] == "Wat Saddler")
        .cloned()
        .unwrap_or_else(|| panic!("{c}"));
    assert_eq!(a["state"], "on_pledges", "{c}");
    let pledges = a["pledges"].as_array().unwrap();
    assert!(
        pledges.iter().any(|p| p == "Orm Saddler") && pledges.iter().any(|p| p == "Hild Saddler"),
        "{c}"
    );
    // The woodmote.
    chase(&mut app, json!({"act": "court"}));
    let said = said_for(&mut app, 900);
    let by = |who: &str, start: &str| said.iter().any(|(w, t)| w == who && t.starts_with(start));
    assert!(
        by(
            "Edda Brand",
            "Attached: Wat Saddler, named at the inquest for a deer out of the chase."
        ),
        "{said:?}"
    );
    assert!(
        by("Aldous Penn", "No one loses life or limb for venison."),
        "{said:?}"
    );
    assert_eq!(fact(&app, "chase_judged_wat_saddler"), json!("amerced"));
    app.update_n(20);
    assert_eq!(quest_now(&mut app, "the_bloody_hand")["state"], "completed");
}

/// The lord's leave: told to the keeper first, a deer taken is the reeve's own (no attachment);
/// untold, the keeper takes the player with the manner and the woodmote clears it.
#[test]
fn the_lords_leave_told_first_makes_a_kill_lawful() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = chase_town();
    let _m = stand_in_chase(&mut app);
    chase(
        &mut app,
        json!({"act": "leave", "beast": "deer", "count": 1}),
    );
    chase(&mut app, json!({"act": "tell_leave"}));
    put(&mut app, "Edda Brand", [76.0, 0.0, -66.0]);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(80.0, 0.0, -70.0));
    rpg_event(
        &mut app,
        "poached",
        player,
        "species.deer",
        "the Reeve's Chase",
    );
    app.update_n(5);
    let c = chase(&mut app, json!({}));
    assert_eq!(c["kills"][0]["state"], "leave", "{c}");
    assert!(c["attachments"].as_array().unwrap().is_empty(), "{c}");
    // Leave again, untold this time.
    chase(
        &mut app,
        json!({"act": "leave", "beast": "deer", "count": 1}),
    );
    rpg_event(
        &mut app,
        "poached",
        player,
        "species.deer",
        "the Reeve's Chase",
    );
    app.update_n(5);
    let c = chase(&mut app, json!({}));
    assert_eq!(c["kills"][1]["state"], "taken", "{c}");
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(47.0, 0.0, -48.0));
    chase(&mut app, json!({"act": "court"}));
    let said = said_for(&mut app, 600);
    assert!(
        said.iter().any(|(w, t)| w == "Aldous Penn"
            && t.starts_with("That one had my leave. Next time, tell the keeper")),
        "{said:?}"
    );
    let c = chase(&mut app, json!({}));
    assert_eq!(c["attachments"][0]["verdict"], "cleared", "{c}");
    assert!(c["offences"].get("player").is_none(), "{c}");
}

/// The forged pass (the RPG's keepsake, c52c06f) answers the night watch once: offered while
/// the fact forged_pass is 1, spent through `rpg.spend_pass`, and the watchman lets them pass.
#[test]
fn the_forged_pass_answers_the_night_watch() {
    let LawTown {
        mut app,
        player,
        guard,
        calls,
        _folder: _keep,
        ..
    } = law_town(100);
    {
        let calls = calls.clone();
        app.register_api("rpg.spend_pass", "test", "{}", move |_, args| {
            calls
                .lock()
                .unwrap()
                .push(("spend_pass".into(), args.clone()));
            Ok(json!({"ok": true, "spent": true}))
        });
    }
    night_at(&mut app, 22.0);
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"forged_pass": 1}}),
    )
    .unwrap();
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let options = options_shown(&mut app);
    let i = options
        .iter()
        .position(|o| o == "I have a pass.")
        .unwrap_or_else(|| panic!("{options:?}"));
    call_api(&mut app.world, "story.choose", json!({"index": i + 1})).unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("Sealed and all")),
        "{lines:?}"
    );
    let spent: Vec<Value> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.0 == "spend_pass")
        .map(|c| c.1.clone())
        .collect();
    assert_eq!(spent.len(), 1, "{spent:?}");
    assert_eq!(spent[0]["at"], "the night watch");
    app.update_n(3);
    assert_eq!(happened(&app, "answered").len(), 1);
}

// ------------------------------------------------------------------- strangers (stranger.rs)

/// The chase town with stranger.yarn, the arrivals' quests, Halfbell's lockup and the hosts:
/// Wenna Kell's inn, Ostrow's farm, Imke Dunmore's Halfbell and Corran Pike's lockup (a night
/// in the cell is under nobody's roof).
fn stranger_town() -> LawTown {
    let mut t = chase_town();
    t._folder.write(
        "dialogue/shared/stranger.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/stranger.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_reeves_hind.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_reeves_hind.quest"),
        ),
        (
            "quests/taken_for_a_vagrant.quest",
            include_str!("../../../assets/rpg/scripts/quests/taken_for_a_vagrant.quest"),
        ),
        (
            "quests/the_guests_purse.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_guests_purse.quest"),
        ),
        (
            "quests/a_letter_from_home.quest",
            include_str!("../../../assets/rpg/scripts/quests/a_letter_from_home.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/stranger.places",
        r#"{
  "places": [
    { "id": "halfbell.lockup", "name": "Halfbell's lockup", "kind": "cell", "region": "Brookfield", "at": [410, 0, 410], "radius": 2, "door": "halfbell cell door" }
  ],
  "strangers": {
    "locals": ["valley_hand"],
    "court": "village.cross",
    "reeve": "Aldous Penn",
    "hosts": [
      { "who": "Wenna Kell", "place": "tavern", "kind": "inn" },
      { "who": "Ostrow", "place": "farm", "kind": "farm" },
      { "who": "Imke Dunmore", "place": "halfbell", "kind": "inn" },
      { "who": "Corran Pike", "place": "halfbell.lockup", "kind": "lockup" }
    ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Corran Pike", [408.0, 0.0, 408.0], "halfbell.lockup"),
        ("Imke Dunmore", [398.0, 0.0, 398.0], "halfbell.bunks"),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(20);
    t
}

fn stranger(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.stranger", args).unwrap()
}

/// The quest's active stage, else its state.
fn stage(app: &mut App, id: &str) -> String {
    let q = quest(app, id);
    q["active"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| q["state"].as_str().unwrap_or("").to_string())
}

/// A night slept where the player stands: noon first (a day on), then half past two.
fn sleep_here(app: &mut App, player: Entity, at: DVec3) {
    night_at(app, 12.0);
    crate::quest_world::put_feet(&mut app.world, player, at);
    night_at(app, 2.5);
    app.update_n(3);
}

/// "Twa night gest, thrid night agenhine": a raft runner sleeps three nights at the inn and the
/// innkeeper answers for them, says so when they meet that morning, and the next noon the reeve
/// receives them at the cross with the host standing by. Born in the Valley is no stranger.
#[test]
fn a_stranger_is_answered_for_on_the_third_night_and_received_at_noon() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = stranger_town();
    let _m = stand_in_chase(&mut app);
    let local = stranger(&mut app, json!({"act": "arrive", "origin": "valley_hand"}));
    assert_eq!(local["stranger"], false, "{local}");
    let s = stranger(&mut app, json!({"act": "arrive", "origin": "raft_runner"}));
    assert_eq!(s["stranger"], true, "{s}");
    assert_eq!(fact(&app, "stranger"), json!(1));
    let inn = DVec3::new(12.0, 0.0, -40.0);
    for n in 1..=2 {
        sleep_here(&mut app, player, inn);
        let s = stranger(&mut app, json!({}));
        assert_eq!(s["nights"]["n"], n, "{s}");
        assert_eq!(s["host"], "", "two nights a guest: {s}");
    }
    sleep_here(&mut app, player, inn);
    let s = stranger(&mut app, json!({}));
    assert_eq!(s["nights"]["n"], 3, "{s}");
    assert_eq!(s["host"], "Wenna Kell", "{s}");
    assert_eq!(s["how"], "third_night", "{s}");
    assert_eq!(fact(&app, "stranger_host"), json!("Wenna Kell"));
    assert_eq!(happened(&app, "stranger_hosted").len(), 1);
    // Told in the morning, when they meet.
    night_at(&mut app, 7.0);
    put(&mut app, "Wenna Kell", [10.0, 0.0, -40.0]);
    let heard = said_for(&mut app, 30);
    assert!(
        heard
            .iter()
            .any(|(who, l)| who == "Wenna Kell" && l.contains("third night")
                || who == "Wenna Kell" && l.contains("Three nights under my roof")),
        "{heard:?}"
    );
    // The noon court: the host is sent for, the reeve receives them at the cross.
    night_at(&mut app, 12.1);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 22.0));
    let heard = said_for(&mut app, 900);
    let s = stranger(&mut app, json!({}));
    assert_eq!(s["received"], true, "{s}");
    assert_eq!(fact(&app, "stranger"), json!(0));
    assert_eq!(fact(&app, "stranger_received"), json!(1));
    assert!(
        heard
            .iter()
            .any(|(who, l)| who == "Aldous Penn" && l.starts_with("Who's this, then")),
        "{heard:?}"
    );
    assert!(
        heard
            .iter()
            .any(|(who, l)| who == "Wenna Kell" && l.starts_with("A stranger come to us")),
        "{heard:?}"
    );
    assert!(
        heard
            .iter()
            .any(|(_, l)| l.contains("in Wenna Kell's keeping")),
        "{heard:?}"
    );
    assert_eq!(happened(&app, "stranger_received").len(), 1);
}

/// Asked outright, a host who doesn't know the player yet says so; one who does answers for
/// them. A crime seen while a house answers for them shames it (the RPG's deed): twice, and the
/// host turns them out and won't again; the word goes round.
#[test]
fn a_host_asked_answers_for_a_stranger_and_turns_them_out_for_shaming_the_house() {
    let LawTown {
        mut app,
        _folder,
        player,
        calls,
        ..
    } = stranger_town();
    let _m = stand_in_chase(&mut app);
    {
        let calls = calls.clone();
        app.register_api("rpg.deed", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("deed".into(), args.clone()));
            Ok(json!({"ok": true}))
        });
    }
    stranger(
        &mut app,
        json!({"act": "arrive", "origin": "lapsed_porter"}),
    );
    let no = stranger(&mut app, json!({"act": "ask", "who": "Wenna Kell"}));
    assert_eq!(no["ok"], false, "{no}");
    assert_eq!(no["why"], "stranger", "{no}");
    let wenna = crate::story::named(&mut app.world, "Wenna Kell").unwrap();
    think(
        &mut app,
        wenna,
        player,
        engine_world::RegardTier::Known,
        false,
    );
    let yes = stranger(&mut app, json!({"act": "ask", "who": "Wenna Kell"}));
    assert_eq!(yes["ok"], true, "{yes}");
    assert_eq!(yes["host"], "Wenna Kell", "{yes}");
    assert_eq!(yes["how"], "asked", "{yes}");
    let other = stranger(&mut app, json!({"act": "ask", "who": "Ostrow"}));
    assert_eq!(other["why"], "hosted", "{other}");
    // Seen stealing, twice.
    tell(&mut app, "witnessed", player, None, "theft", "");
    app.update_n(3);
    let s = stranger(&mut app, json!({}));
    assert_eq!(s["faults"], 1, "{s}");
    assert_eq!(s["host"], "Wenna Kell", "{s}");
    tell(&mut app, "witnessed", player, None, "theft", "");
    app.update_n(3);
    let s = stranger(&mut app, json!({}));
    assert_eq!(s["host"], "", "{s}");
    assert_eq!(s["turned_out"][0], "Wenna Kell", "{s}");
    assert_eq!(fact(&app, "stranger_host"), json!(""));
    let deeds: Vec<Value> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.0 == "deed")
        .map(|c| c.1.clone())
        .collect();
    assert_eq!(deeds.len(), 2, "{deeds:?}");
    assert_eq!(deeds[0]["kind"], "shamed_house");
    assert_eq!(deeds[0]["to"], "Wenna Kell");
    let again = stranger(&mut app, json!({"act": "ask", "who": "Wenna Kell"}));
    assert_eq!(again["why"], "turned_out", "{again}");
    assert_eq!(happened(&app, "stranger_turned_out").len(), 1);
}

/// The night watch asks a stranger out after dark who answers for them: the host's name lets
/// them pass. A stranger's host stands pledge in the chase though they barely know them.
#[test]
fn a_strangers_host_answers_the_watch_and_stands_pledge() {
    let LawTown {
        mut app,
        _folder,
        player,
        guard,
        ..
    } = stranger_town();
    let _m = stand_in_chase(&mut app);
    stranger(
        &mut app,
        json!({"act": "arrive", "origin": "lapsed_porter"}),
    );
    let ok = stranger(&mut app, json!({"act": "offer", "who": "Wenna Kell"}));
    assert_eq!(ok["host"], "Wenna Kell", "{ok}");
    night_at(&mut app, 22.0);
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let options = options_shown(&mut app);
    let i = options
        .iter()
        .position(|o| o == "Wenna Kell answers for me.")
        .unwrap_or_else(|| panic!("{options:?}"));
    call_api(&mut app.world, "story.choose", json!({"index": i + 1})).unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Wenna Kell's guest, is it.")),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(happened(&app, "answered").len(), 1);
    // Taken with the manner in the chase: the host will stand pledge, unknown as they are.
    put(&mut app, "Edda Brand", [76.0, 0.0, -66.0]);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(80.0, 0.0, -70.0));
    rpg_event(
        &mut app,
        "poached",
        player,
        "species.deer",
        "the Reeve's Chase",
    );
    app.update_n(5);
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    let c = chase(&mut app, json!({}));
    assert_eq!(c["attachments"][0]["state"], "pledges", "{c}");
    let p = chase(&mut app, json!({"act": "pledge", "who": "Wenna Kell"}));
    assert_eq!(p["ok"], true, "{p}");
    let q = chase(&mut app, json!({"act": "pledge", "who": "Fenwick Marsh"}));
    assert_eq!(q["why"], "stranger", "{q}");
}

/// The pattern tiler wakes in Halfbell's lockup, taken for a vagrant: at first light its keeper
/// wants to know who answers for them. Talked into mending the gate, they're let out to work;
/// an hour on the keeper answers for them, and the quest goes on to the reeve's court.
#[test]
fn taken_for_a_vagrant_the_tiler_talks_the_lockups_keeper_into_answering() {
    let LawTown {
        mut app,
        _folder,
        player,
        calls,
        ..
    } = stranger_town();
    let _m = stand_in_chase(&mut app);
    {
        let calls = calls.clone();
        app.register_api("game.door", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("door".into(), args.clone()));
            Ok(json!({"ok": true}))
        });
    }
    night_at(&mut app, 1.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(410.0, 0.0, 410.0));
    call_api(
        &mut app.world,
        "story.facts",
        json!({"set": {"origin": "pattern_tiler"}}),
    )
    .unwrap();
    app.update_n(10);
    assert_eq!(stage(&mut app, "taken_for_a_vagrant"), "the_cell");
    assert_eq!(stranger(&mut app, json!({}))["stranger"], true);
    // The night in the cell is under nobody's roof.
    night_at(&mut app, 2.5);
    app.update_n(3);
    let s = stranger(&mut app, json!({}));
    assert_eq!(s["nights"]["host"], "", "{s}");
    night_at(&mut app, 6.5);
    app.update_n(10);
    assert_eq!(stage(&mut app, "taken_for_a_vagrant"), "morning");
    let options = options_shown(&mut app);
    assert_eq!(
        options[0], "Nobody yet. I came north for wall work.",
        "{options:?}"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    options_shown(&mut app);
    let lines = word_choose(&mut app, "I tile walls.", Some(true));
    assert!(
        lines.iter().any(|l| l.starts_with("You've a good eye.")),
        "{lines:?}"
    );
    let doors: Vec<Value> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.0 == "door")
        .map(|c| c.1.clone())
        .collect();
    assert_eq!(doors[0]["name"], "halfbell cell door", "{doors:?}");
    assert_eq!(stranger(&mut app, json!({}))["host"], "");
    // An hour's work on the gate, then the keeper's word.
    crate::quest_world::wait_hours(&mut app.world, 1.2);
    app.update_n(3);
    let (_, topics) = greeting(&mut app, "Corran Pike");
    assert!(
        topics.iter().any(|t| t == "Your gate's mended."),
        "{topics:?}"
    );
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/stranger.yarn", "node": "VagrantMended", "owner": "Corran Pike"}),
    )
    .unwrap();
    lines_until_done(&mut app, 200);
    app.update_n(5);
    assert_eq!(stranger(&mut app, json!({}))["host"], "Corran Pike");
    assert_eq!(stage(&mut app, "taken_for_a_vagrant"), "answered");
}

/// The RPG's letter opened starts A Letter from Home with what it says for the player's origin;
/// Halfbell's caravan master carries an answer south for two chits.
#[test]
fn a_letter_from_home_is_read_and_answered_with_the_caravan() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = stranger_town();
    let m = stand_in_chase(&mut app);
    stranger(&mut app, json!({"act": "arrive", "origin": "raft_runner"}));
    rpg_event(&mut app, "letter_opened", player, "", "Vantress");
    app.update_n(5);
    assert_eq!(stage(&mut app, "a_letter_from_home"), "read");
    assert_eq!(fact(&app, "letter_from"), json!("Vantress"));
    let ev = happened(&app, "letter_home");
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].data["origin"], "raft_runner", "{:?}", ev[0].data);
    assert!(!ev[0].data["says"].as_str().unwrap_or_default().is_empty());
    let (_, topics) = greeting(&mut app, "Imke Dunmore");
    assert!(
        topics
            .iter()
            .any(|t| t == "Can you carry a letter to Vantress?"),
        "{topics:?}"
    );
    let sent = stranger(&mut app, json!({"act": "letter_send"}));
    assert_eq!(sent["ok"], true, "{sent}");
    app.update_n(5);
    let pays = m.lock().unwrap()["pays"].clone();
    assert!(
        pays.as_array()
            .unwrap()
            .iter()
            .any(|p| p["to"] == "Imke Dunmore"),
        "{pays}"
    );
    assert_eq!(quest(&mut app, "a_letter_from_home")["state"], "completed");
}

// ------------------------------------------------------------- the other arrivals (warrant.rs)

/// The stranger town with toll.yarn, the market's toll book (Aldous Penn keeps it, Tobb Lowe
/// buys what it won't write), the seven arrivals' quests, the RPG's two caves, and the folk
/// they need: Garr Holm, Pim Hale, Ewan Dray, Mother Agnet and Lark Marsh.
fn arrivals_town() -> LawTown {
    let mut t = stranger_town();
    t._folder.write(
        "dialogue/shared/toll.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/toll.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_nest_metal.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_nest_metal.quest"),
        ),
        (
            "quests/the_last_wagon.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_last_wagon.quest"),
        ),
        (
            "quests/the_missing_mare.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_missing_mare.quest"),
        ),
        (
            "quests/asked_for_at_dusk.quest",
            include_str!("../../../assets/rpg/scripts/quests/asked_for_at_dusk.quest"),
        ),
        (
            "quests/a_load_of_stone.quest",
            include_str!("../../../assets/rpg/scripts/quests/a_load_of_stone.quest"),
        ),
        (
            "quests/the_wayfarers_dole.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_wayfarers_dole.quest"),
        ),
        (
            "quests/paid_not_to_see.quest",
            include_str!("../../../assets/rpg/scripts/quests/paid_not_to_see.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/warrant.places",
        r#"{
  "places": [
    { "id": "jetty", "name": "the jetty", "kind": "jetty", "region": "Brookfield", "at": [120, 0, -10], "radius": 6 },
    { "id": "westend.shrine", "name": "the shrine on the green", "kind": "shrine", "region": "Brookfield", "at": [-20, 0, 40], "radius": 3 },
    { "id": "westend.penn", "name": "the reeve's house", "kind": "house", "region": "Brookfield", "at": [-50, 0, 42], "radius": 4 },
    { "id": "halfbell.stable", "name": "the caravanserai stable", "kind": "stable", "region": "Brookfield", "at": [395, 0, 405], "radius": 5 },
    { "id": "hollowfang_den", "name": "Hollowfang Den", "kind": "cave", "region": "Brookfield", "at": [460, 0, 400], "radius": 20 },
    { "id": "hollowfang_den.mouth", "name": "the den's mouth", "kind": "mouth", "region": "Brookfield", "at": [440, 0, 400], "radius": 4 },
    { "id": "smugglers_cut", "name": "the Smugglers' Cut", "kind": "cave", "region": "Brookfield", "at": [150, 0, -60], "radius": 20 },
    { "id": "smugglers_cut.back", "name": "the Cut's back way", "kind": "mouth", "region": "Brookfield", "at": [370, 0, 420], "radius": 4 }
  ],
  "warrant": {
    "books": [
      {
        "market": "valley", "keeper": "Aldous Penn", "fence": "Tobb Lowe", "fence_cut": 3,
        "goods": [
          { "item": "nest_metal", "words": "the nest-metal", "price": 24, "buyer": "Garr Holm", "asked": "a factor from the Basin", "asked_h": 24 },
          { "item": "cloth", "words": "a bolt of linen", "price": 6, "buyer": "Merrit Penn" }
        ]
      }
    ]
  },
  "strangers": {
    "hosts": [
      { "who": "Pim Hale", "place": "halfbell.stable", "kind": "stable" },
      { "who": "Mother Agnet", "place": "westend.shrine", "kind": "shrine" }
    ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Garr Holm", [-34.0, 0.0, 24.0], "westend.holm"),
        ("Pim Hale", [396.0, 0.0, 404.0], "halfbell.bunks"),
        ("Ewan Dray", [402.0, 0.0, 398.0], "halfbell.bunks"),
        ("Mother Agnet", [-21.0, 0.0, 41.0], "westend.vell"),
        ("Lark Marsh", [-70.0, 0.0, 60.0], "westend.marsh"),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(20);
    t
}

/// The chase's stand-ins, and the player's pack as the RPG's sheet shows it (`stacks`, which
/// `rpg.take` takes from).
fn stand_in_arrivals(app: &mut App) -> Arc<std::sync::Mutex<Value>> {
    let m = stand_in_chase(app);
    m.lock().unwrap()["stacks"] = json!([]);
    {
        let m = m.clone();
        app.register_api("rpg.describe", "test", "{}", move |_, _| {
            let stacks = m.lock().unwrap()["stacks"].clone();
            Ok(json!({"belongings": {"stacks": stacks}}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.take", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            s["taken"].as_array_mut().unwrap().push(args.clone());
            let item = args["item"].clone();
            s["stacks"]
                .as_array_mut()
                .unwrap()
                .retain(|x| x["item"] != item);
            Ok(json!({"ok": true}))
        });
    }
    let _ = call_api(
        &mut app.world,
        "story.warrant",
        json!({"act": "quiet", "quiet": false}),
    );
    m
}

fn carry(m: &Arc<std::sync::Mutex<Value>>, item: &str, count: u64, stolen_from: &str) {
    let mut stack = json!({"item": item, "count": count, "value_chits": 25 * count});
    if !stolen_from.is_empty() {
        stack["stolen_from"] = json!(stolen_from);
    }
    m.lock().unwrap()["stacks"]
        .as_array_mut()
        .unwrap()
        .push(stack);
}

fn warrant(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.warrant", args).unwrap()
}

fn origin(app: &mut App, o: &str) {
    call_api(&mut app.world, "story.facts", json!({"set": {"origin": o}})).unwrap();
    app.update_n(10);
}

/// The colony keeper's hand at the market: the steward won't write a stranger's goods in the
/// toll book (nobody warrants them); someone who doesn't know them won't warrant them, someone
/// who does will, and then the sale is written with its voucher and the buyer pays in full.
#[test]
fn a_strangers_goods_are_refused_by_the_toll_book_until_someone_warrants_them() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arrivals_town();
    let m = stand_in_arrivals(&mut app);
    carry(&m, "nest_metal", 1, "");
    origin(&mut app, "colony_keepers_hand");
    assert_eq!(stage(&mut app, "the_nest_metal"), "market_day");
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "I've the nest-metal to sell. Will you write it in your book?"),
        "{topics:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/toll.yarn", "node": "TollSell", "owner": "Aldous Penn"}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("And who warrants it?")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "warrant_refused_nest_metal"), json!(true));
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_nest_metal"), "unwarranted");
    let no = warrant(&mut app, json!({"act": "vouch", "who": "Fenwick Marsh"}));
    assert_eq!(no["why"], "stranger", "{no}");
    let fenwick = crate::story::named(&mut app.world, "Fenwick Marsh").unwrap();
    think(
        &mut app,
        fenwick,
        player,
        engine_world::RegardTier::Known,
        false,
    );
    // Someone who knows the player is asked in so many words, whether they stand by or not.
    let (_, topics) = greeting(&mut app, "Fenwick Marsh");
    assert!(
        topics
            .iter()
            .any(|t| t == "The steward won't write my goods. Will you warrant them?"),
        "{topics:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    let yes = warrant(&mut app, json!({"act": "vouch", "who": "Fenwick Marsh"}));
    assert_eq!(yes["ok"], true, "{yes}");
    let sold = warrant(&mut app, json!({"act": "sell"}));
    assert_eq!(sold["ok"], true, "{sold}");
    let e = &sold["entries"][0];
    assert_eq!(e["seller"], "player", "{e}");
    assert_eq!(e["buyer"], "Garr Holm", "{e}");
    assert_eq!(e["voucher"], "Fenwick Marsh", "{e}");
    assert_eq!(e["how"], "vouched", "{e}");
    assert_eq!(m.lock().unwrap()["given"], 24);
    assert_eq!(fact(&app, "warrant_sold_nest_metal"), json!(true));
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_nest_metal")["state"], "completed");
    // The house that answers for a stranger warrants their goods too.
    carry(&m, "cloth", 2, "");
    stranger(&mut app, json!({"act": "offer", "who": "Wenna Kell"}));
    let again = warrant(&mut app, json!({"act": "sell", "item": "cloth"}));
    assert_eq!(again["ok"], true, "{again}");
    assert_eq!(again["entries"][1]["voucher"], "Wenna Kell");
    assert_eq!(m.lock().unwrap()["given"], 24 + 12);
}

/// What the book won't write, the fence buys at a third and sells on at the next bell under the
/// fence's own name. When the Basin's factor comes asking after the nest-metal, the book names
/// the fence, and the fence names who sold it them: the word goes round.
#[test]
fn the_fence_buys_at_a_third_and_names_the_seller_when_the_goods_are_asked_after() {
    let LawTown {
        mut app, _folder, ..
    } = arrivals_town();
    let m = stand_in_arrivals(&mut app);
    carry(&m, "nest_metal", 1, "");
    origin(&mut app, "colony_keepers_hand");
    night_at(&mut app, 14.0);
    let (_, topics) = greeting(&mut app, "Tobb Lowe");
    assert!(
        topics
            .iter()
            .any(|t| t == "Would you buy the nest-metal? The steward won't write it."),
        "{topics:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    let f = warrant(&mut app, json!({"act": "fence", "who": "Tobb Lowe"}));
    assert_eq!(f["paid"], 8, "{f}");
    assert_eq!(m.lock().unwrap()["given"], 8);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_nest_metal"), "fenced");
    night_at(&mut app, 8.5);
    app.update_n(3);
    let w = warrant(&mut app, json!({}));
    assert_eq!(w["entries"][0]["seller"], "Tobb Lowe", "{w}");
    assert_eq!(w["entries"][0]["fenced_from"], "player", "{w}");
    assert_eq!(w["entries"][0]["traced"], false, "{w}");
    crate::quest_world::wait_hours(&mut app.world, 24.5);
    app.update_n(5);
    let w = warrant(&mut app, json!({}));
    assert_eq!(w["entries"][0]["traced"], true, "{w}");
    assert_eq!(w["entries"][0]["named"], "player", "{w}");
    assert_eq!(fact(&app, "warrant_seller_nest_metal"), json!("player"));
    let r = rumours(&mut app);
    assert!(
        r["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["kind"] == "fenced" && x["about"] == "player"),
        "{r}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_nest_metal"), "completed");
}

/// The lapsed porter's caravan linen turns up on Merrit Penn's table, bought through the book:
/// the steward reads its seller and voucher back, and holds the seller for the court.
#[test]
fn the_last_wagons_linen_is_vouched_back_along_the_book_and_its_seller_held() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arrivals_town();
    let _m = stand_in_arrivals(&mut app);
    origin(&mut app, "lapsed_porter");
    assert_eq!(stage(&mut app, "the_last_wagon"), "the_ditch");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(400.0, 0.0, 400.0));
    app.update_n(5);
    assert_eq!(stage(&mut app, "the_last_wagon"), "the_cloth");
    let w = warrant(&mut app, json!({}));
    assert_eq!(w["entries"][0]["seller"], "Cobb Marsh", "{w}");
    let (_, topics) = greeting(&mut app, "Merrit Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "That linen on your table is Ascent weave, off our caravan."),
        "{topics:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/toll.yarn", "node": "LinenOnTheTable", "owner": "Merrit Penn"}),
    )
    .unwrap();
    lines_until_done(&mut app, 300);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_last_wagon"), "the_book");
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/toll.yarn", "node": "TollTrace", "owner": "Aldous Penn"}),
    )
    .unwrap();
    let options = options_shown(&mut app);
    assert_eq!(options[0], "Hold them for the court.", "{options:?}");
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Sold by Cobb Marsh, and Tobb Lowe warranted the sale.")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Cobb Marsh goes to the lockup")),
        "{lines:?}"
    );
    app.update_n(5);
    assert_eq!(fact(&app, "warrant_charged_cloth"), json!(true));
    assert_eq!(stage(&mut app, "the_last_wagon"), "completed");
    let c = cases(&mut app);
    let case = c["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == "receiving_1")
        .cloned()
        .unwrap_or_else(|| panic!("{c}"));
    assert_eq!(case["named"], "Cobb Marsh", "{case}");
    assert_eq!(case["crime"], "receiving", "{case}");
}

/// Stolen goods the player sold through the book are traced by their owner a day on: the book
/// names the player, the word goes round, and the house that warranted it is shamed.
#[test]
fn stolen_goods_sold_through_the_book_come_back_to_their_seller() {
    let LawTown {
        mut app,
        _folder,
        calls,
        ..
    } = arrivals_town();
    let m = stand_in_arrivals(&mut app);
    {
        let calls = calls.clone();
        app.register_api("rpg.deed", "test", "{}", move |_, args| {
            calls.lock().unwrap().push(("deed".into(), args.clone()));
            Ok(json!({"ok": true}))
        });
    }
    stranger(&mut app, json!({"act": "arrive", "origin": "raft_runner"}));
    stranger(&mut app, json!({"act": "offer", "who": "Wenna Kell"}));
    carry(&m, "cloth", 1, "Ama Brisk");
    let sold = warrant(&mut app, json!({"act": "sell", "item": "cloth"}));
    assert_eq!(sold["entries"][0]["stolen_from"], "Ama Brisk", "{sold}");
    crate::quest_world::wait_hours(&mut app.world, 25.0);
    app.update_n(5);
    let w = warrant(&mut app, json!({}));
    assert_eq!(w["entries"][0]["named"], "player", "{w}");
    let r = rumours(&mut app);
    assert!(
        r["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["kind"] == "receiving" && x["about"] == "player"),
        "{r}"
    );
    assert_eq!(stranger(&mut app, json!({}))["faults"], 1);
    let refused = warrant(&mut app, json!({"act": "charge", "item": "cloth"}));
    assert_eq!(refused["why"], "The book names you.", "{refused}");
}

/// The raft runner's pursuers ask after them at the jetty: the house that answers for them
/// lies; with no house, someone who doesn't know them tells, and the quest sets them on.
#[test]
fn asked_after_at_dusk_the_host_lies_or_a_stranger_tells() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arrivals_town();
    let _m = stand_in_arrivals(&mut app);
    origin(&mut app, "raft_runner");
    assert_eq!(stage(&mut app, "asked_for_at_dusk"), "the_jetty");
    // Nobody answers for them: Joss Arn, who doesn't know them, is about the jetty.
    put(&mut app, "Joss Arn", [118.0, 0.0, -8.0]);
    crate::quest_world::wait_hours(&mut app.world, 22.0);
    night_at(&mut app, 19.0);
    app.update_n(10);
    let heard = said_for(&mut app, 600);
    assert_eq!(fact(&app, "asked_after"), json!("told"));
    assert_eq!(fact(&app, "asked_after_by"), json!("Joss Arn"));
    assert!(
        heard
            .iter()
            .any(|(who, l)| who == "Joss Arn" && l.starts_with("The one off the boat?")),
        "{heard:?}"
    );
    app.update_n(5);
    assert_eq!(stage(&mut app, "asked_for_at_dusk"), "hunted");
    // With a host, the host lies.
    stranger(&mut app, json!({"act": "offer", "who": "Wenna Kell"}));
    let r = stranger(
        &mut app,
        json!({"act": "ask_after", "askers": ["Coldwater man 1"], "place": "jetty"}),
    );
    assert_eq!(r["lied"], "Wenna Kell", "{r}");
    assert_eq!(fact(&app, "asked_after"), json!("lied"));
    let _ = player;
}

/// Each of the seven arrivals starts its own opening.
#[test]
fn every_arrival_left_has_its_opening() {
    for (o, q) in [
        ("colony_keepers_hand", "the_nest_metal"),
        ("lapsed_porter", "the_last_wagon"),
        ("rookery_groom", "the_missing_mare"),
        ("raft_runner", "asked_for_at_dusk"),
        ("quarry_hauler", "a_load_of_stone"),
        ("hostel_child", "the_wayfarers_dole"),
        ("lamplighter", "paid_not_to_see"),
    ] {
        let LawTown {
            mut app, _folder, ..
        } = arrivals_town();
        let _m = stand_in_arrivals(&mut app);
        origin(&mut app, o);
        assert_eq!(quest(&mut app, q)["state"], "active", "{o}: {q}");
    }
}

/// The quarry hauler's stone handed over to Ewan Dray at Halfbell: the haulage paid, and the
/// carter answers for them.
#[test]
fn a_load_of_stone_delivered_gets_the_hauler_a_host() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arrivals_town();
    let m = stand_in_arrivals(&mut app);
    origin(&mut app, "quarry_hauler");
    assert_eq!(stage(&mut app, "a_load_of_stone"), "the_road");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(401.0, 0.0, 399.0));
    app.update_n(5);
    assert_eq!(stage(&mut app, "a_load_of_stone"), "the_yard");
    let (_, topics) = greeting(&mut app, "Ewan Dray");
    assert!(
        topics
            .iter()
            .any(|t| t == "I've a cart of stone for the Burnt Mill, out of Veyrhold."),
        "{topics:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/stranger.yarn", "node": "StoneHauled", "owner": "Ewan Dray"}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("Stone for the mill?")),
        "{lines:?}"
    );
    app.update_n(5);
    assert_eq!(stranger(&mut app, json!({}))["host"], "Ewan Dray");
    assert_eq!(quest(&mut app, "a_load_of_stone")["state"], "completed");
    assert!(m.lock().unwrap()["given"].as_u64().unwrap() >= 8);
}

/// The groom's missing mare: the word goes round, the track leads to the den, and Pim Hale
/// unsays it and offers to answer for them. The shrine's dole feeds a stranger once.
#[test]
fn the_groom_and_the_hostel_child_find_their_hosts() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arrivals_town();
    let m = stand_in_arrivals(&mut app);
    origin(&mut app, "rookery_groom");
    crate::quest_world::wait_hours(&mut app.world, 1.2);
    app.update_n(10);
    assert_eq!(stage(&mut app, "the_missing_mare"), "gone");
    let options = options_shown(&mut app);
    assert!(
        options[0].starts_with("The wolves were at the doors"),
        "{options:?}"
    );
    call_api(&mut app.world, "story.choose", json!({"index": 1})).unwrap();
    lines_until_done(&mut app, 300);
    assert!(
        !m.lock().unwrap()["trails"].as_array().unwrap().is_empty(),
        "the wolves' track"
    );
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(441.0, 0.0, 400.0));
    app.update_n(5);
    assert_eq!(stage(&mut app, "the_missing_mare"), "found");
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/stranger.yarn", "node": "MareFound", "owner": "Pim Hale"}),
    )
    .unwrap();
    lines_until_done(&mut app, 300);
    app.update_n(5);
    assert_eq!(fact(&app, "mare_cleared"), json!(true));
    assert_eq!(stranger(&mut app, json!({}))["host"], "Pim Hale");
    assert_eq!(quest(&mut app, "the_missing_mare")["state"], "completed");
    // The shrine's dole, once.
    let (_, topics) = greeting(&mut app, "Mother Agnet");
    assert!(
        topics
            .iter()
            .any(|t| t == "Is it true the shrine gives bread to anyone who asks?"),
        "{topics:?}"
    );
    let _ = call_api(&mut app.world, "story.stop", json!({}));
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/stranger.yarn", "node": "WayfarersDole", "owner": "Mother Agnet"}),
    )
    .unwrap();
    lines_until_done(&mut app, 300);
    assert_eq!(fact(&app, "dole_asked"), json!(true));
    let (_, topics) = greeting(&mut app, "Mother Agnet");
    assert!(
        !topics
            .iter()
            .any(|t| t == "Is it true the shrine gives bread to anyone who asks?"),
        "{topics:?}"
    );
}

// ------------------------------------------------------------------------- Round 61: fish days

/// The arrivals' town with the lake (the reeve's water, Perrin Dace keeping it), the common
/// river below the inn with a kiddle staked across it, and the inn's table buying fish.
fn fish_town() -> LawTown {
    let mut t = arrivals_town();
    t._folder.write(
        "dialogue/shared/fish.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/fish.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_reeves_water.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_reeves_water.quest"),
        ),
        (
            "quests/fresh_on_market_day.quest",
            include_str!("../../../assets/rpg/scripts/quests/fresh_on_market_day.quest"),
        ),
        (
            "quests/a_stick_of_eels.quest",
            include_str!("../../../assets/rpg/scripts/quests/a_stick_of_eels.quest"),
        ),
        (
            "quests/the_kiddle.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_kiddle.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/fish.places",
        r#"{
  "places": [
    { "id": "lake", "name": "the lake", "kind": "lake", "region": "Brookfield", "at": [240, 0, -175], "radius": 40 },
    { "id": "river_bank", "name": "the river bank below the tavern", "kind": "bank", "region": "Brookfield", "at": [18, -2, 30], "radius": 4 },
    { "id": "river_bank.kiddle", "name": "the kiddle", "kind": "weir", "region": "Brookfield", "at": [18, -2, 30], "radius": 3 }
  ],
  "fish": {
    "days": ["Market day", "Rest day"], "keeps_h": 24, "fine": 2,
    "waters": [
      { "place": "lake", "kind": "several", "words": "the reeve's water", "lord": "Aldous Penn", "keeper": "Perrin Dace", "leave_fee": 2 },
      { "place": "river_bank", "kind": "common", "words": "the river below the tavern", "reach": 60 }
    ],
    "buyers": [
      {
        "who": "Wenna Kell", "words": "the tavern's table", "fish_day": 2, "wants": 4,
        "prices": { "brown_trout": 3, "perch": 2, "pike": 6, "eel": 2 }
      }
    ],
    "rents": [
      { "payer": "Perrin Dace", "lord": "Aldous Penn", "item": "eel", "count": 25, "has": 19, "words": "a stick of eels", "due_day": "Rest day", "due_hour": 12 }
    ],
    "kiddles": [
      { "place": "river_bank.kiddle", "builder": "Perrin Dace", "words": "a kiddle of stakes across the river", "water": "river_bank", "grumblers": ["Orm Saddler"] }
    ]
  }
}"#,
    );
    t.app.world.spawn((
        Name::new("Perrin Dace"),
        Transform::from_xyz(205.0, 0.0, -182.0),
        crate::quest_world::Talk::default(),
        Resident {
            home: "westend.dace".into(),
        },
    ));
    t.app.update_n(20);
    t
}

/// The arrivals' stand-ins, with `rpg.take` taking only as many as asked.
fn stand_in_fish(app: &mut App) -> Arc<std::sync::Mutex<Value>> {
    let m = stand_in_arrivals(app);
    {
        let m = m.clone();
        app.register_api("rpg.take", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            s["taken"].as_array_mut().unwrap().push(args.clone());
            let mut n = args["count"].as_u64().unwrap_or(1);
            let stacks = s["stacks"].as_array_mut().unwrap();
            for st in stacks.iter_mut().filter(|x| x["item"] == args["item"]) {
                let c = st["count"].as_u64().unwrap_or(1);
                let k = c.min(n);
                st["count"] = json!(c - k);
                n -= k;
            }
            stacks.retain(|x| x["count"].as_u64().unwrap_or(1) > 0);
            Ok(json!({"ok": true}))
        });
    }
    fish(app, json!({"act": "quiet", "quiet": false}));
    m
}

fn fish(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.fish", args).unwrap()
}

/// A catch as the RPG lands it: onto its stack in the pack, and the story hears `fish_caught`.
fn land(app: &mut App, m: &Arc<std::sync::Mutex<Value>>, player: Entity, item: &str) {
    {
        let mut s = m.lock().unwrap();
        let stacks = s["stacks"].as_array_mut().unwrap();
        match stacks.iter_mut().find(|x| x["item"] == item) {
            Some(st) => {
                let c = st["count"].as_u64().unwrap_or(1);
                st["count"] = json!(c + 1);
            }
            None => stacks.push(json!({"item": item, "count": 1, "value_chits": 2})),
        }
    }
    rpg_event(app, "fish_caught", player, &format!("item.{item}"), "");
}

fn fish_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/fish.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    options_shown(app)
}

fn fish_lines(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/fish.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    lines_until_done(app, 400)
}

/// On to `day` (the merchants' week) at `hour`.
fn fish_to_day(app: &mut App, day: &str, hour: f64) {
    night_at(app, hour);
    for _ in 0..8 {
        if fish(app, json!({}))["weekday"] == day {
            return;
        }
        crate::quest_world::wait_hours(&mut app.world, 24.0);
        app.update_n(2);
    }
    panic!("no {day} in the week");
}

/// A trout landed from the lake with its keeper looking on: the reeve's water, fished without
/// leave. The keeper says so; given back, that's the end of it, and the reeve lets the water by
/// the week. Fished by leave, the next catch is the player's own.
#[test]
fn a_fish_from_the_reeves_water_is_seen_given_back_and_then_fished_by_leave() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = fish_town();
    let m = stand_in_fish(&mut app);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(205.0, 0.0, -175.0));
    app.update_n(2);
    land(&mut app, &m, player, "brown_trout");
    assert_eq!(fact(&app, "fish_taken"), json!("lake"));
    let said = said_for(&mut app, 300);
    assert!(
        said.iter()
            .any(|(who, l)| who == "Perrin Dace" && l.contains("reeve's water")),
        "{said:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_reeves_water"), "seen");
    let (_, topics) = greeting(&mut app, "Perrin Dace");
    assert!(
        topics
            .iter()
            .any(|t| t == "About the fish you saw me take."),
        "{topics:?}"
    );
    fish_talk(&mut app, "Perrin Dace", "ReevesWater");
    let lines = word_choose(&mut app, "Here.", None);
    assert!(
        lines.iter().any(|l| l.starts_with("That's the end of it")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "fish_given_back"), json!(true));
    assert!(m.lock().unwrap()["stacks"].as_array().unwrap().is_empty());
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_reeves_water"), "leave");
    // The reeve lets the water by the week.
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics.iter().any(|t| t == "May I fish your water?"),
        "{topics:?}"
    );
    fish_talk(&mut app, "Aldous Penn", "AskLeave");
    let lines = word_choose(&mut app, "Done.", None);
    assert!(
        lines.iter().any(|l| l.starts_with("A week, then.")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "fish_leave_lake"), json!(true));
    let pays = m.lock().unwrap()["pays"].clone();
    assert!(
        pays.as_array()
            .unwrap()
            .iter()
            .any(|p| p["amount"] == 2 && p["to"] == "Aldous Penn"),
        "{pays}"
    );
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_reeves_water")["state"], "completed");
    // By leave, the keeper looks on and says nothing.
    land(&mut app, &m, player, "perch");
    let st = fish(&mut app, json!({}));
    let last = st["catches"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["item"], "perch", "{last}");
    assert_eq!(last["leave"], true, "{last}");
    assert_eq!(last["seen_by"], "", "{last}");
    // A week on, the leave has run out.
    crate::quest_world::wait_hours(&mut app.world, 24.0 * 7.0 + 1.0);
    app.update_n(3);
    assert!(
        fish(&mut app, json!({}))["leaves"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// The keeper's word to the reeve instead: the fish is the player's, at the reeve's fine. Out of
/// the common river nobody minds.
#[test]
fn a_fish_taken_without_leave_is_amerced_and_the_common_river_is_anyones() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = fish_town();
    let m = stand_in_fish(&mut app);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(205.0, 0.0, -175.0));
    app.update_n(2);
    land(&mut app, &m, player, "pike");
    fish_talk(&mut app, "Perrin Dace", "ReevesWater");
    let lines = word_choose(&mut app, "Tell the reeve", None);
    assert!(
        lines.iter().any(|l| l.starts_with("2 chits to the reeve")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "fish_amerced"), json!(2));
    let pays = m.lock().unwrap()["pays"].clone();
    assert!(
        pays.as_array()
            .unwrap()
            .iter()
            .any(|p| p["amount"] == 2 && p["to"] == "Aldous Penn"),
        "{pays}"
    );
    // The fish stays in the pack.
    assert_eq!(m.lock().unwrap()["stacks"][0]["item"], "pike");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_reeves_water"), "leave");
    // The river below the inn is common water: nobody's to see.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(30.0, 0.0, 30.0));
    app.update_n(2);
    land(&mut app, &m, player, "brown_trout");
    let st = fish(&mut app, json!({}));
    let last = st["catches"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["water"], "river_bank", "{last}");
    assert_eq!(last["kind"], "common", "{last}");
    assert_eq!(last["seen_by"], "", "{last}");
}

/// The inn's table: any other day one fish for the pot at its price; a fish a day old it won't
/// have; on a fish day (the market day, the rest day) as many as it wants, at double.
#[test]
fn the_table_takes_one_on_a_meat_day_none_stale_and_all_at_double_on_a_fish_day() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = fish_town();
    let m = stand_in_fish(&mut app);
    fish_to_day(&mut app, "Copperday", 7.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(30.0, 0.0, 30.0));
    app.update_n(2);
    for _ in 0..3 {
        land(&mut app, &m, player, "brown_trout");
    }
    app.update_n(3);
    assert_eq!(stage(&mut app, "fresh_on_market_day"), "the_catch");
    let (_, topics) = greeting(&mut app, "Wenna Kell");
    assert!(
        topics
            .iter()
            .any(|t| t == "I've fish to sell. Will the table take them?"),
        "{topics:?}"
    );
    let lines = fish_lines(&mut app, "Wenna Kell", "FishSell");
    assert!(
        lines.iter().any(|l| l.starts_with("It's Copperday")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("1 for 3 chits")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["given"], 3);
    assert_eq!(m.lock().unwrap()["stacks"][0]["count"], 2);
    app.update_n(3);
    assert_eq!(stage(&mut app, "fresh_on_market_day"), "a_meat_day");
    // A day on, the two left are stale.
    crate::quest_world::wait_hours(&mut app.world, 25.0);
    app.update_n(3);
    let no = fish(&mut app, json!({"act": "sell", "to": "Wenna Kell"}));
    assert_eq!(no["why"], "stale", "{no}");
    assert_eq!(fact(&app, "fish_stale_refused"), json!(true));
    // Fresh ones on the market day: all of them, at double.
    m.lock().unwrap()["stacks"] = json!([]);
    fish_to_day(&mut app, "Market day", 6.0);
    for item in ["brown_trout", "pike"] {
        land(&mut app, &m, player, item);
    }
    let lines = fish_lines(&mut app, "Wenna Kell", "FishSell");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Market day, and the butcher's shut")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("2 for 18 chits")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["given"], 3 + 18);
    assert_eq!(fact(&app, "fish_sold_on_fish_day"), json!(true));
    app.update_n(3);
    assert_eq!(quest(&mut app, "fresh_on_market_day")["state"], "completed");
}

/// Perrin Dace owes the reeve a stick of 25 eels for the lake and has 19. Six eels brought make
/// it up, and the stakes in the river come out by Perrin's own hand.
#[test]
fn six_eels_make_up_the_stick_and_its_payer_pulls_the_kiddle() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = fish_town();
    let m = stand_in_fish(&mut app);
    let (_, topics) = greeting(&mut app, "Perrin Dace");
    assert!(
        topics.iter().any(|t| t == "You look worried."),
        "{topics:?}"
    );
    let lines = fish_lines(&mut app, "Perrin Dace", "RentTalk");
    assert!(
        lines.iter().any(|l| l.starts_with("19 eels in the barrel")),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "a_stick_of_eels"), "short");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(30.0, 0.0, 30.0));
    app.update_n(2);
    for _ in 0..4 {
        land(&mut app, &m, player, "eel");
    }
    let lines = fish_lines(&mut app, "Perrin Dace", "RentEels");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("That's 23. 2 short still.")),
        "{lines:?}"
    );
    for _ in 0..2 {
        land(&mut app, &m, player, "eel");
    }
    let lines = fish_lines(&mut app, "Perrin Dace", "RentEels");
    assert!(
        lines.iter().any(|l| l.starts_with("25. A full stick.")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("And I'll have my stakes out")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "fish_rent_paid"), json!(true));
    assert_eq!(fact(&app, "kiddle_gone"), json!(true));
    let st = fish(&mut app, json!({}));
    assert_eq!(st["kiddles"][0]["standing"], false, "{st}");
    // Every eel brought is marked as given to the payer, not lost from the pack.
    let given = st["catches"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["given_to"] == "Perrin Dace")
        .count();
    assert_eq!(given, 6, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "a_stick_of_eels")["state"], "completed");
    // The rest day's noon passes with nothing owed.
    fish_to_day(&mut app, "Rest day", 13.0);
    assert_ne!(fact(&app, "fish_rent_short"), json!(true));
}

/// The pot-fishers grumble that the river's empty; the stakes are found below the inn and
/// told to the reeve, who has them out and amerces their builder, and the word goes round.
#[test]
fn the_kiddle_is_grumbled_about_found_and_told_to_the_reeve() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = fish_town();
    let _m = stand_in_fish(&mut app);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(40.0, 0.0, 30.0));
    put(&mut app, "Orm Saddler", [44.0, 0.0, 32.0]);
    app.update_n(2);
    rpg_event(&mut app, "fish_lost", player, "", "");
    let said = said_for(&mut app, 300);
    assert!(said.iter().any(|(who, _)| who == "Orm Saddler"), "{said:?}");
    let (_, topics) = greeting(&mut app, "Orm Saddler");
    assert!(
        topics.iter().any(|t| t == "How's the fishing?"),
        "{topics:?}"
    );
    fish_lines(&mut app, "Orm Saddler", "HowsTheFishing");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_kiddle"), "empty_river");
    // Down at the bank.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(20.0, -2.0, 31.0));
    app.update_n(3);
    assert_eq!(fact(&app, "kiddle_found"), json!(true));
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_kiddle"), "the_stakes");
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "Someone's staked a kiddle across the river."),
        "{topics:?}"
    );
    let lines = fish_lines(&mut app, "Aldous Penn", "KiddleTold");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Stakes across the common water?")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "kiddle_told"), json!(true));
    app.update_n(3);
    assert_eq!(
        quest(&mut app, "the_kiddle")["state"],
        "completed",
        "{}",
        quest(&mut app, "the_kiddle")
    );
    // Out once: the reeve has nothing more to pull.
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        !topics
            .iter()
            .any(|t| t == "Someone's staked a kiddle across the river."),
        "{topics:?}"
    );
}

/// Kept quiet for a share: three chits from Perrin Dace, the stakes stay in, and the rest day's
/// noon comes with the stick still short.
#[test]
fn a_share_for_saying_nothing_and_the_stick_short_on_the_rest_day() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = fish_town();
    let m = stand_in_fish(&mut app);
    fish_lines(&mut app, "Perrin Dace", "RentTalk");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(20.0, -2.0, 31.0));
    app.update_n(3);
    assert_eq!(fact(&app, "kiddle_found"), json!(true));
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_kiddle"), "the_stakes");
    let (_, topics) = greeting(&mut app, "Perrin Dace");
    assert!(
        topics
            .iter()
            .any(|t| t == "Those are your stakes in the river."),
        "{topics:?}"
    );
    fish_talk(&mut app, "Perrin Dace", "KiddleBuilder");
    let lines = word_choose(&mut app, "Say nothing?", None);
    assert!(
        lines.iter().any(|l| l.starts_with("Three chits now")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["given"], 3);
    assert_eq!(fact(&app, "kiddle_share"), json!(true));
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_kiddle"), "a_share");
    // Asked once.
    let (_, topics) = greeting(&mut app, "Perrin Dace");
    assert!(
        !topics
            .iter()
            .any(|t| t == "Those are your stakes in the river."),
        "{topics:?}"
    );
    fish_to_day(&mut app, "Rest day", 13.0);
    assert_eq!(fact(&app, "fish_rent_short"), json!(true));
    app.update_n(3);
    assert_eq!(quest(&mut app, "a_stick_of_eels")["state"], "failed");
    // The share and the short stick stand in the state.
    let st = fish(&mut app, json!({}));
    assert_eq!(st["kiddles"][0]["how"], "share", "{st}");
    assert_eq!(st["rents"][0]["short"], true, "{st}");
}

// ---------------------------------------------------------------- Bones at the inns' tables

/// The strangers' town with the inns' dice tables: Maddy Croft plays at Halfbell's with one
/// loaded die, Ewan Dray greets strangers and brings them to her table.
fn bones_town() -> LawTown {
    let mut t = stranger_town();
    t._folder.write(
        "dialogue/shared/bones.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/bones.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_friendly_carter.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_friendly_carter.quest"),
        ),
        (
            "quests/a_run_of_luck.quest",
            include_str!("../../../assets/rpg/scripts/quests/a_run_of_luck.quest"),
        ),
        (
            "quests/not_on_my_wages.quest",
            include_str!("../../../assets/rpg/scripts/quests/not_on_my_wages.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/bones.places",
        r#"{
  "places": [
    { "id": "halfbell.common", "name": "Halfbell's common room", "kind": "room", "region": "Brookfield", "at": [400, 0, 402], "radius": 6 },
    { "id": "tavern.common", "name": "the tavern's common room", "kind": "room", "region": "Brookfield", "at": [10, 0, -38], "radius": 6 }
  ],
  "bones": {
    "tables": [
      { "place": "tavern.common", "keeper": "Wenna Kell", "words": "the tavern's table" },
      { "place": "halfbell.common", "keeper": "Imke Dunmore", "words": "Halfbell's table" }
    ],
    "crooked": [
      { "dicer": "Maddy Croft", "record": "maddy", "taker": "Ewan Dray", "table": "halfbell.common", "loaded": 0.6, "words": "a die that comes up one" }
    ],
    "servants": { "origins": ["valley_hand"], "master": "Ostrow", "from_h": 6, "to_h": 18, "free_days": ["Rest day"] },
    "court": "village.cross", "reeve": "Aldous Penn", "watch": "Corran Pike", "run": 3, "try_n": 30
  }
}"#,
    );
    for (name, at, home) in [
        ("Maddy Croft", [401.0, 0.0, 403.0], "halfbell.bunks"),
        ("Ewan Dray", [-28.0, 0.0, 26.0], "halfbell.bunks"),
    ] {
        t.app.world.spawn((
            Name::new(name),
            Transform::from_xyz(at[0], at[1], at[2]),
            crate::quest_world::Talk::default(),
            Resident { home: home.into() },
        ));
    }
    t.app.update_n(20);
    t
}

fn bones(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.bones", args).unwrap()
}

/// A game of Bones as the RPG's table ends one: the stake changes hands and the story hears
/// `dice_won` or `dice_lost` (the other's body, their dice record, the room).
fn dice_game(app: &mut App, player: Entity, who: &str, record: &str, room: &str, won: bool) {
    let other = crate::story::named(&mut app.world, who);
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: if won { "dice_won" } else { "dice_lost" }.into(),
            actor: Some(player),
            target: other,
            item: record.into(),
            place: room.into(),
            amount: 10.0,
        });
    app.update_n(3);
}

fn bones_talk(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/bones.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    options_shown(app)
}

fn bones_lines(app: &mut App, owner: &str, node: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/bones.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    lines_until_done(app, 400)
}

/// London's old trick (1311, 1376, 1382): a friendly carter greets the stranger, stands them a
/// stake and brings them to the cook's table, where they lose three straight. The cook won't
/// show the dice; the watch has them off the table and throws each thirty times: one comes up
/// one far too often. At the next noon court the reeve pays the stranger back every chit, puts
/// the cook in the pillory with the dice round their neck, and names the carter.
#[test]
fn a_friendly_carter_brings_a_stranger_to_false_dice_and_the_court_pays_them_back() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bones_town();
    let m = stand_in_chase(&mut app);
    let s = stranger(&mut app, json!({"act": "arrive", "origin": "raft_runner"}));
    assert_eq!(s["stranger"], true, "{s}");
    night_at(&mut app, 19.0);
    // The carter greets the stranger at the cross.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-31.0, 0.0, 24.0));
    let said = said_for(&mut app, 300);
    assert!(
        said.iter().any(|(who, l)| who == "Ewan Dray"
            && (l.starts_with("First night in the Valley") || l.starts_with("New face"))),
        "{said:?}"
    );
    assert_eq!(fact(&app, "bones_hailed"), json!(true));
    let (_, topics) = greeting(&mut app, "Ewan Dray");
    assert!(
        topics
            .iter()
            .any(|t| t == "Where does a body pass an evening here?"),
        "{topics:?}"
    );
    bones_talk(&mut app, "Ewan Dray", "TakerAsk");
    let lines = word_choose(&mut app, "Lead on.", None);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("5 chits. Don't spend them")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["given"], 5);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_friendly_carter"), "sit_in");
    // Three games at Halfbell's table, three lost.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(399.0, 0.0, 401.0));
    for _ in 0..3 {
        dice_game(
            &mut app,
            player,
            "Maddy Croft",
            "maddy",
            "halfbell.common",
            false,
        );
    }
    assert_eq!(fact(&app, "bones_run"), json!("Maddy Croft"));
    assert_eq!(fact(&app, "bones_lost_maddy_croft"), json!(30));
    let said = said_for(&mut app, 300);
    assert!(
        said.iter()
            .any(|(who, l)| who == "Imke Dunmore" && l.contains("Maddy Croft")),
        "{said:?}"
    );
    let st = bones(&mut app, json!({}));
    let games = st["games"].as_array().unwrap();
    assert_eq!(games.len(), 3, "{st}");
    assert!(
        games
            .iter()
            .all(|g| g["crooked"] == true && g["brought_by"] == "Ewan Dray"),
        "{st}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_friendly_carter"), "the_game");
    assert_eq!(stage(&mut app, "a_run_of_luck"), "the_run");
    let (_, topics) = greeting(&mut app, "Imke Dunmore");
    assert!(
        topics
            .iter()
            .any(|t| t == "Does anyone ever beat Maddy Croft?"),
        "{topics:?}"
    );
    // The cook won't show the dice.
    let lines = bones_lines(&mut app, "Maddy Croft", "AskDice");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Touch my dice and you'll lose the hand")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "bones_refused"), json!("Maddy Croft"));
    // The watch has them off the table and throws them.
    let (_, topics) = greeting(&mut app, "Corran Pike");
    assert!(
        topics.iter().any(|t| t == "Maddy Croft's dice are false."),
        "{topics:?}"
    );
    let lines = bones_lines(&mut app, "Corran Pike", "WatchSeize");
    assert!(
        lines.iter().any(|l| l.starts_with("3 straight to them")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("30 throws each, on the keeper's table. One die came up one")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("They'll answer for it at the cross, twelve o'clock")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "bones_dice_false"), json!("Maddy Croft"));
    assert_eq!(fact(&app, "bones_charged"), json!("Maddy Croft"));
    let st = bones(&mut app, json!({}));
    let x = &st["dicers"][0];
    assert_eq!(x["who"], "Maddy Croft", "{st}");
    assert_eq!(x["held_by"], "Corran Pike", "{st}");
    assert!(x["trial"]["ones"][0].as_u64().unwrap() >= 12, "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "a_run_of_luck"), "false");
    assert_eq!(stage(&mut app, "the_friendly_carter"), "false_dice");
    // The noon court at the cross.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-31.0, 0.0, 21.0));
    night_at(&mut app, 12.0);
    let said = said_for(&mut app, 900);
    let by = |who: &str, start: &str| said.iter().any(|(w, l)| w == who && l.starts_with(start));
    assert!(
        by(
            "Aldous Penn",
            "Maddy Croft, you're charged with playing strangers"
        ),
        "{said:?}"
    );
    assert!(
        by("Corran Pike", "I threw them myself, 30 times each"),
        "{said:?}"
    );
    assert!(
        by(
            "Aldous Penn",
            "Then pay back every chit you won with them. 30 to the stranger"
        ),
        "{said:?}"
    );
    assert!(by("Aldous Penn", "And you, Ewan Dray"), "{said:?}");
    assert_eq!(m.lock().unwrap()["given"], 35);
    assert_eq!(fact(&app, "bones_sentenced"), json!("Maddy Croft"));
    assert_eq!(fact(&app, "bones_paid_back"), json!(30));
    assert_eq!(fact(&app, "bones_taker_named"), json!("Ewan Dray"));
    app.update_n(3);
    assert_eq!(quest(&mut app, "a_run_of_luck")["state"], "completed");
    assert_eq!(quest(&mut app, "the_friendly_carter")["state"], "completed");
    // Into the pillory once the court has spoken, and again the next day.
    app.update_n(10);
    assert!(crate::fair::in_pillory(&app.world, "Maddy Croft"));
    let st = bones(&mut app, json!({}));
    assert_eq!(st["dicers"][0]["pillory_left"], 2, "{st}");
    crate::quest_world::wait_hours(&mut app.world, 2.0);
    app.update_n(200);
    assert!(!crate::fair::in_pillory(&app.world, "Maddy Croft"));
    crate::quest_world::wait_hours(&mut app.world, 22.5);
    app.update_n(5);
    assert!(crate::fair::in_pillory(&app.world, "Maddy Croft"));
    let st = bones(&mut app, json!({}));
    assert_eq!(st["dicers"][0]["pillory_left"], 1, "{st}");
    // The cook's not pleased to see the player.
    let (_, topics) = greeting(&mut app, "Maddy Croft");
    assert!(
        topics
            .iter()
            .any(|t| t == "How are the bones treating you?"),
        "{topics:?}"
    );
}

/// Three games lost to an honest player are bad luck: asked, they hand their dice over, thrown
/// thirty times each they're fair, and the watch won't take them now. A Run of Luck ends there.
#[test]
fn honest_dice_shown_and_thrown_make_a_run_of_losses_only_luck() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bones_town();
    let _m = stand_in_chase(&mut app);
    night_at(&mut app, 20.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -37.0));
    for _ in 0..3 {
        dice_game(
            &mut app,
            player,
            "Harl Brand",
            "harl",
            "tavern.common",
            false,
        );
    }
    assert_eq!(fact(&app, "bones_run"), json!("Harl Brand"));
    let st = bones(&mut app, json!({}));
    assert!(
        st["games"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["crooked"] == false && g["table"] == "tavern.common"),
        "{st}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "a_run_of_luck"), "the_run");
    let (_, topics) = greeting(&mut app, "Harl Brand");
    assert!(
        topics.iter().any(|t| t == "Let me see your dice."),
        "{topics:?}"
    );
    let lines = bones_lines(&mut app, "Harl Brand", "AskDice");
    assert!(
        lines.iter().any(|l| l.starts_with("Look all you like")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("30 throws each, and nothing odd")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "bones_dice_fair"), json!("Harl Brand"));
    app.update_n(3);
    assert_eq!(quest(&mut app, "a_run_of_luck")["state"], "completed");
    // Fair dice: nothing for the watch.
    let (_, topics) = greeting(&mut app, "Corran Pike");
    assert!(
        !topics.iter().any(|t| t.ends_with("dice are false.")),
        "{topics:?}"
    );
    let no = bones(
        &mut app,
        json!({"act": "seize", "who": "Harl Brand", "by": "Corran Pike"}),
    );
    assert_eq!(no["ok"], false, "{no}");
    assert_eq!(no["why"], "no_cause", "{no}");
    let (_, topics) = greeting(&mut app, "Harl Brand");
    assert!(
        topics.iter().any(|t| t == "I'm sorry I doubted your dice."),
        "{topics:?}"
    );
}

/// Dice the player lifted are thrown by the keeper on their own table, and carried to the
/// watch, who charges their owner before the noon court.
#[test]
fn lifted_dice_are_thrown_by_the_keeper_and_carried_to_the_watch() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bones_town();
    let _m = stand_in_chase(&mut app);
    night_at(&mut app, 21.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(399.0, 0.0, 401.0));
    let took = bones(
        &mut app,
        json!({"act": "take", "who": "Maddy Croft", "how": "lifted"}),
    );
    assert_eq!(took["ok"], true, "{took}");
    assert_eq!(fact(&app, "bones_dice_taken"), json!("Maddy Croft"));
    let (_, topics) = greeting(&mut app, "Imke Dunmore");
    assert!(
        topics
            .iter()
            .any(|t| t == "Throw these dice for me. I took them off Maddy Croft."),
        "{topics:?}"
    );
    let lines = bones_lines(&mut app, "Imke Dunmore", "KeeperTry");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("30 throws each, on my own table. That one came up one")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("That's no die, that's a liar")),
        "{lines:?}"
    );
    let (_, topics) = greeting(&mut app, "Corran Pike");
    assert!(
        topics
            .iter()
            .any(|t| t == "These dice came up false. They're Maddy Croft's."),
        "{topics:?}"
    );
    let lines = bones_lines(&mut app, "Corran Pike", "WatchCharge");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Then they'll answer at the cross")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "bones_charged"), json!("Maddy Croft"));
    let st = bones(&mut app, json!({}));
    assert_eq!(st["dicers"][0]["trial"]["by"], "Imke Dunmore", "{st}");
    assert_eq!(st["dicers"][0]["held_by"], "Corran Pike", "{st}");
    // Charged once is enough.
    let again = bones(&mut app, json!({"act": "charge", "who": "Maddy Croft"}));
    assert_eq!(again["ok"], false, "{again}");
}

/// The RPG's dice_noticed (the player's Perception catching a die that lands a one too often)
/// is cause enough for the watch, with no run of losses and no refusal.
#[test]
fn a_die_the_player_noticed_is_cause_for_the_watch() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bones_town();
    let _m = stand_in_chase(&mut app);
    night_at(&mut app, 21.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(399.0, 0.0, 401.0));
    dice_game(
        &mut app,
        player,
        "Maddy Croft",
        "maddy",
        "halfbell.common",
        false,
    );
    let (_, topics) = greeting(&mut app, "Corran Pike");
    assert!(
        !topics.iter().any(|t| t == "Maddy Croft's dice are false."),
        "one game lost is no cause: {topics:?}"
    );
    let cook = crate::story::named(&mut app.world, "Maddy Croft");
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "dice_noticed".into(),
            actor: Some(player),
            target: cook,
            item: "maddy".into(),
            place: "halfbell.common".into(),
            amount: 0.0,
        });
    app.update_n(3);
    assert_eq!(fact(&app, "bones_noticed"), json!("Maddy Croft"));
    let (_, topics) = greeting(&mut app, "Corran Pike");
    assert!(
        topics.iter().any(|t| t == "Maddy Croft's dice are false."),
        "{topics:?}"
    );
    let lines = bones_lines(&mut app, "Corran Pike", "WatchSeize");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("One of them comes up one")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("30 throws each, on the keeper's table")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "bones_charged"), json!("Maddy Croft"));
}

/// A hired hand at the bones in the middle of a working day: the master hears and has a word.
/// Evenings are their own. Promised, and at it again by day, the master has had enough.
#[test]
fn a_hired_hand_at_the_bones_by_day_hears_of_it_from_the_master() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bones_town();
    let _m = stand_in_chase(&mut app);
    stranger(&mut app, json!({"act": "arrive", "origin": "valley_hand"}));
    origin(&mut app, "valley_hand");
    // A working day.
    night_at(&mut app, 20.0);
    while crate::fish::weekday(&mut app.world) == "Rest day" {
        crate::quest_world::wait_hours(&mut app.world, 24.0);
        app.update_n(2);
    }
    // Born here: the carter has nothing to say to them.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-31.0, 0.0, 24.0));
    let said = said_for(&mut app, 120);
    assert!(!said.iter().any(|(w, _)| w == "Ewan Dray"), "{said:?}");
    // An evening game is the hand's own.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -37.0));
    dice_game(
        &mut app,
        player,
        "Wenna Kell",
        "wenna",
        "tavern.common",
        true,
    );
    let st = bones(&mut app, json!({}));
    assert_eq!(st["games"][0]["servant"], false, "{st}");
    // The next morning, at the bones at ten.
    night_at(&mut app, 10.0);
    if crate::fish::weekday(&mut app.world) == "Rest day" {
        crate::quest_world::wait_hours(&mut app.world, 24.0);
        app.update_n(2);
    }
    dice_game(
        &mut app,
        player,
        "Wenna Kell",
        "wenna",
        "tavern.common",
        false,
    );
    let st = bones(&mut app, json!({}));
    assert_eq!(st["games"][1]["servant"], true, "{st}");
    assert_eq!(st["master_heard"], false, "{st}");
    // The master has heard by the time the hand is back at the farm.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(54.0, 0.0, -31.0));
    let said = said_for(&mut app, 300);
    assert!(
        said.iter()
            .any(|(w, l)| w == "Ostrow"
                && l.starts_with("At the bones in the middle of a working day")),
        "{said:?}"
    );
    assert_eq!(fact(&app, "bones_master_heard"), json!(true));
    app.update_n(3);
    assert_eq!(stage(&mut app, "not_on_my_wages"), "a_word");
    bones_talk(&mut app, "Ostrow", "MasterWords");
    let lines = word_choose(&mut app, "It won't happen again.", None);
    assert!(
        lines.iter().any(|l| l.starts_with("See it doesn't")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "bones_promised"), json!(true));
    app.update_n(3);
    assert_eq!(stage(&mut app, "not_on_my_wages"), "promised");
    // At it again by day.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(10.0, 0.0, -37.0));
    crate::quest_world::wait_hours(&mut app.world, 1.0);
    app.update_n(2);
    dice_game(
        &mut app,
        player,
        "Wenna Kell",
        "wenna",
        "tavern.common",
        false,
    );
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(54.0, 0.0, -31.0));
    let said = said_for(&mut app, 300);
    assert!(
        said.iter()
            .any(|(w, l)| w == "Ostrow" && l.starts_with("Twice now")),
        "{said:?}"
    );
    assert_eq!(fact(&app, "bones_master_twice"), json!(true));
    app.update_n(3);
    assert_eq!(quest(&mut app, "not_on_my_wages")["state"], "failed");
}

// ------------------------------------------------------- the healer and the beast (sick.rs)

/// The strangers' town with sick.yarn, The Healer's Terms, A Penny a House, The One Who Saw and
/// Two Marks, the healer's house by Una Vell, and the Valley's `sick` block.
fn sick_town() -> LawTown {
    let mut t = stranger_town();
    t._folder.write(
        "dialogue/shared/sick.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/sick.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_healers_terms.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_healers_terms.quest"),
        ),
        (
            "quests/a_penny_a_house.quest",
            include_str!("../../../assets/rpg/scripts/quests/a_penny_a_house.quest"),
        ),
        (
            "quests/the_one_who_saw.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_one_who_saw.quest"),
        ),
        (
            "quests/two_marks.quest",
            include_str!("../../../assets/rpg/scripts/quests/two_marks.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/sick.places",
        r#"{
  "places": [
    { "id": "westend.vell", "name": "the healer's house", "kind": "house", "region": "Brookfield", "at": [-45, 0, 19], "radius": 3 }
  ],
  "sick": {
    "healers": [
      { "who": "Una Vell", "place": "westend.vell", "poor_below": 10, "credit_days": 3 }
    ],
    "court": "village.cross", "reeve": "Aldous Penn", "crier": "Fenwick Marsh", "watch": ["Edda Brand", "Harl Brand"],
    "beasts": ["young_werebeast", "clan_hunter", "pack_speakers_champion"],
    "penny": 1, "silence": 20, "hunt_nights": 3
  }
}"#,
    );
    t.app.update_n(20);
    t
}

/// The RPG's sickness as the story asks it (engine_rpg::afflictions' `rpg.cure` and
/// `rpg.afflictions`, standing in), with its chits (`rpg.pay`, `rpg.give`): `held` [{id, name,
/// class, shown, chits, cures}], `hollow` (no clean hands), `forced` (the story's cures).
fn stand_in_sick(app: &mut App, chits: u64, held: Value) -> Arc<std::sync::Mutex<Value>> {
    let m = Arc::new(std::sync::Mutex::new(json!({
        "chits": chits, "held": held, "hollow": false, "forced": [], "paid": [], "given": 0
    })));
    {
        let m = m.clone();
        app.register_api("rpg.afflictions", "test", "{}", move |_, _| {
            Ok(json!({"held": m.lock().unwrap()["held"].clone()}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.cure", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            if args["force"] == true {
                let id = args["id"].as_str().unwrap_or_default().to_string();
                let kept: Vec<Value> = s["held"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|h| h["id"] != id.as_str())
                    .cloned()
                    .collect();
                s["held"] = json!(kept);
                s["forced"].as_array_mut().unwrap().push(json!(id));
                return Ok(json!({"ok": true}));
            }
            if s["hollow"] == true {
                return Ok(json!({"ok": false, "why": "The healer won't lay a hand on you: whatever is in you has gone too deep for clean hands."}));
            }
            let only = args["id"].as_str().map(str::to_string);
            let held = s["held"].as_array().unwrap().clone();
            let (mut can, mut cannot, mut price) = (Vec::new(), Vec::new(), 0u64);
            for h in &held {
                if only.as_deref().is_some_and(|o| h["id"] != o) {
                    continue;
                }
                let chits = h["chits"].as_u64().unwrap_or(0);
                if chits > 0 && h["class"] != "affliction" {
                    price += chits;
                    can.push(json!({"id": h["id"], "name": h["name"], "chits": chits, "shown": h["shown"]}));
                } else {
                    cannot.push(json!({"id": h["id"], "name": h["name"], "cures": h["cures"].clone()}));
                }
            }
            let have = s["chits"].as_u64().unwrap();
            if args["ask"] == true {
                return Ok(json!({"ok": true, "asked": true, "can": can, "cannot": cannot, "price": price, "have": have}));
            }
            if can.is_empty() {
                return Ok(json!({"ok": false, "why": "Nothing a healer's hands can mend."}));
            }
            if have < price {
                return Ok(json!({"ok": false, "why": format!("{price} chits, and you have {have}")}));
            }
            s["chits"] = json!(have - price);
            let ids: Vec<Value> = can.iter().map(|c| c["id"].clone()).collect();
            let kept: Vec<Value> = held.into_iter().filter(|h| !ids.contains(&h["id"])).collect();
            s["held"] = json!(kept);
            Ok(json!({"ok": true, "cured": ids, "price": price}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.pay", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            let have = s["chits"].as_u64().unwrap();
            let want = args["amount"].as_u64().unwrap_or(0);
            if want > have {
                return Ok(json!({"ok": false, "why": "You haven't the chits."}));
            }
            s["chits"] = json!(have - want);
            s["paid"].as_array_mut().unwrap().push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.give", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            if args["item"] == "chit" {
                let n = args["count"].as_u64().unwrap_or(1);
                let c = s["chits"].as_u64().unwrap() + n;
                s["chits"] = json!(c);
                let g = s["given"].as_u64().unwrap() + n;
                s["given"] = json!(g);
            }
            Ok(json!({"ok": true}))
        });
    }
    m
}

fn sick(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.sick", args).unwrap()
}

/// Talks with `owner` from `node` of sick.yarn up to its options or its end: its lines.
fn sick_talk(app: &mut App, owner: &str, node: &str) -> (Vec<String>, Vec<String>) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/sick.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..300 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    let options = story_now(app)["options"]
        .as_array()
        .map(|o| {
            o.iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    (said(app), options)
}

fn ail(id: &str, name: &str, class: &str, shown: bool, chits: u64) -> Value {
    json!({"id": id, "name": name, "class": class, "shown": shown, "chits": chits, "cures": []})
}

fn has_line(lines: &[String], start: &str) -> bool {
    lines.iter().any(|l| l.starts_with(start))
}

/// "Something's wrong with me." The healer names the rot lung that shows and the wolf fever
/// that hasn't shown yet, and asks 90 chits; with 50 the player can't pay it all, so it is half
/// now (Bologna, 1326) and the rest in three days. Both are mended at once; the rest paid in
/// time squares it (The Healer's Terms).
#[test]
fn a_healer_names_what_shows_and_what_hasnt_and_mends_it_for_half_now_and_half_when_well() {
    let LawTown {
        mut app, _folder, ..
    } = sick_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_sick(
        &mut app,
        50,
        json!([
            ail("rot_lung", "Rot lung", "disease", true, 30),
            ail("wolf_fever", "Wolf fever", "disease", false, 60)
        ]),
    );
    night_at(&mut app, 10.0);
    let (_, topics) = greeting(&mut app, "Una Vell");
    assert!(
        topics.iter().any(|t| t == "Something's wrong with me."),
        "{topics:?}"
    );
    let (lines, options) = sick_talk(&mut app, "Una Vell", "HealerLook");
    assert!(
        has_line(&lines, "Rot lung. I can hear it in you"),
        "{lines:?}"
    );
    assert!(
        has_line(
            &lines,
            "And something that hasn't shown yet: Wolf fever. Better I find it now"
        ),
        "{lines:?}"
    );
    assert!(
        has_line(&lines, "90 chits, and you'll be right"),
        "{lines:?}"
    );
    assert!(
        !options.iter().any(|o| o.starts_with("Mend it.")),
        "50 chits won't pay 90: {options:?}"
    );
    assert!(
        options
            .iter()
            .any(|o| o == "Half now, the rest when I'm well. (45 chits)"),
        "{options:?}"
    );
    let lines = word_choose(&mut app, "Half now", None);
    assert!(
        has_line(
            &lines,
            "Half now, then. The rest when you can climb my stair without blowing: 3 days."
        ),
        "{lines:?}"
    );
    {
        let s = m.lock().unwrap();
        assert_eq!(s["chits"], 5, "{s}");
        assert_eq!(s["forced"], json!(["rot_lung", "wolf_fever"]), "{s}");
        assert_eq!(s["paid"][0]["to"], "Una Vell", "{s}");
    }
    let st = sick(&mut app, json!({}));
    assert_eq!(st["owed"], 45, "{st}");
    assert_eq!(st["cures"][0]["how"], "half", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_healers_terms"), "on_trust");
    // A day on, the player has the chits and pays the rest.
    crate::quest_world::wait_hours(&mut app.world, 30.0);
    app.update_n(3);
    m.lock().unwrap()["chits"] = json!(60);
    let (_, topics) = greeting(&mut app, "Una Vell");
    assert!(
        topics
            .iter()
            .any(|t| t == "I've come to pay what I owe. (45 chits)"),
        "{topics:?}"
    );
    let (lines, _) = sick_talk(&mut app, "Una Vell", "HealerOwed");
    assert!(has_line(&lines, "And you can climb the stair"), "{lines:?}");
    assert_eq!(m.lock().unwrap()["chits"], 15);
    assert_eq!(sick(&mut app, json!({}))["owed"], 0);
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_healers_terms")["state"], "completed");
}

/// The poor are mended for nothing (Mondeville; Bologna's "for the love of God"), once a
/// month; a sickness back within the week of a paid cure is mended again for nothing (the
/// jurists); a cure on trust left unpaid is talked of, and no more trust.
#[test]
fn the_poor_are_mended_free_a_relapse_is_mended_again_and_an_unpaid_rest_is_remembered() {
    let LawTown {
        mut app, _folder, ..
    } = sick_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_sick(
        &mut app,
        4,
        json!([ail("venom", "Poisoned", "poison", true, 10)]),
    );
    night_at(&mut app, 10.0);
    let (_, options) = sick_talk(&mut app, "Una Vell", "HealerLook");
    assert!(
        options.iter().any(|o| o == "I haven't got it."),
        "{options:?}"
    );
    let lines = word_choose(&mut app, "I haven't got it.", None);
    assert!(
        has_line(&lines, "Then you'll have it for nothing."),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["forced"], json!(["venom"]));
    assert_eq!(fact(&app, "sick_charity"), json!("Una Vell"));
    // Paid for rot lung, and it's back in two days: mended again, no charge.
    m.lock().unwrap()["chits"] = json!(100);
    m.lock().unwrap()["held"] = json!([ail("rot_lung", "Rot lung", "disease", true, 30)]);
    let (_, options) = sick_talk(&mut app, "Una Vell", "HealerLook");
    word_choose(&mut app, "Mend it.", None);
    assert_eq!(m.lock().unwrap()["chits"], 70);
    crate::quest_world::wait_hours(&mut app.world, 48.0);
    app.update_n(3);
    m.lock().unwrap()["held"] = json!([ail("rot_lung", "Rot lung", "disease", true, 30)]);
    let (lines, _) = sick_talk(&mut app, "Una Vell", "HealerLook");
    assert!(
        has_line(
            &lines,
            "Rot lung, again? That's come back on you since I mended it."
        ),
        "{lines:?} (first options {options:?})"
    );
    assert!(has_line(&lines, "There. Drink it all"), "{lines:?}");
    assert_eq!(m.lock().unwrap()["chits"], 70, "a relapse is free");
    // On trust, and left unpaid.
    m.lock().unwrap()["held"] = json!([ail("quarry_shakes", "Quarry shakes", "disease", true, 40)]);
    m.lock().unwrap()["chits"] = json!(25);
    let _ = sick_talk(&mut app, "Una Vell", "HealerLook");
    word_choose(&mut app, "Half now", None);
    assert_eq!(m.lock().unwrap()["chits"], 5);
    crate::quest_world::wait_hours(&mut app.world, 73.0);
    app.update_n(5);
    assert_eq!(fact(&app, "sick_defaulted"), json!("Una Vell"));
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_healers_terms")["state"], "failed");
    let w = call_api(&mut app.world, "story.rumour", json!({})).unwrap();
    assert!(
        w["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "owes_healer"),
        "{w}"
    );
    // Poor again, but they cheated the healer: no charity, no trust.
    m.lock().unwrap()["held"] = json!([ail("venom", "Poisoned", "poison", true, 10)]);
    let (_, options) = sick_talk(&mut app, "Una Vell", "HealerLook");
    assert!(
        !options.iter().any(|o| o.starts_with("Half now")),
        "{options:?}"
    );
    let lines = word_choose(&mut app, "I haven't got it.", None);
    assert!(has_line(&lines, "You've had my trust once"), "{lines:?}");
}

/// The blood is past the healer's jars: lycanthropy named and not mended (an old tale told);
/// the Hollowed turned away at the door.
#[test]
fn the_blood_is_past_the_healers_jars_and_the_hollowed_are_turned_away() {
    let LawTown {
        mut app, _folder, ..
    } = sick_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_sick(
        &mut app,
        100,
        json!([ail("lycanthropy", "Lycanthropy", "affliction", true, 0)]),
    );
    night_at(&mut app, 10.0);
    let (lines, options) = sick_talk(&mut app, "Una Vell", "HealerLook");
    assert!(
        has_line(
            &lines,
            "And under all that, something I can't touch. Lycanthropy."
        ),
        "{lines:?}"
    );
    assert!(
        has_line(&lines, "There's an old tale from over the hills"),
        "{lines:?}"
    );
    assert!(options.is_empty(), "nothing to pay for: {options:?}");
    assert!(m.lock().unwrap()["forced"].as_array().unwrap().is_empty());
    m.lock().unwrap()["hollow"] = json!(true);
    let (lines, _) = sick_talk(&mut app, "Una Vell", "HealerLook");
    assert!(
        has_line(&lines, "The healer won't lay a hand on you"),
        "{lines:?}"
    );
    assert!(has_line(&lines, "I'm sorry. Go, please."), "{lines:?}");
}

/// The beast comes in a far field. The one beside the player saw whose face it had; one ten
/// metres off saw a beast, and one it passed after. At the next morning bell the two who saw a
/// beast tell it at the cross, the crier cries a chit from every house for its head and the
/// reeve puts the watch out. The one who saw the player's face thinks well of them: they keep
/// it, and come to say so. A werebeast killed while the hunt is up is claimed from the reeve.
#[test]
fn a_beast_seen_is_told_at_the_cross_and_the_one_who_saw_who_it_was_keeps_it() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = sick_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_sick(&mut app, 10, json!([]));
    night_at(&mut app, 22.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(150.0, 0.0, -150.0));
    put(&mut app, "Gerda Lowe", [151.0, 0.0, -150.0]);
    put(&mut app, "Hild Saddler", [160.0, 0.0, -150.0]);
    put(&mut app, "Merrit Penn", [185.0, 0.0, -150.0]);
    let gerda = crate::story::named(&mut app.world, "Gerda Lowe").unwrap();
    think(
        &mut app,
        gerda,
        player,
        engine_world::RegardTier::Respected,
        false,
    );
    write_event(&mut app, "change", player, "lycanthropy", "");
    app.update_n(2);
    write_event(&mut app, "beast_seen", player, "lycanthropy", "");
    app.update_n(3);
    // The beast goes by Merrit.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(175.0, 0.0, -150.0));
    app.update_n(40);
    crate::quest_world::wait_hours(&mut app.world, 1.5);
    write_event(&mut app, "change_end", player, "lycanthropy", "");
    app.update_n(3);
    let st = sick(&mut app, json!({}));
    let n = &st["nights"][0];
    assert_eq!(n["knew"], json!(["Gerda Lowe"]), "{st}");
    assert_eq!(n["saw"], json!(["Hild Saddler", "Merrit Penn"]), "{st}");
    // The morning bell.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-30.0, 0.0, 18.0));
    night_at(&mut app, 8.05);
    let said = said_for(&mut app, 900);
    let houses = sick(&mut app, json!({}))["hunt"]["houses"]
        .as_u64()
        .unwrap();
    assert!(houses >= 10, "{houses}");
    assert!(
        said.iter()
            .any(|(w, l)| w == "Hild Saddler" || w == "Merrit Penn" && !l.is_empty()),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(w, l)| w == "Fenwick Marsh"
            && l == &format!("Hear the reeve! A beast in the lanes by night! A chit from every house to whoever brings its head: {houses} chits!")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|(w, l)| w == "Aldous Penn"
            && l.starts_with("Doors barred at dark. The watch walks till first light, 3 nights.")),
        "{said:?}"
    );
    assert!(
        !said.iter().any(|(w, _)| w == "Gerda Lowe"),
        "the one who keeps it says nothing at the cross: {said:?}"
    );
    let st = sick(&mut app, json!({}));
    assert_eq!(st["knowers"][0]["choice"], "kept", "{st}");
    assert_eq!(st["named"], false);
    app.update_n(3);
    assert_eq!(stage(&mut app, "a_penny_a_house"), "the_hue");
    assert_eq!(stage(&mut app, "the_one_who_saw"), "seen");
    // Others talk of it; the one who keeps it saw nothing.
    let (lines, _) = sick_talk(&mut app, "Hild Saddler", "BeastTalk");
    assert!(has_line(&lines, "I saw it with my own eyes"), "{lines:?}");
    let (lines, _) = sick_talk(&mut app, "Gerda Lowe", "BeastTalk");
    assert!(has_line(&lines, "A beast? I saw nothing."), "{lines:?}");
    // They come to say so.
    let at = crate::fair::where_is(&mut app.world, "Gerda Lowe").unwrap();
    crate::quest_world::put_feet(&mut app.world, player, at + DVec3::new(2.0, 0.0, 0.0));
    let said = said_for(&mut app, 200);
    assert!(
        said.iter()
            .any(|(w, l)| w == "Gerda Lowe" && l.starts_with("A word, when you've a moment")),
        "{said:?}"
    );
    let (lines, options) = sick_talk(&mut app, "Gerda Lowe", "KnowerWord");
    assert!(has_line(&lines, "I've told nobody. I won't."), "{lines:?}");
    assert!(options.iter().any(|o| o == "Thank you."), "{options:?}");
    word_choose(&mut app, "Thank you.", None);
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_one_who_saw")["state"], "completed");
    // The watch walks at dusk.
    night_at(&mut app, 20.2);
    let said = said_for(&mut app, 200);
    assert!(
        said.iter().any(|(w, l)| w == "Edda Brand"
            && (l.starts_with("Doors barred, lights out") || l.starts_with("Lanterns lit"))),
        "{said:?}"
    );
    // A werebeast killed: the reeve pays a chit a house.
    write_event(&mut app, "slain", player, "foe.young_werebeast", "");
    app.update_n(3);
    assert_eq!(fact(&app, "sick_beast_slain"), json!("young_werebeast"));
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics.iter().any(|t| t == "I killed the beast."),
        "{topics:?}"
    );
    let (lines, _) = sick_talk(&mut app, "Aldous Penn", "BeastClaim");
    assert!(
        has_line(&lines, &format!("{houses} chits, from {houses} houses.")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["given"], houses);
    app.update_n(3);
    assert_eq!(quest(&mut app, "a_penny_a_house")["state"], "completed");
}

/// One who only knows the player saw their face: twenty chits to have seen nothing. Refused,
/// they tell the reeve, and the player is named: the word goes round, and the night watch has
/// them stand where they can be seen.
#[test]
fn one_who_only_knows_the_player_asks_for_silence_and_refused_tells_the_reeve() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = sick_town();
    let _c = stand_in_chase(&mut app);
    let _m = stand_in_sick(&mut app, 10, json!([]));
    night_at(&mut app, 22.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(150.0, 0.0, -150.0));
    put(&mut app, "Gerda Lowe", [152.0, 0.0, -150.0]);
    let gerda = crate::story::named(&mut app.world, "Gerda Lowe").unwrap();
    think(
        &mut app,
        gerda,
        player,
        engine_world::RegardTier::Known,
        false,
    );
    write_event(&mut app, "change", player, "lycanthropy", "");
    app.update_n(3);
    crate::quest_world::wait_hours(&mut app.world, 1.0);
    write_event(&mut app, "change_end", player, "lycanthropy", "");
    app.update_n(3);
    night_at(&mut app, 8.05);
    app.update_n(5);
    let st = sick(&mut app, json!({}));
    assert_eq!(st["knowers"][0]["choice"], "asks", "{st}");
    assert_eq!(st["knowers"][0]["price"], 20, "{st}");
    assert!(
        st["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "only those who keep it saw the beast: nothing told"),
        "{st}"
    );
    let (lines, options) = sick_talk(&mut app, "Gerda Lowe", "KnowerWord");
    assert!(
        has_line(&lines, "20 chits, and I saw nothing at all."),
        "{lines:?}"
    );
    assert!(
        options.iter().any(|o| o == "Here. (20 chits)"),
        "{options:?}"
    );
    let lines = word_choose(&mut app, "Tell who you like.", None);
    assert!(
        has_line(&lines, "I will, then. The reeve first."),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "sick_named"), json!("Gerda Lowe"));
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_one_who_saw")["state"], "failed");
    let w = call_api(&mut app.world, "story.rumour", json!({})).unwrap();
    assert!(
        w["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "werebeast"),
        "{w}"
    );
    // The night watch.
    night_at(&mut app, 23.0);
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/law.yarn", "node": "WhoGoesThere", "owner": "Harl Brand"}),
    )
    .unwrap();
    let options = options_shown(&mut app);
    let lines = said(&mut app);
    assert!(
        has_line(
            &lines,
            "You. They say it's you in the lanes when the moon's up."
        ),
        "{lines:?}"
    );
    assert!(
        options.iter().any(|o| o == "I'm no beast. I'm going home."),
        "{options:?}"
    );
    assert!(
        !options.iter().any(|o| o.starts_with("Only me, out late")),
        "{options:?}"
    );
}

/// A sleeper fed on wakes cold with two marks at the throat and goes to the healer in the
/// morning; the word goes round. Two in a week, and the watch walks.
#[test]
fn a_sleeper_fed_on_wakes_with_two_marks_and_goes_to_the_healer() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = sick_town();
    let _c = stand_in_chase(&mut app);
    let _m = stand_in_sick(&mut app, 10, json!([]));
    night_at(&mut app, 2.0);
    let ama = crate::story::named(&mut app.world, "Ama Brisk");
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "fed".into(),
            actor: Some(player),
            target: ama,
            item: "vampirism".into(),
            amount: 9.0,
            ..Default::default()
        });
    app.update_n(3);
    night_at(&mut app, 8.0);
    let said = said_for(&mut app, 600);
    assert!(
        said.iter().any(|(w, l)| w == "Ama Brisk"
            && (l.starts_with("I woke cold") || l.starts_with("Look at my neck"))),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|(w, l)| w == "Una Vell" && l.starts_with("Two marks, close together.")),
        "{said:?}"
    );
    let at = crate::fair::where_is(&mut app.world, "Ama Brisk").unwrap();
    assert!(
        crate::case::flat(at, DVec3::new(-45.0, 0.0, 19.0)) < 2.0,
        "{at}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "two_marks"), "marks");
    let (lines, _) = sick_talk(&mut app, "Una Vell", "HealerMarks");
    assert!(
        has_line(&lines, "Ama Brisk, this morning. White as whey"),
        "{lines:?}"
    );
    // A second sleeper two nights on.
    night_at(&mut app, 2.0);
    night_at(&mut app, 2.0);
    let rolf = crate::story::named(&mut app.world, "Rolf Brisk");
    app.world
        .resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
        .write(engine_world::StoryEvent {
            kind: "fed".into(),
            actor: Some(player),
            target: rolf,
            item: "vampirism".into(),
            amount: 9.0,
            ..Default::default()
        });
    app.update_n(3);
    night_at(&mut app, 8.0);
    let said = said_for(&mut app, 900);
    assert!(
        said.iter()
            .any(|(w, l)| w == "Fenwick Marsh" && l.starts_with("Hear the reeve! Two bitten")),
        "{said:?}"
    );
    app.update_n(3);
    assert_eq!(quest(&mut app, "two_marks")["state"], "failed");
}

// ------------------------------------------------------------------ wounds and the anvil (R64)

fn wounds_town() -> LawTown {
    let mut t = sick_town();
    t._folder.write(
        "dialogue/shared/wounds.yarn",
        include_str!("../../../assets/rpg/scripts/dialogue/shared/wounds.yarn"),
    );
    for (path, text) in [
        (
            "quests/who_struck_first.quest",
            include_str!("../../../assets/rpg/scripts/quests/who_struck_first.quest"),
        ),
        (
            "quests/the_leechs_fee.quest",
            include_str!("../../../assets/rpg/scripts/quests/the_leechs_fee.quest"),
        ),
        (
            "quests/out_of_danger.quest",
            include_str!("../../../assets/rpg/scripts/quests/out_of_danger.quest"),
        ),
        (
            "quests/at_the_anvil.quest",
            include_str!("../../../assets/rpg/scripts/quests/at_the_anvil.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/wounds.places",
        r#"{
  "places": [
    { "id": "westend.smithy", "name": "the smithy", "kind": "smithy", "region": "Brookfield", "at": [-62, 0, 56], "radius": 4 }
  ],
  "wounds": {
    "healer": "Una Vell", "court": "village.cross", "reeve": "Aldous Penn", "watch": "Corran Pike", "hold": "halfbell.lockup",
    "bind": 3, "day_wage": 2, "bloodwite": 5, "struck": 2, "pledge": 30,
    "smiths": [ { "who": "Garr Holm", "place": "westend.smithy" } ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Ewan Dray", [-34.0, 0.0, 22.0], "halfbell.bunks"),
        ("Garr Holm", [-62.0, 0.0, 57.0], "westend.holm"),
    ] {
        if crate::story::named(&mut t.app.world, name).is_none() {
            t.app.world.spawn((
                Name::new(name),
                Transform::from_xyz(at[0], at[1], at[2]),
                crate::quest_world::Talk::default(),
                Resident { home: home.into() },
            ));
        }
    }
    if !t
        .app
        .world
        .contains_resource::<bevy_ecs::message::Messages<engine_world::DamageEvent>>()
    {
        t.app.add_message::<engine_world::DamageEvent>();
    }
    t.app.update_n(20);
    t
}

fn hurt_zone(zone: &str, state: &str, how: &str, by: &str, wound: f64, bleeding: f64) -> Value {
    json!({"zone": zone, "state": state, "how": how, "by": by, "wound": wound,
           "bleeding": bleeding, "locked": zone.ends_with("knee") && state == "crippled",
           "dressed": false, "severed": state == "severed", "does": ""})
}

fn test_healer_price(zones: &Value) -> u64 {
    let w: f64 = zones
        .as_array()
        .map(|z| {
            z.iter()
                .filter(|x| x["state"] != "severed")
                .map(|x| x["wound"].as_f64().unwrap_or(0.0))
                .sum()
        })
        .unwrap_or(0.0);
    if w > 0.005 {
        ((w * 100.0).round() as u64).max(10)
    } else {
        0
    }
}

/// The RPG's wounds and wear as the story asks them (engine_rpg::wounds' `rpg.wounds`,
/// `rpg.treat`, `rpg.repair`, standing in), with `rpg.describe`, `rpg.pay` and `rpg.give`: the
/// player is "Player" in `zones`.
fn stand_in_wounds(app: &mut App, chits: u64) -> Arc<std::sync::Mutex<Value>> {
    let m = Arc::new(std::sync::Mutex::new(json!({
        "chits": chits, "zones": {}, "scars": [], "gear": [], "stacks": [], "paid": [],
        "given": 0, "mended": [], "repaired": [], "bound": 0
    })));
    {
        let m = m.clone();
        app.register_api("rpg.wounds", "test", "{}", move |_, args| {
            let s = m.lock().unwrap();
            let who = args["who"].as_str().unwrap_or("Player");
            let zones = s["zones"].get(who).cloned().unwrap_or(json!([]));
            let scars = if who == "Player" {
                s["scars"].clone()
            } else {
                json!([])
            };
            Ok(
                json!({"zones": zones, "scars": scars, "gear": s["gear"].clone(),
                      "healer_price": test_healer_price(&zones)}),
            )
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.treat", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            let who = args["who"].as_str().unwrap_or("Player").to_string();
            let zones = s["zones"].get(&who).cloned().unwrap_or(json!([]));
            let kept: Vec<Value> = zones
                .as_array()
                .unwrap()
                .iter()
                .filter(|z| z["state"] == "severed")
                .cloned()
                .collect();
            match args["how"].as_str().unwrap_or_default() {
                "bandage" => {
                    let dressed: Vec<Value> = zones
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|z| {
                            let mut z = z.clone();
                            z["dressed"] = json!(true);
                            z
                        })
                        .collect();
                    s["zones"][&who] = json!(dressed);
                    let b = s["bound"].as_u64().unwrap() + 1;
                    s["bound"] = json!(b);
                    Ok(json!({"ok": true}))
                }
                "mend" => {
                    s["zones"][&who] = json!(kept);
                    s["mended"].as_array_mut().unwrap().push(json!(who));
                    Ok(json!({"ok": true}))
                }
                "healer" => {
                    let scars = s["scars"].as_array().unwrap().len() as u64;
                    let with_scars = args["scars"] == true;
                    let price = test_healer_price(&zones) + if with_scars { scars * 50 } else { 0 };
                    let have = s["chits"].as_u64().unwrap();
                    if args["ask"] == true {
                        return Ok(json!({"ok": true, "asked": true,
                            "price": test_healer_price(&zones), "have": have,
                            "scars": scars, "severed": []}));
                    }
                    if have < price {
                        return Ok(json!({"ok": false, "why": format!("{price} chits, and you have {have}")}));
                    }
                    s["chits"] = json!(have - price);
                    s["zones"][&who] = json!(kept);
                    if with_scars {
                        s["scars"] = json!([]);
                    }
                    s["paid"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"to": args["healer"], "amount": price}));
                    Ok(json!({"ok": true, "price": price}))
                }
                other => Err(format!("no {other}")),
            }
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.repair", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            let item = args["item"].as_str().unwrap_or_default().to_string();
            let value = s["stacks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["item"] == item.as_str())
                .and_then(|x| x["value_chits"].as_f64())
                .unwrap_or(0.0);
            let price = ((value * 0.1).ceil() as u64).max(1);
            let have = s["chits"].as_u64().unwrap();
            if have < price {
                return Ok(
                    json!({"ok": false, "why": format!("{price} chits, and you have {have}")}),
                );
            }
            s["chits"] = json!(have - price);
            for g in s["gear"].as_array_mut().unwrap() {
                if g["item"] == item.as_str() {
                    g["condition"] = json!(1.0);
                }
            }
            s["repaired"]
                .as_array_mut()
                .unwrap()
                .push(json!({"item": item, "smith": args["smith"], "price": price}));
            Ok(json!({"ok": true, "price": price, "condition": 1.0}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.describe", "test", "{}", move |_, _| {
            let s = m.lock().unwrap();
            Ok(json!({"belongings": {"chits": s["chits"].clone(), "stacks": s["stacks"].clone()}}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.pay", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            let have = s["chits"].as_u64().unwrap();
            let want = args["amount"].as_u64().unwrap_or(0);
            if want > have {
                return Ok(json!({"ok": false, "why": "You haven't the chits."}));
            }
            s["chits"] = json!(have - want);
            s["paid"].as_array_mut().unwrap().push(args.clone());
            Ok(json!({"ok": true}))
        });
    }
    {
        let m = m.clone();
        app.register_api("rpg.give", "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            if args["item"] == "chit" {
                let n = args["count"].as_u64().unwrap_or(1);
                let c = s["chits"].as_u64().unwrap() + n;
                s["chits"] = json!(c);
                let g = s["given"].as_u64().unwrap() + n;
                s["given"] = json!(g);
            }
            Ok(json!({"ok": true}))
        });
    }
    m
}

fn wounds(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.wounds", args).unwrap()
}

/// A blow in a fray, as the RPG's combat writes it (engine_world's DamageEvent).
fn fray_blow(app: &mut App, from: &str, to: &str) {
    let f = crate::story::named(&mut app.world, from).unwrap();
    let t = crate::story::named(&mut app.world, to).unwrap();
    app.world.write_message(engine_world::DamageEvent {
        target: t,
        amount: 8.0,
        kind: engine_world::DamageKind::Slash,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: Some(f),
    });
    app.update_n(2);
}

/// Talks with `owner` from `node` of wounds.yarn up to its options or its end.
fn wounds_talk(app: &mut App, owner: &str, node: &str) -> (Vec<String>, Vec<String>) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/wounds.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..300 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    let options = story_now(app)["options"]
        .as_array()
        .map(|o| {
            o.iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    (said(app), options)
}

fn heard_say(barks: &[(String, String)], who: &str, start: &str) -> bool {
    barks.iter().any(|(s, t)| s == who && t.starts_with(start))
}

/// "I'm hurt." The healer names each wound, worst first, and whose work it was, binds the
/// bleeding for three chits and closes the lot for the RPG's price; old scars come off for
/// fifty each.
#[test]
fn the_healer_names_each_wound_and_whose_it_was_binds_the_bleeding_and_closes_them() {
    let LawTown {
        mut app, _folder, ..
    } = wounds_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_wounds(&mut app, 120);
    m.lock().unwrap()["zones"]["Player"] = json!([
        hurt_zone("right forearm", "injured", "cut", "Ewan Dray", 0.35, 0.4),
        hurt_zone("left knee", "crippled", "blow", "Ewan Dray", 0.55, 0.0)
    ]);
    m.lock().unwrap()["scars"] =
        json!([{"zone": "head", "what": "A wolf's bite", "text": "A wolf's bite on the head"}]);
    night_at(&mut app, 10.0);
    let (_, topics) = greeting(&mut app, "Una Vell");
    assert!(topics.iter().any(|t| t == "I'm hurt."), "{topics:?}");
    let (lines, options) = wounds_talk(&mut app, "Una Vell", "WoundsLook");
    assert!(
        has_line(
            &lines,
            "A smashed left knee, the joint locked; and a cut in your right forearm, still bleeding."
        ),
        "{lines:?}"
    );
    assert!(has_line(&lines, "That's Ewan Dray's work."), "{lines:?}");
    assert!(
        has_line(&lines, "To close the lot so it leaves no mark: 90 chits."),
        "{lines:?}"
    );
    assert!(
        options.iter().any(|o| o == "Bind the bleeding. (3 chits)"),
        "{options:?}"
    );
    assert!(
        !options
            .iter()
            .any(|o| o == "And the old scars too. (140 chits)"),
        "120 chits won't pay 140: {options:?}"
    );
    let lines = word_choose(&mut app, "Bind the bleeding.", None);
    assert!(has_line(&lines, "There. Clean linen"), "{lines:?}");
    {
        let s = m.lock().unwrap();
        assert_eq!(s["chits"], 117, "{s}");
        assert_eq!(s["bound"], 1, "{s}");
    }
    assert_eq!(fact(&app, "wounds_bound"), json!("Una Vell"));
    // Bound: nothing bleeds now, and closing it costs the same.
    let (_, options) = wounds_talk(&mut app, "Una Vell", "WoundsLook");
    assert!(
        !options.iter().any(|o| o.starts_with("Bind")),
        "{options:?}"
    );
    let lines = word_choose(&mut app, "Close them. (90 chits)", None);
    assert!(has_line(&lines, "Bite on this."), "{lines:?}");
    assert_eq!(m.lock().unwrap()["chits"], 27);
    assert_eq!(fact(&app, "wounds_closed"), json!(90));
    // Only the scar left: it comes off for fifty.
    m.lock().unwrap()["chits"] = json!(60);
    let (lines, options) = wounds_talk(&mut app, "Una Vell", "WoundsLook");
    assert!(
        has_line(
            &lines,
            "Nothing open on you. Only old marks. A wolf's bite on the head."
        ),
        "{lines:?}"
    );
    assert!(
        options.iter().any(|o| o == "Take them off. (50 chits)"),
        "{options:?}"
    );
    word_choose(&mut app, "Take them off.", None);
    assert_eq!(m.lock().unwrap()["chits"], 10);
    assert_eq!(m.lock().unwrap()["scars"], json!([]));
}

/// Lincolnshire, 1287, the other way: Ewan Dray struck first and drew blood, and the player
/// only gave back a bruise. Ewan lets it lie; the player takes it to the reeve; at noon Una
/// Vell swears to the wounds for no fee, and the reeve has Ewan pay the bot, the healer and
/// the days lost, in mercy for the blood. The player isn't out of danger (the knee), so Ewan
/// is held at the lockup until Una closes the wounds and swears so at the next noon.
#[test]
fn struck_first_by_a_neighbour_the_court_has_them_pay_and_holds_them_till_out_of_danger() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = wounds_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_wounds(&mut app, 0);
    night_at(&mut app, 8.0);
    let _ = wounds(&mut app, json!({"act": "quiet", "quiet": false}));
    fray_blow(&mut app, "Ewan Dray", "Player");
    let st = wounds(&mut app, json!({}));
    assert_eq!(st["frays"][0]["first"], "Ewan Dray", "{st}");
    m.lock().unwrap()["zones"]["Player"] = json!([
        hurt_zone("right forearm", "injured", "cut", "Ewan Dray", 0.35, 0.4),
        hurt_zone("left knee", "crippled", "blow", "Ewan Dray", 0.55, 0.0)
    ]);
    fray_blow(&mut app, "Player", "Ewan Dray");
    m.lock().unwrap()["zones"]["Ewan Dray"] =
        json!([hurt_zone("left upper arm", "injured", "blow", "", 0.3, 0.0)]);
    let _ = wounds(&mut app, json!({"act": "close_fray"}));
    let barks = said_for(&mut app, 60);
    assert!(
        heard_say(&barks, "Ewan Dray", "All right!") || heard_say(&barks, "Ewan Dray", "Enough."),
        "{barks:?}"
    );
    let st = wounds(&mut app, json!({}));
    assert_eq!(st["frays"][0]["let_lie"], true, "{st}");
    assert_eq!(st["frays"][0]["on_me"].as_array().unwrap().len(), 2, "{st}");
    // The reeve takes the complaint.
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics.iter().any(|t| t == "Ewan Dray drew my blood."),
        "{topics:?}"
    );
    let _ = wounds_talk(&mut app, "Aldous Penn", "WoundsComplain");
    let lines = word_choose(&mut app, "Take it to the court.", None);
    assert!(has_line(&lines, "Noon today, at the cross."), "{lines:?}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "who_struck_first"), "to_court");
    // Noon at the cross.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    night_at(&mut app, 12.0);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "The court sits. You say Ewan Dray drew your blood"
        ),
        "{barks:?}"
    );
    assert!(
        barks.iter().any(|(s, t)| s == "Una Vell"
            && t.starts_with("On my oath, and for no fee: ")
            && t.contains("has a smashed left knee")
            && t.ends_with("Not out of danger yet.")),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "Ewan Dray struck first and drew blood: in mercy, 5 chits. To you: 11 for the wounds, 90 for the healer, 6 for three days lost."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "Ewan Dray is held at Halfbell's lockup until Una Vell swears you out of danger."
        ),
        "{barks:?}"
    );
    assert_eq!(m.lock().unwrap()["chits"], 107);
    assert_eq!(stage(&mut app, "who_struck_first"), "completed");
    assert_eq!(stage(&mut app, "out_of_danger"), "held");
    // Closed by Una, and sworn out of danger the next noon: Ewan goes home.
    night_at(&mut app, 15.0);
    let _ = wounds_talk(&mut app, "Una Vell", "WoundsLook");
    word_choose(&mut app, "Close them.", None);
    assert_eq!(m.lock().unwrap()["chits"], 17);
    night_at(&mut app, 12.0);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Una Vell", "On my oath: ")
            && heard_say(&barks, "Aldous Penn", "Then Ewan Dray goes home."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "out_of_danger"), "completed");
}

/// Answering a blow is no assault: the hue the villagers raise on the player for a fray Ewan Dray
/// started is let be (a `settled` story event, item `fray`) and the watch charges nothing; a
/// blow the player strikes first at someone else is charged as before.
#[test]
fn answering_a_blow_is_no_assault_the_hue_on_it_is_let_be() {
    let LawTown {
        mut app,
        _folder,
        player,
        merchant,
        ..
    } = wounds_town();
    let _m = stand_in_wounds(&mut app, 0);
    night_at(&mut app, 8.0);
    let _ = wounds(&mut app, json!({"act": "quiet", "quiet": false}));
    fray_blow(&mut app, "Ewan Dray", "Player");
    fray_blow(&mut app, "Player", "Ewan Dray");
    let ewan = crate::story::named(&mut app.world, "Ewan Dray").unwrap();
    tell(&mut app, "hue", player, Some(ewan), "assault", "");
    tell(&mut app, "witnessed", player, Some(ewan), "assault", "");
    app.update_n(3);
    let let_be: Vec<_> = happened(&app, "settled")
        .into_iter()
        .filter(|e| e.item == "fray")
        .collect();
    assert_eq!(let_be.len(), 1, "{let_be:?}");
    assert_eq!(let_be[0].target, "Ewan Dray", "{let_be:?}");
    let l = law(&mut app);
    assert_eq!(l["regions"], json!({}), "{l}");
    let st = wounds(&mut app, json!({}));
    assert_eq!(st["frays"][0]["hue_let_be"], true, "{st}");
    // The player strikes Merchant Ilse first: that one is an assault.
    fray_blow(&mut app, "Player", "Merchant Ilse");
    tell(&mut app, "witnessed", player, Some(merchant), "assault", "");
    app.update_n(3);
    let l = law(&mut app);
    assert!(
        l["regions"].to_string().contains("\"assault\""),
        "{l} {}",
        wounds(&mut app, json!({}))
    );
    assert_eq!(
        happened(&app, "settled")
            .iter()
            .filter(|e| e.item == "fray")
            .count(),
        1
    );
}

/// The player struck first and drew blood: Ewan Dray goes to the healer within the hour and to
/// the reeve, and the court has the player pay the bot, the healer and the day lost, in mercy
/// for the blood. What they can't pay is owed for three days (The Leech's Fee).
#[test]
fn one_the_player_struck_first_goes_to_the_healer_and_the_reeve_and_the_player_pays() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = wounds_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_wounds(&mut app, 20);
    night_at(&mut app, 8.0);
    fray_blow(&mut app, "Player", "Ewan Dray");
    m.lock().unwrap()["zones"]["Ewan Dray"] = json!([hurt_zone(
        "left upper arm",
        "injured",
        "cut",
        "Player",
        0.3,
        0.3
    )]);
    let _ = wounds(&mut app, json!({"act": "close_fray"}));
    let barks = said_for(&mut app, 60);
    assert!(
        heard_say(&barks, "Ewan Dray", "You'll answer for that")
            || heard_say(&barks, "Ewan Dray", "The reeve'll hear of this."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_leechs_fee"), "summoned");
    // An hour on Ewan is at the healer's, and Una closes the cut.
    night_at(&mut app, 9.2);
    let barks = said_for(&mut app, 120);
    assert!(
        m.lock().unwrap()["mended"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w == "Ewan Dray"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Ewan Dray", "It was the stranger, in the market."),
        "{barks:?}"
    );
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    night_at(&mut app, 12.0);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "The court sits. Ewan Dray says you drew blood"
        ),
        "{barks:?}"
    );
    assert!(
        barks.iter().any(|(s, t)| s == "Una Vell"
            && t.contains("Ewan Dray has a cut in the left upper arm")
            && t.ends_with("Out of danger. It'll mend.")),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "You struck first and drew blood: in mercy, 5 chits. To Ewan Dray: 2 for the wounds, 30 for the healer, 2 for a day lost."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "You owe 34 of it still."),
        "{barks:?}"
    );
    assert_eq!(
        m.lock().unwrap()["chits"],
        15,
        "the mercy paid, the rest owed"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_leechs_fee"), "owing");
    m.lock().unwrap()["chits"] = json!(40);
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "I've come to pay what the court laid on me. (34 chits)"),
        "{topics:?}"
    );
    let (lines, _) = wounds_talk(&mut app, "Aldous Penn", "WoundsOwed");
    assert!(has_line(&lines, "Paid, and written down."), "{lines:?}");
    assert_eq!(m.lock().unwrap()["chits"], 6);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_leechs_fee"), "completed");
    assert!(
        rumours(&mut app)["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "drew_blood"),
        "the word goes round"
    );
}

/// Lincolnshire, 1287: Ewan Dray struck first, a bruise, and the player gave back a cut to the
/// bone. Ewan goes to the reeve, and the court finds both in mercy: Ewan pays for the bruise,
/// the player for the cut.
#[test]
fn struck_back_harder_than_they_were_struck_both_are_in_mercy() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = wounds_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_wounds(&mut app, 200);
    night_at(&mut app, 8.0);
    fray_blow(&mut app, "Ewan Dray", "Player");
    m.lock().unwrap()["zones"]["Player"] =
        json!([hurt_zone("chest", "scratch", "blow", "Ewan Dray", 0.1, 0.0)]);
    fray_blow(&mut app, "Player", "Ewan Dray");
    m.lock().unwrap()["zones"]["Ewan Dray"] = json!([hurt_zone(
        "right thigh",
        "crippled",
        "cut",
        "Player",
        0.6,
        0.5
    )]);
    let _ = wounds(&mut app, json!({"act": "close_fray"}));
    let st = wounds(&mut app, json!({}));
    assert_eq!(st["frays"][0]["complaint"], "Ewan Dray", "{st}");
    night_at(&mut app, 9.5);
    app.update_n(5);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    night_at(&mut app, 12.0);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(
            &barks,
            "Una Vell",
            "And Ewan Dray has a cut to the bone in the right thigh. Given back, and given harder."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Ewan Dray",
            "I struck first, aye. And look what I got for it."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "And you gave back harder than you got, and could have walked away: in mercy too, 5 chits, and 75 to Ewan Dray."
        ),
        "{barks:?}"
    );
    let st = wounds(&mut app, json!({}));
    let j = &st["frays"][0]["judgement"];
    assert_eq!(j["mercy_them"], 2, "a blow, no blood: {j}");
    assert_eq!(j["mercy_me"], 5, "{j}");
    assert_eq!(j["leech_to_me"], 10, "{j}");
    // The player pays 9 + 60 + 6 = 75 for the thigh and gets 10 back for the bruise: 65 net,
    // and 5 in mercy.
    assert_eq!(m.lock().unwrap()["chits"], 200 - 65 - 5);
}

/// "Can you mend this?" The smith names each worn piece and its price (a tenth of its worth),
/// mends the worst or all of it; a broken blade is hailed from the smithy (At the Anvil).
#[test]
fn the_smith_names_the_worn_gear_mends_it_and_hails_a_broken_blade() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = wounds_town();
    let _c = stand_in_chase(&mut app);
    let m = stand_in_wounds(&mut app, 30);
    {
        let mut s = m.lock().unwrap();
        s["gear"] = json!([
            {"item": "arming_sword", "name": "Arming sword", "condition": 0.0, "word": "Broken", "worn": false, "weapon": true},
            {"item": "mail_shirt", "name": "Mail shirt", "condition": 0.4, "word": "Battered", "worn": true, "weapon": false},
            {"item": "leather_cap", "name": "Leather cap", "condition": 1.0, "word": "Sound", "worn": true, "weapon": false}
        ]);
        s["stacks"] = json!([
            {"item": "arming_sword", "name": "Arming sword", "count": 1, "value_chits": 28},
            {"item": "mail_shirt", "name": "Mail shirt", "count": 1, "value_chits": 85},
            {"item": "leather_cap", "name": "Leather cap", "count": 1, "value_chits": 12}
        ]);
    }
    night_at(&mut app, 10.0);
    rpg_event(&mut app, "gear_broke", player, "arming_sword", "");
    app.update_n(3);
    assert_eq!(fact(&app, "anvil_broke"), json!("arming sword"));
    assert_eq!(stage(&mut app, "at_the_anvil"), "broken");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-60.0, 0.0, 55.0));
    let barks = said_for(&mut app, 120);
    assert!(
        heard_say(&barks, "Garr Holm", "That arming sword of yours!")
            || heard_say(&barks, "Garr Holm", "Saw your arming sword go."),
        "{barks:?}"
    );
    let (_, topics) = greeting(&mut app, "Garr Holm");
    assert!(
        topics.iter().any(|t| t == "Can you mend this?"),
        "{topics:?}"
    );
    let (lines, options) = wounds_talk(&mut app, "Garr Holm", "AnvilLook");
    assert!(
        has_line(
            &lines,
            "Your arming sword (broken, 3 chits) and your mail shirt (battered, 9 chits)."
        ),
        "{lines:?}"
    );
    assert!(has_line(&lines, "Broken's not lost."), "{lines:?}");
    assert!(
        options
            .iter()
            .any(|o| o == "Mend the arming sword. (3 chits)"),
        "{options:?}"
    );
    assert!(
        options.iter().any(|o| o == "Mend all of it. (12 chits)"),
        "{options:?}"
    );
    let lines = word_choose(&mut app, "Mend all of it.", None);
    assert!(has_line(&lines, "All of it, sound again."), "{lines:?}");
    assert_eq!(m.lock().unwrap()["chits"], 18);
    let st = wounds(&mut app, json!({}));
    assert_eq!(st["mends"].as_array().unwrap().len(), 2, "{st}");
    assert_eq!(st["mends"][0]["smith"], "Garr Holm", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "at_the_anvil"), "completed");
    let (_, topics) = greeting(&mut app, "Garr Holm");
    assert!(
        !topics.iter().any(|t| t == "Can you mend this?"),
        "{topics:?}"
    );
}
