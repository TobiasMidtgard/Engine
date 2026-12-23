//! Travel in the game (G12; the rules in `engine_rpg::travel`, the research and plan in
//! engine-design/rpg-gap-plan/travel-rpg.md).
//!
//! * **Signposts** stand where the roads meet the Valley's places (the records in
//!   `assets/records/rpg/waystations.json`): walking past one finds it, E on one opens the road.
//! * **The road** (`rpg_travel`): an itinerary strip, the way the old road maps were drawn: not
//!   to scale, every stop in its order and the distance written on the road between. Where you
//!   stand, what you have found, how long each way takes at a walk, when you would be there and
//!   how often trouble is met on it; Set out goes.
//! * **The trip**: the screen goes dark while the hours pass (the rules' [`travel::travel`]), the
//!   party is put at the far signpost and the dark says where you are and how long it took.
//!   Waylaid, you stand on the road where it happened, and as the dark clears robbers come at
//!   you or wolves stand in the way.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::companion::{Companion, CompanionCommand};
use engine_npc::roads::NavRoads;
use engine_rpg::travel::{self, Waystation};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::{Node, Screen};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Phase;
use crate::builder::{Builder, stone, timber};
use crate::down::{ControlsTaken, give_back_controls};
use crate::flow::{self, hero};
use crate::stage::Site;
use crate::standing::{display, heading, line, small};

/// The road screen's key.
pub const TRAVEL_SCREEN: &str = "rpg_travel";
/// The dark over a trip, and the words over it.
pub const VEIL_SCREEN: &str = "rpg_travel_veil";
pub const WORDS_SCREEN: &str = "rpg_travel_words";
/// How long the screen takes to go dark, to hold on where you are, and to clear (game s).
pub const DARKEN_S: f64 = 1.3;
pub const HOLD_S: f64 = 2.8;
pub const CLEAR_S: f64 = 1.5;
/// Waylaid: what waits stands this far ahead on the road (m).
pub const FOES_AHEAD_M: f64 = 15.0;
/// The party walks this far behind the one they follow (m).
const BEHIND_M: f64 = 2.3;
/// The strip: each stop's width (px).
const STOP_W: f32 = 196.0;
/// The badge's middle, down from the strip's top (px): the road runs through it.
const ROAD_Y: f32 = 62.0;

/// The waystation records (the game's: the rules' fields and where the signpost stands).
pub(crate) const BASE: &str = include_str!("../../../assets/records/rpg/waystations.json");

/// A waystation record.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StationDef {
    pub id: String,
    pub name: String,
    pub region: String,
    pub icon: String,
    pub road_km: f64,
    pub side_km: f64,
    pub danger: f32,
    pub waits: Vec<String>,
    /// The signpost's foot in the Valley's world (its height is the ground's).
    pub post: [f64; 3],
    /// Where a trip ends beside it.
    pub arrive: [f64; 3],
    /// The way the traveller looks on arriving (x, z).
    pub facing: [f64; 2],
}

impl StationDef {
    /// The rules' half.
    pub fn rules(&self) -> Waystation {
        Waystation {
            id: self.id.clone(),
            name: self.name.clone(),
            region: self.region.clone(),
            road_km: self.road_km,
            side_km: self.side_km,
            danger: self.danger,
            waits: self.waits.clone(),
        }
    }
}

/// The waystation records, in the strip's order.
pub fn defs() -> Vec<StationDef> {
    let file: Value = serde_json::from_str(BASE).unwrap_or_default();
    file["records"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// A signpost: where a trip to it ends and the way the traveller looks there.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Signpost {
    pub arrive: DVec3,
    pub facing: Vec3,
}

/// The waystation the road screen has chosen.
#[derive(Resource, Debug, Default)]
pub struct TravelScreen {
    pub sel: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Off,
    Darkening,
    Dark,
    Clearing,
}

/// What waits on the road when the dark clears: wolves or bandits, where, facing which way.
#[derive(Debug, Clone, PartialEq)]
pub struct Foes {
    pub kind: String,
    pub at: DVec3,
    pub facing: Vec3,
}

/// Where a trip is.
#[derive(Resource, Debug, Clone, Default)]
pub struct TripShow {
    pub stage: Stage,
    /// When the stage began (game s).
    pub since: f64,
    pub to: String,
    /// A story's (or the tour's) ambush: how far along, by what.
    pub force: Option<(f64, String)>,
    pub veil: Option<Entity>,
    pub words: Option<Entity>,
    pub foes: Option<Foes>,
    /// The toast as the dark clears: good, title, text.
    pub toast: Option<(bool, String, String)>,
}

/// The signposts are up.
#[derive(Resource, Debug, Default)]
pub struct PostsUp;

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn ground(world: &World, mut p: DVec3) -> DVec3 {
    if let Some(h) = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(p.x, p.y + 1000.0, p.z)))
    {
        p.y = h;
    }
    p
}

/// A point of the Valley's world where the farm stands at `site`.
fn placed(site: &Site, p: [f64; 3]) -> DVec3 {
    site.at(DVec3::from_array(p) - Site::VALLEY.origin)
}

fn flat(x: f64, z: f64) -> Vec3 {
    Vec3::new(x as f32, 0.0, z as f32).normalize_or(Vec3::X)
}

// --------------------------------------------------------------------------- the signposts

/// Puts up a signpost at each waystation (`Update`, once the ground is there).
pub fn put_up(world: &mut World, mut frames: Local<u32>) {
    if world.contains_resource::<PostsUp>() {
        return;
    }
    *frames += 1;
    if !world.contains_resource::<engine::world::Ground>() && *frames < 30 {
        return;
    }
    world.insert_resource(PostsUp);
    build_posts(world);
}

