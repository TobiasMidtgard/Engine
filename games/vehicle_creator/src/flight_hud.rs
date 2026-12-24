//! The flight screen: what a test flight shows instead of the editor.
//!
//! The instruments are engine_ui's glass-cockpit painters (`engine_ui::flight`): the navball
//! at the foot of the screen, the staging stack bottom left, propellant gauges beside the
//! ball and the time-warp strip at the top. This module lays them out, adds the readouts
//! (heights, speeds, the orbit's high and low points and the time to each), the holds as
//! buttons, the test pilot's log and the way back to the hangar, and feeds them all through
//! [`UiData`] under `flight.` every frame.
//!
//! Actions are `fl.*`: `fl.back` (Esc too) ends the flight, `fl.sas:<hold>`, `fl.warp:up`,
//! `fl.warp:down`, `fl.pilot` (the test pilot takes over or hands back), `fl.stage`, `fl.map`
//! (M: the orbit map, [`crate::flight_map`]) and `fl.node:<burn>:<axis>:<m/s>` from its burn
//! handles.

use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, Ground, VehicleControls};
use engine_space::rails::OnRails;
use engine_space::{Conic, SpaceClock, SpaceState};
use engine_ui::flight::orbit::FlightOrbitMap;
use engine_ui::flight::{FlightGauges, FlightNavball, FlightStages, FlightWarp};
use engine_ui::input::read_events;
use engine_ui::style::{Align, Justify, Pick, Position};
use engine_ui::{Color, El, Screen, UiData, UiEvent, el, screens};
use engine_vehicles::rocket::Rocket;
use engine_vehicles::rocket::design::{PartKind as RocketPart, Propellant, burn_plan, stage_stats};
use serde_json::{Value, json};

use crate::flight::Flight;
use crate::flight_map;
use crate::moon_pilot::{self, MoonPilot, Sas, WARPS};
use crate::space_flight::{SpaceFlight, is_space_kind};

/// Edge margin, logical px.
const M: f32 = 22.0;

/// The flight screen's state.
#[derive(Resource, Default)]
pub struct FlightHud {
    screen: Option<Entity>,
    holds: Option<Entity>,
    /// The holds as last drawn (hold, test pilot flying).
    drawn: Option<(Sas, bool)>,
    /// Seconds to the next staging sums (they run at 2 Hz).
    stage_timer: f32,
    /// Where the orbit map goes.
    map_slot: Option<Entity>,
    /// The orbit map is wanted (M) / is up.
    pub map_on: bool,
    map_shown: bool,
    /// Seconds to the next path prediction for the map (1 Hz).
    map_timer: f32,
    /// Delta-v left as last read off the flying craft: on rails its telemetry rests at
    /// zero, so the readout and the staging stack keep what they showed before.
    last_dv: Option<f32>,
}

/// The orbit map's size, logical px: between the readouts and the log above and the ball
/// and holds below on a 1080-line screen (1440p draws at 4/3).
const MAP_W: f32 = 1100.0;
const MAP_H: f32 = 490.0;

/// The orbit map, in the middle of the screen over the flight.
fn map_el() -> El {
    El::new()
        .paint("flight_orbit_map")
        .attach("FlightOrbitMap", &FlightOrbitMap::default())
        .with_style(|s| s.size(MAP_W, MAP_H))
}

fn glass() -> Color {
    engine_ui::flight::glass()
}

/// A glass box for readouts.
fn pane() -> El {
    El::new().with_style(|s| {
        s.position(Position::Absolute)
            .bg(glass())
            .border(1.0, engine_ui::flight::edge())
            .radius(6.0)
            .column()
            .padding([12.0, 16.0, 12.0, 16.0])
            .gap(4.0)
    })
}

fn line(path: &str, size: f32, color: Color) -> El {
    El::text(format!("{{{path}}}"))
        .pick_ignore()
        .with_style(|s| s.font_size(size).color(color))
}

