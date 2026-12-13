# Scripts

Gameplay scripts in [Luau](https://luau.org), run by `engine_script` (crate docs:
`crates/script/src/lib.rs`; design and research: `engine-design/scripting-research.md`).
A `Script { path, props }` component runs a file from this folder on its entity; edit the file
while the game runs and it reloads within a quarter second, keeping the script's state.

## A script

```lua
--!strict
local Lantern = {}
Lantern.props = { color = vec3(1, 0.6, 0.3), period = 2 } -- defaults; Script.props override

function Lantern:start() -- once; may task.wait
	self.t = 0
end

function Lantern:update(dt: number) -- every frame, world seconds (slow motion aware)
	self.t += dt
	local glow = 0.6 + 0.4 * math.sin(self.t * 2 * math.pi / self.props.period)
	self.entity:set("PointLight", { color = self.props.color, intensity_lm = 900 * glow })
end

function Lantern:on_interact(by: Entity) -- the player pressed E on it; may task.wait
	vfx.spawn({ effect = "spell.fireball_impact", position = self.entity.world_position })
end

return Lantern
```

Every engine function is there as `module.verb(args)` (`fire.ignite`, `weather.set`,
`npc.spawn`, ...), plus `world.find/spawn`, entity handles, `vec3`/`quat`, the `task` library
(`wait`, `spawn`, `delay`, `defer`, `cancel`, `tween`, `wait_until`), `self:every`,
`self:after`, `ease.*`, tweens, springs and timelines (`self:tween`, `self:spring`,
`self:timeline`), `input.pressed`, and `require("lib/name")` for shared modules.

## Many scripts at once: `parallel_update`

For hundreds of scripts that each move their own entity (a swarm, a crowd, flocks), use
`parallel_update(dt)` instead of `update`: those scripts run in actor VMs side by side, one per
core. In it a script reads the world as the frame's parallel part began, sees its own moves at
once, and its other changes (`e:set`, `e.name =`, `e:material`, `e:despawn`) apply right after.
An engine call that needs the whole world (`fire.ignite`, spawning) needs `task.synchronize()`
first; the rest of the function then runs after the parallel part, one script at a time.

```lua
function Wisp:parallel_update(dt: number)
	local at = self.entity.position
	self.velocity = self.velocity * (1 - 2.5 * dt) + (self:orbit_point() - at) * (6 * dt)
	self.entity.position = at + self.velocity * dt
	if self.entity.position.y > 30 then
		task.synchronize()
		vfx.spawn({ effect = "spell.starburst", position = self.entity.world_position })
	end
end
```

Each VM has its own globals and modules: talk to a script in another VM with `e:send`, or give
scripts the same `ScriptActor` number to keep them in one VM. The showcase swarm:
`showcase/wisp.luau`.

## In the editor

The editor's **Scripts** tab (beside Scene) edits these files: the folder with each file's
state (green: running, red: an error), colored code with line numbers, and the file's functions
to jump to. A syntax error is marked on its line as you type, before you save, and a call to an
engine function that doesn't exist is underlined with the nearest name. Completion (as you
type, or Ctrl+Space) knows every engine function with its summary and example arguments,
`vec3`, entities, `task`, `self`, hooks and component names. Scripts run when you press Play,
and every Play starts them afresh; Ctrl+S then hot reloads them with their state. While playing,
click a line's number to see its values live, and Profile shows each line's share of the script
time. The Output under the code shows prints and errors (click one to open its line), and its
command bar runs Luau in the game. With an entity selected, open its script, or run the open
file on it.

Scripts are type checked as you type by Luau's own checker (the one Roblox Studio and luau-lsp
use; scripts here start with `--!strict`). A type error is underlined in red and a lint warning
(an unused local, a shadowed name) in yellow, with the message on hover and at the line's end;
**Problems** beside Output lists them all (click one to open it), the file list shows a ✖ count
and the status line says "✔ types" when a file is clean. Hover over a name to see its type,
`.` and `:` complete the members of that value's real type (`self.props.` lists the props), a
call shows its parameters with the current one in bold, and F12 or Ctrl+click goes to where a
name is defined. The checker knows what `self` is in a class script: the engine's part
(`entity`, `every`, `after`, `spawn`, the `ScriptBase` type), the class's methods and `props`,
and the fields its methods set, typed from what they are set to.

## Props in the Details panel

Select an entity with a script and the Details panel shows each of its props as a field, as
Unity's inspector shows a component's fields: numbers, sliders, colors, vectors, angles,
toggles, text, a list to choose from, a picker of the scene's entities, and tables that fold
out. The comment after a prop is its tooltip, and hints in it shape the field:

```lua
Beacon.props = {
	-- @group Light
	lumens = 2400, -- at the top of a pulse @range 0 8000 @unit lm
	color = vec3(0.35, 0.75, 1), -- linear RGB
	-- @group Signal
	mode = "pulse", -- how it shines @enum steady|pulse|blink
	target = "Stone", -- who hears it flash @entity
	every = 4, -- flashes between messages @int @min 1
}
```

| Hint | Field |
| --- | --- |
| `@range min max [step]` | a slider; values stay inside |
| `@min v`, `@max v`, `@step v` | a number kept above or below `v`, or moving in steps |
| `@int` | a whole number |
| `@unit text` | shown after the number (`lm`, `m`, `s`) |
| `@angle` | radians, shown in degrees |
| `@color` | a `vec3` as a color (props named `color`, `colour` or `tint` are colors anyway) |
| `@enum a\|b\|c` | a string chosen from a list |
| `@entity` | a string naming an entity, picked from the scene (`world.find(self.props.target)`) |
| `@hide` | not shown |
| `@handle [x\|y\|z]` | a handle in the scene view: a point (`vec3`), a radius, or a distance along an axis |
| `@group Name` | on a comment line of its own: the props below it fold under `Name` |

A value set in the panel belongs to that entity (its name turns bold blue, with a bar, as
Unity marks an override); ↺ or right-click puts the script's default back. While playing, a
change reaches the running script at once (`on_props()` is called), the script's own values
(`self.t`, ...) show live under its props, and **Keep after Stop** keeps what you tuned when
Stop puts the scene back. `examples/beacon.luau` uses every kind of field.

## Signals: wiring scripts together in the Details panel

A script says what it tells the world in a `signals` table, and fires one with `self:emit`:

```lua
Lever.signals = {
	pulled = "by: Entity", -- the arm went over; who pulled it
	reset = "", -- it can be pulled again
}

function Lever:on_interact(by: Entity)
	-- ... swing the arm ...
	self:emit("pulled", by)
end
```

Who hears it is set per object in the editor, like Godot's signal connections and Unity's
events: select the lever, and under **Signals** in its Script component press **+ Connect**,
pick a scene object and one of its script's methods (or **+ New method**, which writes
`function Door:on_pulled(by)` into that script and opens it). A connection can pass fixed
values instead of the signal's own (`2, "open"`) and fire only once. The object on the other
end lists it under **Heard from**, and its script shows a bolt beside the method; hover it to
see who calls it. One lever script then serves every lever: each one is wired to its own door.

Code can listen too: `lever:on("pulled", function(by) ... end)` (every time) and
`lever:once(...)` (the next time) return a connection with `disconnect()`, and
`task.wait_for(lever, "pulled")` waits for one and returns its values. Listeners run later in
the same frame, each as a task of its own, so they may wait and one that fails doesn't stop the
others. Emitting a signal the class doesn't declare is an error, and the type checker knows each
signal's values: `self:emit("pulled", 3)` is underlined as you type.

## State machines: a `states` table

Most gameplay objects are a few states: a gate is closed, opening, open or closing. Give the
class a `states` table and the engine runs it; the state's own work goes in methods named after
it:

```lua
Gate.states = {
	initial = "closed",
	states = {
		closed = { on = { interact = "opening" } },             -- E on it
		opening = { done = "open" },                            -- when enter_opening returns
		open = { after = { "hold", "closing" } },               -- a prop: seconds
		closing = { done = "closed", when = { blocked = "opening" } }, -- checked every frame
	},
}

function Gate:enter_opening()
	self:move_to(1) -- may wait (a tween): `done` follows when it returns
end
```

- Per state: `on = { event = "target" }` (or `{ to = "target", guard = "method" }`, or a list
  of those: the first whose guard holds), `after = { seconds or a prop's name, "target" }`,
  `done = "target"` and `when = { method_or_field = "target" }` (`"not blocked"` too).
  Transitions on the outer table fire from any state.
