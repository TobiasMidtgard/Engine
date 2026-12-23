//! Titles in the game (the rules in `engine_rpg::titles`, the names and powers from the wiki):
//!
//! * **The revelation** (`rpg_title`): when a title is earned, its name across the screen with
//!   what it was earned by and what it does, for a few seconds (Enter puts it away), and the
//!   people about say so (stand-in lines from its record, as barks to the player).
//! * **The titles screen** (`rpg_titles`, Y): every title the wiki lists, by its group. Earned
//!   ones bright, with their power and a Wear or Take off; worn ones marked. The rest dim, with
//!   how they are earned and how far along you are. Titles are swapped only where a rest is
//!   allowed (no enemy after you, on your feet), as the wiki says ("swap them at any rest").

use std::collections::VecDeque;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::{LineKind, SpokenLine};
use engine_rpg::RpgRecords;
use engine_rpg::titles::{self, Deeds, TitleDef, TitleEarned, Titles};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::gilt;
use engine_ui::gilt::blocks::{self, Moment};
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian;
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick};
use engine_ui::text::BOOK_FONT;
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::Phase;
use crate::flow::hero;
use crate::standing::{heading, small};

/// The titles screen.
pub const SCREEN: &str = "rpg_titles";
/// The revelation.
pub const REVEAL: &str = "rpg_title_won";
/// The revelation stays this long, s (real time).
pub const REVEAL_S: f32 = 7.0;
/// People this near react to a title earned, m; this many of them.
const REACT_M: f64 = 15.0;
const REACTS: usize = 2;

/// Titles earned and waiting to be revealed, and the one shown.
#[derive(Resource, Debug, Default)]
pub struct Reveals {
    queue: VecDeque<TitleEarned>,
    showing: Option<(TitleEarned, f32)>,
    /// The last one the people about spoke of (one put back by a fight isn't said twice).
    said: Option<String>,
}

impl Reveals {
    /// A revelation is on the screen.
    pub fn showing(&self) -> bool {
        self.showing.is_some()
    }
}

fn records(world: &World) -> Option<&RpgRecords> {
    world.get_resource::<RpgRecords>()
}

fn def_of(world: &World, id: &str) -> Option<TitleDef> {
    records(world).and_then(|r| r.titles.get(id).cloned())
}

/// Hears the player's titles earned (`Update`).
fn hear(world: &mut World, mut seen: Local<MessageCursor<TitleEarned>>) {
    let earned: Vec<TitleEarned> = match world.get_resource::<Messages<TitleEarned>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    if earned.is_empty() {
        return;
    }
    let Some(h) = hero(world) else { return };
    let mut r = world.get_resource_or_insert_with(Reveals::default);
    for e in earned.into_iter().filter(|e| e.who == h) {
        r.queue.push_back(e);
    }
}

/// Shows the next revelation and puts each away after [`REVEAL_S`] or Enter (`Update`, real
/// time: a menu's paused world doesn't hold it).
fn reveal(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.real_delta_secs())
        .min(0.1);
    let enter = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::Enter));
    // One card at a time: a breakthrough's or Awakening's card (often what earned the title)
    // goes first, the revelation after it.
    let card_first = world
        .get_resource::<crate::beyond::Cards>()
        .is_some_and(|c| c.showing.is_some() || !c.queue.is_empty());
    let sheet = screens::sheet_open(world);
    // Not across the middle of the picture in a fight: it waits till the fight is over.
    let fight = crate::rest::fight_on(world);
    let Some(mut r) = world.get_resource_mut::<Reveals>() else {
        return;
    };
    if fight && let Some((e, _)) = r.showing.take() {
        r.queue.push_front(e);
        if let Some(s) = screens::find_screen(world, REVEAL) {
            screens::close_screen(world, s, false);
        }
        return;
    }
    let closing = match r.showing.as_mut() {
        Some((_, left)) => {
            *left -= dt;
            if *left > 0.0 && !enter {
                return;
            }
            r.showing = None;
            true
        }
        None => false,
    };
    let upcoming = if card_first || sheet || fight {
        None
    } else {
        r.queue.pop_front()
    };
    if let Some(e) = upcoming.clone() {
        r.showing = Some((e, REVEAL_S));
    }
    if closing && let Some(s) = screens::find_screen(world, REVEAL) {
        screens::close_screen(world, s, false);
    }
    if let Some(e) = upcoming {
        if world.contains_resource::<ScreenRegistry>()
            && let Err(err) = screens::show(world, REVEAL, &json!({}))
        {
            tracing::warn!("titles: {err}");
        }
        let again = world
            .get_resource::<Reveals>()
            .is_some_and(|r| r.said.as_deref() == Some(e.id.as_str()));
        if !again {
            react(world, &e);
            if let Some(mut r) = world.get_resource_mut::<Reveals>() {
                r.said = Some(e.id.clone());
            }
        }
    }
}

