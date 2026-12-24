#![doc = include_str!("../README.md")]

pub mod api;
pub mod atlas;
pub mod bubbles;
pub mod color;
pub mod crafting;
pub mod data;
pub mod demo;
pub mod dialogue;
pub mod draw;
pub mod el;
pub mod feature;
pub mod flight;
pub mod gilt;
pub mod hud;
pub mod icons;
pub mod input;
pub mod inventory;
pub mod items;
pub mod kit;
pub mod layout;
pub mod loading;
pub mod localmap;
pub mod map;
pub mod menus;
pub mod node;
pub mod planet_noise;
pub mod quests;
pub mod saves;
pub mod screens;
pub mod settings_help;
pub mod shop;
pub mod skills;
pub mod style;
pub mod subtitles;
pub mod text;
pub mod theme;
pub mod title;
pub mod toast;
pub mod wheel;
pub mod widgets;
pub mod worldmap;

pub use color::Color;
pub use data::UiData;
pub use draw::{DrawCtx, Painters};
pub use el::El;
pub use feature::UiFeature;
pub use icons::IconLibrary;
pub use input::{UiEvent, UiInputCapture, UiInputState};
pub use layout::{UiSettings, UiViewport};
pub use node::*;
pub use screens::{ScreenRegistry, hide, hide_all, show};
pub use style::{Fill, Shadow, Style, StylePatch, Val, pct};
pub use theme::{Palette, Theme};

use engine_core::prelude::*;
use engine_render::RenderAppExt;

/// Everything needed to build UI.
pub mod prelude {
    pub use crate::color::Color;
    pub use crate::data::UiData;
    pub use crate::el::El;
    pub use crate::input::{UiEvent, UiInputCapture};
    pub use crate::layout::UiSettings;
    pub use crate::node::*;
    pub use crate::screens::ScreenRegistry;
    pub use crate::style::*;
    pub use crate::theme::Theme;
    pub use crate::{UiPlugin, hide, show};
}

