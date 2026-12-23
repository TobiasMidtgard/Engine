//! Going down, as the game shows it (the rules in `engine_rpg::defeat` decide what follows).
//!
//! The player who went down falls limp, their controls taken, and the screen darkens over them
//! as the world goes on: "You are down", and who did it. While it is dark they get up unseen
//! and the rules wake them (time passes, a robber takes their purse and the thing they
//! carry worth most); a robbery leaves them by the nearest road away from the robbers, hurt;
//! the watch hands them to the story's law, which jails them; a beast leaves them torn and
//! bleeding. The dark holds a moment on the line that says where they woke and what was taken,
//! then clears on it.
//!
//! A death stays dim over the body where it fell: the death screen offers the last save
//! (Enter), the saves (L) or the title (Esc). One life (Extreme's choice): the story ends there
//! and its saves go.

use engine::prelude::*;
use engine::world::animation::Ragdoll;
use engine::world::combat::BodyZone;
use engine_movement::combat::CombatState;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_rpg::defeat::{self, Outcome};
use engine_rpg::{Defeats, Progress};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::gilt;
use engine_ui::node::{Node, Screen};
use engine_ui::screens;
use engine_ui::style::{Align, Pick, Position};
use engine_ui::text::{BOOK_FONT, TITLE_FONT};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::json;

use crate::flow::{self, hero};
use crate::{Phase, roads, saves, stage};

/// The black that falls over the world. While it darkens the world goes on (so the body falls)
/// and only the death screen's is modal (the world stops, the keys are the screen's).
pub const VEIL_SCREEN: &str = "rpg_down_veil";
/// The words over it.
pub const DOWN_SCREEN: &str = "rpg_down";

/// How long the screen takes to go dark, s (real time).
pub const DARKEN_S: f64 = 2.2;
/// How long the dark holds on the line that says where you woke, s.
pub const HOLD_S: f64 = 3.4;
/// How long it takes to clear, s.
pub const CLEAR_S: f64 = 1.8;
/// How dark the death screen is: your body still shows where it fell.
pub const DEAD_VEIL: f32 = 0.8;
/// A robber leaves you at least this far from where they stand, m.
const AWAY_FROM_ROBBER_M: f64 = 30.0;
/// The road must be this near to where you fell, m (else you wake where you fell).
const ROAD_WITHIN_M: f64 = 400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Up,
    /// Going dark.
    Darkening,
    /// Dark, the wake line showing.
    Dark,
    /// Clearing on where you woke.
    Clearing,
    /// Dead: the death screen.
    Dead,
}

/// Where the going-down sequence is.
#[derive(Resource, Debug, Clone, Default)]
pub struct DownShow {
    pub stage: Stage,
    /// When the stage began, s (real time).
    pub since: f64,
    pub title: String,
    pub sub: String,
    pub line: String,
    pub veil: Option<Entity>,
    pub words: Option<Entity>,
}

/// "a wolf" -> "A wolf".
fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn real_now(world: &World) -> f64 {
    world.resource::<Time>().real_elapsed_secs_f64()
}

fn display(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.bold().nowrap().shadow().caps(0.14))
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

fn words(text: impl Into<String>, size: f32, color: Color, italic: bool) -> El {
    El::text(text)
        .text_style(move |t| {
            let t = t.shadow().center();
            if italic { t.italic() } else { t }
        })
        .with_style(move |s| {
            s.font_size(size)
                .font_family(BOOK_FONT)
                .color(color)
                .max_width(1100.0)
        })
        .pick_ignore()
}

/// The death's blood red, and the pale gold of the other titles.
fn title_color(dead: bool) -> Color {
    if dead {
        Color::hex(0xc23a2e)
    } else {
        gilt::gold_light()
    }
}