/// A readout: its caption over its value.
fn figure(caption: &str, path: &str) -> El {
    El::new()
        .pick_ignore()
        .with_style(|s| {
            s.row()
                .justify(Justify::SpaceBetween)
                .gap(18.0)
                .width(330.0)
        })
        .child(
            El::text(caption)
                .pick_ignore()
                .with_style(|s| s.font_size(15.0).color(engine_ui::flight::dim())),
        )
        .child(line(path, 17.0, engine_ui::flight::ink()))
}

fn button(label: &str, action: &str, tip: &str) -> El {
    El::button(label, action)
        .class("ghost")
        .tooltip(label, tip)
        .with_style(|s| s.font_size(15.0))
}

/// The hold buttons, the one held lit.
fn holds(sas: Sas, auto: bool) -> Vec<El> {
    let keys = [
        (Sas::Hold, "T"),
        (Sas::Prograde, "1"),
        (Sas::Retrograde, "2"),
        (Sas::Normal, "3"),
        (Sas::AntiNormal, "4"),
        (Sas::RadialOut, "5"),
        (Sas::RadialIn, "6"),
        (Sas::Target, "7"),
        (Sas::Maneuver, "8"),
        (Sas::Off, "T T"),
    ];
    let mut out = vec![
        El::text(if auto {
            "Holds (test pilot flying)"
        } else {
            "Holds"
        })
        .pick_ignore()
        .with_style(|s| s.font_size(14.0).color(engine_ui::flight::dim())),
    ];
    for (s, key) in keys {
        out.push(
            El::button(
                format!("{}  ·  {key}", s.name()),
                format!("fl.sas:{}", s.key()),
            )
            .class("ghost")
            .selected(s == sas && !auto)
            .disabled(auto)
            .with_style(|st| st.font_size(14.0).width(190.0).height(30.0)),
        );
    }
    out
}