/// No revelations (a tour's titles handed over for a picture of the screen).
pub fn quiet(world: &mut World) {
    world.insert_resource(Reveals::default());
    if let Some(s) = screens::find_screen(world, REVEAL) {
        screens::close_screen(world, s, false);
    }
}

/// The people about say what the player is called now.
fn react(world: &mut World, e: &TitleEarned) {
    let Some(def) = def_of(world, &e.id) else {
        return;
    };
    if def.reacts.is_empty() {
        return;
    }
    let Some(at) = world.get::<Transform>(e.who).map(|t| t.translation) else {
        return;
    };
    let them = world
        .get::<Name>(e.who)
        .map_or("them".to_string(), |n| n.as_str().to_string());
    let mut near: Vec<(f64, Entity, String)> = {
        let mut q = world.query::<(Entity, &crate::people::Person, &Transform, Option<&Name>)>();
        q.iter(world)
            .filter_map(|(p, _, t, n)| {
                let d = t.translation.distance(at);
                (d <= REACT_M && p != e.who).then(|| {
                    (
                        d,
                        p,
                        n.map_or("Someone".to_string(), |n| n.as_str().to_string()),
                    )
                })
            })
            .collect()
    };
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (k, (_, p, name)) in near.into_iter().take(REACTS).enumerate() {
        let text = def.reacts[k % def.reacts.len()]
            .replace("{Title}", &def.name)
            .replace("{them}", &them);
        world.write_message(SpokenLine {
            line_id: format!("titles:{}:{k}", def.id),
            kind: LineKind::Bark,
            to: Some(e.who),
            ..SpokenLine::new(p, name, text)
        });
    }
}