/// What the dark says under the title: who put you down.
pub fn sub_line(name: &str, outcome: Outcome) -> String {
    let who = capital(name);
    match outcome {
        Outcome::Death => match name {
            "a fall" => "You fell to your death".into(),
            "fire" => "You burned".into(),
            "the cold" => "The cold took you".into(),
            "bleeding" | "your wounds" => "You bled out".into(),
            _ => format!("Killed by {name}"),
        },
        Outcome::Bout => format!("{who} put you on the sand"),
        Outcome::Mauled => format!("{who} mauled you"),
        _ => format!("{who} beat you down"),
    }
}

fn veil(world: &mut World, alpha: f32, modal: bool) -> Option<Entity> {
    let el = El::new()
        .class("screen")
        .with_style(move |s| s.bg(Color::hex(0x050404)).opacity(alpha));
    screens::spawn_screen(
        world,
        Screen {
            key: VEIL_SCREEN.into(),
            modal,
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

fn words_screen(world: &mut World, show: &DownShow, dead: bool, one_life: bool) -> Option<Entity> {
    // The words on a band of smoke ruled in gold above and below, the title in the gilt
    // capitals over a flourish, who did it in the book face's italic, then what followed.
    let mut col = El::new()
        .with_style(|s| {
            s.column()
                .align_items(Align::Center)
                .gap(10.0)
                .padding([34.0, 90.0, 30.0, 90.0])
                .margin([0.0, 0.0, 40.0, 0.0])
        })
        .child(
            El::new()
                .paint("gilt_smoke")
                .attach("GiltSmoke", &gilt::GiltSmoke::new(0, 0.72, 3))
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(-260.0)
                        .right(-260.0)
                        .top(0.0)
                        .bottom(0.0)
                        .pick(Pick::Ignore)
                }),
        )
        .child(display(show.title.clone(), 74.0, title_color(dead)))
        .child(
            El::icon("gilt_flourish")
                .icon_tint(if dead {
                    Color::hex(0xe0a090)
                } else {
                    Color::WHITE
                })
                .with_style(|s| s.size(330.0, 41.0).margin([-4.0, 0.0, 4.0, 0.0]))
                .pick_ignore(),
        )
        .child(words(show.sub.clone(), 27.0, gilt::tan(), true));
    if !show.line.is_empty() {
        col = col.child(
            El::new()
                .with_style(|s| s.margin([10.0, 0.0, 0.0, 0.0]))
                .child(words(show.line.clone(), 22.0, gilt::ivory(), false)),
        );
    }
    if dead {
        let hints = if one_life {
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([26.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Enter", "", "To the title"))
        } else {
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([26.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Enter", "", "Load the last save"))
                .child(widgets::key_hint("L", "", "Load a save"))
                .child(widgets::key_hint("Esc", "", "Quit to the title"))
        };
        col = col.child(hints);
    }
    let el = El::new()
        .class("screen")
        .with_style(|s| s.center())
        .child(col);
    screens::spawn_screen(
        world,
        Screen {
            key: DOWN_SCREEN.into(),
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

fn close(world: &mut World, e: Option<Entity>, instant: bool) {
    if let Some(e) = e
        && world.get_entity(e).is_ok()
    {
        screens::close_screen(world, e, instant);
    }
}

fn reword(world: &mut World, show: &mut DownShow, dead: bool, one_life: bool) {
    let old = show.words.take();
    close(world, old, true);
    show.words = words_screen(world, show, dead, one_life);
}

/// The nearest point by a road at least [`AWAY_FROM_ROBBER_M`] from the robber, within
/// [`ROAD_WITHIN_M`] of where you fell: (feet on the verge, facing along the road, its name).
pub fn road_spot(
    site: &stage::Site,
    fell: DVec3,
    robber: Option<DVec3>,
) -> Option<(DVec3, Vec3, &'static str)> {
    let fell2 = DVec2::new(fell.x, fell.z);
    let mut best: Option<(f64, DVec3, Vec3, &'static str)> = None;
    for road in roads::ROADS {
        let pts = roads::course(site, &road);
        for i in 0..pts.len().saturating_sub(1) {
            let (p, q) = (pts[i], pts[i + 1]);
            let d = p.distance(fell2);
            if d > ROAD_WITHIN_M {
                continue;
            }
            if let Some(r) = robber
                && p.distance(DVec2::new(r.x, r.z)) < AWAY_FROM_ROBBER_M
            {
                continue;
            }
            if best.as_ref().is_some_and(|b| b.0 <= d) {
                continue;
            }
            let along = (q - p).normalize_or_zero();
            // On the verge, a step off the road's edge.
            let side = DVec2::new(-along.y, along.x);
            let at = p + side * (road.width * 0.5 + 1.4);
            best = Some((
                d,
                DVec3::new(at.x, fell.y, at.y),
                Vec3::new(along.x as f32, 0.0, along.y as f32),
                road.name,
            ));
        }
    }
    best.map(|(_, at, dir, name)| (at, dir, name))
}

fn on_ground(world: &World, mut feet: DVec3) -> DVec3 {
    if let Some(h) = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(feet.x, 1000.0, feet.z)))
    {
        feet.y = h;
    }
    feet
}

fn position(world: &World, e: Entity) -> Option<DVec3> {
    world
        .get::<GlobalTransform>(e)
        .map(|t| t.translation())
        .or_else(|| world.get::<Transform>(e).map(|t| t.translation))
}

/// While it is dark: the rules wake the player, a robbery leaves them by the road, the watch's
/// cell takes them in. The line that says where they woke and what happened.
pub fn wake(world: &mut World, h: Entity) -> String {
    let Some(down) = world.get::<Defeats>(h).and_then(|d| d.down.clone()) else {
        return String::new();
    };
    // The watch: the story's law jails you (its cell, its days, what it takes); without it
    // the rules' jail moves the clock on a day where you are.
    let mut cell_line = None;
    if down.outcome == Outcome::Cell {
        let law = engine::core::registry::call_api(world, "story.law", json!({"act": "jail"}));
        match law {
            Ok(v) if v["ok"] != false => {
                let days = v["days"].as_u64().unwrap_or(1);
                let cell = v["cell"].as_str().unwrap_or_default();
                let days = if days == 1 {
                    "a day".to_string()
                } else {
                    format!("{days} days")
                };
                cell_line = Some(if cell.is_empty() {
                    format!(
                        "{} dragged you off. You served {days}.",
                        capital(&down.name)
                    )
                } else {
                    format!("You wake in {cell}. You served {days}.")
                });
            }
            _ => {
                let _ = engine::core::registry::call_api(world, "rpg.jail", json!({"days": 1}));
            }
        }
    }
    let robber_at = down.by.and_then(|b| position(world, b));
    let fell = position(world, h).unwrap_or(down.point);
    let woke = match defeat::wake(world, h) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("wake: {e}");
            return String::new();
        }
    };
    let line = woke["line"].as_str().unwrap_or_default().to_string();
    match down.outcome {
        Outcome::Robbed => {
            let site = *world.resource::<stage::Site>();
            let spot = road_spot(&site, fell, robber_at);
            if let Some((feet, dir, _)) = spot {
                let feet = on_ground(world, feet);
                flow::place_hero(world, h, feet, dir);
            }
            // Beaten about the head.
            crate::wounds::open_wound(world, h, BodyZone::Head, 0.0, 0.35);
            let chits = woke["chits"].as_u64().unwrap_or(0);
            let item = woke["item_name"].as_str();
            let what = match (chits, item) {
                (0, None) => "found nothing worth taking".to_string(),
                (0, Some(i)) => format!("took {i}"),
                (c, None) => format!("took your purse ({c} chits)"),
                (c, Some(i)) => format!("took your purse ({c} chits) and {i}"),
            };
            let road = spot.map_or("the road".to_string(), |s| s.2.to_string());
            format!("You wake by {road}. {} {what}.", capital(&down.name))
        }
        Outcome::Mauled => {
            let zone = if fell.x.to_bits().is_multiple_of(2) {
                BodyZone::ForearmL
            } else {
                BodyZone::ThighR
            };
            crate::wounds::open_wound(world, h, zone, 0.35, 0.5);
            line
        }
        Outcome::Cell => cell_line.unwrap_or(line),
        _ => line,
    }
}

/// The hero's controls, taken while they are down (so they come back only if this took them).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ControlsTaken;

/// Down: the knees give and the body falls and lies still (the movement module's rig for the
/// pilot, the animation module's ragdoll for a body it animates), not moving on its own, the
/// controls taken; up: none of it.
pub fn limp(world: &mut World, h: Entity, down: bool) {
    let Ok(mut e) = world.get_entity_mut(h) else {
        return;
    };
    if let Some(mut cs) = e.get_mut::<CombatState>() {
        cs.defeated = down;
        if down {
            cs.attack = None;
            cs.blocking = false;
        }
    }
    if let Some(mut m) = e.get_mut::<Mover>() {
        m.disabled = down;
        if down {
            m.dash = None;
        }
    }
    if down {
        e.insert(Ragdoll { weight: 1.0 });
        if e.take::<PlayerControlled>().is_some() {
            e.insert(ControlsTaken);
        }
        return;
    }
    if let Some(mut r) = e.get_mut::<Ragdoll>()
        && r.weight > 0.0
    {
        r.weight = 0.0;
    }
}

/// The HUD back, unless it is there.
fn hud_back(world: &mut World) {
    if screens::find_screen(world, "rpg_hud").is_none() {
        let _ = screens::show(world, "rpg_hud", &json!({}));
    }
}

/// The controls back, if going down took them.
pub fn give_back_controls(world: &mut World, h: Entity) {
    let Ok(mut e) = world.get_entity_mut(h) else {
        return;
    };
    if e.take::<ControlsTaken>().is_some() && !e.contains::<PlayerControlled>() {
        e.insert(PlayerControlled::default());
    }
}

/// The going-down sequence (`Update`, after the rules).
pub fn show(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Play {
        let mut show = world.resource::<DownShow>().clone();
        if show.stage != Stage::Up {
            close(world, show.veil.take(), true);
            close(world, show.words.take(), true);
            *world.resource_mut::<DownShow>() = DownShow::default();
            if let Some(h) = hero(world) {
                limp(world, h, false);
                give_back_controls(world, h);
            }
        }
        return;
    }
    let Some(h) = hero(world) else {
        return;
    };
    let down = world.get::<Defeats>(h).and_then(|d| d.down.clone());
    let one_life = world.get::<Defeats>(h).is_some_and(|d| d.one_life);
    let now = real_now(world);
    let mut show = world.resource::<DownShow>().clone();
    let t = now - show.since;
    match (show.stage, &down) {
        // A load (or the story) stood you up: the dark goes.
        (Stage::Darkening | Stage::Dark | Stage::Dead, None) => {
            close(world, show.veil.take(), true);
            close(world, show.words.take(), true);
            show = DownShow::default();
            limp(world, h, false);
            give_back_controls(world, h);
            hud_back(world);
        }
        (Stage::Up, Some(d)) if !d.woke => {
            show.stage = Stage::Darkening;
            show.since = now;
            show.title = d.outcome.title().into();
            show.sub = sub_line(&d.name, d.outcome);
            show.line.clear();
            // The HUD and its prompts go with the light (they come back as it clears).
            screens::hide_all(world, &[], true);
            limp(world, h, true);
            show.veil = veil(world, 0.0, false);
            reword(world, &mut show, false, one_life);
        }
        (Stage::Darkening, Some(d)) => {
            let a = (t / DARKEN_S).clamp(0.0, 1.0) as f32;
            let full = if d.outcome == Outcome::Death {
                DEAD_VEIL
            } else {
                1.0
            };
            set_alpha(world, show.veil, full * a * a * (3.0 - 2.0 * a));
            if t >= DARKEN_S {
                show.since = now;
                if d.outcome == Outcome::Death {
                    show.stage = Stage::Dead;
                    // The death screen stops the world and has the keys.
                    close(world, show.veil.take(), true);
                    show.veil = veil(world, DEAD_VEIL, true);
                    if one_life {
                        show.line = format!("Your story ends here.{}", life_summary(world, h));
                    }
                    reword(world, &mut show, true, one_life);
                } else {
                    show.stage = Stage::Dark;
                    // Up again unseen, before the wake moves you anywhere.
                    limp(world, h, false);
                    show.line = wake(world, h);
                    reword(world, &mut show, false, one_life);
                }
            }
        }
        (Stage::Dark, _) if t >= HOLD_S => {
            show.stage = Stage::Clearing;
            show.since = now;
            let words = show.words.take();
            close(world, words, false);
            let outcome = down.as_ref().map_or(Outcome::Beaten, |d| d.outcome);
            engine_rpg::defeat::stand(world, h);
            give_back_controls(world, h);
            hud_back(world);
            // What the dark said stays a while as you see again.
            if !show.line.is_empty() {
                let (kind, icon, title) = woke_toast(outcome);
                toast::notify(world, kind, icon, title, &show.line, WAKE_TOAST_S);
            }
        }
        (Stage::Clearing, _) => {
            let a = 1.0 - (t / CLEAR_S).clamp(0.0, 1.0) as f32;
            set_alpha(world, show.veil, a * a * (3.0 - 2.0 * a));
            if t >= CLEAR_S {
                close(world, show.veil.take(), true);
                show = DownShow::default();
            }
        }
        (Stage::Dead, Some(_)) => {
            let saves_open = screens::find_screen(world, "saves").is_some();
            if show.veil.is_none() && !saves_open {
                // Back from the saves without loading: the death screen again.
                show.veil = veil(world, DEAD_VEIL, true);
                reword(world, &mut show, true, one_life);
            }
            set_alpha(world, show.veil, DEAD_VEIL);
            if !saves_open && dead_keys(world, one_life) {
                // The saves list goes over the dark (it is drawn beneath it).
                close(world, show.veil.take(), true);
                close(world, show.words.take(), true);
                let _ = screens::show(world, "saves", &json!({"mode": "load"}));
            }
        }
        _ => {}
    }
    *world.resource_mut::<DownShow>() = show;
}

/// How long the wake line stays as a toast, s.
pub const WAKE_TOAST_S: f32 = 9.0;

/// The toast that keeps the wake line: its kind, icon and title.
fn woke_toast(outcome: Outcome) -> (ToastKind, &'static str, &'static str) {
    match outcome {
        Outcome::Robbed => (ToastKind::Bad, "coins", "Robbed"),
        Outcome::Cell => (ToastKind::Bad, "ui_lock", "Jailed"),
        Outcome::Mauled => (ToastKind::Bad, "heart", "Mauled"),
        Outcome::Bout => (ToastKind::Info, "sword", "Bout lost"),
        Outcome::Spared => (ToastKind::Info, "heart", "Spared"),
        _ => (ToastKind::Bad, "heart", "Beaten"),
    }
}

/// One life's last words: how far they got.
fn life_summary(world: &mut World, h: Entity) -> String {
    let level = world.get::<Progress>(h).map_or(1, |p| p.level);
    let days = world
        .get_resource::<engine::world::GameClock>()
        .map_or(0, |c| c.day());
    format!(
        " Level {level}, {} day{} on the road.",
        days + 1,
        if days == 0 { "" } else { "s" }
    )
}

/// The death screen's keys: the last save, the saves, the title. One life: its saves go, then
/// the title. True when the saves list was asked for.
fn dead_keys(world: &mut World, one_life: bool) -> bool {
    let Some(keys) = world.get_resource::<ButtonInput<KeyCode>>() else {
        return false;
    };
    let (enter, load, title) = (
        keys.just_pressed(KeyCode::Enter),
        keys.just_pressed(KeyCode::L),
        keys.just_pressed(KeyCode::Escape),
    );
    if one_life {
        if enter || title {
            end_the_life(world);
            flow::quit_to_title(world);
        }
        return false;
    }
    if enter {
        match saves::newest(world) {
            Some(slot) => {
                if let Err(e) = saves::load(world, &slot) {
                    tracing::warn!("load after death: {e}");
                }
            }
            None => flow::quit_to_title(world),
        }
    } else if title {
        flow::quit_to_title(world);
    }
    load
}

/// One life is over: this character's saves go (others' stay).
fn end_the_life(world: &mut World) {
    let me = engine_ui::saves::current_slot(world, "x").character;
    let ids: Vec<String> = saves::slots(world)
        .slots
        .into_iter()
        .filter(|s| s.character == me)
        .map(|s| s.id)
        .collect();
    for id in ids {
        saves::delete_file(world, &id);
    }
}

/// Whether the hero is down (the keys of play wait).
pub fn hero_down(world: &mut World) -> bool {
    hero(world).is_some_and(|h| world.get::<Defeats>(h).is_some_and(|d| d.down.is_some()))
}

/// `--difficulty` and `--one-life` on a new character; old saves get their [`Defeats`].
pub fn defeats_on_hero(world: &mut World) {
    let Some(h) = hero(world) else {
        return;
    };
    if world.get::<engine_rpg::Progress>(h).is_some() && world.get::<Defeats>(h).is_none() {
        world.entity_mut(h).insert(Defeats::default());
    }
}

/// The going-down screens and sequence.
pub fn register(app: &mut App) {
    app.init_resource::<DownShow>();
    app.add_systems(Update, (defeats_on_hero, show).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dark_says_who_did_it() {
        assert_eq!(
            sub_line("Old Sorrel", Outcome::Robbed),
            "Old Sorrel beat you down"
        );
        assert_eq!(sub_line("a wolf", Outcome::Death), "Killed by a wolf");
        assert_eq!(sub_line("a fall", Outcome::Death), "You fell to your death");
        assert_eq!(sub_line("a bear", Outcome::Mauled), "A bear mauled you");
    }

    #[test]
    fn down_you_lie_limp_without_your_controls_and_get_both_back() {
        let mut world = World::new();
        let h = world
            .spawn((
                PlayerControlled::default(),
                CombatState::default(),
                Mover::default(),
            ))
            .id();
        limp(&mut world, h, true);
        assert_eq!(world.get::<Ragdoll>(h).map(|r| r.weight), Some(1.0));
        assert!(
            world.get::<CombatState>(h).unwrap().defeated,
            "the rig's fall"
        );
        assert!(world.get::<Mover>(h).unwrap().disabled);
        assert!(world.get::<PlayerControlled>(h).is_none());
        limp(&mut world, h, false);
        assert_eq!(world.get::<Ragdoll>(h).map(|r| r.weight), Some(0.0));
        assert!(!world.get::<CombatState>(h).unwrap().defeated);
        assert!(!world.get::<Mover>(h).unwrap().disabled);
        assert!(
            world.get::<PlayerControlled>(h).is_none(),
            "not while it is dark"
        );
        give_back_controls(&mut world, h);
        assert!(world.get::<PlayerControlled>(h).is_some());
        // Someone who had no controls (a cutscene) gets none.
        let other = world.spawn_empty().id();
        limp(&mut world, other, true);
        give_back_controls(&mut world, other);
        assert!(world.get::<PlayerControlled>(other).is_none());
    }

    #[test]
    fn robbers_leave_you_by_the_road_away_from_them() {
        let site = stage::Site::VALLEY;
        // Fallen on the Bell Road, the robber standing where you fell.
        let road = roads::course(&site, &roads::BELL_ROAD);
        let p = road[road.len() / 2];
        let fell = DVec3::new(p.x, 0.0, p.y);
        let (at, dir, name) = road_spot(&site, fell, Some(fell)).expect("a road near");
        let from_robber = DVec2::new(at.x, at.z).distance(p);
        assert!(from_robber >= AWAY_FROM_ROBBER_M - 6.0, "{from_robber}");
        assert!(dir.length() > 0.9);
        assert!(name.contains("road") || name.contains("lane") || name.contains("Road"));
        // Nobody near: the nearest point.
        let (at2, _, _) = road_spot(&site, fell, None).unwrap();
        assert!(DVec2::new(at2.x, at2.z).distance(p) < 8.0);
    }
}