/// The UI: layout, text, theming, input, screens, the `ui.*` API and the render feature.
///
/// Works without a GPU (layout, input and events run; nothing is drawn) and without the
/// input plugin (the UI is then driven only through the API).
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Theme>()
            .init_resource::<gilt::field::Typing>()
            .init_resource::<UiSettings>()
            .init_resource::<UiViewport>()
            .init_resource::<UiData>()
            .init_resource::<text::Fonts>()
            .init_resource::<text::TextLayouts>()
            .init_resource::<draw::UiAtlases>()
            .init_resource::<IconLibrary>()
            .init_resource::<draw::DrawList>()
            .init_resource::<layout::UiDrawOrder>()
            .init_resource::<layout::UiLayout>()
            .init_resource::<Painters>()
            .init_resource::<ScreenRegistry>()
            .init_resource::<UiInputState>()
            .init_resource::<UiInputCapture>()
            .init_resource::<input::UiEventLog>()
            .add_message::<UiEvent>();

        register_types(app);

        app.world
            .resource_mut::<ScreenRegistry>()
            .add(
                "layout",
                "Any UI tree from JSON in `layout` (give it a `key` to open several).",
                r#"{"key": "quest_log", "modal": false, "layout": {"class": "panel", "style": {"width": 320}, "children": [{"text": "Find the relay", "class": "heading"}]}}"#,
                screens::build_layout,
            );

        {
            let mut painters = app.world.resource_mut::<Painters>();
            widgets::add_painters(&mut painters);
            hud::add_painters(&mut painters);
            map::add_painters(&mut painters);
            localmap::add_painters(&mut painters);
            worldmap::add_painters(&mut painters);
            wheel::add_painters(&mut painters);
            skills::add_painters(&mut painters);
            crafting::add_painters(&mut painters);
            gilt::add_painters(&mut painters);
            flight::add_painters(&mut painters);
            painters.add("brass_socket_state", kit::brass::paint_socket_state);
            painters.add("brass_split_ring", kit::brass::paint_split_ring);
            saves::add_painters(&mut painters);
            title::add_painters(&mut painters);
            loading::add_painters(&mut painters);
            settings_help::add_painters(&mut painters);
        }
        app.init_resource::<items::ItemDatabase>()
            .init_resource::<dialogue::DialogueLibrary>()
            .init_resource::<map::MapData>()
            .init_resource::<localmap::LocalMap>()
            .init_resource::<worldmap::WorldMap>()
            .init_resource::<hud::MarkerSettings>()
            .init_resource::<quests::QuestLog>()
            .init_resource::<skills::SkillTree>()
            .init_resource::<crafting::RecipeBook>()
            .init_resource::<saves::SaveSlots>()
            .init_resource::<menus::PauseState>()
            .init_resource::<menus::MapScreen>();
        {
            let mut screens = app.world.resource_mut::<ScreenRegistry>();
            screens.add(
                "inventory",
                "The player's bag, equipment and item details, with drag and drop. `owner` names the entity with the Inventory (default: Player).",
                r#"{"owner": "Player", "tab": 0}"#,
                inventory::build_screen,
            );
            screens.add(
                "shop",
                "Buy from and sell to a merchant. `vendor` names the entity with the Vendor, `owner` the buyer (default: Player), `mode` \"buy\" or \"sell\".",
                r#"{"vendor": "Merchant", "mode": "buy"}"#,
                shop::build_screen,
            );
            screens.add(
                "dialogue",
                "A two-person conversation. `tree` is a DialogueLibrary id or a whole tree; `node` starts elsewhere; `speed` is characters per second (0 = instant).",
                r#"{"tree": "merchant_intro"}"#,
                dialogue::build_screen,
            );
            screens.add(
                "hud",
                "The in-game HUD bound to UiData (player.*, quest.*, abilities, weapon.*, prompt.*, location.*) and MapData. `portrait` names the player's portrait icon.",
                r#"{"portrait": "portrait:pilot"}"#,
                hud::build_screen,
            );
            screens.add(
                "map",
                "The star map: zoom 0-1 surface, 1-2 planet globe, 2-3 star system, 3-4 galaxy. `system`/`planet` pick what the inner levels show; `select` an item ({\"type\": \"poi\", \"id\": ...}); `focus: true` opens looking at it.",
                r#"{"zoom": 1.4}"#,
                map::build_screen,
            );
            screens.add(
                "journal",
                "The quest journal: active and finished quests by kind, with objectives, rewards, who gave them and a live map of where they lead. Track a quest here. `select` a quest id, `tab` \"active\" or \"finished\".",
                r#"{"select": "silent_relay"}"#,
                quests::build_screen,
            );
            screens.add(
                "wheel",
                "The quick-select wheel: weapons, items and abilities around a ring, picked by pointing (mouse or either stick), a click, Enter or A, or a number key. The world slows to `slow` (default 0.2) while it is open. `items` are slots (id, icon, label, kind, count, details, color, action, data, disabled, instant = used at once, not taken in hand; default: UiData wheel.items); `current` is the id in hand; `hold` (a key name like \"Tab\") and/or `hold_pad` (a pad button like \"LeftBumper\") pick the pointed slot when released; `verb` names what picking does in the hints and the note (default \"Equip\"; an orders wheel passes \"Order\").",
                r#"{"current": "pistol", "slow": 0.2, "hold": "Tab"}"#,
                wheel::build_screen,
            );
            screens.add(
                "crafting",
                "The crafting bench: recipes by station (alchemy, smithing, tinkering) with what each makes and needs from the bag; pick how many and craft (a timed build-up, then the items land in the bag). `station` opens a bench, `select` a recipe id, `owner` the crafter (default Player).",
                r#"{"station": "alchemy", "select": "r_potion_mana"}"#,
                crafting::build_screen,
            );
            screens.add(
                "skills",
                "The skill tree: branches of passive, active and ultimate skills linked by prerequisites, with ranks, point costs and level gates (SkillTree). Pick a node for its details; learn with the button, Space or X; reset with R or Y. `select` a skill id.",
                r#"{"select": "c_momentum"}"#,
                skills::build_screen,
            );
            screens.add(
                "saves",
                "Save and load: the game's save slots (SaveSlots) as cards with a painted view of where each was made, chapter, place, level, play time and date. Load (after a confirm), save into a new slot or over one, delete. Sends game.load:<id>, game.save:<id>, game.delete_save:<id>. `mode` \"load\" or \"save\", `select` a slot id.",
                r#"{"mode": "load"}"#,
                saves::build_screen,
            );
            screens.add(
                "title",
                "The title screen over a turning view of the home world and the galaxy: Continue (the newest save in SaveSlots), New Game (sends game.new), Load Game, Settings and Quit (asks, then sends game.exit).",
                "{}",
                title::build_screen,
            );
            screens.add(
                "loading",
                "The loading screen for travel: the destination planet (MapData id, default the player's) turning slowly, its name, `place`, description and facts, a progress bar with loading stages, a spinner and fading tips. `progress` names a data path the game writes 0..1 to; without it the bar fills over `simulate_s` seconds from `at`. Waits for Enter or a click when done (`hold`, default true), then sends game.loading_done. `tips` replaces the tip list, `tip` picks the first.",
                r#"{"planet": "veyra", "place": "Hollow Reach", "simulate_s": 6.0}"#,
                loading::build_screen,
            );
            screens.add(
                "pause",
                "The pause menu (stops game time while open): resume, inventory, journal, map, settings, save, quit.",
                "{}",
                menus::build_pause,
            );
            screens.add(
                "settings",
                "Settings: gameplay, video (RenderSettings), audio, controls (InputMap, rebinding) and interface (UiSettings, accent color). `tab` 0-4 or a name.",
                r#"{"tab": "video"}"#,
                menus::build_settings,
            );
            screens.add(
                "confirm",
                "A yes/no dialog: title, text, confirm (label), cancel (label), action (sent on confirm), danger.",
                r#"{"title": "Quit to title?", "text": "Unsaved progress will be lost.", "confirm": "Quit", "action": "game.quit", "danger": true}"#,
                menus::build_confirm,
            );
        }

        app.add_systems(
            PreUpdate,
            input::ui_input_system.after(engine_input::update_actions_system),
        )
        .add_systems(
            PreUpdate,
            gilt::field::typing_system
                .after(engine_input::apply_input_events_system)
                .before(engine_input::update_actions_system),
        )
        .add_systems(Update, ui_screens_system)
        .add_systems(
            PostUpdate,
            (ui_frame_system, input::log_events_system)
                .chain()
                .in_set(UpdateSet::AfterPropagate),
        )
        .add_message::<engine_world::WorldShift>()
        .add_systems(
            PostUpdate,
            layout::follow_world_shift.in_set(engine_world::WorldShiftSet::Apply),
        )
        .add_render_feature(UiFeature::default());

        api::register(app);
        inventory::register_api(app);
        shop::register_api(app);
        dialogue::register_api(app);
        hud::register_api(app);
        bubbles::register(app);
        map::register_api(app);
        quests::register_api(app);
        skills::register_api(app);
        crafting::register_api(app);
        saves::register_api(app);
    }
}

