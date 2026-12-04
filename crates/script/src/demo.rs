//! The scripting showcase: the Script courtyard, a cobbled circle at dusk run entirely by Luau.
//!
//! What to look for:
//!
//! - The ring of twelve lanterns and the brass orrery in the middle are built by
//!   `assets/scripts/showcase/courtyard.luau` when it starts, not by Rust: the stone, the
//!   braziers, the lever and the code board are the only things spawned here.
//! - A wave of light chases round the lanterns and the orrery's rings turn, every frame from
//!   the script's `update`.
//! - The code board on the north side shows the director script's own source, syntax-colored.
//!   Edit the file while the game runs and the courtyard changes within a quarter second: the
//!   board shows the new text with the changed lines lit, the lanterns keep their place in the
//!   wave (the script keeps its state), and a typo shows an error on the board while the old
//!   code keeps running.
//! - Pull the lever (E) and the ritual plays (its `pulled` signal is wired to the director's
//!   `ritual`): the lanterns go out one by one, flare back in
//!   sequence, the braziers light, the orrery spins up and a beam goes up from its core, with a
//!   moment of slow motion. It is one coroutine in the script, written with `task.wait`.
//! - The profile board beside the code board shows where the scripts spend their time, as a
//!   flame graph and the hottest lines, recorded live ten seconds at a time; the code board
//!   shows each line's share of it beside the line.
//! - An error in a script marks its line on the board in red with the message, and the rest of
//!   the courtyard keeps running.
//! - The crystal left of the code board is run by a visual script, `showcase/crystal.graph`
//!   (nodes and wires, as Unreal's Blueprints): it spins and bobs, changes color every 1.5 s
//!   and flares when used (E) or when its `flare` custom event runs (the lever's `pulled`
//!   signal is wired to it too), then fires its own `flared` signal. The graph board on the
//!   easel behind it draws the graph live: the nodes that run light up and every wire shows
//!   the value it carries.
//! - The portcullis on the west side is run by a state machine: `examples/gate.luau`'s
//!   `states` table (closed, opening, open, closing inside `powered`, and `unpowered`). Press E
//!   and it rises, waits `hold` seconds and comes down by itself, and goes back up if someone
//!   stands under it while it closes. The state board on the easel beside it draws the machine
//!   live, as the editor does: the state it is in with its time, the change just made glowing
//!   along its arrow, the `after hold` timer filling and the last changes with their causes.
//! - The rune seal on the east side is run by final states: `examples/seal.luau`. Its three
//!   rune stones (E on each) are the three regions of a parallel group, each going from dark to
//!   lit, a final state; once all three are lit the group is done and its `done` sinks the
//!   round door into the ground, lighting the sanctum behind it, for `hold` seconds. Its state
//!   board marks each finished region "done".
//! - The captain of the gate watch musters his company on the south-west side
//!   (`examples/captain.luau`). E on him and he asks who speaks for the company
//!   (`dialogue/muster.yarn`); the answer is where you walk: hold your place in the rank, step
//!   past him, lean in to his ear or slip behind him. Each is a `StorySpot` under him; while
//!   the choice is open the view rises over the muster, the world slows and a ring glows at
//!   each spot, filling as you stand in it (the `script_story_spots` stops, the recruit in the
//!   rank walking for the tour). Stepping past him and whispering are skill checks, their odds
//!   over their rings and rolled over them; his soldiers turn to watch you and mutter. The
//!   muster starts his quest (`quests/dawn_parley.quest`), whose stages branch by your answer;
//!   the HUD tracks it and a quest marker shows where to go (`script_story_quest_marker`).
//! - A patrol drone flies a loop over the seal (`examples/patrol.luau`). With script gizmos on
//!   (`script.gizmos {"show": true}`, the `script_gizmos` stop), its route shows as lines, and
//!   the seal, as if selected, shows where each rune's touch reaches and the socket it lights.
//!   The seal, its runes and the drone build themselves in `construct`, so the editor shows
//!   them before Play, and the drone's waypoints and the seal's spread have handles there.
//! - Rewind (`script.rewind {"show_ago": 2}`, the `script_rewind` stop): the recorder keeps
//!   what every script does and draws where each scripted thing went around the moment two
//!   seconds ago: the wisps' flight and the drone's loop as streaks.
//! - The drawbridge on the south side, between two lanterns, is run by a timeline:
//!   `examples/drawbridge.luau`'s `timelines` table plays `curves/drawbridge.curve` (slow to
//!   start, a heavy landing with a small bounce) and keys of its own for the winch wheels,
//!   with events that clank and thud; E lowers it, E again raises it from wherever it is. Its
//!   lamps blink by a looping tween of their material while it moves (the `script_drawbridge`
//!   stops). The editor's Curves tab edits the curve while it plays.
//! - A cutscene, `cutscenes/courtyard.cutscene`, made in the editor's Sequencer: a glowing
//!   herald rises over the orrery and glides south to the drawbridge, which its events lower
//!   as it comes, and lands over the deck in a flare of light. Its camera cuts go from a high
//!   wide shot to a camera tracking the herald (a blended cut) and a low one by the bridge,
//!   letterboxed like cinema; the `script_cutscene` stops look through them. The herald and
//!   the three cameras are only placed here: everything that moves is the cutscene's.
//!
//! `script.send {"entity": {"name": "Courtyard director"}, "event": "ritual"}` plays the ritual
//! from the console or a tour stop; `script.edit` changes a script file like an editor would.