/// Builds the flight screen for a craft of `space` kind (rockets and spaceships get the
/// staging, gauges and warp; everything gets the ball, the readouts and the way back).
fn screen(space: bool, nose_up: bool) -> El {
    let ball = FlightNavball {
        forward: if nose_up {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, -1.0]
        },
        // Rockets fly belly (+Z) down (`moon_pilot::belly_down`): their top is -Z.
        top: if nose_up {
            [0.0, 0.0, -1.0]
        } else {
            [0.0, 1.0, 0.0]
        },
        ..FlightNavball::default()
    };
    let mut root = El::new()
        .id("fl_root")
        .with_style(|s| s.fill_parent().pick(Pick::Ignore))
        // The ball, bottom centre.
        .child(
            El::new()
                .paint("flight_navball")
                .attach("FlightNavball", &ball)
                .pick_ignore()
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .bottom(M)
                        .left(engine_ui::style::Val::Percent(50.0))
                        .translate([-150.0, 0.0])
                        .size(300.0, 346.0)
                }),
        )
        // The readouts, top left.
        .child(
            pane()
                .with_style(|s| s.left(M).top(M))
                .child(line("flight.read.title", 20.0, engine_ui::flight::cyan()))
                .child(figure("Altitude", "flight.read.alt"))
                .child(figure("Above ground", "flight.read.radar"))
                .child(figure("Speed", "flight.read.speed"))
                .child(figure("Vertical speed", "flight.read.vs"))
                .child(figure("High point", "flight.read.ap"))
                .child(figure("Low point", "flight.read.pe"))
                .child(figure("Thrust to weight", "flight.read.twr"))
                .child(figure("Delta-v left", "flight.read.dv")),
        )
        // The pilot's log and what it is doing, top right.
        .child(
            pane()
                .with_style(|s| s.right(M).top(M).width(560.0))
                .child(line("flight.log.doing", 18.0, engine_ui::flight::cyan()))
                .child(line("flight.log.l0", 14.0, engine_ui::flight::dim()))
                .child(line("flight.log.l1", 14.0, engine_ui::flight::dim()))
                .child(line("flight.log.l2", 14.0, engine_ui::flight::dim()))
                .child(line("flight.log.l3", 14.0, engine_ui::flight::ink())),
        )
        // The way back and the big switches, bottom right.
        .child(
            pane()
                .with_style(|s| s.right(M).bottom(M).gap(8.0).align_items(Align::Stretch))
                .child_opt(space.then(|| {
                    button(
                        "Test pilot  ·  P",
                        "fl.pilot",
                        "The test pilot flies the mission from where you are, or hands back.",
                    )
                }))
                .child_opt(space.then(|| {
                    button(
                        "Orbit map  ·  M",
                        "fl.map",
                        "Shows the path ahead: high and low points, the Moon, the next burn.",
                    )
                }))
                .child_opt(space.then(|| {
                    button(
                        "Next stage  ·  Space",
                        "fl.stage",
                        "Fires the next stage: drops what is spent and lights what is next.",
                    )
                }))
                .child(button(
                    "Back to hangar  ·  Esc",
                    "fl.back",
                    "Ends the flight and goes back to the editor.",
                ))
                .child(line("flight.keys", 13.0, engine_ui::flight::dim())),
        );
    if space {
        root = root
            // Time warp, top centre.
            .child(
                El::new()
                    .pick_ignore()
                    .with_style(|s| {
                        s.position(Position::Absolute)
                            .top(M)
                            .left(engine_ui::style::Val::Percent(50.0))
                            .translate([-220.0, 0.0])
                            .column()
                            .align_items(Align::Center)
                            .gap(6.0)
                    })
                    .child(
                        El::new()
                            .paint("flight_warp")
                            .attach("FlightWarp", &FlightWarp::default())
                            .with_style(|s| s.size(440.0, 44.0)),
                    )
                    .child(line("flight.clock", 18.0, engine_ui::flight::ink())),
            )
            // The orbit map's place, under the log and over the ball (empty until M).
            .child(El::new().id("fl_map").pick_ignore().with_style(|s| {
                s.position(Position::Absolute)
                    .top(205.0)
                    .left(engine_ui::style::Val::Percent(50.0))
                    .translate([-0.5 * MAP_W, 0.0])
            }))
            // Gauges beside the ball.
            .child(
                El::new()
                    .paint("flight_gauges")
                    .attach("FlightGauges", &FlightGauges::default())
                    .pick_ignore()
                    .with_style(|s| {
                        s.position(Position::Absolute)
                            .bottom(M)
                            .left(engine_ui::style::Val::Percent(50.0))
                            .translate([170.0, 0.0])
                            .size(132.0, 226.0)
                    }),
            )
            // The holds left of the ball.
            .child(
                pane()
                    .id("fl_holds")
                    .with_style(|s| {
                        s.bottom(M)
                            .left(engine_ui::style::Val::Percent(50.0))
                            .translate([-400.0, 0.0])
                            .gap(3.0)
                    })
                    .children(holds(Sas::Hold, false)),
            )
            // Staging, bottom left.
            .child(
                El::new()
                    .paint("flight_stages")
                    .attach("FlightStages", &FlightStages::default())
                    .pick_ignore()
                    .with_style(|s| {
                        s.position(Position::Absolute)
                            .bottom(M)
                            .left(M)
                            .size(360.0, 330.0)
                    }),
            );
    }
    root
}

/// Puts the flight screen up (called as a flight starts).
pub fn open(world: &mut World) {
    close(world);
    let (space, nose_up) = {
        let f = world.resource::<Flight>();
        (is_space_kind(f.kind()), is_space_kind(f.kind()))
    };
    let el = screen(space, nose_up);
    match screens::spawn_screen(
        world,
        Screen {
            key: "flight_hud".into(),
            modal: false,
            closable: false,
            layer: 6,
            ..Default::default()
        },
        &el,
    ) {
        Ok(sp) => {
            let mut hud = world.resource_mut::<FlightHud>();
            hud.screen = sp.root;
            hud.holds = sp.get("fl_holds");
            hud.drawn = None;
            hud.stage_timer = 0.0;
            hud.map_slot = sp.get("fl_map");
            hud.map_shown = false;
            hud.map_timer = 0.0;
            hud.last_dv = None;
        }
        Err(e) => tracing::warn!("flight screen: {e}"),
    }
}