fn reveal_content(world: &World) -> El {
    let showing = world
        .get_resource::<Reveals>()
        .and_then(|r| r.showing.as_ref().map(|(e, _)| e.clone()));
    let Some(e) = showing else {
        return El::new();
    };
    let def = def_of(world, &e.id).unwrap_or_default();
    let worn = if e.worn {
        "Worn now".to_string()
    } else {
        "Every slot is taken: wear it at a rest (Y)".to_string()
    };
    let lines = [
        def.power.clone(),
        format!("For {}", lower_first(&def.earned_by)),
    ];
    blocks::moment(&Moment {
        kicker: "A name the world gives you",
        name: &def.name,
        lines: &lines,
        foot: &worn,
        ..Default::default()
    })
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

fn build_reveal(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = reveal_content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: REVEAL.into(),
            modal: false,
            layer: 26,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the revelation is empty".into())
}

// --- The titles screen ---------------------------------------------------------------------

/// Why titles can't be swapped here now (no rest allowed), if not.
fn no_swap(world: &World) -> Option<String> {
    world
        .get_resource::<engine_rpg::survival::RestHere>()
        .and_then(|r| r.blocked.clone())
}

fn title_row(def: &TitleDef, mine: Option<&Titles>, deeds: Option<&Deeds>, can_swap: bool) -> El {
    let earned = mine.is_some_and(|m| m.has(&def.id));
    let worn = mine.is_some_and(|m| m.wears(&def.id));
    let name_color = if worn {
        gilt::gold_light()
    } else if earned {
        gilt::bright()
    } else {
        gilt::tan().with_alpha(0.62)
    };
    let mut info = El::new()
        .class("col")
        .with_style(|s| s.gap(1.0).width(262.0))
        .child(
            El::text(def.name.clone())
                .text_style(|t| t.nowrap().shadow())
                .with_style(move |s| s.font_size(21.0).font_family(BOOK_FONT).color(name_color))
                .pick_ignore(),
        )
        .child(small(
            def.power.clone(),
            14.0,
            if earned {
                gilt::ivory()
            } else {
                gilt::tan().with_alpha(0.8)
            },
        ));
    if !earned {
        let (done, count) = if def.deed.is_empty() {
            (0.0, 0)
        } else {
            let done = deeds
                .map_or(0.0, |d| d.get(&def.deed))
                .min(f64::from(def.count));
            (done, def.count)
        };
        let progress = if count == 0 {
            "a deed of the story".to_string()
        } else {
            format!("{done:.0} of {count}")
        };
        info = info.child(
            El::text(format!("{}  ·  {progress}", def.earned_by))
                .text_style(|t| t.italic())
                .with_style(|s| {
                    s.font_size(13.5)
                        .font_family(BOOK_FONT)
                        .color(gilt::tan().with_alpha(0.62))
                })
                .pick_ignore(),
        );
        if count > 1 && done > 0.0 {
            // How far along: a fine gold line on a dark one.
            let frac = (done / f64::from(count)).clamp(0.0, 1.0) as f32;
            info = info.child(
                El::new()
                    .with_style(|s| {
                        s.size(200.0, 3.0)
                            .margin([4.0, 0.0, 0.0, 0.0])
                            .background(Color::hexa(0x00000099))
                            .pick(Pick::Ignore)
                    })
                    .child(El::new().with_style(move |s| {
                        s.size(200.0 * frac, 3.0)
                            .background(gilt::gold())
                            .pick(Pick::Ignore)
                    })),
            );
        }
    }
    let mut row = El::new()
        .class("row")
        .with_style(|s| s.gap(12.0).align_items(Align::Start).padding([8.0, 0.0]))
        .child(
            blocks::mark(u8::from(earned) + u8::from(worn), 16.0)
                .with_style(|s| s.margin([5.0, 0.0, 0.0, 0.0])),
        )
        .child(info);
    if earned && can_swap {
        let (label, action) = if worn {
            ("Take off", format!("titles.off.{}", def.id))
        } else {
            ("Wear", format!("titles.wear.{}", def.id))
        };
        row = row.child(
            El::new()
                .class(if worn { "button ghost" } else { "button" })
                .with_style(|s| s.padding([5.0, 12.0]).margin([2.0, 0.0, 0.0, 0.0]))
                .on_click(action)
                .child(
                    El::text(label)
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(14.0))
                        .pick_ignore(),
                ),
        );
    } else if worn {
        row = row.child(
            El::text("Worn")
                .text_style(|t| t.nowrap().italic())
                .with_style(|s| {
                    s.font_size(15.0)
                        .font_family(BOOK_FONT)
                        .color(gilt::gold_light())
                })
                .pick_ignore(),
        );
    }
    row
}