fn register_types(app: &mut App) {
    app.register_component::<Node>(
        "A UI element: theme `classes` plus an inline `style` and per-state patches (hover, pressed, focused, selected, disabled). Logical px.",
    )
    .register_component::<Interaction>(
        "UI state: hovered/pressed/focused (set by the UI), selected/disabled (set by the game).",
    )
    .register_component::<Text>(
        "Text in a UI node: markup [b] [i] [color=#hex] [size=N], bindings {path} and {@Entity.Component.field}, typewriter `reveal` (characters).",
    )
    .register_component::<Icon>(
        "An SVG icon or portrait fitted to the node (`ui.icons` lists names), with tint, flip and desaturate.",
    )
    .register_component::<OnClick>(
        "Action string sent as a UiEvent when the node is clicked or accepted, e.g. \"shop.buy\".",
    )
    .register_component::<Focusable>("Reachable with arrow keys, d-pad and left stick.")
    .register_component::<Tooltip>("Tooltip (title, rich text, title color) shown on hover or focus.")
    .register_component::<Draggable>("Can be dragged; `payload` travels to the drop target.")
    .register_component::<DropTarget>(
        "Accepts drops whose payload starts with one of `accepts` (empty = all); `slot` names it.",
    )
    .register_component::<ScrollState>("Scroll offset of an overflow: scroll node (physical px).")
    .register_component::<Screen>(
        "A top-level screen: key, modal (takes keyboard/gamepad and blocks game input), layer, closable.",
    )
    .register_component::<WorldAnchor>(
        "Pins a top-level UI node to a world position or entity (nameplates, markers); can clamp to screen edges and fade with distance (m).",
    )
    .register_component::<CustomPaint>("Drawn by a custom painter by `kind` (maps, charts).")
    .register_component::<UiId>("Stable name of a UI node for events, ui.click and ui.tree.")
    .register_component::<widgets::Bar>(
        "Value bar painted in a bar_track node: value 0..1 or bind/bind_max (data paths), color/color2 gradient, segments, low (pulse threshold), label.",
    )
    .register_component::<saves::SaveThumb>(
        "A painted view for a save slot (paint: save_thumb): scene (valley, forest, village_night, snow, desert, orbit) and seed.",
    )
    .register_component::<loading::LoadingView>(
        "The loading screen's painted state (paint: loading_backdrop): time, progress, shown (eased bar), planet, tips, tip_from, ready_for.",
    )
    .register_component::<settings_help::SettingPreview>(
        "A settings row's live preview (paint: setting_preview): kind, the path it reads, min, max, decimals, suffix and accent index.",
    )
    .register_component::<title::TitleView>(
        "The title screen backdrop's clock (paint: title_backdrop): time in seconds.",
    )
    .register_component::<widgets::Cooldown>(
        "Cooldown sweep over a slot: remaining/total seconds (or bind/bind_total), label.",
    )
    .register_component::<widgets::KeyHint>(
        "Key prompt showing `key` on keyboard or `pad` (A, B, X, Y, LB, ...) on gamepad.",
    )
    .register_component::<widgets::Slider>(
        "Slider: value, min, max, step, bind (data path or $Resource.field), decimals, suffix.",
    )
    .register_component::<widgets::Toggle>("On/off switch writing a bool to `bind`.")
    .register_component::<input::Adjustable>(
        "Left/right adjusts this node (sends UiEvent::Adjust) instead of moving focus.",
    )
    .register_component::<items::Inventory>(
        "Bag slots [{item, count} or null], equipment {slot: {item, count}}, gold, max_weight (kg).",
    )
    .register_component::<items::Vendor>(
        "A merchant: name, portrait, greeting, stock [{item, count (0 = unlimited)}], markup, buy_rate, gold.",
    )
    .register_component::<toast::Toast>("A toast notification's timing (real seconds).")
    .register_resource::<items::ItemDatabase>(
        "Every item by id: name, icon, rarity 0-4, category, description, value (gold), stack, slot, stats, weight (kg).",
    )
    .register_resource::<dialogue::DialogueLibrary>(
        "Conversations by id: {start, speakers {id: {name, title, portrait, color, side}}, nodes {id: {speaker, text, choices [{text, next, action, requires}], next, action}}}.",
    )
    .register_component::<hud::Compass>(
        "Heading strip (paint: compass): bind (heading path), fov_deg. Shows the waypoint and nearby places.",
    )
    .register_component::<hud::Minimap>(
        "Round minimap (paint: minimap) of the player's planet around them: span_deg, heading (path).",
    )
    .register_component::<localmap::WorldCompass>(
        "Heading strip at walking scale (paint: world_compass), turned by the camera: fov_deg, range_m (places), tracked (path of the tracked quest's title). Shows LocalMap places and world markers.",
    )
    .register_component::<localmap::LocalMapView>(
        "Map sheet at walking scale (paint: local_map) of LocalMap: span_m across, span_range, center [x, z] (none follows the player), tracked. Wheel zooms, drag pans, Home recenters.",
    )
    .register_component::<hud::Crosshair>("Crosshair (paint: crosshair): spread 0..1 or bind.")
    .register_component::<gilt::GiltPortrait>("A portrait in a gold diamond frame (paint: gilt_portrait): picture (an icon or portrait:name).")
    .register_component::<gilt::GiltBar>("A vital bar that leans at its start and ends in a point (paint: gilt_bar): bind/max data paths, dark and lit colours, numbers, slant.")
    .register_component::<gilt::field::TextField>("A gilt text field (paint: gilt_field; gilt::field::field builds one): value, placeholder, max_len, bind (data path), submit (action on Enter).")
    .register_component::<gilt::GiltEffect>("Something on the body as a round gilt mark with a ring for its time left (paint: gilt_effect): icon, harmful, left (1..0; below 0 no ring), count.")
    .register_component::<gilt::GiltReticle>("An aiming reticle in gilt (paint: gilt_reticle): spread (ring across, logical px), tone (0 rest, 1 ready, 2 shaking, 3 loading), fill (0..1 loading arc; below 0 none).")
    .register_component::<gilt::GiltGait>("A ridden horse's gait as four diamonds, walk to gallop (paint: gilt_gait): bind (0 standing .. 4 galloping), blown (1: the lit ones burn red).")
    .register_component::<gilt::GiltDiamond>("A status or mark (paint: gilt_diamond): icon (a gilt_* picture is drawn as it is, others in a small diamond), lit, tint.")
    .register_component::<flight::FlightNavball>("A spacecraft's attitude ball with its markers, heading, speed and throttle (paint: flight_navball): prefix (data path; att, prograde, normal, radial, target, maneuver, mode, speed, throttle under it), forward and top (the ship's nose and top in its own axes).")
    .register_component::<flight::FlightStages>("A spacecraft's staging stack, next stage at the foot (paint: flight_stages): bind (data path of [{name, parts [{kind, count}], dv, fuel, active}]).")
    .register_component::<flight::FlightGauges>("Propellant, monopropellant and electric charge gauges (paint: flight_gauges): prefix (data path; fuel, mono, elec 0..1 under it).")
    .register_component::<flight::FlightRings>("Engine mounts as rings of dots for a small chip (paint: flight_rings): rings (counts from the middle out; a first 1 is the middle dot), lit.")
    .register_component::<flight::orbit::FlightOrbitMap>("An orbit map: bodies, the ship's path by legs with high and low points, target and burns with draggable handles (paint: flight_orbit_map): prefix (data path), action (sent as action:burn:axis:delta), yaw, pitch (90 top-down), zoom, selected (burn with handles, -1 none).")
    .register_component::<flight::FlightWarp>("A time-warp strip (paint: flight_warp): prefix (data path; steps, index, rails under it).")
    .register_component::<gilt::GiltRow>("A gilt menu row (paint: gilt_row): icon, word, rule (0 none, 1 faint, 2 plain) over it.")
    .register_component::<gilt::GiltSmoke>("A dark band behind gilt words (paint: gilt_smoke): fade (-1 left, 1 right, 0 all round), alpha, rule (1 top, 2 foot).")
    .register_component::<gilt::GiltCompass>("The heading as a fine gold line (paint: gilt_compass): fov_deg, tracked (data path of the followed quest's title).")
    .register_component::<gilt::GiltSlot>("A spell or ability bar slot (paint: gilt_slot): bind (data path of the slot: icon, key, cooldown, total, flash, short, held; prefix.count hides later slots).")
    .register_component::<gilt::GiltKey>("A key in a gilt diamond (paint: gilt_key): key (its words).")
    .register_component::<gilt::GiltWide>("A long bar pointed at both ends in a gold edge (paint: gilt_wide): bind/max data paths, dark and lit colours, numbers.")
    .register_component::<gilt::GiltCast>("The name of the spell just cast over a bar (paint: gilt_cast): bind (the bar's data prefix), slots.")
    .register_component::<gilt::GiltMinimap>("The local map round the player in a gold ring (paint: gilt_minimap): span_m across, tracked.")
    .register_component::<hud::GrappleSight>("Grapple sight (paint: grapple_sight): bind ($GrappleAim) to Movement's grapple aim; turn $GrappleReticle.enabled off when you draw it.")
    .register_component::<kit::brass::SocketState>(
        "What an item in a brass socket is doing (paint: brass_socket_state): cooldown, fill, acting, pips, ready, inert, color, label.",
    )
    .register_component::<kit::brass::SplitRing>(
        "How well a need is met, as a ring split green and red (paint: brass_split_ring): frac 0..1, idle, width.",
    )
    .register_component::<hud::TimeGauge>("Ring gauge of the engine's time scale (paint: time_gauge).")
    .register_component::<hud::MarkerDistance>("The distance label inside a world marker.")
    .register_component::<hud::MarkerArrow>("The edge arrow inside a world marker.")
    .register_component::<hud::Marker>(
        "World marker: title, subtitle, icon, color, show_distance. Pair with WorldAnchor on a top-level node.",
    )
    .register_resource::<localmap::LocalMap>(
        "The map at walking scale: title, subtitle, features [{kind (building, road, path, field, water, fence, wall, tree, rock, well, meadow), shape {shape: box {center [x, z], half [x, z], yaw} | line {points, width} | dot {at, radius}}, label}], places [{name, icon, at [x, z], discovered}], player {at, heading_deg}.",
    )
    .register_resource::<worldmap::WorldMap>(
        "The world map (paint: world_map, viewed through a LocalMapView): title, bounds [[min x, min z], [max x, max z]], coasts and lakes as closed rings of [x, z] (land = inside an odd number of coasts), rivers and roads [{id, name, kind, points, width_m}], places [{id, name, kind (city, waystation, dungeon, gate, region), at, discovered}]; engine_continent's continent.outline reads straight in.",
    )
    .register_resource::<menus::MapScreen>(
        "The map the pause menu and the journal open: screen (default \"map\", the star map), label, icon.",
    )
    .register_resource::<hud::MarkerSettings>(
        "Which HUD screen the world markers belong to (host, default \"hud\"): they fade with it and behind its panels (panels: element ids; covered: how much still shows there, default 0.2, 0 hides).",
    )
    .register_resource::<map::MapData>(
        "The universe the map shows: galaxy, systems [{id, name, x, y, star_color, star_class, faction, discovered, planets [{id, name, kind, seed, radius_km, orbit_au, rings, moons, pois}]}], lanes, player {system, planet, lon, lat}, waypoint.",
    )
    .register_resource::<quests::QuestLog>(
        "Quests: {quests [{id, title, kind (main, side, contract), state (offered, active, completed, failed), level, giver, giver_title, giver_portrait, region, summary, objectives [{text, count, progress, optional, place}], rewards {xp, gold, items}}], tracked}. The tracked quest drives the HUD tracker and the waypoint.",
    )
    .register_resource::<UiSettings>(
        "UI scale (multiplier), reference_height (px the layouts are designed for), min_scale, enabled, debug_outlines, tooltip_delay (real s), block_game_input (while a modal screen is open).",
    )
    .register_resource::<Theme>(
        "Colors (palette) and the style of every class (panel, button, slot, title, ...). Changing it restyles all UI.",
    )
    .register_resource::<UiInputCapture>(
        "Whether the UI owns the pointer / keyboard this frame and whether something is dragged.",
    );
}