/// Every signpost, in the world (the farm's frame at the [`Site`]).
pub fn build_posts(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let defs = defs();
    let spots: Vec<(StationDef, DVec3, DVec3)> = defs
        .into_iter()
        .map(|d| {
            let post = ground(world, placed(&site, d.post));
            let arrive = ground(world, placed(&site, d.arrive));
            (d, post, arrive)
        })
        .collect();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        for (d, post, arrive) in spots {
            let facing = flat(d.facing[0], d.facing[1]);
            signpost(&mut commands, &d, post, arrive, facing);
        }
    }
    queue.apply(world);
    // Where they stand from the first frame (a post still at the origin would be found by
    // anyone standing there).
    let posts: Vec<(Entity, Transform)> = world
        .query_filtered::<(Entity, &Transform), With<Waystation>>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    for (e, t) in posts {
        world.entity_mut(e).insert(GlobalTransform::from(t));
    }
}

/// A signpost: a stone footing, a timber post and three pointing boards (to the place, back
/// the way, and the other road), the post carrying the waystation and its prompt.
fn signpost(c: &mut Commands, d: &StationDef, foot: DVec3, arrive: DVec3, facing: Vec3) {
    // The frame's +X points along `facing`.
    let yaw = (-facing.z).atan2(facing.x).to_degrees();
    let mut b = Builder::at(c, foot);
    b.yaw = yaw;
    let name = format!("Signpost ({})", d.name);
    // The solids (footing and post) keep their colliders; what is seen is the fingerpost
    // from the village kit: field stones, a capped oak post and three lettered fingers.
    let footing = b.bx(
        &format!("{name} footing"),
        [-0.22, -0.3, -0.22],
        [0.22, 0.16, 0.22],
        stone(),
    );
    let post = b.bx(&name, [-0.07, 0.0, -0.07], [0.07, 2.45, 0.07], timber());
    b.c.entity(footing).remove::<MeshRenderer>();
    b.c.entity(post).remove::<MeshRenderer>();
    // The fingers: to the place, back the way, and the other road.
    use showcase::waykit::{self, Arm};
    let arms = [
        Arm {
            y: 2.12,
            heading: 0.0,
            len: 1.0,
        },
        Arm {
            y: 1.82,
            heading: std::f32::consts::PI,
            len: 0.95,
        },
        Arm {
            y: 1.52,
            heading: -std::f32::consts::FRAC_PI_2,
            len: 0.85,
        },
    ];
    let mut k = showcase::outbuilding::Kit::new();
    let seed = d
        .name
        .bytes()
        .fold(7u64, |h, c| h.wrapping_mul(31) ^ u64::from(c));
    waykit::signpost(&mut k, 2.45, &arms, seed);
    b.c.spawn((
        Name::new(format!("{name} kit")),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        showcase::cottage::Cottage {
            parts: k.finish(),
            look: showcase::cottage::CottageLook {
                timber: waykit::WEATHERED,
                ..Default::default()
            },
        },
    ));
    c.entity(post).insert((
        d.rules(),
        Signpost { arrive, facing },
        Interactable::new("Travel").reach(2.4),
    ));
}

/// The signpost of a waystation: its entity, where it stands and where a trip ends there.
fn post_of(world: &mut World, id: &str) -> Option<(Entity, DVec3, Signpost)> {
    let mut q = world.query::<(Entity, &Waystation, &Signpost, &Transform)>();
    q.iter(world)
        .find(|(_, w, _, _)| w.id == id)
        .map(|(e, _, s, t)| (e, t.translation, *s))
}

/// E on a signpost: the road screen.
pub fn use_posts(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let used: Vec<(Entity, Entity)> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).map(|u| (u.actor, u.target)).collect(),
        None => return,
    };
    for (actor, target) in used {
        if world.get::<Waystation>(target).is_none() || hero(world) != Some(actor) {
            continue;
        }
        open_screen(world);
    }
}

// --------------------------------------------------------------------------- the road screen

/// Opens the road screen (from a signpost), choosing the nearest found place along it.
pub fn open_screen(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let j = travel::waystations_json(world, h);
    let here = j["from"].as_str().map(str::to_string);
    let list = j["waystations"].as_array().cloned().unwrap_or_default();
    let sel = world.resource::<TravelScreen>().sel.clone();
    let chosen = list
        .iter()
        .any(|w| w["id"] == sel.as_str() && w["here"] != true);
    if !chosen {
        let order = defs();
        let at = here
            .as_ref()
            .and_then(|h| order.iter().position(|d| &d.id == h))
            .unwrap_or(0);
        let known = |id: &str| list.iter().any(|w| w["id"] == id && w["known"] == true);
        // The nearest found place along the strip, ahead first.
        let pick = (1..order.len())
            .flat_map(|k| [at + k, at.wrapping_sub(k)])
            .filter_map(|i| order.get(i))
            .find(|d| known(&d.id))
            .or_else(|| order.iter().find(|d| Some(&d.id) != here.as_ref()));
        world.resource_mut::<TravelScreen>().sel = pick.map(|d| d.id.clone()).unwrap_or_default();
    }
    redraw(world);
}

fn redraw(world: &mut World) {
    if let Some(e) = screens::find_screen(world, TRAVEL_SCREEN) {
        screens::close_screen(world, e, true);
    }
    if let Err(e) = screens::show(world, TRAVEL_SCREEN, &json!({})) {
        tracing::warn!("road screen: {e}");
    }
}