- `enter_<state>()`, `update_<state>(dt)` and `exit_<state>()` run as it starts, every frame
  and as it ends; leaving a state stops its enter work where it is. A state with `states` of
  its own is a group: its `initial` starts first, its hooks and transitions hold for all of
  them, and `history = true` resumes the child it was in.
- Events come in by themselves: E on the object is `interact`, a message or a wired signal of
  that name is that event. From code: `self:trigger("power")`, `self:go("open")`,
  `self:in_state("powered")`, `self:state_time()` and `self.state` (the innermost state).
- The type checker knows the names: `self:go("openning")` is underlined. A transition to a
  state that isn't there is an error on its line; a loop of `done` or `when` changes stops
  after 32 in a frame and says which. Hot reload keeps the state it is in.
- In the editor the **States** button beside a script draws its machine: while playing the
  current state is green with its time, `after` timers fill up, the transition just taken
  glows, and the log below says each change and why ("interact by Player"). Click a state or
  an arrow to go to its line. The Details panel shows the same for the selected object.
- Two things at once: a group with `parallel = true` runs all its states side by side
  (regions, usually groups of their own), as a turret's aim and its gun. Every region takes
  each event; a change inside one leaves the others where they are; leaving the group leaves
  them all. It has no `initial`. `self:in_state` asks about any region's state.

```lua
Turret.states = {
	initial = "active",
	states = {
		active = {
			parallel = true,
			on = { power = "off" },
			states = {
				aim = { initial = "scanning", states = {
					scanning = { when = { sees = "tracking" } },
					tracking = { when = { ["not sees"] = "scanning" } },
				} },
				gun = { initial = "ready", states = {
					ready = { when = { locked = "firing" } },
					firing = { done = "cooling" },
					cooling = { after = { "cooldown", "ready" } },
				} },
			},
		},
		off = { on = { power = "active" } },
	},
}
```

- Pausing on a state: right-click a state in the diagram, "Pause the game when it starts" (a
  red dot) or "when it ends" (a red ring). Play stops there, the object selected and the panel
  saying what got it there; Play goes on. Click a change in the log to see the machine as it
  was right after it (Earlier, Later, Live).