fn content(world: &mut World) -> El {
    let h = hero(world);
    let mine = h.and_then(|h| world.get::<Titles>(h).cloned());
    let deeds = h.and_then(|h| world.get::<Deeds>(h).cloned());
    let level = h
        .and_then(|h| world.get::<engine_rpg::Progress>(h))
        .map_or(1, |p| p.level);
    let slots = titles::slots(level);
    let blocked = no_swap(world);
    let defs: Vec<TitleDef> = records(world)
        .map(|r| r.titles.values().cloned().collect())
        .unwrap_or_default();
    let mut groups: Vec<(usize, String)> = defs
        .iter()
        .map(|d| (titles::group_order(&d.group), d.group.clone()))
        .collect();
    groups.sort();
    groups.dedup();
    let mut columns = El::new()
        .class("row")
        .with_style(|s| s.gap(14.0).align_items(Align::Start));
    for (_, group) in &groups {
        let mut col = meridian::plate()
            .class("col")
            .with_style(|s| s.width(400.0).padding([16.0, 20.0]).gap(0.0))
            .child(heading(group));
        let mut in_group: Vec<&TitleDef> = defs.iter().filter(|d| &d.group == group).collect();
        // Earned first, then by name.
        in_group.sort_by_key(|d| (!mine.as_ref().is_some_and(|m| m.has(&d.id)), d.name.clone()));
        for d in in_group {
            col = col.child(title_row(
                d,
                mine.as_ref(),
                deeds.as_ref(),
                blocked.is_none(),
            ));
        }
        columns = columns.child(col);
    }
    let worn_n = mine.as_ref().map_or(0, |m| m.worn.len());
    let earned_n = mine.as_ref().map_or(0, |m| m.earned.len());
    let note = match &blocked {
        Some(why) => format!("Titles are swapped at a rest, and you can't rest now: {why}."),
        None => "Swap them here: wear the ones that suit what you mean to do.".to_string(),
    };
    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(10.0).align_items(Align::Center))
                .child(blocks::crest(
                    "Names the world gives you",
                    "Titles",
                    54.0,
                    &format!(
                        "Worn {worn_n} of {slots}  ·  earned {earned_n} of {}",
                        defs.len()
                    ),
                ))
                .child(
                    El::text(note)
                        .text_style(|t| t.italic().nowrap().shadow())
                        .with_style(|s| {
                            s.font_size(16.0)
                                .font_family(BOOK_FONT)
                                .color(gilt::tan().with_alpha(0.8))
                                .margin([0.0, 0.0, 6.0, 0.0])
                        })
                        .pick_ignore(),
                )
                .child(columns)
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(22.0).margin([8.0, 0.0, 0.0, 0.0]))
                        .child(widgets::key_hint("Y", "", "Close"))
                        .child(widgets::key_hint("R", "", "Reputation")),
                ),
        )
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the titles screen is empty".into())
}

/// Puts a title on or off from the screen, where a rest is allowed; the screen redrawn.
pub fn swap(world: &mut World, id: &str, on: bool) -> Result<(), String> {
    if let Some(why) = no_swap(world) {
        return Err(format!("Not here: {why}"));
    }
    let h = hero(world).ok_or("no character")?;
    titles::wear(world, h, id, on)?;
    if let Some(s) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, s, true);
        let _ = screens::show(world, SCREEN, &json!({}));
    }
    Ok(())
}

/// The screen's buttons (`Update`).
fn clicks(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    if !world.contains_resource::<Messages<UiEvent>>() {
        return;
    }
    let events = engine_ui::input::read_events(world, &mut seen);
    if world
        .get_resource::<Phase>()
        .is_some_and(|p| *p != Phase::Play)
    {
        return;
    }
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        let (on, id) = if let Some(id) = action.strip_prefix("titles.wear.") {
            (true, id.to_string())
        } else if let Some(id) = action.strip_prefix("titles.off.") {
            (false, id.to_string())
        } else {
            continue;
        };
        if let Err(e) = swap(world, &id, on)
            && world.contains_resource::<engine_ui::Theme>()
        {
            engine_ui::toast::notify(
                world,
                engine_ui::toast::ToastKind::Bad,
                "crown",
                "Titles",
                &e,
                2.8,
            );
        }
    }
}