fn say(world: &mut World, good: bool, text: &str) {
    let kind = if good {
        ToastKind::Info
    } else {
        ToastKind::Bad
    };
    toast::notify(world, kind, "map_scroll", "", text, 3.0);
}

/// How the road's trouble is coloured: a quiet road dim, a watchful one amber, a bad one red.
fn risk_color(risk: f64) -> Color {
    match risk {
        r if r < 0.02 => Colors::text_dim(),
        r if r < 0.08 => Color::hex(0xa6d27f),
        r if r < 0.2 => Color::hex(0xe0b85a),
        _ => Color::hex(0xd8553f),
    }
}

/// The strip: each stop on the road with the distance written between.
fn strip(world: &mut World, list: &[Value], sel: &str) -> El {
    let order = defs();
    let all: Vec<Waystation> = order.iter().map(StationDef::rules).collect();
    let hour = engine_rpg::reputation::game_hours(world);
    let n = order.len();
    let width = STOP_W * n as f32;
    let mut s = El::new().with_style(move |s| s.size(width, 176.0));
    // The road, leg by leg, coloured by its trouble; its length written over it.
    for i in 0..n.saturating_sub(1) {
        let leg = travel::plan(&all[i], &all[i + 1], &all, hour, 0, 0);
        let x = STOP_W * (i as f32 + 0.5);
        let color = risk_color(leg.risk).with_alpha(0.85);
        s = s
            .child(El::new().with_style(move |s| {
                s.at(x, ROAD_Y - 2.0)
                    .size(STOP_W, 4.0)
                    .bg(color)
                    .pick(Pick::Ignore)
            }))
            .child(
                El::new()
                    .with_style(move |s| s.at(x, ROAD_Y - 34.0).width(STOP_W).pick(Pick::Ignore))
                    .child(
                        El::new()
                            .class("row")
                            .with_style(|s| s.grow(1.0).center())
                            .child(small(format!("{:.1} km", leg.km), 14.0, Colors::text_dim())),
                    ),
            );
    }
    for (i, d) in order.iter().enumerate() {
        let w = list.iter().find(|w| w["id"] == d.id.as_str());
        let known = w.is_some_and(|w| w["known"] == true);
        let here = w.is_some_and(|w| w["here"] == true);
        let chosen = d.id == sel && !here;
        let x = STOP_W * i as f32;
        let size = if chosen || here { 58.0 } else { 46.0 };
        let name_color = if chosen {
            Colors::accent_light()
        } else if known {
            Colors::text()
        } else {
            Colors::text_faint()
        };
        let under = if here {
            ("You are here".to_string(), Colors::accent())
        } else if !known {
            ("Not yet found".to_string(), Colors::text_faint())
        } else {
            (capital(&d.region), Colors::text_dim())
        };
        let mut stop = El::new()
            .class("col")
            .on_click(format!("travel.sel:{}", d.id))
            .with_style(move |s| {
                s.at(x, ROAD_Y - size * 0.5)
                    .width(STOP_W)
                    .gap(4.0)
                    .align_items(Align::Center)
            })
            .child(meridian::badge(
                if d.icon.is_empty() {
                    "marker_waypoint"
                } else {
                    &d.icon
                },
                size,
            ))
            .child(display(capital(&d.name), 19.0, name_color))
            .child(small(under.0, 13.0, under.1));
        if !known && !here {
            stop = stop.with_style(|s| s.opacity(0.55));
        }
        s = s.child(stop);
    }
    s
}

/// The chosen place: how far, how long, when you'd be there, the road's trouble, Set out.
fn detail(world: &mut World, j: &Value, w: Option<&Value>, members: usize) -> El {
    let mut p = meridian::plate()
        .class("col")
        .with_style(|s| s.width(760.0).padding([20.0, 26.0]).gap(6.0));
    let Some(w) = w else {
        return p.child(small(
            "Choose a place on the road.",
            16.0,
            Colors::text_dim(),
        ));
    };
    let name = capital(w["name"].as_str().unwrap_or(""));
    let id = w["id"].as_str().unwrap_or("").to_string();
    p = p.child(display(format!("To {name}"), 30.0, Colors::text()));
    if w["here"] == true {
        return p.child(small(
            "You stand by its signpost.",
            16.0,
            Colors::text_dim(),
        ));
    }
    if w["known"] != true {
        return p
            .child(line(
                "You haven't found the way there yet.",
                16.0,
                Colors::text_dim(),
            ))
            .child(small(
                "Walk the road to its signpost once, or have someone show you the way.",
                14.0,
                Colors::text_faint(),
            ));
    }
    if j["from"].is_null() {
        return p.child(line(
            "Stand by a signpost to set out.",
            16.0,
            Colors::warn(),
        ));
    }
    let km = w["km"].as_f64().unwrap_or(0.0);
    let risk = w["risk"].as_f64().unwrap_or(0.0);
    p = p
        .child(line(
            format!(
                "{km:.1} km  ·  {} at a walk",
                w["hours_words"].as_str().unwrap_or("")
            ),
            17.0,
            Colors::text(),
        ))
        .child(line(
            format!(
                "You would be there {}",
                w["arrive_words"].as_str().unwrap_or("")
            ),
            17.0,
            Colors::text(),
        ))
        .child(heading("The road"))
        .child(line(
            if risk < 0.005 {
                "A quiet road".to_string()
            } else {
                format!(
                    "{}  ·  about one in {}",
                    w["risk_words"].as_str().unwrap_or(""),
                    (1.0 / risk).round().max(1.0)
                )
            },
            17.0,
            risk_color(risk),
        ));
    if risk >= 0.005 {
        let hour = engine_rpg::reputation::game_hours(world).rem_euclid(24.0);
        let dark = !(travel::NIGHT_TO..travel::NIGHT_FROM - 1.0).contains(&hour);
        let mut notes = Vec::new();
        if dark {
            notes.push("By night the wolves and robbers are bolder.".to_string());
        }
        if members > 0 {
            let who = match members {
                1 => "One walks",
                2 => "Two walk",
                _ => "Three walk",
            };
            notes.push(format!("{who} with you: fewer will try you."));
        } else {
            notes.push("Alone, you are easy pickings.".into());
        }
        p = p.child(small(notes.join(" "), 14.0, Colors::text_dim()));
    }
    let why = j["why_not"].as_str().map(str::to_string);
    let mut buttons = El::new().class("row").with_style(|s| {
        s.gap(10.0)
            .margin([14.0, 0.0, 0.0, 0.0])
            .align_items(Align::Center)
    });
    if let Some(why) = &why {
        buttons = buttons.child(line(why.clone(), 16.0, Colors::bad()));
    } else {
        buttons = buttons.child(El::button("Set out", format!("travel.go:{id}")));
    }
    buttons = buttons.child(
        El::new()
            .class("button ghost")
            .on_click("travel.close")
            .child(El::text("Stay").pick_ignore()),
    );
    p.child(buttons)
}