/// Takes the flight screen down (called as a flight ends).
pub fn close(world: &mut World) {
    let screen = world.resource_mut::<FlightHud>().screen.take();
    if let Some(e) = screen {
        screens::close_screen(world, e, true);
    }
    let mut hud = world.resource_mut::<FlightHud>();
    hud.holds = None;
    hud.map_slot = None;
    hud.map_shown = false;
}

/// The flight screen's buttons and keys.
pub fn actions(world: &mut World, mut seen: Local<engine::ecs::message::MessageCursor<UiEvent>>) {
    let mut acts: Vec<String> = read_events(world, &mut seen)
        .into_iter()
        .filter_map(|e| match e {
            UiEvent::Action { action, .. } => action.strip_prefix("fl.").map(String::from),
            _ => None,
        })
        .collect();
    if !world.resource::<Flight>().active() {
        return;
    }
    if world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::Escape))
    {
        acts.push("back".into());
    }
    if world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::M))
    {
        acts.push("map".into());
    }
    for a in acts {
        let (verb, arg) = a.split_once(':').unwrap_or((a.as_str(), ""));
        match verb {
            "back" => {
                crate::flight::stop(world);
                return;
            }
            "sas" => {
                if let Some(s) = Sas::from_key(arg) {
                    world.resource_mut::<MoonPilot>().choose(s);
                }
            }
            "pilot" => world.resource_mut::<MoonPilot>().toggle = true,
            "map" => {
                let mut hud = world.resource_mut::<FlightHud>();
                hud.map_on = !hud.map_on;
            }
            "node" => {
                let mut it = arg.split(':');
                let (Some(_burn), Some(axis), Some(delta)) = (
                    it.next(),
                    it.next(),
                    it.next().and_then(|d| d.parse::<f64>().ok()),
                ) else {
                    continue;
                };
                let Some((r, v, mu, now)) = ship_state(world) else {
                    continue;
                };
                flight_map::nudge(
                    &mut world.resource_mut::<MoonPilot>(),
                    r,
                    v,
                    mu,
                    now,
                    axis,
                    delta,
                );
                world.resource_mut::<FlightHud>().map_timer = 0.0;
            }
            "warp" => {
                let mut clock = world.resource_mut::<SpaceClock>();
                clock.warp = moon_pilot::step_warp(clock.warp, arg == "up");
            }
            "stage" => {
                let body = world.resource::<Flight>().body;
                if let Some(mut r) = body.and_then(|b| world.get_mut::<Rocket>(b)) {
                    r.stage();
                }
            }
            _ => {}
        }
    }
}

/// The ship's inertial position and velocity against the body it flies at, that body's mu
/// and the space clock.
fn ship_state(world: &World) -> Option<(DVec3, DVec3, f64, f64)> {
    let body = world.resource::<Flight>().body?;
    let p = world.get::<Transform>(body)?.translation;
    let v = world
        .get::<Velocity>(body)
        .copied()
        .unwrap_or_default()
        .linear;
    let space = world.resource::<SpaceState>();
    let anchor = &space.bodies[space.anchor?];
    let (r, v) = moon_pilot::rv_against(space, world.resource::<Gravity>(), p, v, &anchor.name)?;
    Some((r, v, anchor.mu, world.resource::<SpaceClock>().seconds))
}