- In the world: a `StateBoard { target = "Gate" }` on a quad draws that object's machine live,
  as the editor does (the Script courtyard's portcullis and rune seal have one).
- Finishing: `final = true` marks a state that ends its group. A group's `done` follows once
  it reaches one of its final states, and a parallel group's once every region has, so "all
  three runes lit" needs no counting (XState's `onDone`). A final state at the outer level
  ends the machine: nothing changes it until `self:go(...)`. A final state has no way out of
  its own (no `on`, `after`, `when` or `done`).

```lua
Seal.states = {
	initial = "sealed",
	states = {
		sealed = {
			parallel = true,
			done = "opening", -- once every rune is lit
			states = {
				left = { initial = "left_dark", states = {
					left_dark = { on = { touch_left = "left_lit" } },
					left_lit = { final = true },
				} },
				-- middle and right the same
			},
		},
		opening = { done = "open" },
		open = { after = { "hold", "closing" } },
		closing = { done = "sealed" },
	},
}
```

- `history = "deep"` resumes a group all the way in: the state it was in and, inside that
  one, where each group was (`history = true` resumes only the state directly inside it).
  A guard called away from its patrol comes back to the same waypoint.
- An event or `go` from an enter or exit hook waits until the change it is part of is done
  (each change runs to completion, as in SCXML), so `self:trigger("next")` in `enter_b` takes
  effect once b is fully entered.
- Each change keeps the script's values (props and its own fields). Click a change in the log
  and the panel beside it shows them as they were right after it, the ones that change set
  lit and what they are now beside them (PlayMaker's Debug Flow).

## Tweens and timelines

Doors swing, lifts rise, pickups bob, lights pulse, menus slide in: most of what a script
animates is a value going somewhere over a set time. A **tween** moves values for you; the
runtime runs every tween each frame, after `update`, so they cost no Lua time.

```lua
-- Over 0.8 s, out_back (past the end and back): an entity's position, rotation, scale, any
-- component's field ("PointLight.intensity_lm"), its material's ("material.emissive"), or a
-- table's fields.
self:tween(self.door, { rotation = quat.euler(1.6) }, 0.8, { ease = "out_back" })
self:tween(self.lamp, { ["PointLight.intensity_lm"] = 900 }, 0.3, { loops = -1, yoyo = true })
self:tween(self.hud, { alpha = 0 }, 1, { delay = 2, done = function() self.hud_shown = false end })

-- A sequence: `to` after the last step, `join` with it, `at` at a time of its own.
self:sequence({ loops = -1 })
	:to(self.lift, { position = vec3(0, 6, 0) }, 2, { ease = "in_out_cubic" })
	:join(self.lamp, { ["material.emissive_strength"] = 40 }, 2)
	:interval(1)
	:call(function() self:emit("arrived") end)
	:to(self.lift, { position = vec3(0, 0, 0) }, 2)
```

- Options: `ease` (a name, `ease.bezier(x1, y1, x2, y2)` as CSS, `ease.steps(n)`, a curve
  file `"curves/drop"`, or a function), `delay`, `loops` (passes; -1 forever), `yoyo` (back
  and forth), `speed`, `relative` (adds to the value), `from` (starts there),
  `unscaled` (keeps going in slow motion), `paused`, `label` (shown in the editor) and `done`.
- The handle: `:pause()`, `:play()`, `:kill()` (`:kill(true)` jumps to the end first),
  `:restart()`, `:seek(s)`, `:speed(r)`, `:wait()` (in a task), and `.playing`, `.done`,
  `.time`, `.length`, `.progress`. `tween.kill(entity)` stops whatever moves it.
- A newer tween of the same value takes it over: tween a door open while it closes and it
  turns round. Tweens stop with the script that made them and follow its `LocalTimeScale`.
- Eases: `in_`, `out_`, `in_out_` and `out_in_` with `sine`, `quad`, `cubic`, `quart`,
  `quint`, `expo`, `circ`, `back`, `elastic` or `bounce`, plus `linear`, `smooth`, `smoother`
  and `spring`; out_quad when none is given. The Curves tab's Eases view shows them all
  moving. `ease.out_back(x)` is a plain function too.

**Springs** follow a goal that moves (a camera, a drone, a hand reaching for something):

```lua
function Drone:update(dt)
	-- Each call gives it a new goal and keeps its speed. halflife: seconds to close half the
	-- gap; bounce: 0 (none) to 0.9 (wobbly).
	self:spring(self.entity, { position = self.target.position + vec3(0, 2, 0) }, { halflife = 0.3, bounce = 0.4 })
end
```

**Curves** are `.curve` files here (JSON: keys with a time, a value, how the curve leaves it
and its slope), drawn and edited in the editor's **Curves** tab. Keys are smooth without
overshooting by themselves; `"tangent": "user"` or `"break"` gives them slopes of their own.
`curve("curves/door_swing"):at(t)` reads one in code; a tween eases by one; a timeline plays
them. Saving the file (or dragging a key in the editor) changes every script using it at once.

**Timelines** are Unreal's: a few curves played together, with events at times on them,
forward or backward from wherever they are.

```lua
Bridge.timelines = {
	lower = {
		tracks = { swing = "curves/drawbridge", winch = { { 0, 0 }, { 1.9, 1 } } },
		events = { clank = { 0.05, 1.1 }, thud = 1.9 }, -- methods called as it passes them
	},
}

function Bridge:on_lower(v) -- each frame it plays, each track's value
	self.deck.rotation = quat.axis_angle(vec3(1, 0, 0), -1.4 * (1 - v.swing))
end

function Bridge:on_interact()
	local tl = self:timeline("lower")
	if tl.direction > 0 and tl.time > 0 then tl:reverse() else tl:play() end
end
```

- `:play()`, `:play_from_start()`, `:reverse()`, `:reverse_from_end()`, `:stop()`,
  `:seek(s, fire_events)`, `:set_rate(r)`, `:wait()`; `.time`, `.length`, `.playing`,
  `.direction`, `.values`. `on_<name>_done(tl)` runs at either end. A timeline may also have
  `length`, `loop = true`, `autoplay = true` and `rate`.
- Hot reload rebuilds its tracks and keeps where it is. In the editor's Curves tab, select the
  object to see its timelines with their playheads; click a track to edit its curve under the
  playhead while it plays.

## Cutscenes (`.cutscene`)

A cutscene is a file of **tracks** on one timeline, made in the editor's **Sequencer** tab
(Unreal's Sequencer, Unity's Timeline): values of named objects as curves, events sent to
their scripts, and camera cuts. Nothing is spawned for it: its tracks name objects in the
scene, so the same cutscene plays wherever those names are.

```lua
-- Plays it; names are looked up below this script's entity first, then in the whole world.
local cs = cutscene.play("cutscenes/lift", { done = function() self:emit("arrived") end })
cs:pause() cs:play() cs:seek("top") cs:set_rate(2)
cs:skip() -- to the end at once: what it changes ends as it leaves it, its retro events still go out
cs:wait() -- in a task: returns when it ends
```

- A **value track** binds a name and a property: `position`, `rotation` (as `yaw`, `pitch`
  and `roll`, in degrees), `scale`, any component's number (`"PointLight.intensity_lm"`) or
  the material's (`"material.emissive_strength"`). Each axis is a curve with the same keys as
  `.curve` files; axes it doesn't key are left as they are, so an object can be moved up by
  the cutscene and sideways by its own script.
- An **event track** sends messages to a name's script at times (a method of that name runs,
  with the event's `data`); `retro = true` sends one even if a seek or a late start jumps past
  it, so a door the cutscene opens is open after a skip. With no name, events go to the
  player's own script.
- The **camera cuts** track switches between cameras in the scene (`blend` seconds to ease
  from the last one). While it plays, its own camera shows the shot (with black bars to the
  file's `aspect`), blending in from the game's camera over `blend_in` and back over
  `blend_out`.
- When it ends, everything keeps the value it was left at; `finished = "restore"` on a track,
  or `restore = true` when playing, puts things back as they were.
- Options: `at` (the calling script's entity unless given), `bind` (`{ Hero = entity }`:
  a name played by an entity of your choosing), `rate`, `loop`, `from` (seconds or a mark's
  name), `to`, `restore`, `cameras = false` (leave the game's camera alone), `unscaled`
  (keeps going in slow motion), `done`. The handle's fields: `.playing`, `.done`, `.time`, `.length`, `.missing` (names it
  couldn't find). `cutscene.stop_all()` stops every one.
- A `CutscenePlayer` component plays one with no script at all (`autoplay`, `loop`, `rate`,
  `restore`, `cameras`), as Unreal's Level Sequence Actor does.

In the **Sequencer**, each object is a group of rows with a diamond at each key; click the
arrow on a track to unfold its axes. Drag the ruler to scrub: the objects are posed as they
would be then, their paths are drawn through the scene view, and the shot's camera shows in
its corner. The pose is put back before Play and before the scene is saved, so a preview
never ends up in the scene. S keys the selection's position and rotation at the playhead;
with ⏺ Auto key on, moving a bound object keys only the axes that changed. ➕ Track adds
tracks for the selection; double-click an axis to edit its curve in the Curves tab. Drag keys
to retime them (snapped to frames), box select across rows, Delete removes them; each change
is saved at once and is one undo step. While the game plays, the playhead follows the
cutscene and its camera shows in the corner.

## Story: conversations (`.yarn`), facts and quests (`.quest`)

Conversations are written in **Yarn Spinner**'s language, in `.yarn` files under
`dialogue/`; each compiles to Luau line for line, so a mistake is reported at its `.yarn`
line. A file is **nodes**: headers (`title: Start`), `---`, the body, `===`.

```
title: Start
when: once
---
<<bow>>
Keeper: Ah. A traveller. {$runes_lit} of three runes are lit.
-> Who sealed it?
    <<jump Lore>>
-> Can it be opened? <<if quest_state("sealed_bridge") == "inactive">>
    <<quest start sealed_bridge>>
-> Goodbye.
===
```

- **Lines** are `Speaker: text`, with `{expressions}` in them and `#tags` after. **Options**
  are `->` lines, their replies indented under them; `<<if ...>>` after one hides it.
- `$name` is a **fact**: the story's shared memory, `facts.name` in any script. Facts are
  part of the scene's state (the editor's Stop puts back the scene's).
  `<<set $x to 3>>`, `<<declare $x = 3>>` (its starting value), `<<if>>`, `<<elseif>>`,
  `<<else>>`, `<<endif>>`.
- `<<jump Node>>` goes on there; `<<detour Node>>` runs it and comes back (`<<return>>`
  comes back early); `<<stop>>` ends the conversation; `<<wait 2>>` hides the screen for two
  seconds.
- `<<once>> ... <<else>> ... <<endonce>>`: the first time only. `=>` lines are a **line
  group**: one of them is said, the most specific one whose `<<if>>` holds, ties going to the
  one said least.
- **Node groups**: nodes with the same title and `when:` headers (`when: $seal_opened`,
  `when: once`, `when: always`). Jumping to the title runs the one whose conditions test the
  most and hold (Valve's dynamic dialog, Yarn Spinner 3's saliency), so a character answers
  by what has happened without a chain of ifs.
- Functions: `visited("Node")`, `visited_count("Node")`, `random()`, `random_range(a, b)`,
  `dice(6)`, `round`, `floor`, `ceil`, `quest_state(id)`, `quest_active(id)`,
  `quest_done(id)`, `quest_stage(id)`, `quest_reached(id, stage)`, `near("Name", meters)`
  (the player within that many meters of the entity, 3 unless given); add your own with
  `dialogue.functions.name = function(...) end`.
- **Commands**: `<<cutscene cutscenes/courtyard>>` plays one and waits for it,
  `<<quest start id>>` (`complete`, `fail`, and `<<quest stage id name>>` to put it in a
  stage), `<<emit signal>>` (the starting script emits
  it), `<<hide>>`; then `dialogue.commands.name`; then a method of the script that started
  the conversation (`<<bow>>` runs `Keeper:bow()`). A command that returns a function holds
  the conversation until that function returns true.

```lua
-- In a script: the conversation shows in the UI's conversation screen.
self.talk = dialogue.start("dialogue/keeper", "Start", {
    speakers = { Keeper = { title = "Keeper of the rune seal", portrait = "portrait:merchant" } },
})
-- The handle: .done .node .line .speaker .options .waiting .taken .error, :choose(i), :stop()
facts.runes_lit = 2           -- read in dialogue as $runes_lit
quests.start("sealed_bridge") -- quests.complete / quests.fail / quests.state
quests.stage("dawn_parley")   -- the stage it is in; quests.set_stage(id, stage) moves it
```

With no conversation screen (a test, or the editor without the UI module) a conversation
runs **headless**: lines go to the log and options wait for `handle:choose(i)`.

### Choices made by walking: spots

An option set can be answered by **where the player walks** instead of a menu (as in
Oxenfree, Pendragon and Detroit: Become Human): tag each option with the spot it is picked at.

```
Captain: Who speaks for the company? Step up, or hold your place.
<<spots 12>>
-> Hold your place in the rank #spot:rank #fallback
-> Step past him and take the front #spot:forward
-> Lean in and whisper him an idea #spot:ear
-> Slip behind him, a hand on your knife #spot:behind
```

- A **spot** is an entity with a `StorySpot` component (`name`, `radius_m`), placed in the
  scene; often a child of the speaker, so "at the captain's ear" moves with him. Of several
  spots with one name, the nearest is used.
- While the choice is open the player keeps walking: a ring glows at each spot with its option
  over it and the question over the speaker, the view blends up to one from above (keeping the
  camera's heading, so up still walks up the screen) and the world slows while the player keeps
  full speed. Standing in a ring for 0.7 s (it fills meanwhile) or pressing E there picks it.
  A spot the player already stands in when the choice opens counts once they step out and back.
- `<<spots 12>>` gives 12 seconds, after which the `#fallback` option is taken (else the
  nearest spot's); `<<spots 12 0.5>>` slows the world to half instead of 0.35, `1` not at all.
  Tags come after an option's condition: `-> Go <<if $brave>> #spot:front`.
- `standing_at("rank")` in the conversation tells whether the player stands in that spot
  (`Captain: Out of the line already? <<if not standing_at("rank")>>`).
- The speaker's script can react as the player comes close: `on_spot_near(name)` runs when they
  step into a spot, and the text it returns is the speaker's new line over their head.
- `dialogue.start(path, node, { chooser = recruit })` lets someone else walk (an entity, or its
  name); the player's body (the `Interactor`) otherwise. `story.choose` still picks directly.

In the Story tab each option walked to shows its spot on its card (red when the scene has no
spot of that name), and **Walked to** draws the choice from above: the speaker, the people round
them, the player and each spot, to drag where it belongs (one undo step), with buttons to place a
missing spot and to look down on it all in the scene view. The scene view draws each spot as a
dashed ring with its name; while the game plays, the open choice shows there as in the game, and
the corner preview looks through the game's view from above. The captain at the courtyard's gate
(`examples/captain.luau`, `dialogue/muster.yarn`) is the example.

### Skill checks

An option can be a **skill check** (Disco Elysium's and Baldur's Gate 3's): picking it rolls,
and `passed()` in the reply says how it went.

```
<<if $read_orders>>
    <<bonus persuade 2 "You read the parley orders">>
<<endif>>
-> Step past him and take the front #check:nerve:9 #red
    <<jump Forward>>
-> Lean in and whisper him an idea #check:persuade:8
    <<if passed()>>
        Captain: ...Clever. Quietly now.
    <<else>>
        Captain: Not now, recruit.
    <<endif>>
```

- `#check:skill:difficulty`: 2d6 plus the chooser's skill and the bonuses, against the
  difficulty; double six always passes, double one always fails. The option shows its odds
  ("PERSUADE 8 · 83%"), counted exactly over every way the dice fall.
- The skill is the fact `$skill_persuade` (`<<declare $skill_persuade = 1>>`), or a game's own
  stats: `dialogue.checks.skill = function(name, chooser) return ... end`.
- Bonuses, each shown with why: `<<bonus persuade 2 "why">>` (or `all`) for the next options;
  `dialogue.checks.bonuses = function(skill, chooser) return { { 2, "Watch colours" } } end`;
  the speaker's regard for the player (fact `$regard_captain` for Captain); and luck, +1 for
  each check failed in a row.
- A failed check (white) is shut until the skill is higher; a **red** check (`#red`) rolls
  once, ever. Both are remembered with the facts. `#each` keeps them for each person whose
  conversation it is (a lie told to one villager can still be told to the next). `#doubt`
  (case.rs) shakes a witness's account: +2 if they stood more than 15 m off, +2 if the light
  was under 15 lux (the Rule of 15), shown as "31 m off" and "9 lux". `#hearsay`
  (rumour.rs) talks one out of what they heard: +1 for each telling past the first between
  them and where it started ("Third-hand talk", at most +3), +2 if the player has traced it to
  a teller who spoke from spite ("Gerda Lowe spoke from spite").
- `dialogue.settings({ dice = "d20", difficulty = "easy", luck = false })` (or the Story tab's
  Checks row, or the `story.settings` API): a d20 with natural 20 and 1 instead, easy or hard
  (−2 or +2 on every difficulty), no luck.
- In a choice made by walking the roll shows over the ring for a moment before the reply. With
  the UI's conversation screen, the screen rolls (its choices carry the odds).
- Tests decide a check: `dialogue.checks.next = true`, `handle:choose(2, true)`, or
  `story.choose {index, pass}`; the handle has `.passed` and `.roll`.

### Barks and people watching

While the player walks to choose, the people round them react:

- `<<watch Soldier*>>` before the options: they turn their heads (then their bodies, past 45°)
  to follow the chooser and look back once it's over. The speaker always watches;
  `<<watch none>>` turns it off. A trailing `*` matches the start of a name. Each turns its
  child named `Head` (and `Body`, else itself), and its eyes when it has a face.
- `<<barks Murmur>>` before the options: the node group `Murmur` is said as **barks** (lines
  in a bubble over each speaker's head, while play goes on) when something happens: `moment()`
  is `"out"` (the chooser left where they stood), `"near"` (stepped into a spot; ask
  `standing_at("ear")`) or `"hurry"` (three seconds left). The node whose `when:` fits best is
  said, one at a time.
- `<<bark Laugh>>` says a node as barks anywhere in a conversation; `dialogue.bark(path, node,
  { owner = self.entity })` from a script. A bark has no options.

A **quest** is a `.quest` file under `quests/`: JSON with a title, a giver and its
**objectives**, each a condition on the facts (`"done_when": "$seal_opened"`, or
`"progress": "$runes_lit", "count": 3`), plus `start_when`, `fail_when`, `rewards` and
`on_done` (facts it sets when it completes). Nobody has to tell a quest it moved on: it
checks its conditions as the facts change, completes when its objectives are done, and the
journal and the HUD's tracker follow it.

### Quest stages: quests that branch

A quest that goes different ways has **stages** instead (Skyrim's stages, The Witcher 3's
quest graph), each with its journal line, its objectives and where it goes next:

```json
{ "id": "dawn_parley", "title": "Who Speaks at Dawn", "start": "muster",
  "stages": [
    { "id": "muster", "log": "The captain asked who speaks at the parley.",
      "objectives": [{ "text": "Answer the captain", "at": "Captain" }],
      "next": [
        { "to": ["terms", "ground"], "when": "$spoke_up == true" },
        { "to": "rank", "when": "$spoke_up == false" } ] },
    { "id": "terms", "objectives": [{ "text": "Ask the keeper the old terms", "reach": "Keeper" }],
      "next": [{ "to": "speak" }] },
    { "id": "ground", "objectives": [{ "text": "Walk the drawbridge", "reach": "Drawbridge", "radius": 4 }],
      "next": [{ "to": "speak" }] },
    { "id": "speak", "after": ["terms", "ground"], "set": { "ready": true },
      "objectives": [{ "text": "Lower the drawbridge", "done_when": "$bridge_down" }] },
    { "id": "rank", "complete": true, "log": "The captain speaks for us." } ] }
```

- **next**: the stage's exits, in order. One with `when` is taken as soon as its condition
  holds, objectives done or not; the first that holds wins. One without `when` is taken once
  the stage's objectives are done (an objective with no condition only describes the stage).
  `to` names one stage or several, which all start: a fork.
- **after**: the stage starts only once all of these are done: a join, for the forks above.
- A stage with no exits completes the quest once its objectives are done; `"complete": true`
  or `"fail": true` ends it as soon as it starts. `set` sets facts as it starts; `cutscene`
  plays one as it starts (`"cutscenes/courtyard"`, or `{"path": ..., "at": "Entity"}` to play
  it from that entity); `log` is the journal's summary from then on (the journal lists the
  stages it went through, done, then the ones it is in).
- An objective's **at** (an entity's name, a list of them, or `[x, y, z]`) puts a quest marker
  over that place while it is to be done; **reach** is "go there": done once the player
  stands within `radius` meters of that entity (3 unless given), also marked. The markers are
  the UI's (`hud.marker`), held at the screen's edge when the place is off to the side.
- By hand: `quests.set_stage(id, stage)`, `<<quest stage id name>>` or the API's
  `story.quests {id, stage}` (Skyrim's `setstage`, for testing).

`quests/dawn_parley.quest` is the captain's: the muster (`dialogue/muster.yarn`) starts it, and
where you walked picks its branch.

In the editor's **Story** tab, a `.yarn` file is a map of its nodes (arrows for jumps,
detours and each option; drag a card to place it, kept in its `position:` header;
double-click to edit its text). While the game plays, the node a conversation is in glows,
the ones it went through are tinted, its lines and options are beside the map (click one to
pick it), and ▶ Talk plays the selected node a line at a time. The facts are listed and can
be changed there, and the quests started, completed or failed. A `.quest` file of stages is a
map of them too (its exits arrows, orange when a condition takes them; 📍 for each marked
place): live, the stages it is in glow and the way it came is tinted, and ⏭ Go to stage puts it
in the selected one. Its marked places show as gold diamonds in the scene view, as the game's
markers do. A check shows its odds on its
card and, once offered, what makes them (the skill, each bonus and why, the luck), with each
roll in the transcript; **Checks** sets the dice, the difficulty and the luck. The Scripts tab colors
`.yarn` files and marks their mistakes as it does Luau's.

### Radiant jobs: roles, story events and pools

A quest can be a job that comes back, filled anew each time from what the world has
(Skyrim's radiant quests and its Story Manager). `quests/wolf_bounty.quest`:

```json
{ "id": "wolf_bounty", "title": "Bounty: the wolves at {den}", "giver": "{giver}",
  "pool": "courtyard_board", "repeat": { "after_hours": 24 },
  "start_on": { "event": "use", "when": "event(\"target\") == \"Notice board\"" },
  "roles": [
    { "id": "giver", "tag": "innkeeper" },
    { "id": "den", "place": { "kind": "den" }, "fresh": true, "pick": "random" } ],
  "stages": [
    { "id": "hunt", "objectives": [{ "text": "Kill the wolves at {den}", "count": 3, "at": "@den",
        "on": { "event": "kill", "when": "event(\"place\") == role(\"den\")" } }],
      "next": [{ "to": "collect" }] }, ... ] }
```

- **roles** are filled in order when it starts, and it doesn't start while one can't be
  (`optional` ones may stay empty). Who: `name` (a glob, `"Guard*"`), `with` (components and
  fields: `{"Merchant": true, "Trainer.rank": 2}`), `tag` (their `Talk` tags), `in` (a place),
  `near` (`"player"` or another role, within `radius`), `event` (a field of the event that
  started it: `"target"`), `one_of` a list (of names, only those in the world); `place` picks
  a place instead (`{kind, id, keywords, region, visited}`). A role an objective goes to
  (`"@recipient"`) must be someone or somewhere in the world, or the quest waits. `pick` is closest (the default), random, first or farthest;
  `fresh` skips what the last run had; `dead` allows the dead; a role is reserved while its
  quest runs, so two quests don't share a giver. Texts say `{den}` (a place's name, an entity's
  name); conditions say `role("den")`, objectives `"@den"`; dialogue says
  `quest_role("wolf_bounty", "den")` and `quest_role_text(...)`, scripts `quests.role(...)`.
- **Story events** are what quests start from (`start_on`) and count (an objective's `on`,
  each event adding its `amount` until `count`). Scripting sends `kill` (engine_world's
  `Died`, at the place the victim fell), `use` (what was pressed), `enter` and `leave` (places
  and rooms), `talk`, `check`, `quest_done` and `quest_failed`; the RPG sends `take`, `crime`,
  `buy`, `sell`, `learn`, `skill_up`, `level_up`; scripts `quests.event("craft", { item =
  "iron_sword" })`, dialogue `<<event craft item iron_sword>>`, anything `story.event`. In a
  condition `event("target")` reads the event (`event()` its kind).
- **pool**: of the quests in one pool an event could start, only one does, the one run least
  (then least lately), and none while one of the pool runs: the notice board offers the
  wolves, then the letter, then the wolves.
  `priority` orders quests an event could start; `chance` (on `start_on`) starts it only
  sometimes. **repeat**: inactive again `after_hours` game hours after it ends, its roles and
  facts fresh (`times` caps the runs).
- **Places** are `places/*.places` files (a list, or `{"places": [...]}`; `//` lines are
  comments): `{id, name, kind, keywords, region, at, radius}`, `at` an entity's name or
  `[x, y, z]`. The rooms of interiors (engine_world's `Indoors`) are places too, by name.
  `visited_place("old_well")`, `inside("kennel_yard")`; `hours()` and `hour()` are the clock.
- With `story.settings {map: {planet, lon, lat}}`, marked objectives are also points on the
  map (the UI's tracker follows them) and the map follows the player.

### Talking to people: greetings, topics and services

Anyone with a **`Talk`** component can be talked to (E, its `verb`). With no file of its own it
talks from `dialogue/shared/talk.yarn`: `<<talk>>` says the best **Greeting** (a node group
across this file and every file of `dialogue/shared/`, the one whose `when:` tests the most;
the least said on a tie), then lists the **topics** (every node with a `topic:` header whose
`when:` holds) until Goodbye, back to the list after each. A service is one more node:

```yarn
title: Rent
topic: I need a room for the night. (10 chits)
when: speaker_tag("innkeeper")
---
<<rent_room 10>>
<<if ok()>>
    _: Upstairs, second door.
<<else>>
    _: Ten chits, friend. {why()}
<<endif>>
===
```

`_:` lines are said by whoever you are talking to. `speaker_is("Ost*")`, `speaker_has
("Merchant")` (a component), `speaker_field("Trainer.rank")` and `speaker_tag("innkeeper")`
test them. The RPG's state is facts: `$skill_persuasion`, `$level`, `$chits`, `$attr_presence`,
`$perk_...` (`rpg.facts`, kept up to date). Its services are commands: `<<trade>>` (the trade
screen; the conversation waits until it closes), `<<train>>` (or `<<train persuasion>>`),
`<<rent_room 10>>`, `<<pay 20>>`, `<<give wolf_pelt 2>>`, `<<take wolf_pelt 3>>`; `ok()` is
whether the last one worked. With the RPG there, skill checks (`#check:persuasion:40`) are
its checks: the dice setting `auto` uses `rpg.check`'s chance (skill, attribute, the
listener's opinion `$opinion_<name>`) against a difficulty of 0..100, and a roll teaches the
skill (`rpg.use_skill`).

### The console, and quests that play themselves

`story.console` (the editor's Story tab has it in Play; scripts `quests.console(line)`) is
Skyrim's: `sqo` (running quests and their stages), `sqs id`, `getstage id`, `setstage id
stage`, `startquest id`, `completequest id`, `failquest id`, `resetquest id`,
`setobjectivecompleted id n`, `movetoqt id` (the player to the quest's target), `roles id`,
`set name value`, `get name`, `facts`, `event kind key value ...`, `wait hours`, `places`,
`visit place`, `talk name`, `events`, `play id`, `live id [way] [speed]` (`live` says how it
goes, `live stop`); and for talk, `walk file [node]`, `lines [file]`, `taglines [file]` and
`loose` (below).

**`story.play {quest}`** (⏵ Play every path in the editor) plays a quest through every way it
can go, as a player would: at each stage it takes each exit in turn, making its condition true
(setting the facts it tests, walking the player to what `near` wants, sending the events an
objective counts, finishing the quests it waits for), and puts the story back between ways. It
reports each path to an end and the problems: stages no path reaches, exits that hold before
anything happened (an unset fact equals false), conditions it can't make true, roles nothing
fits. A test can assert `unreached` and `problems` are empty.

**`story.live {quest, way: n | moves: [labels], speed: 1, restart: true}`** (▶ Live beside
each way under ⏵ Play every path; `live` in the console) plays one of those ways in the game,
the way a player would, as The Division's test bots do: the player walks (its `MoveIntent`, so
the movement module carries it; a glide in a game without one), talks to whoever sets the fact
a move needs (the walker below picks the options that set it, skill checks the way the move
wants), uses props, walks over when a scene asks (`<<wait_near player ...>>`), watches a scene
play out rather than walking off, and waits for people to die in theirs. Someone to be killed
in a world with no fight dies at once (a stand-in, noted). After each move the quest must have
moved on; when it doesn't, the run stops and says whose fault it was: the **story**'s (the move
isn't open, or nothing moves the quest on), the **world**'s or the **player**'s (a step took too
long; the player is put where it was going when stuck or far, and that is noted as a cut).
`{}` returns how it goes (the moves, what it is doing, its log, the failure); `{stop: true}`
stops it. The Story tab shows it as it plays: the way move by move, what it is doing, the log,
■ Stop and 1×/2×/4×.

The story's state (facts, quests with their roles and progress, places, the clock) is one
entry of the save game (engine_world's saves); a load ends the conversations that were going.

### Stages that change the world: `do`

A stage's `do` list runs as the stage begins (Skyrim's stage fragments, as data):

```json
{ "id": "courier",
  "do": [
    { "remove": "Grey coat*" },
    { "spawn": "Kit Fenn", "at": "tavern.door", "person": "kit_fenn" },
    { "scene": "dialogue/valley/courier", "node": "Arrives", "owner": "Kit Fenn", "actors": ["Kit Fenn"] }
  ] }
```

A role nothing fitted when the quest started (an `optional` one) is filled as soon as
something fits, so a stage that spawns the innkeeper its `@innkeeper` role asks for can use the
role in its next steps.

`spawn` brings someone in at a place, a role or a position (`count` makes "Name 1", "Name 2";
`tags` and `talk` make them talkable; `script` gives them one; `unless_tag` skips it when
someone with that tag is there). It asks the RPG (`person`: `rpg.spawn_person`) or any `api`
(`npc.spawn_animal`) and stands in with a bare entity in a game without them. `script` puts a
prop script on a placed prop, `remove` takes people out (`*` matches), `move`, `start` (a
quest), `event`, `wait_until` (an hour), `give` (an item), `api` (any call; noted as a stand-in
where the game lacks it) and `scene`. What a stage brings in stays: it is saved, comes back after
a load (but the dead), and the Story tab's **Stage steps** list shows each step and each
stand-in used.

`errand` gives people one of NPC AI's errands for as long as the quest is in the stage, the way
Skyrim puts an AI package on a quest alias:

```json
{ "errand": "search", "who": "Grey coat*", "rooms": ["tavern.rooms", "tavern.common"], "name": "wardens.search" }
{ "errand": "ask", "who": "Grey coat 1", "name": "wardens.ask" }
{ "errand": "follow", "who": "@warden", "gap": 14, "keep": true, "name": "wardens.follow" }
{ "errand": "go_to", "who": "@innkeeper", "at": "tavern.kitchen", "run": true }
```

`who` is a name, `Prefix*` or `@role`; `whom` who it is about (the player when left out). NPC
AI says what happened as story events with the errand's `name` as their item (`arrive`, `ask`,
`found`, `searched`, `lost`), so a stage waits with `happened("searched", "wardens.search")`. A
`go_to` or an `ask` ends once there; the rest last while the quest is in the stage (`keep`: until
it ends; `until`: until it reaches that stage). Errands are saved with the story. They go
through `npc.errand` when the game has it, else NPC AI's `Errand` and `Resident` by name; in a
world without NPC AI they are stand-ins (a walk over is taken as done at once). `story.live`
plays a hide as a player would: in the cellar until the search is over.

Places can be rooms: a place whose id is a room's name (`tavern.cellar`) is that room once the
game builds it; until then its `at`, `radius` and `height`. Conditions: `inside("tavern.cellar")`,
`at_place("Cellar rat", "tavern.coal_store")`, `dead("Kit Fenn")`, `alive(name)`,
`count_dead("Sheepfold wolf*")`, `count_alive(...)`, and `happened(kind, who)`: whether a story
event of that kind has happened by, to or at them (`happened("surrender", "Old Sorrel")` from
the NPC module, `happened("room_flashover", "tavern.common")` from the Fire module; kept in the
save, and the planner sends the event to reach it).

### Scenes: conversations said in the world

A scene is a `.yarn` node said while the player walks about (Skyrim's scenes, Valve's
choreography): a stage's `{"scene": ...}`, `dialogue.scene(path, node, {owner, actors,
earshot})` in Luau, or `story.scene {path, node, owner}`. Each line is said over its speaker's
head, the next when it is done; the camera stays the player's. A line waits while the player is
farther than `earshot` (14 m) from its speaker. Options show on the conversation screen, or as
places to walk to with `#spot:`. Stage directions:

```yarn
<<walk "Kit Fenn" "tavern.hearth" wait>>   // or <<run ...>>: the NPC module walks them, else a glide
<<face "Kit Fenn" player>>
<<camera "Kit Fenn">>                         // the conversation camera on Kit and the player
<<camera off>>                                // (anim.talk_camera; the scene's end lets go too)
<<pose "Kit Fenn" slumped>>                  // the animation module's anim.pose
<<wait_near player "Kit Fenn" 2.5>>           // holds until the player is there (the scene
                                              // asks the player over: a live run goes)
<<door "Cellar trap door" open>>              // or shut, lock, unlock: game.door, else noted
<<wait_for case_taken>>                       // holds until a fact is true
<<wait_event room_on_fire "tavern.common" 4>>  // until that happened (happened()), at most 4 s
<<die "Kit Fenn">>                            // rpg.kill, else the story marks him dead
<<ignite tavern.common 5>>                    // fire.ignite
```

The conversation screen turns the conversation camera on by itself (onto whoever you talk
with) and off when the talk ends; a scene leaves the camera to the player unless it says
`<<camera>>`.

An actor in `actors` who dies before the scene is done ends it, and node `<Start>_Interrupted`
is said instead when the file has one.

Every line said (conversations, barks, scenes) goes out as engine_world's `SpokenLine`: by its
speaker's entity, to the player, with a mood from its tags (`#whisper`, `#shout`, `#pained`,
`#sad`...) and the id `<file>:<node>:<#line: tag, else L<line>>`, so faces move, voices play
and subtitles show wherever those modules are.

### Lines for voices and translation: ids, statuses, the table

Every line, option and line-group item carries a stable id, its `#line:` tag (Yarn Spinner's):

```yarn
#status:stand_in
title: Arrives
---
// Barely a breath now.
Kit Fenn: Take this to Ivo Tarrant, at the Charter House. #whisper #status:written #line:981d9371
```

**`story.tag_lines {file?}`** (🏷 Give lines ids in the Story tab's Lines view; `taglines` in
the console) writes an id on every line that has none: 8 hex digits, unique in the project. An
id never changes once written, whatever happens to the text, so a voice recorded for it
(`voices/<file>/<node>/<id>.ogg`, Audio's) and its translations stay with the line. The same id
twice is a problem the file shows.

How far a line's writing is: `#status:` `stand_in` (a placeholder), `draft`, `written`,
`final` (locked for recording) or `rework`, on the line, else among its node's `tags:`, else a
file tag above the first node (`#status:stand_in`). A `//` comment right above a line is its
note for the actor or the translator.

**`story.lines {file?, speaker?, status?, csv?, since?}`** (📋 Lines in the Story tab) is the
table: each line's id, speaker (`_` is whoever you talk to, `player` an option), text, mood,
status, file, node and a `lock` (a hash of its text). `csv: "dialogue/lines.csv"` writes it
for a recording script or a translation tool; `since: "dialogue/lines.csv"` compares with one
written before and lists the lines whose text changed since (their voice is out of date), the
new ones and the ones gone.

### Walking every way through a conversation

**`story.walk {path, node, owner?, facts?, max_paths: 256}`** (🔀 Walk every way in the Story
tab; `walk` in the console) plays a conversation again and again from the same facts, as
Inkle's Ink-Tester does: each option in turn, each skill check both passing and failing, a
topic list asked round until it comes back to where it was, with nothing shown, said or done
in the world (commands are noted; `<<give>>` and `<<take>>` change `has_<item>`). It returns
every way through (what was picked, where it ended, the facts it set, the commands it met) and
the lines no way reached: in the Story tab they turn red on their cards. The node walked starts
even when its `when:` doesn't hold now; `facts` sets some for the walk. The facts are put back.

### Loose ends: the files checked against each other

**`story.loose_ends`** (⚠ Loose ends in the Story tab; `loose` in the console) reads every
`.yarn`, `.quest`, `.luau` and `.places` file and lists, as errors, a fact a quest or a
conversation waits for that nothing sets (a `<<set>>`, a script's `facts.name = `, a stage's
`set`, `on_done`, a `give`; a `<<declare>>` or a quest's `facts` is only a starting value), a
scene or a talk in a file or node that isn't there, and a place, role, quest or script named
that isn't; and as notes a fact set that nothing reads and a node nothing starts. The game's
own facts (`rpg.facts`: `skill_*`, `has_*`...) count as set. A fact the game is to set goes in
the quest's `from_game` (`{"bout_1_won": "the arena, when a fighter yields"}`) or a Yarn file
tag (`#from_game:read_orders`): it is listed as an ask, not an error.

## In the editor's view: `construct`, gizmos and handles

A script can show in the editor before anyone presses Play, as Unreal's construction script and
Unity's gizmos do:

```lua
Turret.props = {
	range = 6, -- how near someone must come @range 1 20 @unit m @handle
}

-- Builds the turret's parts: in the editor (again whenever a prop changes) and in the game
-- before start.
function Turret:construct()
	self.head = self.entity:spawn({ name = "Head", components = { ... } })
end

-- Drawn while gizmos show (Show menu, "Script gizmos"), in the entity's own space.
function Turret:draw_gizmos()
	draw.circle(vec3.zero, self.props.range, { color = "orange", normal = vec3.up })
end

-- Drawn only while the entity is selected.
function Turret:draw_gizmos_selected()
	draw.arrow(vec3(0, 1.2, 0), vec3(0, 1.2, 0) + vec3.forward * self.props.range, "red")
end
```

- `construct()` builds the parts an entity's look depends on. In the editor it runs on its own
  copy of the script (no `start`, no `update`), and runs again when the file is saved or a prop
  changes, so dragging a prop's slider or handle rebuilds the parts at once. What it spawns is
  marked as built (`Constructed`): never saved with the scene, removed before it is built
  again, and clicking a part selects its owner. In the game it runs just before `start`, so
  `start` can use what it built. Keep it to building: timers, messages and prints from it are
  dropped in the editor.
- `draw_gizmos()` runs every frame while gizmos show, in the editor and in the game, and
  `draw_gizmos_selected()` while the entity is selected in the editor (Unity's `OnDrawGizmos`
  and `OnDrawGizmosSelected`). Both start in the entity's own space: `vec3.zero` is the entity,
  and the shapes move, turn and scale with it. They show in the scene view, not in the Game
  view. `script.gizmos({ show = true, selected = { "Turret" } })` turns them on from code or
  the console.
- `@handle` on a prop puts a handle for it in the scene view, where it is (Unreal's "Show 3D
  Widget", Unity's `Handles`): a `vec3` prop is a point to drag (on the ground; Shift drags it
  up and down), a number with `@handle` is a radius drawn as a ring, and `@handle x` (or `y`,
  `z`) a distance along that axis. Ctrl snaps to the prop's step. The value changes while you
  drag (and `construct` rebuilds); releasing it is one undo step, and Escape puts it back.
  Points are in the entity's own space.

`draw` works in any hook, in the editor and the game (Unreal's DrawDebug functions). A shape
lasts this frame unless `seconds` says longer, and its last value is a color (a name such as
`"orange"`, a `vec3`, or `{r, g, b, a}`) or a table of options:

| Call | Draws |
| --- | --- |
| `draw.line(a, b)`, `draw.ray(from, dir)`, `draw.arrow(from, to)` | a line, a ray, an arrow |
| `draw.sphere(at, radius)`, `draw.box(at, size)` | a wire sphere, a box (`rotation`) |
| `draw.circle(at, radius)`, `draw.arc(at, radius, from, angle)` | a ring round `normal`, part of one |
| `draw.cone(apex, dir, half_angle)` | a cone `dir` long (a turret's view) |
| `draw.capsule(a, b, radius)`, `draw.cylinder(a, b, radius)` | a capsule or cylinder from a to b |
| `draw.point(at)`, `draw.path(points)`, `draw.axes(at, rotation?, size?)` | a cross (`size`), lines through points (`closed`), red-green-blue axes |
| `draw.space(entity?)` | what follows is in that entity's space (none: the world's) |

Options: `color`, `alpha`, `seconds` (up to 600, real time, so they count while paused),
`on_top` (seen through walls), `normal` (circles and arcs), `rotation` (boxes), `closed`
(paths) and `size` (points). `examples/patrol.luau` uses all three: its route is three
`@handle` points, its drone is built by `construct`, and its gizmos draw the loop.

## Tool buttons and tool scripts

Scripts can also be tools for whoever builds the level, as Unity's `[ContextMenu]` and
`[MenuItem]`, Unreal's Call In Editor functions and Godot's `@export_tool_button` and
EditorScript are:

```lua
-- Makes the stones scene objects of their own, saved with the scene. @button Bake
function Scatter:bake()
	for i, stone in stones(self.props) do
		self.entity:spawn(spec(i, stone))
	end
	self.props.baked = true
end
```

- `@button [Label]` in the comment above a method puts a button for it in the entity's Details
  panel (the rest of the comment is its tooltip; without a label the button is the method's
  name in words). It works before Play: it runs on the script's editor copy, the one
  `construct` builds from. What it sets in `self.props` is kept in the entity's props, and
  what it spawns becomes part of the scene (saved with it, listed in the Scene panel); parts
  `construct` builds stay the script's own. While playing, the button runs on the running
  script.
- A file in `tools/` that returns a table with `run(selection)` (and a `title`) is a tool: the
  Scripts tab's **Tools** menu lists them and runs one on the selected objects (the comment at
  the top of the file is its tooltip). `tools/line_up.luau` and `tools/vary.luau` are two.
- Whatever a button or a tool changes in the scene (moved, made, removed, renamed, a
  component set) is one step that Ctrl+Z undoes and Ctrl+Y redoes, with its name in History.
- Buttons and tools run at once and must not wait: in the editor, timers, messages and
  listeners they start are dropped. From code or the console: `script.tool {entity, method}`
  or `script.tool {file, selection}`; `script.tools {}` lists the tool files.

`examples/scatter.luau` scatters stones round its entity as you tune it, and its buttons
bake the scatter into scene objects, reseed it or clear it.

## Visual scripts (`.graph`)

A `.graph` file is a script drawn as nodes and wires, for people who would rather not write
code. Put it on an entity like a Luau file (`Script { path: "examples/pulse.graph" }`): the
engine compiles it to Luau and runs that, so hot reload, errors, the profiler and the debugger
work the same. Edit graphs in the editor's **Graphs** tab:

- Right-click (or Space) for the node search; drag from a pin into empty space to search only
  for nodes that can take that wire. Events are red, execution wires white, data wires colored
  by type.
- Variables (the script's own state) and props (settings each entity can override) are listed
  on the left; Get and Set put their nodes on the canvas.
- **Signals** and **Events** are listed there too, as Unreal's event dispatchers and custom
  events. A signal (its values typed as `count: number, by: Entity`) is fired by an **Emit**
  node and wired per object in the Details panel like a Luau script's. An event is a node of
  its own with its values as outputs: what a wired signal, a **Bind signal to** node (another
  object's signal, from now on or once), a **Call** node or a message of its name runs.
- Mistakes show before you run: on the node, in Problems, and on the line of the Luau panel,
  which shows the code the graph runs as. A graph with mistakes doesn't load; the old one keeps
  running. Luau's type checker reads the code too, and its errors (a value of the wrong type
  into a call, say) show on the node they come from.
- While playing, the nodes that run light up, pulses run along their execution wires and every
  data wire shows its value. Ctrl+S hot reloads the graph in the running game.
- **States** (in the toolbar) shows the graph's state machine instead of its nodes: add states,
  drag an arrow from one to another, and set its event, timer or condition in the sidebar; each
  state gets Enter, Update and Exit nodes, and **Go to** and **In?** nodes for the graph. It runs
  as a Luau script's `states` table does, and lights up the same while playing.
- **Construct**, **Draw gizmos** and **Draw gizmos (selected)** are events too (see "In the
  editor's view"), and the **Draw** nodes (line, arrow, sphere, circle, box) draw after them
  or after Update. A **Button** event is a tool button in the Details panel with its label
  (see "Tool buttons and tool scripts").
- **To script** writes the graph's Luau as a `.luau` file, for when a graph outgrows nodes.

The file is JSON text with one node or wire per line, so changes diff and merge in git like
code. Every engine function is a node (`fire.ignite`, `weather.set`, ...), and every
component has Get and Set nodes.

## Tests (`*.test.luau`)

A test file says what your scripts should do, and the engine checks it in the running game. It
reads like Jest (or Roblox's Jest Lua and TestEZ): `describe` groups tests, `it` is one test,
`expect` checks a value.

```lua
describe("Lamp", function()
	it("goes out when pressed", function(t)
		local lamp = t:spawn({ name = "Test lamp", components = {
			Transform = {}, PointLight = {}, MeshRenderer = {},
			Script = { path = "examples/lamp.luau" } } })
		t:press(lamp)                         -- E, as the player
		expect(lamp.script.lit).to_be(false)  -- its script's own state
	end)
end)
```

- Each test runs as a task in the game, one after another, so it can wait like gameplay does:
  `t:wait(seconds)`, `t:frames(n)`, `t:wait_until(check)`, `t:wait_for(entity, "signal")`.
- `t:spawn(spec)` makes an entity for this test only (with a Script component it waits until
  the script runs); it is gone after the test. `t:find(name)` finds one in the scene,
  `t:press(entity)` presses E on it, `t:listen(entity, "signal")` counts its signals.
- Checks: `to_be`, `to_equal` (tables all the way down), `to_be_near(x, within)` (numbers and
  vectors), `to_be_greater_than`, `to_be_less_than`, `to_be_at_least`, `to_be_at_most`,
  `to_be_truthy`, `to_be_falsy`, `to_be_nil`, `to_be_a("number")`, `to_contain`,
  `to_have_length`, `to_throw`; `expect(x).never.to_be_nil()` turns any of them around.
- `before_each` and `after_each` run around each test of their group; `it.skip` and
  `describe.skip` leave tests out, `it.only` runs only those. A test longer than 10 seconds of
  game time fails (`it(name, function(t) ... end, 30)` gives it longer).
- In the editor's Scripts tab, the **Tests** panel (beside Output and Problems) runs them all
  or the open file, presses Play for the run and Stop after, and lists every test with its
  time; a failed one says why and on which line (click it). In a test file, the mark left of
  each `it` and `describe` runs just that one, then shows ✔ or ✖.
- `script.test {}` runs them from the console or the AI bridge (`{"files": [...]}`, `{"file":
  ..., "line": 12}`, `{"filter": "lamp"}`, `{"stop": true}`); `script.tests` returns the
  results. The examples' tests also run in the engine's own test suite.

## VS Code setup (autocomplete and type checking)

1. Install the **Luau Language Server** extension (`JohnnyMorganz.luau-lsp`) in VS Code.
2. Write the engine's type definitions from the running game, in the console or through the AI
   bridge: `script.types` (it writes `assets/scripts/engine.d.luau`, which git ignores).
3. Add to `.vscode/settings.json`:

   ```json
   {
     "luau-lsp.types.definitionFiles": ["assets/scripts/engine.d.luau"],
     "luau-lsp.platform.type": "standard",
     "luau-lsp.sourcemap.enabled": false
   }
   ```

## Live tools

`script.eval {code}` runs Luau in the live game (`return world.find("Lantern 3").position`),
`script.errors` and `script.log` show what scripts reported, `script.list` shows every file and
instance with its cost per frame, `script.edit` and `script.write` change files like an editor,
and `script.restart` starts an entity's script from scratch. `script.typecheck {path?, text?}`
type checks one file (or text as that file), or every script, and returns the problems.

## Debugging

In the editor's Scripts tab, click left of a line number for a breakpoint (right-click for one
that stops only when a condition holds; F9 on the caret's line). Press Play: when a script gets
there it waits on that line, the other scripts wait with it and the world's time stands still,
but the editor keeps running. The line gets a yellow arrow, each local's value shows beside the
line that set it, hovering a name shows its value, and the panel on the right has the call
stack (click a frame for its line and values), the variables (tables open up) and your watches.
F5 goes on, F10 steps over, F11 in, Shift+F11 out; ⏸ Break stops at the next line any script
runs, and Stop on errors stops where an error is raised. In the Graphs tab, F9 or a node's
right-click menu puts a breakpoint on a node, and Next node (F10) runs on to the next one.
`script.break {"path": ..., "lines": [31]}` does the same from the API or the AI bridge.

Start the game with `ENGINE_SCRIPT_DEBUG=4711` (or call `script.debug` while it runs) and attach
VS Code with the extension in `crates/script/vscode` (its README has the setup) or any other
Debug Adapter Protocol client (to try it without starting the game:
`cargo run -p engine_script --example headless -- examples/float.luau`). Breakpoints with conditions, hit counts and logpoints, stepping,
the call stack, variables, watches and the debug console all work in these files, and follow hot
reloads. "Uncaught errors" in VS Code's breakpoint list (on by default) stops where an error
nothing catches is raised, with the stack and locals still there. Without an editor,
`script.logpoint {path, line, message}` prints values from a line without stopping
(`"message": "glow = {glow}"`), and code boards show them beside the line. A code board also
marks the line the last error came from, with the message, until the file is fixed.

## Rewind: scrubbing back through what scripts did

Every Play in the editor is recorded, frame by frame: each script's values (its own fields,
then its props), its state machine's states, where it and the entities it holds were
(`self.drone`, `self.head`), what happened (prints, errors, messages sent and received, signals,
hot reloads) and what it drew (`draw`, gizmos). The editor's **Rewind** tab (beside History)
shows it as a timeline, one track per script: states as colored bars (one row per parallel
region), what happened as marks along the top (a dot for a print, triangles for messages, a
diamond for a signal, a red diamond for an error). Click a track's arrow for its values: numbers
as curves, `true`/`false` as bars, text and entities as spans; hover anywhere for the value then.

Click or drag on the timeline to see that moment: the game pauses, and the scripts' entities
and their parts go back to where they were, with each moving part's path drawn around it
(bright behind, faint ahead, a dot each second), the shapes the scripts drew then and a label
on each. The panel on the right has the picked script's values at that moment (the ones that
changed right then are lit) and what it did just before. ◀ ▶ (or the arrow keys) step a frame,
⚠ jumps to the next error, Live goes back to now, and Play goes on from where the game was
paused: nothing is replayed, so what you see is what happened. After Stop the recording stays to
look through; the next Play starts a new one. A failed test in the Tests panel has a
**Rewind to it** button. Ctrl+wheel zooms the timeline, Shift+wheel pans, Fit shows it all.

A typical find: a script errors now and then. Press ⚠ to land on the error, look at the values
it had (the one that just went unset is lit), then ◀ one frame for what they were before.

From the API or the AI bridge, `script.rewind {"record": true}` records in a game too;
`{"at": 12.5}` gives every script as it was then, `{"entity": {"name": "Turret"}, "value":
"yaw"}` one value over time, `{"events": true, "kind": "error"}` what happened, and
`{"show": 12.5}` draws that moment in the world.

## Profiling

`script.profile {"seconds": 5}` records where the scripts spend their time while the game runs;
`script.profile {}` lists the functions and lines that took the most, with engine calls such as
`e:set` or `fire.ignite` as entries of their own. Code boards show each line's share beside it,
and a `ProfileBoard` draws the flame graph (the Script courtyard has one recording live).

What things cost (release build, one core; `math_speed` in the crate's tests): a `vec3` field
read is a plain table read and `a + b` a short Luau function, so vector math stays in the VM.
Engine calls (`e:set`, `world.find`, `e.position`) cross into Rust and cost more: read
`self.entity.position` once into a local, not once per use. For heavy number crunching on
directions or colors where `f32` is enough, Luau's own `vector` is faster still
(`vector.create(x, y, z)`, `vector.magnitude(v)`); `vec3(v)` turns one into a `vec3`. The
built-in libraries (`math`, `string`, `table`, `vector`) take Luau's fast path; `getfenv`,
`setfenv` and `loadstring` would switch it off (and reach into other scripts), so scripts don't
have them.

## In this folder

- `showcase/courtyard.luau`: the Script courtyard's director (lanterns, orrery, the ritual).
- `showcase/lever.luau`: a lever that sends an event to another entity's script.
- `showcase/wisp.luau`: one of the 320 wisps round the orrery (`parallel_update`, on every core).
- `examples/lamp.luau`: a lamp that breathes and flickers (the editor's starter courtyard has a
  lamp to put it on).
- `examples/beacon.luau`: a light that pulses, turns and signals another entity; its props
  show every kind of field in the Details panel.
- `examples/float.luau`: a stone that floats and turns, with a curve from a module
  (`examples/lib/wave.luau`).
- `examples/gate.luau`: a portcullis whose logic is all in its `states` table (E raises it, it
  closes after `hold` seconds, goes back up if someone is under it, and stops on a power cut);
  `examples/gate.test.luau` tests each of those.
- `examples/turret.luau`: a sentry turret with two regions at once (`parallel = true`): its
  aim sweeps or follows whoever comes near while its gun fires and cools down; power off and
  on starts both again. `examples/turret.test.luau` tests them.
- `examples/seal.luau`: a rune seal run by final states: three rune stones
  (`examples/rune.luau`, E on each) are the regions of a parallel group, and the door sinks
  once all three are lit. `examples/seal.test.luau` tests it. The courtyard has one.
- `examples/patrol.luau`: a drone that flies a loop through three waypoints: the waypoints are
  `@handle` props to drag in the scene view, `construct` builds the drone (so it shows in the
  editor) and its gizmos draw the route. `examples/patrol.test.luau` tests it. The turret's
  range and the seal's spread are handles too, and both draw gizmos.
- `examples/scatter.luau`: stones scattered round an entity, built as you tune them, with Bake,
  Reseed and Clear buttons in its Details panel. `examples/scatter.test.luau` tests it.
- `examples/drawbridge.luau`: a drawbridge on a timeline (`curves/drawbridge.curve` and keys
  of its own), with events that clank and thud, raised from wherever it is; its lamps blink
  by a tween. `examples/ease_race.luau`: six runners each easing its own way, a ring going
  round a sequence and an orb following it on a spring. Each has a `.test.luau`.
- `cutscenes/lift.cutscene` and `examples/cutscene_trigger.luau`: a lift that rises, turns
  its gear and pulses its beacon, played (and skipped) by pressing E; its events go to the
  trigger's script. `examples/cutscene_trigger.test.luau` tests it. `cutscenes/courtyard.cutscene`
  is the courtyard's cinematic: a herald rises and lights the way to the drawbridge, which
  lowers on its event, through three camera shots.
- `examples/captain.luau`, `dialogue/muster.yarn`, `quests/dawn_parley.quest`: the captain's
  muster, answered by walking (spots, checks, barks), and the quest it starts, which branches
  by your answer. `examples/captain.test.luau` tests them.
- `examples/keeper.luau`, `dialogue/keeper.yarn`, `quests/sealed_bridge.quest`: the keeper of
  the rune seal, who talks (E) and gives the quest "The Sealed Door", which follows the seal's
  runes by itself; it answers by what has happened (a node group). `examples/keeper.test.luau`
  tests both.
- `tools/line_up.luau`, `tools/vary.luau`: tools for the Scripts tab's Tools menu (line the
  selection up; give each a random turn and size).
- `examples/pulse.graph`, `examples/hover.graph`: the same lamp and stone as visual scripts.
- `examples/lamp.test.luau`, `examples/beacon.test.luau`, `examples/float.test.luau`: tests of
  the examples (and of the `wave` module), run in the game.
- `showcase/crystal.graph`: the courtyard's graph crystal (spins, changes color every 1.5 s,
  flares when used or when its `flare` event runs, then fires `flared`), drawn live on the
  board beside it; the lever's `pulled` signal is wired to its `flare`.