fn content(world: &mut World) -> El {
    let Some(h) = hero(world) else {
        return small("No character yet.", 18.0, Colors::text());
    };
    let j = travel::waystations_json(world, h);
    let list = j["waystations"].as_array().cloned().unwrap_or_default();
    let sel = world.resource::<TravelScreen>().sel.clone();
    let members = crate::party::members(world, h).len();
    let here_name = j["from"]
        .as_str()
        .and_then(|id| list.iter().find(|w| w["id"] == id))
        .and_then(|w| w["name"].as_str())
        .map(capital);
    let hour = engine_rpg::reputation::game_hours(world).rem_euclid(24.0);
    let clock = format!(
        "{:02}:{:02}, {}",
        hour.floor() as u32,
        ((hour.fract() * 60.0).floor() as u32).min(59),
        travel::hour_words(hour)
    );
    let found = list.iter().filter(|w| w["known"] == true).count();
    let strip_el = strip(world, &list, &sel);
    let chosen = list.iter().find(|w| w["id"] == sel.as_str());
    let detail_el = detail(world, &j, chosen, members);
    let body = El::new()
        .class("col")
        .with_style(|s| s.gap(14.0).align_items(Align::Center))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(18.0).align_items(Align::Center))
                .child(meridian::badge("map_scroll", 54.0))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(2.0))
                        .child(display(
                            match &here_name {
                                Some(n) => format!("The roads from {n}"),
                                None => "The roads".to_string(),
                            },
                            34.0,
                            Colors::text(),
                        ))
                        .child(small(
                            format!(
                                "{clock}  ·  {found} of {} places found  ·  every distance at a walk",
                                list.len()
                            ),
                            15.0,
                            Colors::text_dim(),
                        )),
                ),
        )
        .child(
            meridian::plate()
                .with_style(|s| s.padding([26.0, 30.0, 12.0, 30.0]))
                .child(strip_el),
        )
        .child(detail_el)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([6.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint2(["Left", "Right"], ["", ""], "Choose"))
                .child(widgets::key_hint("Enter", "A", "Set out"))
                .child(widgets::key_hint("Esc", "B", "Stay")),
        );
    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(body)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: TRAVEL_SCREEN.into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the road screen is empty".into())
}

/// The screen's buttons and keys (`Update`).
pub fn actions(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    let open = screens::find_screen(world, TRAVEL_SCREEN).is_some();
    let mut todo: Vec<(String, String)> = Vec::new();
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        if let Some(rest) = action.strip_prefix("travel.") {
            let (verb, arg) = rest.split_once(':').unwrap_or((rest, ""));
            todo.push((verb.to_string(), arg.to_string()));
        }
    }
    if open && let Some(keys) = world.get_resource::<ButtonInput<KeyCode>>() {
        let step = if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::D) {
            1
        } else if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::A) {
            -1
        } else {
            0
        };
        let go = keys.just_pressed(KeyCode::Enter);
        if step != 0 {
            todo.push(("step".into(), step.to_string()));
        }
        if go {
            let sel = world.resource::<TravelScreen>().sel.clone();
            todo.push(("go".into(), sel));
        }
    }
    for (verb, arg) in todo {
        match verb.as_str() {
            "sel" => {
                world.resource_mut::<TravelScreen>().sel = arg;
                redraw(world);
            }
            "step" => {
                let Some(h) = hero(world) else { continue };
                let here = travel::here(world, h).map(|w| w.id);
                let order: Vec<String> = defs()
                    .into_iter()
                    .map(|d| d.id)
                    .filter(|id| Some(id) != here.as_ref())
                    .collect();
                if order.is_empty() {
                    continue;
                }
                let sel = world.resource::<TravelScreen>().sel.clone();
                let at = order.iter().position(|id| *id == sel).unwrap_or(0) as i64;
                let k = (at + arg.parse::<i64>().unwrap_or(1)).rem_euclid(order.len() as i64);
                world.resource_mut::<TravelScreen>().sel = order[k as usize].clone();
                redraw(world);
            }
            "go" => {
                if let Err(e) = set_out(world, &arg, None) {
                    say(world, false, &e);
                }
            }
            "close" => {
                if let Some(e) = screens::find_screen(world, TRAVEL_SCREEN) {
                    screens::close_screen(world, e, false);
                }
            }
            _ => {}
        }
    }
}