/// The screens' and the HUD's exclusive systems, one after another inside one exclusive
/// system: Bevy waits for the whole pool to go idle before each exclusive system, so thirteen of
/// them in Update cost thirteen waits every frame, and one costs one (round 24 on Tobias's PC,
/// engine-perf/update-exclusives.md). `run_system_cached` keeps each one's own state (its
/// `Local` message cursor) from frame to frame, as when it ran as a system of its own.
pub fn ui_screens_system(world: &mut World) {
    macro_rules! run {
        ($($name:literal => $system:path),* $(,)?) => {$(
            {
                let _span = tracing::info_span!($name).entered();
                if let Err(e) = world.run_system_cached($system) {
                    static WARNED: std::sync::Once = std::sync::Once::new();
                    WARNED.call_once(|| tracing::warn!("ui: {} did not run: {e}", $name));
                }
            }
        )*};
    }
    run!(
        "inventory screen" => inventory::inventory_screen_system,
        "shop screen" => shop::shop_screen_system,
        "dialogue" => dialogue::dialogue_system,
        "hud" => hud::hud_system,
        "map" => map::map_system,
        "local map" => localmap::localmap_system,
        "world map" => worldmap::worldmap_system,
        "subtitles" => subtitles::subtitles_system,
        "speech bubbles" => bubbles::bubbles_system,
        "quests" => quests::quests_system,
        "wheel" => wheel::wheel_system,
        "skills" => skills::skills_system,
        "crafting" => crafting::crafting_system,
        "saves" => saves::saves_system,
        "title" => title::title_system,
        "loading" => loading::loading_system,
        "menus" => menus::menus_system,
    );
}