/// Puts the orbit map up or down as wanted, and feeds it once a second while it is up.
fn feed_map(world: &mut World, dt: f32) {
    let hud = world.resource::<FlightHud>();
    let (on, slot) = (
        hud.map_on && world.resource::<SpaceFlight>().on(),
        hud.map_slot,
    );
    let Some(slot) = slot else {
        return;
    };
    if on != hud.map_shown {
        world.resource_mut::<FlightHud>().map_shown = on;
        world.resource_mut::<FlightHud>().map_timer = 0.0;
        let kids = if on { vec![map_el()] } else { Vec::new() };
        if let Err(e) = el::replace_children(world, slot, &kids) {
            tracing::warn!("orbit map: {e}");
        }
    }
    if !on {
        return;
    }
    let mut hud = world.resource_mut::<FlightHud>();
    hud.map_timer -= dt;
    if hud.map_timer > 0.0 {
        return;
    }
    hud.map_timer = 1.0;
    let Some((r, v, _, now)) = ship_state(world) else {
        return;
    };
    let space = world.resource::<SpaceState>();
    let Some(anchor) = space.anchor.map(|i| space.bodies[i].clone()) else {
        return;
    };
    let Some((list, ..)) = moon_pilot::bodies_of(world) else {
        return;
    };
    let plan = world.resource::<MoonPilot>().plan.clone();
    if let Some(d) = flight_map::data(&list, &anchor.name, anchor.soi_m, r, v, now, plan.as_ref()) {
        world.resource_mut::<UiData>().set("flight.map", d);
    }
}

fn km(m: f64) -> String {
    if m.abs() >= 100_000.0 {
        format!("{:.0} km", m / 1e3)
    } else if m.abs() >= 10_000.0 {
        format!("{:.1} km", m / 1e3)
    } else {
        format!("{:.0} m", m)
    }
}

fn speed(v: f64) -> String {
    if v.abs() >= 1_000.0 {
        format!("{:.2} km/s", v / 1e3)
    } else {
        format!("{:.1} m/s", v)
    }
}

/// Hours:minutes:seconds, days in front past one.
fn span(s: f64) -> String {
    if !s.is_finite() {
        return "—".into();
    }
    let s = s.max(0.0) as u64;
    let (d, h, m, sec) = (s / 86_400, s / 3_600 % 24, s / 60 % 60, s % 60);
    if d > 0 {
        format!("{d}d {h:02}:{m:02}:{sec:02}")
    } else if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// The local horizon at `p` (east, up, north) in world axes, from the body the world is
/// anchored on and its spin axis (north is where it points).
fn horizon(space: &SpaceState, p: DVec3) -> (DVec3, DVec3, DVec3) {
    let Some(b) = space.anchor.map(|i| &space.bodies[i]) else {
        return (DVec3::X, DVec3::Y, DVec3::NEG_Z);
    };
    let up = (p - b.world_position).normalize_or(DVec3::Y);
    let pole = (space.world_from_inertial.0 * b.spin).normalize_or(DVec3::NEG_Z);
    let north = (pole - up * pole.dot(up)).normalize_or(DVec3::NEG_Z);
    (north.cross(up), up, north)
}

fn vec3(v: DVec3) -> Value {
    json!([v.x, v.y, v.z])
}

/// Picture kinds for the staging stack.
fn kind_name(k: RocketPart) -> &'static str {
    match k {
        RocketPart::Engine => "engine",
        RocketPart::Booster => "booster",
        RocketPart::Decoupler => "decoupler",
        RocketPart::RadialDecoupler => "radial_decoupler",
        RocketPart::Parachute => "parachute",
        RocketPart::Legs => "legs",
        RocketPart::Fairing => "fairing",
        _ => "part",
    }
}