// --------------------------------------------------------------------------------- the trip

/// Sets out for `to` from the signpost the hero stands by: the screen darkens, and at its
/// darkest the hours pass and the party is put where the road took them. `force` waylays it.
pub fn set_out(world: &mut World, to: &str, force: Option<(f64, String)>) -> Result<(), String> {
    let h = hero(world).ok_or("No character.")?;
    if world.resource::<TripShow>().stage != Stage::Off {
        return Err("You are on the road already.".into());
    }
    if let Some(why) = travel::why_not(world, h) {
        return Err(why);
    }
    let from = travel::here(world, h).ok_or("Find a signpost to set out from.")?;
    if from.id == to {
        return Err(format!("You are at {} already.", from.name));
    }
    let known = world
        .get::<engine_rpg::Travels>(h)
        .is_some_and(|t| t.knows(to));
    if !known {
        return Err("You haven't found the way there yet.".into());
    }
    if let Some(e) = screens::find_screen(world, TRAVEL_SCREEN) {
        screens::close_screen(world, e, true);
    }
    screens::hide_all(world, &[], true);
    hold(world, h, true);
    let veil = veil(world);
    let t = now(world);
    *world.resource_mut::<TripShow>() = TripShow {
        stage: Stage::Darkening,
        since: t,
        to: to.to_string(),
        force,
        veil,
        ..Default::default()
    };
    Ok(())
}

/// The hero stands still on the road while it is dark (their controls are theirs again as it
/// clears).
fn hold(world: &mut World, h: Entity, on: bool) {
    let Ok(mut e) = world.get_entity_mut(h) else {
        return;
    };
    if let Some(mut m) = e.get_mut::<Mover>() {
        m.disabled = on;
        if on {
            m.dash = None;
        }
    }
    if on {
        if e.take::<PlayerControlled>().is_some() {
            e.insert(ControlsTaken);
        }
    } else {
        give_back_controls(world, h);
    }
}

fn veil(world: &mut World) -> Option<Entity> {
    let el = El::new()
        .class("screen")
        .with_style(|s| s.bg(Color::hex(0x050404)).opacity(0.0));
    screens::spawn_screen(
        world,
        Screen {
            key: VEIL_SCREEN.into(),
            modal: false,
            layer: 40,
            closable: false,
            ..Default::default()
        },
        &el,
    )
    .ok()
    .and_then(|s| s.root)
}

fn set_alpha(world: &mut World, e: Option<Entity>, alpha: f32) {
    if let Some(e) = e
        && let Some(mut n) = world.get_mut::<Node>(e)
        && n.style.opacity != Some(alpha)
    {
        n.style.opacity = Some(alpha);
    }
}

fn close(world: &mut World, e: Option<Entity>, instant: bool) {
    if let Some(e) = e
        && world.get_entity(e).is_ok()
    {
        screens::close_screen(world, e, instant);
    }
}

/// The words over the dark: where you are, the road, the hours.
fn words(world: &mut World, title: &str, sub: &str, line_: &str, bad: bool) -> Option<Entity> {
    let title_color = if bad {
        Color::hex(0xd8553f)
    } else {
        Color::hex(0xe9dfc8)
    };
    let col = El::new()
        .with_style(|s| {
            s.column()
                .align_items(Align::Center)
                .gap(12.0)
                .margin([0.0, 0.0, 40.0, 0.0])
        })
        .child(meridian::divider(360.0))
        .child(display(title, 60.0, title_color))
        .child(line(sub, 24.0, Colors::text_dim()))
        .child(
            El::new()
                .with_style(|s| s.margin([14.0, 0.0, 0.0, 0.0]))
                .child(line(line_, 20.0, Colors::text())),
        )
        .child(meridian::divider(360.0));
    let el = El::new()
        .class("screen")
        .with_style(|s| s.center())
        .child(col);
    screens::spawn_screen(
        world,
        Screen {
            key: WORDS_SCREEN.into(),
            modal: false,
            layer: 41,
            closable: false,
            ..Default::default()
        },
        &el,
    )
    .ok()
    .and_then(|s| s.root)
}

/// The road from one signpost to another as walkers follow it (the road graph), ends included.
fn road_between(world: &World, a: DVec3, b: DVec3) -> Vec<DVec2> {
    let (a2, b2) = (DVec2::new(a.x, a.z), DVec2::new(b.x, b.z));
    let mut pts = vec![a2];
    if let Some(g) = world.get_resource::<NavRoads>() {
        pts.extend(g.route(a2, b2));
    }
    pts.push(b2);
    pts
}

/// The point `f` (0..1) of the way along `pts`, and the way on from it.
pub fn along(pts: &[DVec2], f: f64) -> (DVec2, DVec2) {
    let total: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * f.clamp(0.0, 1.0);
    for w in pts.windows(2) {
        let d = w[0].distance(w[1]);
        if d > 1e-6 && left <= d {
            let dir = (w[1] - w[0]) / d;
            return (w[0] + dir * left, dir);
        }
        left -= d;
    }
    let n = pts.len();
    let dir = if n >= 2 {
        (pts[n - 1] - pts[n - 2]).normalize_or_zero()
    } else {
        DVec2::X
    };
    (pts.last().copied().unwrap_or_default(), dir)
}