pub fn register(app: &mut App) {
    if let Some(mut r) = app.world.get_resource_mut::<ScreenRegistry>() {
        r.add(
            SCREEN,
            "Titles (Y): every title by its group; earned ones with their power and Wear or \
             Take off (where a rest is allowed), the rest with how they are earned and how far \
             along you are (engine_rpg::titles).",
            "{}",
            build_screen,
        );
        r.add(
            REVEAL,
            "A title earned: its name, what it was earned by and what it does, for a few \
             seconds.",
            "{}",
            build_reveal,
        );
    }
    app.init_resource::<Reveals>();
    app.add_systems(Update, (hear, reveal, clicks).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.insert_resource(Phase::Play);
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                engine_rpg::Progress::default(),
                Transform::from_translation(DVec3::ZERO),
            ))
            .id();
        app.update();
        (app, h)
    }

    /// A title earned is queued for its revelation, shown for its seconds, then put away; a
    /// person standing by says the player's new name.
    #[test]
    fn a_title_earned_is_revealed_and_the_people_about_say_so() {
        let (mut app, h) = app();
        let garr = app
            .world
            .spawn((
                Name::new("Garr Holm"),
                crate::people::Person { id: "garr".into() },
                Transform::from_translation(DVec3::new(4.0, 0.0, 0.0)),
            ))
            .id();
        let r = call_api(
            &mut app.world,
            "rpg.title_deed",
            json!({"deed": "pockets", "n": 100}),
        )
        .unwrap();
        assert_eq!(r["earned"], json!(["light_fingers"]), "{r}");
        app.update();
        let showing = app
            .world
            .resource::<Reveals>()
            .showing
            .as_ref()
            .map(|(e, _)| e.id.clone());
        assert_eq!(showing.as_deref(), Some("light_fingers"));
        let said: Vec<SpokenLine> = app
            .world
            .resource::<Messages<SpokenLine>>()
            .iter_current_update_messages()
            .cloned()
            .collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].speaker, Some(garr));
        assert!(said[0].text.contains("Light Fingers"), "{}", said[0].text);
        assert!(said[0].text.contains("Wren"), "{}", said[0].text);
        assert_eq!(said[0].to, Some(h));
        // Gone after its seconds (real time: a test's frames are a sixtieth each).
        app.update_n((REVEAL_S * 60.0) as usize + 5);
        assert!(app.world.resource::<Reveals>().showing.is_none());
    }

    /// Earned in a fight, the revelation waits till the fight is over (and one up when a fight
    /// starts steps aside till then).
    #[test]
    fn a_title_earned_in_a_fight_waits_till_it_is_over() {
        let (mut app, _) = app();
        let fight = |app: &mut App, on: bool| {
            app.world.insert_resource(engine_rpg::survival::RestHere {
                blocked: on.then(|| crate::rest::ENEMIES_NEAR.to_string()),
                ..Default::default()
            });
        };
        fight(&mut app, true);
        call_api(
            &mut app.world,
            "rpg.title_deed",
            json!({"deed": "pockets", "n": 100}),
        )
        .unwrap();
        app.update_n(30);
        assert!(!app.world.resource::<Reveals>().showing());
        fight(&mut app, false);
        app.update();
        assert!(app.world.resource::<Reveals>().showing());
        fight(&mut app, true);
        app.update();
        assert!(!app.world.resource::<Reveals>().showing(), "stepped aside");
        fight(&mut app, false);
        app.update();
        assert!(app.world.resource::<Reveals>().showing(), "and back");
    }

    /// Swapping a title wants a rest allowed here; with one, it goes on.
    #[test]
    fn titles_are_swapped_only_where_a_rest_is_allowed() {
        let (mut app, h) = app();
        for id in ["light_fingers", "ten_faces", "army_of_one"] {
            titles::grant(&mut app.world, h, id).unwrap();
        }
        app.world.insert_resource(engine_rpg::survival::RestHere {
            blocked: Some("enemies are near".into()),
            ..Default::default()
        });
        let e = swap(&mut app.world, "light_fingers", false).unwrap_err();
        assert!(e.contains("enemies are near"), "{e}");
        app.world
            .insert_resource(engine_rpg::survival::RestHere::default());
        swap(&mut app.world, "light_fingers", false).unwrap();
        swap(&mut app.world, "army_of_one", true).unwrap();
        let t = app.world.get::<Titles>(h).unwrap();
        assert!(t.wears("army_of_one") && !t.wears("light_fingers"));
    }
}