/// The widgets' exclusive systems (bars, cooldowns, key hints, sliders, toggles, toasts) and
/// the layout pass after them, in one exclusive system for the same reason as
/// [`ui_screens_system`]: seven of them in `PostUpdate` made the pool go idle seven times a
/// frame (`scripts/trace-blockers.py` on round 29's plaza trace put 0.6 ms a frame of work
/// running alone before them). The widgets run in the order they are listed, then the layout.
pub fn ui_frame_system(world: &mut World) {
    macro_rules! run {
        ($($name:literal => $system:path),* $(,)?) => {$(
            {
                let _span = tracing::info_span!($name).entered();
                if let Err(e) = world.run_system_cached($system) {
                    static WARNED: std::sync::Once = std::sync::Once::new();
                    WARNED.call_once(|| tracing::warn!("ui: {} did not run: {e}", $name));
                }
            }
        )*};
    }
    run!(
        "bars" => widgets::bars_system,
        "cooldowns" => widgets::cooldowns_system,
        "key hints" => widgets::key_hints_system,
        "sliders" => widgets::sliders_system,
        "toggles" => widgets::toggles_system,
        "orbit map" => flight::orbit::orbit_map_system,
        "toasts" => toast::toasts_system,
        "layout" => layout::ui_layout_system,
    );
}