/// The camera looks the way the traveller does.
fn look_along(world: &mut World, dir: Vec3) {
    let yaw = (-dir.x).atan2(-dir.z);
    let mut q = world.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(world) {
        c.yaw = yaw;
        c.pitch = -0.12;
    }
}

/// The party (those following) behind the one they follow, a step to each side.
fn bring_the_party(world: &mut World, h: Entity, feet: DVec3, facing: Vec3) {
    let members = crate::party::members(world, h);
    let back = -facing.as_dvec3();
    let left = DVec3::new(f64::from(facing.z), 0.0, f64::from(-facing.x));
    for (i, (e, _)) in members.into_iter().enumerate() {
        let following = world
            .get::<Companion>(e)
            .is_none_or(|c| !matches!(c.command, CompanionCommand::Wait { .. }));
        if !following {
            continue;
        }
        let side = if i % 2 == 0 { 1.1 } else { -1.1 };
        let at = feet + back * (BEHIND_M + 1.4 * (i / 2) as f64) + left * side;
        let at = ground(world, at);
        let t = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z)));
        if let Ok(mut ent) = world.get_entity_mut(e) {
            ent.insert((t, GlobalTransform::from(t)));
        }
    }
}

/// At the darkest: the trip is made, the party put where it ended. The words for the dark and
/// the toast for after, and what waits on the road.
pub fn arrive(
    world: &mut World,
    h: Entity,
    to: &str,
    force: Option<(f64, String)>,
) -> Result<(String, String, String, bool, Option<Foes>), String> {
    let from_id = travel::here(world, h).map(|w| w.id).unwrap_or_default();
    let from_post = post_of(world, &from_id).map(|p| p.1);
    let set_out_at = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    let start_h = engine_rpg::reputation::game_hours(world);
    let trip = travel::travel(world, h, to, force)?;
    let names: Vec<(String, String, String)> = travel::stations(world)
        .into_iter()
        .map(|(_, w)| (w.id, w.name, w.region))
        .collect();
    let name = |id: &str| {
        names
            .iter()
            .find(|n| n.0 == id)
            .map(|n| (n.1.clone(), n.2.clone()))
            .unwrap_or_default()
    };
    let (to_name, region) = name(&trip.to);
    let (from_name, _) = name(&trip.from);
    let (_, dest_at, dest) = post_of(world, &trip.to).ok_or("No signpost there.")?;
    match &trip.waylaid {
        None => {
            let feet = ground(world, dest.arrive);
            flow::place_hero(world, h, feet, dest.facing);
            look_along(world, dest.facing);
            bring_the_party(world, h, feet, dest.facing);
            crate::riding::bring_the_horse(world, h, feet, dest.facing, set_out_at);
            Ok((
                capital(&to_name),
                capital(&region),
                format!(
                    "{} on the road. You arrive {}.",
                    capital(&travel::hours_words(trip.hours)),
                    travel::hour_words(start_h + trip.hours)
                ),
                false,
                None,
            ))
        }
        Some((f, kind)) => {
            let pts = road_between(world, from_post.unwrap_or(dest_at), dest_at);
            let (at, dir) = along(&pts, *f);
            let facing = Vec3::new(dir.x as f32, 0.0, dir.y as f32).normalize_or(dest.facing);
            let feet = ground(world, DVec3::new(at.x, dest_at.y, at.y));
            flow::place_hero(world, h, feet, facing);
            look_along(world, facing);
            bring_the_party(world, h, feet, facing);
            crate::riding::bring_the_horse(world, h, feet, facing, set_out_at);
            let ahead = (f + FOES_AHEAD_M
                / pts
                    .windows(2)
                    .map(|w| w[0].distance(w[1]))
                    .sum::<f64>()
                    .max(1.0))
            .min(1.0);
            let (foe_at, _) = along(&pts, ahead);
            let mut foes_at = DVec3::new(foe_at.x, feet.y, foe_at.y);
            if foes_at.distance(feet) < FOES_AHEAD_M * 0.6 {
                foes_at = feet + facing.as_dvec3() * FOES_AHEAD_M;
            }
            let hours = trip.hours * f;
            Ok((
                "Waylaid".to_string(),
                format!("{} on the road to {to_name}", travel::waylaid_words(kind)),
                format!(
                    "{} out of {from_name}, {}.",
                    capital(&travel::hours_words(hours)),
                    travel::hour_words(start_h + hours)
                ),
                true,
                Some(Foes {
                    kind: kind.clone(),
                    at: ground(world, foes_at),
                    facing: -facing,
                }),
            ))
        }
    }
}

fn call(world: &mut World, api: &str, args: Value) -> Option<Value> {
    match engine::core::registry::call_api(world, api, args) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!("{api}: {e}");
            None
        }
    }
}