/// The staging stack and gauges from the rocket as it is: per stage what it fires, the
/// delta-v left in it and how full its propellant is.
fn stages(rocket: &Rocket, g: f32) -> (Value, f64, f64) {
    let design = &rocket.design;
    let seq = design.sequence();
    let n = design.parts.len();
    let mut attached = vec![false; n];
    for &i in &rocket.parts {
        attached[i] = true;
    }
    let fuel: Vec<f32> = (0..n)
        .map(|i| if attached[i] { rocket.fuel[i] } else { 0.0 })
        .collect();
    let lit: Vec<bool> = (0..n)
        .map(|i| rocket.engines[i].lit && rocket.engines[i].running)
        .collect();
    let now = burn_plan(
        design,
        rocket.assembly.clone(),
        fuel,
        lit,
        rocket.next_stage,
        true,
        g,
        0.0,
    );
    let full = stage_stats(design, g, 0.0);
    let burned = |s: &engine_vehicles::rocket::design::StageStats| s.mass_start_kg - s.mass_end_kg;
    let mut out = Vec::new();
    let mut first_fuel = 0.0;
    for (k, s) in now.iter().enumerate() {
        let Some(ev) = seq.get(s.stage) else {
            continue;
        };
        let active = k == 0 && rocket.next_stage > 0;
        // Pictures: what the press fires that is still on the craft.
        let mut counts: Vec<(&'static str, u32)> = Vec::new();
        for &pi in &ev.activate {
            let Some(i) = design.parts.iter().position(|p| p.part == pi) else {
                continue;
            };
            if !attached[i] {
                continue;
            }
            let name = kind_name(design.parts[i].kind);
            match counts.iter_mut().find(|(nm, _)| *nm == name) {
                Some(c) => c.1 += 1,
                None => counts.push((name, 1)),
            }
        }
        let was = full
            .iter()
            .find(|f| f.stage == s.stage)
            .map_or(0.0, burned)
            .max(1.0);
        let left = (burned(s) / was).clamp(0.0, 1.0);
        if k == 0 {
            first_fuel = left as f64;
        }
        if counts.is_empty() && s.delta_v_vac_mps < 1.0 && !active {
            continue;
        }
        out.push(json!({
            "name": ev.name,
            "parts": counts.iter().map(|(k, c)| json!({"kind": k, "count": c})).collect::<Vec<_>>(),
            "dv": s.delta_v_vac_mps,
            "fuel": left,
            "active": active,
        }));
    }
    // Thruster propellant aboard against what the tanks hold.
    let (mut mono, mut mono_cap) = (0.0f64, 0.0f64);
    for &i in &rocket.parts {
        if let Some(t) = &design.parts[i].tank
            && t.propellant == Propellant::Monoprop
        {
            mono += rocket.fuel[i] as f64;
            mono_cap += t.capacity_kg as f64;
        }
    }
    let mono = if mono_cap > 0.0 { mono / mono_cap } else { 0.0 };
    (Value::Array(out), first_fuel, mono)
}

/// Feeds the flight screen: the ball, the readouts, the log, the warp and the staging.
pub fn feed(world: &mut World) {
    let Some(body) = world.resource::<Flight>().body else {
        if world.resource::<FlightHud>().screen.is_some() {
            close(world);
        }
        return;
    };
    if world.resource::<FlightHud>().screen.is_none() {
        open(world);
    }
    let dt = world.resource::<Time>().delta_secs();
    feed_map(world, dt);
    let space_on = world.resource::<SpaceFlight>().on();
    let Some(tf) = world.get::<Transform>(body).copied() else {
        return;
    };
    let vel = world.get::<Velocity>(body).copied().unwrap_or_default();
    let throttle = world
        .get::<VehicleControls>(body)
        .map_or(0.0, |c| c.throttle);
    let rails = world.get::<OnRails>(body).is_some();
    let p = tf.translation;
    let (space, gravity) = (world.resource::<SpaceState>(), world.resource::<Gravity>());
    let (east, up, north) = horizon(space, p);
    let to_horizon = DQuat::from_mat3(&DMat3::from_cols(east, up, -north)).inverse();
    let anchor = space.anchor.map(|i| space.bodies[i].clone());
    let v_orbit = if space_on {
        gravity.inertial_velocity(p, vel.linear)
    } else {
        vel.linear.as_dvec3()
    };
    let v_surface = vel.linear.as_dvec3();
    let r_body = anchor.as_ref().map_or(f64::INFINITY, |b| b.radius_m);
    let alt = anchor
        .as_ref()
        .map_or(p.y, |b| (p - b.world_position).length() - b.radius_m);
    let surface_mode = !space_on || alt < 0.012 * r_body;
    let ground_h = world
        .resource::<Ground>()
        .0
        .height(p)
        .map(|h| p.y - h)
        .filter(|h| *h < 30_000.0);
    let moon = space
        .body("Moon")
        .filter(|_| anchor.as_ref().is_some_and(|a| a.name != "Moon"))
        .map(|m| (m.world_position - p).normalize_or(DVec3::ZERO));
    let world_from_inertial = space.world_from_inertial.0;
    let clock = world.resource::<SpaceClock>();
    let (t_now, warp) = (clock.seconds, clock.warp);
    let pilot = world.resource::<MoonPilot>();
    let (sas, auto) = (pilot.sas, pilot.auto);
    let maneuver = pilot.plan.as_ref().map(|b| {
        let left = b.dv - b.done.unwrap_or(DVec3::ZERO);
        world_from_inertial * left
    });
    let doing = pilot.doing();
    let log: Vec<String> = pilot.log.iter().rev().take(4).rev().cloned().collect();
    let clock_line = pilot.mission_time(t_now);

    // The orbit's high and low points against the body the world sits on.
    let orbit = anchor.as_ref().filter(|_| space_on).map(|b| {
        let r = p - b.world_position;
        let r_in = world_from_inertial.inverse() * r;
        let v_in = world_from_inertial.inverse() * v_orbit;
        let o = Conic::new(r_in, v_in, b.mu, t_now);
        let pe = o.periapsis() - b.radius_m;
        let ap = o.apoapsis() - b.radius_m;
        let t_pe = moon_pilot::next_low_point(&o, t_now) - t_now;
        let t_ap = moon_pilot::next_high_point(&o, t_now) - t_now;
        (ap, pe, t_ap, t_pe, b.name.clone())
    });

    let (stack, stage_fuel, mono, twr, dv) = {
        let g = anchor.as_ref().map_or(9.81, |b| {
            (b.mu / (p - b.world_position).length_squared()) as f32
        });
        match world.get::<Rocket>(body) {
            Some(_) => {
                let timer = &mut world.resource_mut::<FlightHud>().stage_timer;
                *timer -= dt;
                // On rails the craft's telemetry and tanks read empty: keep the last sums.
                // The warp is up a frame before the craft goes on rails, and its tanks read
                // empty from then.
                let still = !rails && warp <= 1.5;
                let due = *timer <= 0.0 && still;
                if due {
                    *timer = 0.5;
                }
                let r = world.get::<Rocket>(body).expect("rocket");
                let (stack, fuel, mono) = if due {
                    let (a, b, c) = stages(r, g);
                    (Some(a), b, c)
                } else {
                    (None, -1.0, -1.0)
                };
                let twr = r.telemetry.thrust_n / (r.telemetry.mass_kg * g).max(1.0);
                let dv = r.telemetry.total_delta_v_mps;
                let mut hud = world.resource_mut::<FlightHud>();
                if still {
                    hud.last_dv = Some(dv);
                }
                (stack, fuel, mono, Some(twr), hud.last_dv.or(Some(dv)))
            }
            None => (None, -1.0, -1.0, None, None),
        }
    };

    let readout = world.resource::<Flight>().readout.clone();
    let mut data = world.resource_mut::<UiData>();
    let q = to_horizon * tf.rotation.as_dquat();
    data.set("flight.nav.att", json!([q.x, q.y, q.z, q.w]));
    let (v_mode, mode) = if surface_mode {
        (v_surface, "Surface")
    } else {
        (v_orbit, "Orbit")
    };
    let pro = v_mode.normalize_or(DVec3::ZERO);
    let normal = (p - anchor.as_ref().map_or(DVec3::ZERO, |b| b.world_position))
        .cross(v_orbit)
        .normalize_or(DVec3::ZERO);
    let radial = pro.cross(normal).normalize_or(DVec3::ZERO);
    data.set("flight.nav.prograde", vec3(to_horizon * pro));
    data.set(
        "flight.nav.normal",
        vec3(if space_on {
            to_horizon * normal
        } else {
            DVec3::ZERO
        }),
    );
    data.set(
        "flight.nav.radial",
        vec3(if space_on {
            to_horizon * radial
        } else {
            DVec3::ZERO
        }),
    );
    data.set(
        "flight.nav.target",
        vec3(moon.map_or(DVec3::ZERO, |d| to_horizon * d)),
    );
    data.set(
        "flight.nav.maneuver",
        vec3(maneuver.map_or(DVec3::ZERO, |d| to_horizon * d.normalize_or(DVec3::ZERO))),
    );
    data.set("flight.nav.mode", mode);
    data.set("flight.nav.speed", v_mode.length());
    data.set("flight.nav.throttle", throttle as f64);

    let title = match &orbit {
        Some((.., name)) => format!("Flying at {name}"),
        None => "Test flight".to_string(),
    };
    data.set("flight.read.title", title);
    data.set("flight.read.alt", km(alt));
    data.set("flight.read.radar", ground_h.map_or("—".into(), km));
    data.set(
        "flight.read.speed",
        format!(
            "{} {}",
            speed(v_mode.length()),
            if surface_mode { "(ground)" } else { "(orbit)" }
        ),
    );
    data.set("flight.read.vs", speed(v_surface.dot(up)));
    match &orbit {
        Some((ap, pe, t_ap, t_pe, _)) => {
            let ap_s = if ap.is_finite() && *ap > 0.0 {
                format!("{}  in {}", km(*ap), span(*t_ap))
            } else {
                "escaping".into()
            };
            let pe_s = if *pe > 0.0 {
                format!("{}  in {}", km(*pe), span(*t_pe))
            } else {
                "under ground (not in orbit)".into()
            };
            data.set("flight.read.ap", ap_s);
            data.set("flight.read.pe", pe_s);
        }
        None => {
            data.set("flight.read.ap", "—");
            data.set("flight.read.pe", "—");
        }
    }
    data.set(
        "flight.read.twr",
        twr.map_or("—".into(), |t| format!("{t:.2}")),
    );
    data.set(
        "flight.read.dv",
        dv.map_or("—".into(), |d| format!("{d:.0} m/s")),
    );

    if space_on {
        data.set(
            "flight.log.doing",
            if auto { doing } else { "You fly".into() },
        );
    } else {
        data.set("flight.log.doing", readout);
    }
    for k in 0..4 {
        data.set(
            &format!("flight.log.l{k}"),
            log.get(k).cloned().unwrap_or_default(),
        );
    }
    data.set("flight.clock", clock_line);
    data.set(
        "flight.keys",
        if space_on {
            "Shift/Ctrl throttle · Z full · X cut · WASD QE steer · , . warp · M map"
        } else {
            "Esc back to the hangar"
        },
    );
    let index = WARPS
        .iter()
        .position(|w| (*w - warp).abs() < 1e-6)
        .unwrap_or(0);
    data.set("flight.warp.index", index as f64);
    data.set("flight.warp.rails", rails);
    data.set("flight.warp.steps", json!(WARPS));
    if let Some(stack) = stack {
        data.set("flight.stages", stack);
        data.set("flight.gauge.fuel", stage_fuel);
        data.set("flight.gauge.mono", mono);
    }

    // The holds, redrawn when the one held changes.
    let hud = world.resource::<FlightHud>();
    if let Some(slot) = hud.holds
        && hud.drawn != Some((sas, auto))
    {
        world.resource_mut::<FlightHud>().drawn = Some((sas, auto));
        if let Err(e) = el::replace_children(world, slot, &holds(sas, auto)) {
            tracing::warn!("flight holds: {e}");
        }
    }
}