use engine_core::math::{DVec3, Quat};
use engine_core::prelude::*;
use engine_render::{Camera, MaterialPreset, MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::Interactable;

use crate::Script;
use crate::board::{CodeBoard, ProfileBoard};
use crate::graph_board::GraphBoard;
use crate::quest_world::Talk;
use crate::spots::StorySpot;
use crate::state_board::StateBoard;

/// The director: its script builds the lanterns and the orrery and plays the ritual.
pub const DIRECTOR: &str = "Courtyard director";
/// The director's script.
pub const COURTYARD_SCRIPT: &str = "showcase/courtyard.luau";
/// The lever's script.
pub const LEVER_SCRIPT: &str = "showcase/lever.luau";

/// Radius of the cobbled floor, meters.
pub const FLOOR_RADIUS: f64 = 14.0;
/// How far the courtyard stands above its pad: a low plinth, since the terrain's coarser
/// patches rise a few centimeters above a flat pad between their vertices and showed through
/// a floor laid flush with it. Everything here is built this much higher.
pub const LIFT: f64 = 0.3;
/// Where the code board stands (meters from the middle, facing the middle).
pub const BOARD: [f64; 3] = [0.0, 2.05, -9.0];
/// Where the profile board stands, and its turn about Y (it faces the middle).
pub const PROFILE_BOARD: [f64; 3] = [4.3, 2.05, -8.2];
pub const PROFILE_BOARD_YAW: f32 = -0.483;
/// Where the lever stands.
pub const LEVER: [f64; 3] = [4.2, 0.0, 6.6];
/// The crystal's visual script.
pub const CRYSTAL_GRAPH: &str = "showcase/crystal.graph";
/// The crystal's entity, which runs it.
const CRYSTAL_NAME: &str = "Graph crystal";
/// The graph board, on the code board's left (the profile board's mirror image).
pub const GRAPH_BOARD: [f64; 3] = [-4.3, 2.05, -8.2];
pub const GRAPH_BOARD_YAW: f32 = 0.483;
/// The crystal, on its pedestal in front of the graph board.
pub const CRYSTAL: [f64; 3] = [-2.4, 1.2, -7.0];
/// Where the braziers stand: on the diagonals between the lanterns and the middle.
pub const BRAZIER_RADIUS: f64 = 7.6;
/// The portcullis on the west side, turned to face the middle, and the example script whose
/// state machine runs it.
pub const GATE: [f64; 3] = [-9.4, 0.0, 0.0];
pub const GATE_YAW: f32 = std::f32::consts::FRAC_PI_2;
pub const GATE_NAME: &str = "Courtyard gate";
pub const GATE_SCRIPT: &str = "examples/gate.luau";
/// The gate's state board, on an easel north of it, turned to the middle and a little south.
pub const STATE_BOARD: [f64; 3] = [-9.0, 2.0, -4.3];
pub const STATE_BOARD_YAW: f32 = std::f32::consts::FRAC_PI_2 - 0.25;
/// The rune seal on the east side, opposite the gate, facing the middle (its script builds it
/// facing its +Z), and the example script whose final states run it.
pub const SEAL: [f64; 3] = [9.4, 0.0, 0.0];
pub const SEAL_YAW: f32 = -std::f32::consts::FRAC_PI_2;
pub const SEAL_NAME: &str = "Rune seal";
pub const SEAL_SCRIPT: &str = "examples/seal.luau";
/// The seal's state board, on an easel south of it, turned to the middle and a little north.
pub const SEAL_BOARD: [f64; 3] = [8.8, 2.0, 5.0];
pub const SEAL_BOARD_YAW: f32 = -std::f32::consts::FRAC_PI_2 - 0.25;
/// The keeper of the seal (`examples/keeper.luau`): it talks from `dialogue/keeper.yarn` and
/// gives the quest `quests/sealed_bridge.quest`. South-west of the seal by a brazier, facing
/// the seal, out of the seal stops' views.
pub const KEEPER: [f64; 3] = [5.6, 0.0, 3.6];
pub const KEEPER_YAW: f32 = 2.47;
pub const KEEPER_NAME: &str = "Keeper";
pub const KEEPER_SCRIPT: &str = "examples/keeper.luau";
/// The captain of the gate watch (`examples/captain.luau`) and his company, mustered on the
/// south-west of the floor between the lanterns at 120 and 150 degrees, facing north to his rank
/// (the gate beyond it), clear of the other stops' views. His conversation
/// (`dialogue/muster.yarn`) is answered by walking to one of his spots, scene entities under him.
pub const MUSTER: [f64; 3] = [-9.0, 0.0, 7.3];
pub const MUSTER_YAW: f32 = std::f32::consts::PI;
pub const CAPTAIN_NAME: &str = "Captain";
pub const CAPTAIN_SCRIPT: &str = "examples/captain.luau";
/// His spots in his space (he faces +Z): name, where, radius in meters.
pub const MUSTER_SPOTS: [(&str, [f64; 3], f32); 4] = [
    ("rank", [0.0, 0.0, 3.2], 0.5),
    ("forward", [1.45, 0.0, 0.15], 0.6),
    ("ear", [-0.62, 0.0, -0.18], 0.42),
    ("behind", [0.1, 0.0, -1.35], 0.55),
];
/// The drawbridge (`examples/drawbridge.luau`): its hinge, between the lanterns at 90 and 120
/// degrees, and its turn (the deck lowers toward the middle).
pub const BRIDGE: [f64; 3] = [-2.69, 0.0, 10.05];
pub const BRIDGE_YAW: f32 = 2.88;
pub const BRIDGE_NAME: &str = "Drawbridge";
pub const BRIDGE_SCRIPT: &str = "examples/drawbridge.luau";
/// A patrol drone flying a loop over the seal (`examples/patrol.luau`; its waypoints are props
/// with handles in the editor), high enough to stay out of the other stops' way.
pub const PATROL: [f64; 3] = [9.4, 0.0, 0.0];
pub const PATROL_NAME: &str = "Courtyard patrol";
pub const PATROL_SCRIPT: &str = "examples/patrol.luau";

/// The innkeeper: no conversation file of its own; its Talk tags (innkeeper, gossip) give it
/// the shared greetings and the room, rumour and bounty topics (dialogue/shared/).
pub const INNKEEPER: [f64; 3] = [9.0, 0.0, -4.6];
pub const INNKEEPER_YAW: f32 = -1.1;
pub const INNKEEPER_NAME: &str = "Innkeeper";
pub const INNKEEPER_SCRIPT: &str = "examples/innkeeper.luau";
/// The notice board: reading it (a `use` story event) starts one of the board's radiant jobs
/// (quests/wolf_bounty.quest, quests/board_letter.quest; one pool, taking turns).
pub const NOTICE: [f64; 3] = [10.8, 0.0, -6.9];
pub const NOTICE_YAW: f32 = -1.0;
pub const NOTICE_NAME: &str = "Notice board";
pub const NOTICE_SCRIPT: &str = "examples/notice_board.luau";
/// The two wolf dens (places of kind "den" in places/courtyard.places; name, middle, place id,
/// look): the bounty picks one it didn't send you to last time, and three wolves wait at each.
pub const DENS: [(&str, [f64; 3], &str, &str); 2] = [
    ("Kennel yard", [-8.4, 0.0, -8.2], "kennel_yard", "kennel"),
    ("Old well", [7.4, 0.0, 9.6], "old_well", "well"),
];
pub const DEN_SCRIPT: &str = "examples/den.luau";
/// Where a den's wolves stand from its middle, and their headings.
pub const WOLVES: [(f64, f64, f32); 3] = [(-1.5, 0.8, 2.2), (1.3, 1.2, -2.6), (0.2, -1.6, 0.4)];
pub const WOLF_SCRIPT: &str = "examples/wolf.luau";

/// The cutscene's player, at the middle: its herald and cameras are its children, so the
/// cutscene's positions are from the middle.
pub const CINEMATIC_NAME: &str = "Courtyard cinematic";
pub const CINEMATIC_PATH: &str = "cutscenes/courtyard";

/// A tour stop: eye and target relative to the courtyard's middle, and API calls made on
/// arriving and leaving (name, JSON args).
pub struct DemoView {
    pub key: &'static str,
    pub name: &'static str,
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub hour: f32,
    pub warmup_secs: f32,
    pub on_arrive: &'static [(&'static str, &'static str)],
    pub on_leave: &'static [(&'static str, &'static str)],
}

/// The lanterns' color as the director script ships, and the color the hot-reload stop edits
/// it to (`script.edit` finds this exact text).
const WARM: &str = r#"{"path": "showcase/courtyard.luau", "find": "color = vec3(1.0, 0.56, 0.22)", "replace": "color = vec3(0.25, 0.62, 1.0)"}"#;
const COOL: &str = r#"{"path": "showcase/courtyard.luau", "find": "color = vec3(0.25, 0.62, 1.0)", "replace": "color = vec3(1.0, 0.56, 0.22)"}"#;

/// The debugger stop: the board scrolls to `update` and logpoints show what its lines compute
/// each frame (`script.logpoint`), without stopping the game. Line numbers are
/// courtyard.luau's (the courtyard test checks they still hold code).
pub const LIVE_VALUES_ON: &[(&str, &str)] = &[
    (
        "script.eval",
        r#"{"code": "world.find('Code board'):set('CodeBoard', { first_line = 17 })"}"#,
    ),
    (
        "script.logpoint",
        r#"{"path": "showcase/courtyard.luau", "line": 26, "message": "t = {self.t}"}"#,
    ),
    (
        "script.logpoint",
        r#"{"path": "showcase/courtyard.luau", "line": 30, "message": "lamp {i}: phase = {phase}"}"#,
    ),
    (
        "script.logpoint",
        r#"{"path": "showcase/courtyard.luau", "line": 31, "message": "crest = {crest}"}"#,
    ),
    (
        "script.logpoint",
        r#"{"path": "showcase/courtyard.luau", "line": 32, "message": "glow = {glow}"}"#,
    ),
    (
        "script.logpoint",
        r#"{"path": "showcase/courtyard.luau", "line": 36, "message": "spin = {self.spin}"}"#,
    ),
];
const LIVE_VALUES_OFF: &[(&str, &str)] = &[
    ("script.logpoint", r#"{"clear": true}"#),
    (
        "script.eval",
        r#"{"code": "world.find('Code board'):set('CodeBoard', { first_line = 1 })"}"#,
    ),
];

/// Scrolls the code board to `update` (the lines the profile and the error stops show).
const BOARD_AT_UPDATE: (&str, &str) = (
    "script.eval",
    r#"{"code": "world.find('Code board'):set('CodeBoard', { first_line = 17 })"}"#,
);
const BOARD_AT_TOP: (&str, &str) = (
    "script.eval",
    r#"{"code": "world.find('Code board'):set('CodeBoard', { first_line = 1 })"}"#,
);

/// The tour records one profile from its first courtyard stop to the profiler's stop, so the
/// flame graph covers the ritual too.
const PROFILE_START: (&str, &str) = ("script.profile", r#"{"seconds": 0, "hz": 4000}"#);
const PROFILE_STOP: (&str, &str) = ("script.profile", r#"{"stop": true}"#);
/// Back to the live profile, a window at a time.
const PROFILE_RESET: (&str, &str) = ("script.profile", r#"{"reset": true}"#);

/// The error stop's typo (a field that doesn't exist, so `update` fails on that line every
/// frame), and its fix.
const TYPO: &str = r#"{"path": "showcase/courtyard.luau", "find": "local glow = lamp.dim * (", "replace": "local glow = lamp.dimm * ("}"#;
const FIX: &str = r#"{"path": "showcase/courtyard.luau", "find": "local glow = lamp.dimm * (", "replace": "local glow = lamp.dim * ("}"#;

/// Undoes the tour's edits if a tour was stopped before it could (a killed screenshot run
/// left the typo in the file once). Stops that show the courtyard as written start with it.
const TIDY: &[(&str, &str)] = &[
    (
        "script.edit",
        r#"{"path": "showcase/courtyard.luau", "find": "local glow = lamp.dimm * (", "replace": "local glow = lamp.dim * (", "missing_ok": true}"#,
    ),
    (
        "script.edit",
        r#"{"path": "showcase/courtyard.luau", "find": "color = vec3(0.25, 0.62, 1.0)", "replace": "color = vec3(1.0, 0.56, 0.22)", "missing_ok": true}"#,
    ),
];

/// A breakpoint on the line that lights each lantern (the editor's client, as the Scripts tab
/// sets them), and off again: the director goes on.
const PAUSE_AT_GLOW: (&str, &str) = (
    "script.break",
    r#"{"path": "showcase/courtyard.luau", "lines": [32]}"#,
);
const GO_ON: (&str, &str) = ("script.break", r#"{"detach": true}"#);

/// Flares the crystal (a message runs its graph's custom event of that name).
const FLARE: (&str, &str) = (
    "script.send",
    r#"{"entity": {"name": "Graph crystal"}, "event": "flare"}"#,
);

/// The gate from the start: down (`go` back to `closed`, the bars put down at once), then raised
/// as E would (an `interact` event), so a stop shows the same moment each time.
pub const GATE_PRESS: (&str, &str) = (
    "script.eval",
    r#"{"code": "local g = world.find('Courtyard gate').script g:go('closed') g:place(0) g:trigger('interact')"}"#,
);

/// The seal from the start (`go` back to `sealed`, the door put up at once), then its left and
/// right runes touched as E on them would: two of its three regions in their final state.
pub const SEAL_TWO: (&str, &str) = (
    "script.eval",
    r#"{"code": "local s = world.find('Rune seal').script s:go('sealed') s:place(0) s:trigger('touch_left') s:trigger('touch_right')"}"#,
);

/// As [`SEAL_TWO`], and the middle rune too: every region is done, so the seal opens.
pub const SEAL_ALL: (&str, &str) = (
    "script.eval",
    r#"{"code": "local s = world.find('Rune seal').script s:go('sealed') s:place(0) s:trigger('touch_left') s:trigger('touch_right') s:trigger('touch_middle')"}"#,
);

/// The story from the start: no facts, every quest inactive.
pub const STORY_FRESH: [(&str, &str); 2] = [
    ("story.facts", r#"{"clear": true}"#),
    ("story.quests", r#"{"reset": true}"#),
];
/// Talking to the keeper as E would; three presses of Space (the first line's typing shown
/// whole, the second line, its typing) leave its options on screen.
pub const KEEPER_TALK: [(&str, &str); 4] = [
    (
        "story.start",
        r#"{"path": "dialogue/keeper", "owner": "Keeper"}"#,
    ),
    ("dialogue.next", "{}"),
    ("dialogue.next", "{}"),
    ("dialogue.next", "{}"),
];
pub const KEEPER_BYE: [(&str, &str); 2] = [
    ("story.stop", "{}"),
    ("ui.hide", r#"{"screen": "dialogue", "instant": true}"#),
];
/// The keeper's quest taken, its tracker on the HUD.
pub const QUEST_TAKEN: [(&str, &str); 2] = [
    (
        "story.quests",
        r#"{"reset": true, "start": "sealed_bridge"}"#,
    ),
    ("ui.show", r#"{"screen": "hud", "instant": true}"#),
];

/// Talking to the captain with the recruit choosing (it walks for the tour; the player does in
/// the game): two presses of Space read his first line through, then the choice opens. The
/// recruit has read the parley orders (+2) and is a fair talker (Persuade 4), so the whisper's
/// check is 97% and its roll the same every tour but one in 36.
pub const MUSTER_TALK: [(&str, &str); 4] = [
    (
        "story.facts",
        r#"{"set": {"read_orders": true, "skill_persuade": 4}}"#,
    ),
    (
        "story.start",
        r#"{"path": "dialogue/muster", "owner": "Captain", "chooser": "Recruit"}"#,
    ),
    ("dialogue.next", "{}"),
    ("dialogue.next", "{}"),
];
/// The recruit out of the rank and at the captain's ear, turned to him.
const MUSTER_TO_EAR: (&str, &str) = (
    "script.eval",
    r#"{"code": "local c = world.find('Captain') local r = c:find('Recruit') r.position = c:find('Spot ear').position r.rotation = quat.euler(1.29, 0, 0)"}"#,
);
/// The talk over, the captain and the recruit back in their places.
const MUSTER_BYE: [(&str, &str); 3] = [
    ("story.stop", "{}"),
    ("ui.hide", r#"{"screen": "dialogue", "instant": true}"#),
    (
        "script.eval",
        r#"{"code": "local c = world.find('Captain') c.script:reset() local r = c:find('Recruit') r.position = vec3(0, 0, 3.2) r.rotation = quat.euler(math.pi, 0, 0)"}"#,
    ),
];

/// The UI module's HUD (its quest tracker and markers), for the quest stop.
const HUD_ON: (&str, &str) = ("ui.show", r#"{"screen": "hud", "instant": true}"#);
const HUD_OFF: (&str, &str) = ("ui.hide_all", "{}");

/// The drawbridge from the top: raised at once, then lowered as E would, so a stop shows the
/// same moment each time.
pub const BRIDGE_LOWER: (&str, &str) = (
    "script.eval",
    r#"{"code": "local b = world.find('Drawbridge').script b:raise_now() b:toggle()"}"#,
);

/// The cutscene from its start, looking through its cameras, and stopped again.
const CINEMATIC_PLAY: (&str, &str) = (
    "script.cutscene",
    r#"{"path": "cutscenes/courtyard", "play": true, "at": {"name": "Courtyard cinematic"}}"#,
);
/// From its "bridge" mark, where it sends the drawbridge "toggle".
const CINEMATIC_FROM_BRIDGE: (&str, &str) = (
    "script.cutscene",
    r#"{"path": "cutscenes/courtyard", "play": true, "from": 6.0, "at": {"name": "Courtyard cinematic"}}"#,
);
const CINEMATIC_STOP: (&str, &str) = ("script.cutscene", r#"{"stop": true}"#);

/// Script gizmos on (every script's `draw_gizmos`, and the seal's `draw_gizmos_selected` as if
/// it were selected in the editor), and off.
const GIZMOS_ON: (&str, &str) = (
    "script.gizmos",
    r#"{"show": true, "selected": ["Rune seal", "Courtyard patrol"]}"#,
);
const GIZMOS_OFF: (&str, &str) = ("script.gizmos", r#"{"show": false, "selected": []}"#);
/// Record, and keep drawing the moment two seconds ago (each moving part's path round it).
const REWIND_ON: (&str, &str) = ("script.rewind", r#"{"show_ago": 2.0}"#);
const REWIND_OFF: (&str, &str) = (
    "script.rewind",
    r#"{"record": false, "show": false, "clear": true}"#,
);

/// The courtyard's overview, from above the lanterns in the south-east, looking down enough
/// that the floor fills the frame (the moonlit grass outside it outshone the lanterns).
const OVERVIEW: ([f64; 3], [f64; 3]) = ([7.0, 11.0 + LIFT, 11.0], [0.0, LIFT, -1.0]);

/// Suggested viewpoints (camera bookmarks and screenshot-tour stops). The first two are a
/// before and after pair: the same view, then again once the tour has edited the lanterns'
/// color in the file.
pub const VIEWS: &[DemoView] = &[
    DemoView {
        key: "script_courtyard",
        name: "Script courtyard at dusk: lanterns and orrery built and run by Luau",
        eye: OVERVIEW.0,
        target: OVERVIEW.1,
        hour: 18.9,
        warmup_secs: 2.0,
        on_arrive: &[TIDY[0], TIDY[1], PROFILE_START],
        on_leave: &[],
    },
    DemoView {
        key: "script_reload",
        name: "Hot reload: the lantern color edited in the file while the game runs",
        eye: OVERVIEW.0,
        target: OVERVIEW.1,
        hour: 18.9,
        warmup_secs: 2.0,
        on_arrive: &[("script.edit", WARM)],
        on_leave: &[("script.edit", COOL)],
    },
    DemoView {
        key: "script_board",
        name: "The code board: the director script's live source, the edited line lit",
        eye: [0.5, 2.2 + LIFT, -5.9],
        target: [0.0, 2.05 + LIFT, -9.0],
        hour: 18.9,
        warmup_secs: 0.5,
        on_arrive: &[],
        on_leave: &[],
    },
    DemoView {
        key: "script_live_values",
        name: "Live values: logpoints print what update() computes beside each line, without \
               stopping the game",
        eye: [0.5, 2.2 + LIFT, -5.9],
        target: [0.0, 2.05 + LIFT, -9.0],
        hour: 18.9,
        warmup_secs: 1.0,
        on_arrive: LIVE_VALUES_ON,
        on_leave: LIVE_VALUES_OFF,
    },
    DemoView {
        key: "script_swarm",
        name: "Parallel scripts: 320 wisps, each its own Luau script, run side by side on every \
               core round the orrery",
        // From the south, between the braziers, the boards behind the swarm.
        eye: [-1.2, 1.4 + LIFT, 10.4],
        target: [0.3, 3.0 + LIFT, 0.0],
        hour: 18.9,
        warmup_secs: 2.0,
        on_arrive: TIDY,
        on_leave: &[],
    },
    DemoView {
        key: "script_ritual",
        name: "The lever ritual: braziers, flaring lanterns and the orrery's beam",
        eye: [9.5, 3.2 + LIFT, 12.5],
        target: [0.0, 2.6 + LIFT, 0.0],
        hour: 18.9,
        // The ritual peaks 5.6 s after it starts (courtyard.luau, Courtyard:ritual).
        warmup_secs: 5.5,
        on_arrive: &[(
            "script.send",
            r#"{"entity": {"name": "Courtyard director"}, "event": "ritual"}"#,
        )],
        on_leave: &[],
    },
    DemoView {
        key: "script_profiler",
        name: "The script profiler: a flame graph of where the courtyard's scripts spend their \
               time, engine calls included, and the hottest lines",
        eye: [2.86, 2.2 + LIFT, -5.46],
        target: [4.3, 2.05 + LIFT, -8.2],
        hour: 18.9,
        warmup_secs: 1.0,
        on_arrive: &[PROFILE_STOP],
        on_leave: &[],
    },
    DemoView {
        key: "script_heat",
        name: "Profile heat on the code board: each line of update() with its share of the \
               script time",
        eye: [0.5, 2.2 + LIFT, -5.9],
        target: [0.0, 2.05 + LIFT, -9.0],
        hour: 18.9,
        warmup_secs: 0.5,
        on_arrive: &[BOARD_AT_UPDATE],
        on_leave: &[],
    },
    DemoView {
        key: "script_graph",
        name: "A visual script: the crystal's graph on its board, live: the nodes that run lit \
               and each wire's value beside it",
        // Square on, 2.1 m out along the board's normal (GRAPH_BOARD_YAW).
        eye: [-3.33, 2.05 + LIFT, -6.34],
        target: [GRAPH_BOARD[0], GRAPH_BOARD[1] + LIFT, GRAPH_BOARD[2]],
        hour: 18.9,
        warmup_secs: 0.6,
        on_arrive: &[FLARE],
        on_leave: &[],
    },
    DemoView {
        key: "script_graph_close",
        name: "Close up on the graph board: the flare's nodes lit as they run, each wire with \
               the value it carried",
        // 0.9 m from the board, on the flare section in its lower middle.
        eye: [-4.01, 1.49 + LIFT, -7.34],
        target: [-4.42, 1.49 + LIFT, -8.14],
        hour: 18.9,
        warmup_secs: 0.6,
        on_arrive: &[FLARE],
        on_leave: &[],
    },
    DemoView {
        key: "script_graph_crystal",
        name: "The graph-driven crystal flaring in front of its graph board",
        eye: [-2.4, 1.2 + LIFT, -5.93],
        target: [-3.06, 1.5 + LIFT, -7.42],
        hour: 18.9,
        warmup_secs: 0.5,
        on_arrive: &[FLARE],
        on_leave: &[],
    },
    DemoView {
        key: "script_gate",
        name: "A state machine runs the portcullis: raised (E), it waits, then closes by itself; \
               the state board beside it shows the machine live",
        // From the east, outside the wisps' ring: the gate on the left, its board on the right.
        eye: [-6.6, 2.1 + LIFT, 2.7],
        target: [-9.2, 1.6 + LIFT, -1.6],
        hour: 18.9,
        warmup_secs: 1.0,
        on_arrive: &[GATE_PRESS],
        on_leave: &[],
    },
    DemoView {
        key: "script_gate_board",
        name: "The gate's state board: open, its `after hold` timer filling, the change just \
               made glowing along its arrow and the last changes with what caused each",
        // 2.4 m out along the board's normal (STATE_BOARD_YAW).
        eye: [-6.68, 2.0 + LIFT, -3.71],
        target: [STATE_BOARD[0], STATE_BOARD[1] + LIFT, STATE_BOARD[2]],
        hour: 18.9,
        // Raised in 1.6 s, then open: the `done` arrow still glows and the hold timer runs.
        warmup_secs: 2.4,
        on_arrive: &[GATE_PRESS],
        on_leave: &[],
    },
    DemoView {
        key: "script_seal",
        name: "Final states run the rune seal: each rune is a region that ends in a final \
               state; two of three lit, the door stays shut",
        // From the north-west, outside the wisps' ring: the left rune near, the door ahead.
        eye: [6.0, 1.9 + LIFT, -3.2],
        target: [9.4, 1.4 + LIFT, 0.3],
        hour: 18.9,
        warmup_secs: 1.2,
        on_arrive: &[SEAL_TWO],
        on_leave: &[],
    },
    DemoView {
        key: "script_seal_board",
        name: "The seal's state board: the two lit runes' regions marked done in their final \
               states (drawn with a double edge), the middle one still dark",
        // 2.4 m out along the board's normal (SEAL_BOARD_YAW).
        eye: [6.47, 2.0 + LIFT, 4.41],
        target: [SEAL_BOARD[0], SEAL_BOARD[1] + LIFT, SEAL_BOARD[2]],
        hour: 18.9,
        warmup_secs: 1.2,
        on_arrive: &[SEAL_TWO],
        on_leave: &[],
    },
    DemoView {
        key: "script_seal_open",
        name: "All three runes lit: every region is done, so the group's `done` opens the \
               seal; the door sinks and the sanctum's crystal lights the arch",
        eye: [6.0, 1.9 + LIFT, -3.2],
        target: [9.4, 1.4 + LIFT, 0.3],
        hour: 18.9,
        // The door sinks in 2.2 s (seal.luau's open_secs), then the seal is open.
        warmup_secs: 3.0,
        on_arrive: &[SEAL_ALL],
        on_leave: &[],
    },
    DemoView {
        key: "script_gizmos",
        name: "Script gizmos in the game: the seal shows where each rune's touch reaches and \
               the socket it lights (cyan once lit), the drone its route over the arch, drawn \
               by their draw_gizmos hooks",
        // Back and up from the seal stops, so the rune rings on the floor and the route show.
        eye: [3.6, 4.4 + LIFT, -6.2],
        target: [9.0, 2.2 + LIFT, 0.6],
        hour: 18.9,
        warmup_secs: 1.2,
        on_arrive: &[SEAL_TWO, GIZMOS_ON],
        on_leave: &[GIZMOS_OFF],
    },
    DemoView {
        key: "script_rewind",
        name: "Rewind in the game: the recorder keeps what every script did, and draws where \
               each scripted thing went over the last seconds from it: the wisps' flight round \
               the orrery and the drone's loop as streaks, bright behind, faint ahead",
        eye: OVERVIEW.0,
        target: OVERVIEW.1,
        hour: 18.9,
        // Six seconds recorded: four behind the moment shown, two ahead of it.
        warmup_secs: 6.0,
        on_arrive: &[REWIND_ON],
        on_leave: &[REWIND_OFF],
    },
    DemoView {
        key: "script_drawbridge",
        name: "A drawbridge on a timeline: its deck swings down along a curve file while the \
               winches turn, and its lamps blink by a looping tween of their glow",
        // From inside the courtyard, outside the wisps' ring, the deck side-on.
        eye: [-4.9, 2.4 + LIFT, 4.8],
        target: [-2.38, 1.5 + LIFT, 8.89],
        hour: 18.9,
        // A second into the timeline: the deck about a third of the way down.
        warmup_secs: 1.0,
        on_arrive: &[BRIDGE_LOWER],
        on_leave: &[],
    },
    DemoView {
        key: "script_drawbridge_down",
        name: "The drawbridge down: the curve's heavy landing and bounce are over, the timeline \
               fired its thud, and the lamps fade back",
        eye: [-4.9, 2.4 + LIFT, 4.8],
        target: [-2.38, 1.0 + LIFT, 8.89],
        hour: 18.9,
        warmup_secs: 2.8,
        on_arrive: &[BRIDGE_LOWER],
        on_leave: &[],
    },
    DemoView {
        key: "script_cutscene",
        name: "A cutscene through its own camera: the herald rises over the orrery in the high \
               wide shot, letterboxed, the camera easing in on its key frames",
        // The stop's eye only places the streaming; the picture is the cutscene camera's.
        eye: [9.5, 8.6 + LIFT, 13.5],
        target: [0.0, 3.0 + LIFT, 1.5],
        hour: 18.9,
        warmup_secs: 2.6,
        on_arrive: &[CINEMATIC_PLAY],
        on_leave: &[CINEMATIC_STOP],
    },
    DemoView {
        key: "script_cutscene_bridge",
        name: "The cutscene's last cut, low by the drawbridge: its event lowered the deck as \
               the herald came, and the herald flares as it glides over",
        eye: [-6.7, 1.05 + LIFT, 5.3],
        target: [-2.3, 1.2 + LIFT, 8.0],
        hour: 18.9,
        warmup_secs: 3.0,
        on_arrive: &[CINEMATIC_FROM_BRIDGE],
        on_leave: &[CINEMATIC_STOP],
    },
    DemoView {
        key: "script_story_talk",
        name: "Talking to the keeper: its conversation is a Yarn file (dialogue/keeper.yarn), \
               the first meeting's node of its Start group, the keeper bowing as it begins",
        // Between the keeper and the seal, outside the wisps' ring, a little off its front:
        // the brazier behind it.
        eye: [7.8, 1.7 + LIFT, 2.3],
        target: [5.6, 1.2 + LIFT, 3.6],
        hour: 18.9,
        warmup_secs: 2.0,
        on_arrive: &[
            STORY_FRESH[0],
            STORY_FRESH[1],
            KEEPER_TALK[0],
            KEEPER_TALK[1],
            KEEPER_TALK[2],
            KEEPER_TALK[3],
        ],
        on_leave: &[KEEPER_BYE[0], KEEPER_BYE[1]],
    },
    DemoView {
        key: "script_story_quest",
        name: "The keeper's quest follows the facts by itself: the seal's script sets \
               $runes_lit, so two runes touched read 2 of 3 on the HUD's tracker",
        eye: [6.0, 1.9 + LIFT, -3.2],
        target: [9.4, 1.4 + LIFT, 0.3],
        hour: 18.9,
        warmup_secs: 1.6,
        on_arrive: &[STORY_FRESH[0], QUEST_TAKEN[0], SEAL_TWO, QUEST_TAKEN[1]],
        on_leave: &[],
    },
    DemoView {
        key: "script_story_journal",
        name: "The quest in the journal: its giver, its objectives and their progress, kept \
               up to date from the same facts",
        eye: [6.0, 1.9 + LIFT, -3.2],
        target: [9.4, 1.4 + LIFT, 0.3],
        hour: 18.9,
        warmup_secs: 1.2,
        on_arrive: &[(
            "ui.show",
            r#"{"screen": "journal", "select": "sealed_bridge"}"#,
        )],
        on_leave: &[
            ("ui.hide", r#"{"screen": "journal", "instant": true}"#),
            ("ui.hide", r#"{"screen": "hud", "instant": true}"#),
        ],
    },
    DemoView {
        key: "script_story_spots",
        name: "A choice made by walking: the captain asks who speaks for the company, and the \
               view rises over the muster while the world slows; a ring glows at each place \
               to stand: hold the rank, step past him, lean in to his ear, slip behind him; \
               two are skill checks, their odds over their rings",
        // South-east of the captain over his shoulder, a lantern beyond him: the view from
        // above keeps this heading.
        eye: [-7.0, 2.6 + LIFT, 11.6],
        target: [-9.0, 0.9 + LIFT, 5.6],
        hour: 18.9,
        // The first line read through, then the view's 0.8 s rise.
        warmup_secs: 1.6,
        on_arrive: &[
            STORY_FRESH[0],
            STORY_FRESH[1],
            MUSTER_TALK[0],
            MUSTER_TALK[1],
            MUSTER_TALK[2],
            MUSTER_TALK[3],
        ],
        on_leave: &[],
    },
    DemoView {
        key: "script_story_spots_walk",
        name: "Walking to his ear: the recruit leaves the rank for the captain's shoulder and \
               stands in its ring; the whisper's skill check is rolled over the ring, and the \
               soldiers turn their heads to watch and mutter",
        // Follows script_story_spots: its choice is still open.
        eye: [-7.0, 2.6 + LIFT, 11.6],
        target: [-9.0, 0.9 + LIFT, 5.6],
        hour: 18.9,
        // The picture comes the tour's settling frames after the move: the ring picked (0.7 s
        // of standing), its roll over it for 2.8 s while the reply waits 1.6 s.
        warmup_secs: 0.0,
        on_arrive: &[MUSTER_TO_EAR],
        on_leave: &[],
    },
    DemoView {
        key: "script_story_spots_after",
        name: "The whisper taken: the view comes back down, the world's pace returns, the \
               captain nods and the conversation goes on from the place chosen",
        // In front of the captain, the recruit at his right shoulder; looking down onto the
        // cobbles, so the lit field beyond the wall stays out of the picture.
        eye: [-7.4, 2.4 + LIFT, 4.6],
        target: [-8.8, 1.2 + LIFT, 7.3],
        hour: 18.9,
        warmup_secs: 1.6,
        on_arrive: &[],
        on_leave: &[MUSTER_BYE[0], MUSTER_BYE[1], MUSTER_BYE[2]],
    },
    DemoView {
        key: "script_story_quest_marker",
        name: "The quest the muster started (quests/dawn_parley.quest): the whisper took it \
               down the adviser's branch by itself, the HUD's tracker says what is next and a \
               quest marker stands over the drawbridge, where to wait at the captain's side",
        // Behind the rank, looking down past the captain to the drawbridge on the left.
        eye: [-6.5, 3.6 + LIFT, 2.0],
        target: [-5.6, 1.0 + LIFT, 8.8],
        hour: 18.9,
        warmup_secs: 1.2,
        on_arrive: &[HUD_ON],
        on_leave: &[HUD_OFF],
    },
    DemoView {
        key: "script_paused",
        name: "Paused at a breakpoint: the director waits on its line with the arrow, each \
               local's value beside the line that set it; the courtyard's time holds with it",
        eye: [0.5, 2.2 + LIFT, -5.9],
        target: [0.0, 2.05 + LIFT, -9.0],
        hour: 18.9,
        warmup_secs: 1.0,
        on_arrive: &[PAUSE_AT_GLOW, BOARD_AT_UPDATE],
        on_leave: &[GO_ON, BOARD_AT_TOP],
    },
    DemoView {
        key: "script_error",
        name: "A typo while the game runs: the board marks the failing line with the error and \
               how often it repeated; the rest of the courtyard keeps running",
        eye: [0.5, 2.2 + LIFT, -5.9],
        target: [0.0, 2.05 + LIFT, -9.0],
        hour: 18.9,
        warmup_secs: 1.0,
        on_arrive: &[("script.edit", TYPO), BOARD_AT_UPDATE],
        on_leave: &[("script.edit", FIX), BOARD_AT_TOP, PROFILE_RESET],
    },
];

fn mesh(shape: Shape, material: StandardMaterial) -> MeshRenderer {
    MeshRenderer::new(shape, material)
}

/// A state board on a walnut easel at `center` (its middle), turned `yaw`, drawing the machine
/// of the entity named `target`.
fn state_easel(
    commands: &mut Commands,
    at: &dyn Fn(f64, f64, f64) -> Transform,
    center: [f64; 3],
    yaw: f32,
    target: &str,
) {
    let walnut = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_tint(0.38, 0.27, 0.2);
    let [sx, sy, sz] = center;
    let turn = Quat::from_rotation_y(yaw);
    let local = |x: f64, y: f64, z: f64| {
        let o = turn.as_dquat() * DVec3::new(x, y, z);
        at(sx + o.x, sy + o.y, sz + o.z).with_rotation(turn)
    };
    commands.spawn((
        Name::new("State board frame"),
        local(0.0, 0.0, -0.08),
        mesh(
            Shape::RoundedCuboid {
                size: [3.45, 2.25, 0.14],
                radius: 0.04,
                segments: 0,
            },
            walnut,
        ),
    ));
    for side in [-1.0, 1.0] {
        commands.spawn((
            Name::new("State board post"),
            local(side * 1.6, 1.55 - sy, -0.17),
            mesh(
                Shape::RoundedCuboid {
                    size: [0.13, 3.1, 0.13],
                    radius: 0.03,
                    segments: 0,
                },
                walnut,
            ),
        ));
    }
    commands.spawn((
        Name::new("State board"),
        local(0.0, 0.0, 0.0),
        mesh(
            Shape::Quad { size: [3.2, 2.0] },
            StandardMaterial::color(0.02, 0.022, 0.026),
        )
        .without_shadows(),
        StateBoard::new(target),
    ));
}

/// The innkeeper, the notice board and the wolf dens its jobs send you to (each builds itself
/// in its script's `construct`).
fn spawn_board_jobs(commands: &mut Commands, at: &dyn Fn(f64, f64, f64) -> Transform) {
    let [ix, _, iz] = INNKEEPER;
    commands.spawn((
        Name::new(INNKEEPER_NAME),
        at(ix, 0.0, iz).with_rotation(Quat::from_rotation_y(INNKEEPER_YAW)),
        Talk {
            tags: vec!["innkeeper".into(), "gossip".into()],
            ..Default::default()
        },
        Interactable {
            verb: "Talk".into(),
            reach_m: 2.6,
            offset: Vec3::new(0.0, 1.5, 0.0),
            ..Default::default()
        },
        Script::new(INNKEEPER_SCRIPT),
    ));
    let [nx, _, nz] = NOTICE;
    commands.spawn((
        Name::new(NOTICE_NAME),
        at(nx, 0.0, nz).with_rotation(Quat::from_rotation_y(NOTICE_YAW)),
        Interactable {
            verb: "Read".into(),
            reach_m: 2.4,
            offset: Vec3::new(0.0, 1.5, 0.2),
            ..Default::default()
        },
        Script::new(NOTICE_SCRIPT),
    ));
    for (d, (name, [dx, _, dz], place, look)) in DENS.into_iter().enumerate() {
        commands.spawn((
            Name::new(name),
            at(dx, 0.0, dz),
            Script::new(DEN_SCRIPT).with_props(serde_json::json!({ "look": look })),
        ));
        for (k, (ox, oz, yaw)) in WOLVES.into_iter().enumerate() {
            commands.spawn((
                Name::new(format!("{name} wolf {}", k + 1)),
                at(dx + ox, 0.0, dz + oz).with_rotation(Quat::from_rotation_y(yaw)),
                Interactable {
                    verb: "Strike".into(),
                    reach_m: 2.2,
                    ..Default::default()
                },
                Script::new(WOLF_SCRIPT).with_props(serde_json::json!({
                    "den": place,
                    "coat": (k as f64 * 0.37 + d as f64 * 0.5) % 1.0,
                })),
            ));
        }
    }
}

/// Spawns the courtyard's stone, braziers, lever, code board and director around `origin`
/// (on the ground there).
pub fn spawn_demo(commands: &mut Commands, origin: DVec3) {
    let at =
        |x: f64, y: f64, z: f64| Transform::from_translation(origin + DVec3::new(x, y + LIFT, z));
    let cobbles = StandardMaterial::preset(MaterialPreset::Cobblestone).with_triplanar_world();
    let marble = StandardMaterial::preset(MaterialPreset::Marble);
    let granite = StandardMaterial::preset(MaterialPreset::Rock).with_tint(0.62, 0.6, 0.58);
    let iron = StandardMaterial::color(0.045, 0.043, 0.042)
        .with_metallic(0.85)
        .with_roughness(0.55);
    let brass = StandardMaterial::color(0.78, 0.56, 0.26)
        .with_metallic(1.0)
        .with_roughness(0.28);
    let walnut = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_tint(0.38, 0.27, 0.2);

    // The floor: cobbles in a ring of marble curb stones, a dark polished disc in the middle
    // with a brass inlay where the orrery stands. Floor and curbs reach down to the pad.
    commands.spawn((
        Name::new("Courtyard floor"),
        at(0.0, -0.13 - LIFT / 2.0, 0.0),
        mesh(
            Shape::Cylinder {
                radius: FLOOR_RADIUS as f32,
                height: (0.3 + LIFT) as f32,
                segments: 96,
            },
            cobbles,
        ),
    ));
    let curb_stones = 36;
    let curb_r = FLOOR_RADIUS + 0.25;
    let curb_len = (std::f64::consts::TAU * curb_r / curb_stones as f64 - 0.04) as f32;
    for i in 0..curb_stones {
        let a = i as f64 / curb_stones as f64 * std::f64::consts::TAU;
        commands.spawn((
            Name::new(format!("Curb stone {}", i + 1)),
            at(a.cos() * curb_r, 0.06 - LIFT / 2.0, a.sin() * curb_r).with_rotation(
                Quat::from_rotation_y(-(a as f32) + std::f32::consts::FRAC_PI_2),
            ),
            mesh(
                Shape::RoundedCuboid {
                    size: [curb_len, (0.24 + LIFT) as f32, 0.5],
                    radius: 0.04,
                    segments: 0,
                },
                marble,
            ),
        ));
    }
    commands.spawn((
        Name::new("Orrery dais"),
        at(0.0, 0.035, 0.0),
        mesh(
            Shape::Cylinder {
                radius: 3.4,
                height: 0.07,
                segments: 64,
            },
            StandardMaterial::preset(MaterialPreset::Marble)
                .with_tint(0.16, 0.17, 0.2)
                .with_roughness(0.12)
                .with_triplanar_world(),
        ),
    ));
    commands.spawn((
        Name::new("Dais inlay"),
        at(0.0, 0.07, 0.0),
        mesh(
            Shape::Torus {
                radius: 3.4,
                tube: 0.035,
                segments: 96,
            },
            brass,
        ),
    ));

    // The code board: a walnut easel holding the director script's source.
    let [bx, by, bz] = BOARD;
    commands.spawn((
        Name::new("Code board frame"),
        at(bx, by, bz - 0.08),
        mesh(
            Shape::RoundedCuboid {
                size: [3.85, 2.5, 0.14],
                radius: 0.04,
                segments: 0,
            },
            walnut,
        ),
    ));
    for side in [-1.0, 1.0] {
        commands.spawn((
            Name::new("Code board post"),
            at(bx + side * 1.78, 1.68, bz - 0.17),
            mesh(
                Shape::RoundedCuboid {
                    size: [0.13, 3.36, 0.13],
                    radius: 0.03,
                    segments: 0,
                },
                walnut,
            ),
        ));
    }
    commands.spawn((
        Name::new("Code board"),
        at(bx, by, bz),
        mesh(
            Shape::Quad { size: [3.6, 2.25] },
            StandardMaterial::color(0.02, 0.022, 0.026),
        )
        .without_shadows(),
        CodeBoard {
            // Big enough to read from the board's tour stop; the props and `update` fit.
            lines: 28,
            ..CodeBoard::new(COURTYARD_SCRIPT)
        },
    ));

    // The profile board, on its own easel to the code board's right, turned to the middle.
    let [px, py, pz] = PROFILE_BOARD;
    let turn = Quat::from_rotation_y(PROFILE_BOARD_YAW);
    let local = |x: f64, y: f64, z: f64| {
        let o = turn.as_dquat() * DVec3::new(x, y, z);
        at(px + o.x, py + o.y, pz + o.z).with_rotation(turn)
    };
    commands.spawn((
        Name::new("Profile board frame"),
        local(0.0, 0.0, -0.08),
        mesh(
            Shape::RoundedCuboid {
                size: [3.85, 2.5, 0.14],
                radius: 0.04,
                segments: 0,
            },
            walnut,
        ),
    ));
    for side in [-1.0, 1.0] {
        commands.spawn((
            Name::new("Profile board post"),
            local(side * 1.78, 1.68 - py, -0.17),
            mesh(
                Shape::RoundedCuboid {
                    size: [0.13, 3.36, 0.13],
                    radius: 0.03,
                    segments: 0,
                },
                walnut,
            ),
        ));
    }
    commands.spawn((
        Name::new("Profile board"),
        local(0.0, 0.0, 0.0),
        mesh(
            Shape::Quad { size: [3.6, 2.25] },
            StandardMaterial::color(0.02, 0.022, 0.026),
        )
        .without_shadows(),
        ProfileBoard::default(),
    ));

    // The graph board, on the code board's left, and the crystal its graph runs.
    let [gx, gy, gz] = GRAPH_BOARD;
    let turn = Quat::from_rotation_y(GRAPH_BOARD_YAW);
    let local = |x: f64, y: f64, z: f64| {
        let o = turn.as_dquat() * DVec3::new(x, y, z);
        at(gx + o.x, gy + o.y, gz + o.z).with_rotation(turn)
    };
    commands.spawn((
        Name::new("Graph board frame"),
        local(0.0, 0.0, -0.08),
        mesh(
            Shape::RoundedCuboid {
                size: [3.85, 2.5, 0.14],
                radius: 0.04,
                segments: 0,
            },
            walnut,
        ),
    ));
    for side in [-1.0, 1.0] {
        commands.spawn((
            Name::new("Graph board post"),
            local(side * 1.78, 1.68 - gy, -0.17),
            mesh(
                Shape::RoundedCuboid {
                    size: [0.13, 3.36, 0.13],
                    radius: 0.03,
                    segments: 0,
                },
                walnut,
            ),
        ));
    }
    commands.spawn((
        Name::new("Graph board"),
        local(0.0, 0.0, 0.0),
        mesh(
            Shape::Quad { size: [3.6, 2.25] },
            StandardMaterial::color(0.02, 0.022, 0.026),
        )
        .without_shadows(),
        GraphBoard::new(CRYSTAL_GRAPH),
    ));
    let [cx, cy, cz] = CRYSTAL;
    commands.spawn((
        Name::new("Crystal pedestal"),
        at(cx, (cy - 0.42) / 2.0, cz),
        mesh(
            Shape::Cylinder {
                radius: 0.2,
                height: (cy - 0.42) as f32,
                segments: 24,
            },
            granite,
        ),
    ));
    commands.spawn((
        Name::new("Crystal pedestal cap"),
        at(cx, cy - 0.4, cz),
        mesh(
            Shape::Cylinder {
                radius: 0.27,
                height: 0.05,
                segments: 32,
            },
            brass,
        ),
    ));
    commands.spawn((
        Name::new(CRYSTAL_NAME),
        at(cx, cy, cz).with_scale(Vec3::new(1.0, 1.9, 1.0)),
        mesh(
            Shape::Sphere {
                radius: 0.17,
                segments: 6,
            },
            StandardMaterial::color(0.05, 0.12, 0.16)
                .with_roughness(0.08)
                .with_emissive([0.25, 0.75, 1.0], 14.0),
        ),
        PointLight {
            color: [0.25, 0.75, 1.0],
            intensity_lm: 1500.0,
            range: 9.0,
            radius: 0.15,
        },
        Interactable {
            verb: "Flare".into(),
            reach_m: 2.5,
            ..Default::default()
        },
        Script::new(CRYSTAL_GRAPH),
    ));

    // The portcullis, built by its script, and its state board on an easel beside it.
    let [gx, _, gz] = GATE;
    commands.spawn((
        Name::new(GATE_NAME),
        at(gx, 0.0, gz).with_rotation(Quat::from_rotation_y(GATE_YAW)),
        Interactable {
            verb: "Raise".into(),
            reach_m: 3.0,
            offset: Vec3::new(0.0, 1.2, 0.0),
            ..Default::default()
        },
        // It won't close on the player (the play mode's pilot).
        Script::new(GATE_SCRIPT).with_props(serde_json::json!({ "blocker": "Pilot" })),
    ));
    state_easel(commands, &at, STATE_BOARD, STATE_BOARD_YAW, GATE_NAME);

    // The rune seal, built by its script with its three rune stones, and its own state board.
    let [rx, _, rz] = SEAL;
    commands.spawn((
        Name::new(SEAL_NAME),
        at(rx, 0.0, rz).with_rotation(Quat::from_rotation_y(SEAL_YAW)),
        Script::new(SEAL_SCRIPT),
    ));
    state_easel(commands, &at, SEAL_BOARD, SEAL_BOARD_YAW, SEAL_NAME);
    // Its keeper, who talks (Yarn dialogue) and gives the quest to open it.
    let [kx, _, kz] = KEEPER;
    commands.spawn((
        Name::new(KEEPER_NAME),
        at(kx, 0.0, kz).with_rotation(Quat::from_rotation_y(KEEPER_YAW)),
        Interactable {
            verb: "Talk".into(),
            reach_m: 2.6,
            offset: Vec3::new(0.0, 1.5, 0.0),
            ..Default::default()
        },
        Script::new(KEEPER_SCRIPT),
    ));
    // The captain and his company; his spots are his children, so they go where he goes.
    let [mx, _, mz] = MUSTER;
    commands
        .spawn((
            Name::new(CAPTAIN_NAME),
            at(mx, 0.0, mz).with_rotation(Quat::from_rotation_y(MUSTER_YAW)),
            Interactable {
                verb: "Talk".into(),
                reach_m: 2.6,
                offset: Vec3::new(0.0, 1.5, 0.0),
                ..Default::default()
            },
            Script::new(CAPTAIN_SCRIPT).with_props(serde_json::json!({ "recruit": true })),
        ))
        .with_children(|c| {
            for (name, [x, y, z], radius_m) in MUSTER_SPOTS {
                c.spawn((
                    Name::new(format!("Spot {name}")),
                    Transform::from_xyz(x, y, z),
                    StorySpot {
                        name: name.into(),
                        radius_m,
                    },
                ));
            }
        });
    // The drawbridge, built by its script and run by its timeline.
    let [bx, _, bz] = BRIDGE;
    commands.spawn((
        Name::new(BRIDGE_NAME),
        at(bx, 0.0, bz).with_rotation(Quat::from_rotation_y(BRIDGE_YAW)),
        Interactable {
            verb: "Lower or raise".into(),
            reach_m: 3.5,
            offset: Vec3::new(0.0, 1.0, 1.2),
            ..Default::default()
        },
        Script::new(BRIDGE_SCRIPT).with_props(serde_json::json!({ "span": 3.4, "width": 2.2 })),
    ));
    spawn_board_jobs(commands, &at);

    let [px, _, pz] = PATROL;
    commands.spawn((
        Name::new(PATROL_NAME),
        at(px, 0.0, pz),
        Script::new(PATROL_SCRIPT).with_props(serde_json::json!({
            "a": [-1.6, 5.4, -3.8],
            "b": [-1.6, 5.8, 3.8],
            "c": [2.2, 6.2, 0.0],
            "speed": 1.8,
        })),
    ));

    spawn_cinematic(commands, at(0.0, 0.0, 0.0));

    // Four braziers on the diagonals, cold until the ritual lights them.
    for i in 0..4 {
        let a = (i as f64 + 0.5) * std::f64::consts::FRAC_PI_2;
        let (x, z) = (a.cos() * BRAZIER_RADIUS, a.sin() * BRAZIER_RADIUS);
        commands
            .spawn((Name::new(format!("Brazier {}", i + 1)), at(x, 0.0, z)))
            .with_children(|b| {
                b.spawn((
                    Transform::from_xyz(0.0, 0.42, 0.0),
                    mesh(
                        Shape::Cylinder {
                            radius: 0.24,
                            height: 0.84,
                            segments: 24,
                        },
                        granite,
                    ),
                ));
                b.spawn((
                    Transform::from_xyz(0.0, 1.06, 0.0)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::PI)),
                    mesh(
                        Shape::Cone {
                            radius: 0.52,
                            height: 0.44,
                            segments: 32,
                        },
                        iron,
                    ),
                ));
            });
    }

    // The lever on its stone pedestal: pulling it fires `pulled`, wired to the director's
    // `ritual`.
    let [lx, _, lz] = LEVER;
    // Facing the middle (its -Z toward the orrery).
    let facing = Quat::from_rotation_y(lx.atan2(lz) as f32);
    commands.spawn((
        Name::new("Lever pedestal"),
        at(lx, 0.5, lz).with_rotation(facing),
        mesh(
            Shape::RoundedCuboid {
                size: [0.62, 1.0, 0.46],
                radius: 0.05,
                segments: 0,
            },
            granite,
        ),
    ));
    commands
        .spawn((
            Name::new("Ritual lever"),
            at(lx, 1.025, lz).with_rotation(facing),
            mesh(
                Shape::RoundedCuboid {
                    size: [0.16, 0.05, 0.42],
                    radius: 0.015,
                    segments: 0,
                },
                brass,
            ),
            Interactable {
                verb: "Pull".into(),
                reach_m: 2.5,
                ..Default::default()
            },
            // Its `pulled` signal wired to the director's ritual and the crystal graph's `flare`
            // custom event, as the Details panel does.
            Script::new(LEVER_SCRIPT)
                .connect("pulled", DIRECTOR, "ritual")
                .connect("pulled", CRYSTAL_NAME, "flare"),
        ))
        .with_children(|l| {
            l.spawn((
                Name::new("Lever arm"),
                Transform::from_xyz(0.0, 0.02, 0.0).with_rotation(Quat::from_rotation_x(-0.55)),
            ))
            .with_children(|arm| {
                arm.spawn((
                    Transform::from_xyz(0.0, 0.3, 0.0),
                    mesh(
                        Shape::Cylinder {
                            radius: 0.022,
                            height: 0.6,
                            segments: 12,
                        },
                        iron,
                    ),
                ));
                arm.spawn((
                    Transform::from_xyz(0.0, 0.62, 0.0),
                    mesh(
                        Shape::Sphere {
                            radius: 0.055,
                            segments: 16,
                        },
                        StandardMaterial::color(0.42, 0.05, 0.04).with_roughness(0.3),
                    ),
                ));
            });
        });

    // The director: everything that moves or glows is its script's doing.
    commands.spawn((
        Name::new(DIRECTOR),
        at(0.0, 0.0, 0.0),
        Script::new(COURTYARD_SCRIPT),
    ));
}

/// The courtyard cutscene's player at `at` (the courtyard's middle), with its herald and its
/// three cameras placed where the cutscene starts them (cameras off until it looks through
/// them).
pub fn spawn_cinematic(commands: &mut Commands, at: Transform) {
    let camera = |fov: f32| Camera {
        active: false,
        ..Camera::perspective(fov)
    };
    let looking = |eye: [f64; 3], target: [f64; 3]| {
        Transform::from_xyz(eye[0], eye[1], eye[2])
            .looking_at(DVec3::new(target[0], target[1], target[2]), Vec3::Y)
    };
    commands
        .spawn((
            Name::new(CINEMATIC_NAME),
            at,
            crate::CutscenePlayer {
                path: CINEMATIC_PATH.into(),
                autoplay: false,
                ..Default::default()
            },
        ))
        .with_children(|c| {
            c.spawn((
                Name::new("Herald"),
                Transform::from_xyz(0.0, 4.6, 0.0),
                mesh(
                    Shape::Sphere {
                        radius: 0.24,
                        segments: 24,
                    },
                    StandardMaterial::color(0.3, 0.22, 0.1).with_emissive([1.0, 0.72, 0.36], 2.0),
                )
                .without_shadows(),
                PointLight {
                    color: [1.0, 0.72, 0.42],
                    intensity_lm: 0.0,
                    range: 9.0,
                    radius: 0.24,
                },
            ));
            for (name, eye, target, fov) in [
                ("Cam wide", [9.5, 8.6, 13.5], [0.0, 4.6, 0.0], 50.0),
                ("Cam herald", [2.48, 4.84, 1.94], [-0.48, 4.18, 2.72], 44.0),
                ("Cam bridge", [-6.7, 1.05, 5.3], [-2.3, 1.2, 8.0], 40.0),
            ] {
                c.spawn((Name::new(name), looking(eye, target), camera(fov)));
            }
        });
}