/// What waited on the road comes on: a pack of wolves standing in the way, or robbers who go
/// for the traveller (they are bandits to the party's eyes).
pub fn loose(world: &mut World, h: Entity, foes: &Foes) {
    let trips = world.get::<engine_rpg::Travels>(h).map_or(0, |t| t.trips);
    let across = DVec3::new(f64::from(foes.facing.z), 0.0, f64::from(-foes.facing.x));
    let company = crate::party::members(world, h).len();
    let mut spawned = Vec::new();
    if foes.kind == "wolves" {
        for (i, side) in [0.0, -2.6, 2.4].into_iter().enumerate() {
            let at = ground(
                world,
                foes.at + across * side - foes.facing.as_dvec3() * (i as f64 * 1.5),
            );
            call(
                world,
                "npc.spawn_animal",
                // NPC AI's hunting pack: it circles you, lunges by turns, and breaks off
                // when two are hurt or help comes.
                json!({"species": "wolf", "position": [at.x, at.y, at.z],
                       "herd": 800 + trips % 100, "range": 30.0, "hunting": h.to_bits(),
                       "name": format!("Road wolf {}", i + 1)}),
            );
        }
        return;
    }
    let n = if company > 0 { 3 } else { 2 };
    for i in 0..n {
        let side = [0.0, -2.2, 2.2][i];
        let at = ground(
            world,
            foes.at + across * side - foes.facing.as_dvec3() * (i as f64 * 1.2),
        );
        // Firearms are rare this far from Tessara: one road in three, the third has a powder
        // carbine (`gunners`).
        let gunner = i == 2 && trips % 3 == 2;
        let (skills, weapon) = match i {
            0 => ("soldier", "sword"),
            1 => ("rookie", "sword"),
            _ if gunner => ("rookie", "carbine"),
            _ => ("rookie", "bow"),
        };
        let face = foes.at + foes.facing.as_dvec3() * 10.0;
        if let Some(v) = call(
            world,
            "npc.spawn",
            json!({"position": [at.x, at.y + 0.95, at.z], "skills": skills, "weapon": weapon,
                   "faction": "enemy", "squad": 71, "name": format!("Highwayman {}", i + 1),
                   "face": [face.x, face.y, face.z]}),
        ) && let Ok(e) = engine::core::registry::resolve_entity(world, &v["id"])
        {
            world.entity_mut(e).insert(engine_rpg::Opinion {
                outlook: "bandits".into(),
                faction: "bandit".into(),
                place: "bell_road".into(),
                ..Default::default()
            });
            if gunner {
                crate::gunners::arm_with_powder(world, e);
            }
            spawned.push(e.to_bits());
        }
    }
    if !spawned.is_empty() {
        call(
            world,
            "npc.order",
            json!({"ids": spawned, "order": {"attack": h.to_bits()}}),
        );
    }
}

/// The trip as the screen shows it (`Update`).
pub fn show(world: &mut World) {
    if world.resource::<TripShow>().stage == Stage::Off {
        return;
    }
    let mut show = world.resource::<TripShow>().clone();
    let h = hero(world);
    if *world.resource::<Phase>() != Phase::Play || h.is_none() {
        close(world, show.veil.take(), true);
        close(world, show.words.take(), true);
        if let Some(h) = h {
            hold(world, h, false);
        }
        *world.resource_mut::<TripShow>() = TripShow::default();
        return;
    }
    let h = h.unwrap();
    let t = now(world) - show.since;
    match show.stage {
        Stage::Darkening => {
            let a = (t / DARKEN_S).clamp(0.0, 1.0) as f32;
            set_alpha(world, show.veil, a * a * (3.0 - 2.0 * a));
            if t >= DARKEN_S {
                show.since = now(world);
                show.stage = Stage::Dark;
                let force = show.force.take();
                match arrive(world, h, &show.to, force) {
                    Ok((title, sub, line_, bad, foes)) => {
                        show.words = words(world, &title, &sub, &line_, bad);
                        show.toast = Some((!bad, title, sub));
                        show.foes = foes;
                    }
                    Err(e) => {
                        show.words = words(world, "You stay", &e, "", true);
                        show.toast = Some((false, "You stay".into(), e));
                    }
                }
            }
        }
        Stage::Dark if t >= HOLD_S => {
            show.stage = Stage::Clearing;
            show.since = now(world);
            close(world, show.words.take(), false);
            hold(world, h, false);
            if screens::find_screen(world, "rpg_hud").is_none() {
                let _ = screens::show(world, "rpg_hud", &json!({}));
            }
            if let Some(foes) = show.foes.take() {
                loose(world, h, &foes);
            }
            if let Some((good, title, text)) = show.toast.take() {
                let (kind, icon) = if good {
                    (ToastKind::Good, "map_scroll")
                } else {
                    (ToastKind::Bad, "marker_danger")
                };
                toast::notify(world, kind, icon, &title, &text, 6.0);
            }
        }
        Stage::Clearing => {
            let a = 1.0 - (t / CLEAR_S).clamp(0.0, 1.0) as f32;
            set_alpha(world, show.veil, a * a * (3.0 - 2.0 * a));
            if t >= CLEAR_S {
                close(world, show.veil.take(), true);
                show = TripShow::default();
            }
        }
        _ => {}
    }
    *world.resource_mut::<TripShow>() = show;
}

/// Whether a trip holds the screen (other keys wait).
pub fn on_the_road(world: &World) -> bool {
    world
        .get_resource::<TripShow>()
        .is_some_and(|s| s.stage != Stage::Off)
}

pub fn register(app: &mut App) {
    app.init_resource::<TravelScreen>()
        .init_resource::<TripShow>();
    app.world.resource_mut::<ScreenRegistry>().add(
        TRAVEL_SCREEN,
        "The road from the signpost you stand by: every waystation in the road's order with \
         the distance between, which you have found, how long each way takes at a walk, when \
         you'd be there and how often trouble is met; Set out travels.",
        "{}",
        build_screen,
    );
    app.add_systems(
        Update,
        (put_up, use_posts, actions.after(flow::keys), show).chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_waystation_is_a_story_place_with_a_signpost_off_the_road() {
        let defs = defs();
        assert!(defs.len() >= 6);
        let places = include_str!("../../../assets/rpg/scripts/places/valley.places");
        for d in &defs {
            assert!(
                places.contains(&format!("\"id\": \"{}\"", d.id)),
                "{} is no place of the story's",
                d.id
            );
            assert!(defs.iter().filter(|o| o.id == d.id).count() == 1);
            for w in &d.waits {
                assert!(travel::STOPS.contains(&w.as_str()), "{}: {w}", d.id);
            }
            let post = DVec3::from_array(d.post);
            let arrive = DVec3::from_array(d.arrive);
            let gap = DVec2::new(post.x - arrive.x, post.z - arrive.z).length();
            assert!(
                gap > 2.0 && gap < travel::SET_OUT_M - 2.0,
                "{}: {gap} m from its post",
                d.id
            );
        }
        // Halfbell's road takes hours; the market to the tavern, minutes.
        let all: Vec<Waystation> = defs.iter().map(StationDef::rules).collect();
        let get = |id: &str| all.iter().find(|w| w.id == id).unwrap();
        let far = travel::plan(get("farm"), get("halfbell"), &all, 10.0, 0, 0);
        assert!((1.0..2.5).contains(&far.hours), "{}", far.hours);
        assert!(far.risk > 0.02);
        let near = travel::plan(get("village"), get("tavern"), &all, 10.0, 0, 0);
        assert!(near.hours < 0.25 && near.risk == 0.0);
        let mill = travel::plan(get("halfbell"), get("burnt_mill"), &all, 22.0, 0, 0);
        assert!(mill.risk > far.risk);
    }

    #[test]
    fn a_point_along_the_road_and_the_way_on() {
        let pts = [DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 10.0)];
        let (p, d) = along(&pts, 0.25);
        assert!(p.distance(DVec2::new(5.0, 0.0)) < 1e-9);
        assert!(d.distance(DVec2::X) < 1e-9);
        let (p, d) = along(&pts, 0.75);
        assert!(p.distance(DVec2::new(10.0, 5.0)) < 1e-9);
        assert!(d.distance(DVec2::Y) < 1e-9);
        let (p, _) = along(&pts, 1.0);
        assert!(p.distance(DVec2::new(10.0, 10.0)) < 1e-9);
    }

    /// Played: the signposts go up, the one you stand by is found, and a trip puts you at the
    /// far one (or, waylaid, on the road between with robbers ahead).
    #[test]
    fn a_trip_from_halfbell_ends_at_the_farm_or_on_the_road_with_robbers_ahead() {
        use engine::core::time::TimeSource;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_npc::NpcPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        app.insert_resource(Site::VALLEY);
        build_posts(&mut app.world);
        let defs = defs();
        let halfbell = defs.iter().find(|d| d.id == "halfbell").unwrap();
        let farm = defs.iter().find(|d| d.id == "farm").unwrap();
        let h = app
            .world
            .spawn((Name::new("Wren"), engine::world::Interactor, {
                let t = Transform::from_translation(
                    DVec3::from_array(halfbell.arrive) + DVec3::Y * 0.95,
                );
                (t, GlobalTransform::from(t))
            }))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        for _ in 0..40 {
            app.update();
        }
        let t = app
            .world
            .get::<engine_rpg::Travels>(h)
            .cloned()
            .unwrap_or_default();
        assert!(t.knows("halfbell"), "found by walking up: {:?}", t.known);
        assert!(!t.knows("farm"));
        // Not found yet: no way there.
        assert!(arrive(&mut app.world, h, "farm", None).is_err());
        engine::core::registry::call_api(&mut app.world, "rpg.discover", json!({"id": "farm"}))
            .unwrap();
        let (title, _, line_, bad, foes) = arrive(&mut app.world, h, "farm", None).unwrap();
        assert_eq!(title, "The Ostrow farm");
        assert!(!bad && foes.is_none(), "{line_}");
        assert!(line_.contains("on the road"), "{line_}");
        let at = app.world.get::<Transform>(h).unwrap().translation;
        let want = DVec3::from_array(farm.arrive);
        assert!(
            DVec2::new(at.x - want.x, at.z - want.z).length() < 0.5,
            "{at} vs {want}"
        );
        // Back, waylaid half way: on the river road between, robbers ahead.
        for _ in 0..3 {
            app.update();
        }
        let (title, sub, _, bad, foes) =
            arrive(&mut app.world, h, "halfbell", Some((0.5, "bandits".into()))).unwrap();
        assert_eq!(title, "Waylaid");
        assert!(bad && sub.starts_with("Robbers"), "{sub}");
        let foes = foes.expect("robbers on the road");
        let at = app.world.get::<Transform>(h).unwrap().translation;
        let (a, b) = (
            DVec3::from_array(farm.post),
            DVec3::from_array(halfbell.post),
        );
        let mid = (a + b) * 0.5;
        assert!(
            DVec2::new(at.x - mid.x, at.z - mid.z).length() < 60.0,
            "half way: {at}"
        );
        assert!((foes.at - at).length() > 10.0);
        loose(&mut app.world, h, &foes);
        let highwaymen = app
            .world
            .query::<(&Name, &engine_rpg::Opinion)>()
            .iter(&app.world)
            .filter(|(n, o)| n.as_str().starts_with("Highwayman") && o.faction == "bandit")
            .count();
        assert_eq!(highwaymen, 2);
        let t = app.world.get::<engine_rpg::Travels>(h).cloned().unwrap();
        assert_eq!((t.trips, t.waylaid), (2, 1));
    }
}
