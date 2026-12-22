//! The Spells page (`rpg_spellbook`, key P; magic round 23): every spell the hero has. The
//! common spells their effects and skills opened, and the weavings of their own. Pick one to
//! read what it is made of and what it costs, put it on a key or take it off, and forget a
//! weaving for good to make room for another (a character keeps
//! [`super::weave::MOST_WOVEN`]). Common spells are never forgotten: they are what the
//! effects and the skill give.

use bevy_ecs::message::MessageCursor;
use engine::prelude::*;
use engine_magic::crafter;
use engine_magic::effects::effect;
use engine_magic::player::{SLOTS, SpellBar};
use engine_magic::spellbook::{Spellbook, SpellsKnown};
use engine_magic::study::{self, Study};
use engine_magic::{MagicCaster, Modifier, Subclass, weave};
use engine_ui::el::El;
use engine_ui::input::UiEvent;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Overflow, Pick};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use super::bar;
use super::weave::{MOST_WOVEN, bold, caps, chip_as, display, jewel, lozenge, spacer, stat, text};
use crate::Phase;
use crate::flow::hero;

/// The screen's key.
pub const SCREEN: &str = "rpg_spellbook";
/// Every action the page sends starts with this.
const ACTION: &str = "rpg.spells.";
/// The list's and the side's widths, logical px.
const LIST_W: f32 = 700.0;
const SIDE_W: f32 = 400.0;

/// The open page.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct PageState {
    /// The grimoire entry shown at the side.
    pub selected: Option<usize>,
    /// The weaving the player was asked "for good?" about.
    pub forgetting: Option<usize>,
    /// What the page last drew: the grimoire's names and the bar's keys.
    drawn: (Vec<String>, Vec<Option<usize>>),
}

/// The key a grimoire entry is on, if any (the first).
fn key_of(bar: Option<&SpellBar>, g: usize) -> Option<usize> {
    bar?.slots.iter().position(|s| *s == Some(g))
}

/// Puts grimoire entry `g` on key `slot`, or takes it off if it is there.
pub fn toggle_key(bar: &mut SpellBar, slot: usize, g: usize) {
    if bar.slots.len() < SLOTS {
        bar.slots.resize(SLOTS, None);
    }
    if slot >= SLOTS {
        return;
    }
    bar.slots[slot] = if bar.slots[slot] == Some(g) {
        None
    } else {
        Some(g)
    };
    if let Some(cd) = bar.cooldown.get_mut(slot) {
        *cd = 0.0;
    }
    // (A key that was down was down for the spell it had.)
    bar.held = None;
    bar.buffered = None;
}

fn ink(t: impl Into<String>, size: f32, width: f32) -> El {
    El::text(t)
        .with_style(move |s| s.font_size(size).color(Colors::ink()).max_width(width))
        .pick_ignore()
}

fn ink_caps(t: &str) -> El {
    El::text(t)
        .text_style(|t| t.bold().nowrap().caps(0.14))
        .with_style(|s| s.font_size(12.0).color(Colors::ink_dim()))
        .pick_ignore()
}

/// One spell in the list.
fn row(world: &World, caster: &MagicCaster, bar: Option<&SpellBar>, i: usize, on: bool) -> El {
    let known = &caster.grimoire[i];
    let design = caster.grown(i).unwrap_or_else(|| known.design.clone());
    let mana = caster
        .compile(&design, 0.0)
        .map_or(String::new(), |s| format!(" · {:.0} mana", s.cost.mana));
    let school = MagicCaster::subclass_of(&design);
    let mut el = El::new()
        .class("list_item")
        .id(format!("spells_pick_{i}"))
        .selected(on)
        .on_click(format!("{ACTION}pick:{i}"))
        .focusable(true)
        .with_style(|s| s.gap(16.0).align_items(Align::Center).padding([9.0, 14.0]))
        .child(meridian::badge(&bar::picture(world, known), 44.0))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(2.0).grow(1.0))
                .child(display(design.name.clone(), 20.0, Colors::text()))
                .child(text(
                    format!("{} · {}{mana}", school.name(), design.cast.name()),
                    14.0,
                    Colors::text_dim(),
                ))
                .pick_ignore(),
        );
    if let Some(k) = key_of(bar, i) {
        el = el.child(lozenge(&(k + 1).to_string(), 22.0, true));
    }
    el
}

/// The road (round 28): every school the hero has begun, its effects in the order study
/// gives them. An effect understood is its name; one still ahead says the level it asks, and
/// what it asked before the hero met it in the world.
fn road_rows(world: &World, h: Entity, caster: &MagicCaster) -> Vec<El> {
    let known = world.get::<SpellsKnown>(h).cloned().unwrap_or_default();
    let none = Study::default();
    let met = world.get::<Study>(h).unwrap_or(&none);
    let mut out = Vec::new();
    for school in Subclass::ALL {
        let road = study::road(school);
        let level = caster.skills.get(&school).map_or(0.0, |s| s.level);
        let begun = level >= 1.0
            || road
                .iter()
                .any(|(k, _)| known.effects.contains(*k) || met.points(k) > 0);
        if !begun {
            continue;
        }
        let steps: Vec<String> = road
            .iter()
            .map(|(k, at)| {
                let name = effect(k).map_or(*k, |e| e.name);
                if known.effects.contains(*k) {
                    return name.to_string();
                }
                let asks = met.asks(k).unwrap_or(*at);
                if asks < *at {
                    format!("{name} at {asks} (was {at})")
                } else {
                    format!("{name} at {at}")
                }
            })
            .collect();
        out.push(
            El::new()
                .class("col")
                .with_style(|s| s.gap(2.0).padding([6.0, 14.0]))
                .child(display(
                    format!("{} {:.0}", school.name(), level.floor()),
                    18.0,
                    Colors::text(),
                ))
                .child(
                    El::text(steps.join(" · "))
                        .with_style(|s| {
                            s.font_size(15.0)
                                .color(Colors::text_dim())
                                .max_width(LIST_W - 40.0)
                        })
                        .pick_ignore(),
                )
                .pick_ignore(),
        );
    }
    out
}

/// What a spell is made of, in a line: "Fire + Frost, thrown as a Lob, with Blast".
fn made_of(design: &engine_magic::SpellDesign) -> String {
    let effects: Vec<&str> = design
        .effects
        .iter()
        .map(|k| engine_magic::effects::effect(k).map_or(k.as_str(), |e| e.name))
        .collect();
    let mods: Vec<String> = design
        .modifiers
        .iter()
        .map(|m| match crafter::count_of(m) {
            Some(n) => format!("{} {n}", m.name()),
            None => m.name().to_string(),
        })
        .collect();
    let mut out = format!("{}, cast as {}", effects.join(" + "), design.cast.name());
    if !mods.is_empty() {
        out.push_str(&format!(", with {}", mods.join(", ")));
    }
    out
}

/// The chosen spell, at the side.
fn side(world: &World, caster: &MagicCaster, bar: Option<&SpellBar>, st: &PageState) -> El {
    let inner = SIDE_W - 52.0;
    let mut col = meridian::folio()
        .class("col")
        .with_style(|s| s.width(SIDE_W).padding([24.0, 26.0]).gap(14.0));
    let Some(i) = st.selected.filter(|i| *i < caster.grimoire.len()) else {
        return col.child(ink(
            "Each school teaches its effects as your skill in it grows, and magic you live \
             through or watch being worked teaches you too. The common spells they open come \
             by themselves. At a ring of weaving stones you can weave effects you know into \
             spells of your own.",
            16.0,
            inner,
        ));
    };
    let known = &caster.grimoire[i];
    let design = caster.grown(i).unwrap_or_else(|| known.design.clone());
    let w = weave(&design.effects);
    let color = w.as_ref().map_or([0.8, 0.8, 0.8], |w| w.color);
    let school = MagicCaster::subclass_of(&design);
    let about = world
        .get_resource::<Spellbook>()
        .and_then(|b| b.named(&known.design.name))
        .map(|r| r.words.clone())
        .filter(|w| !w.is_empty())
        .or_else(|| w.as_ref().map(|w| w.description.clone()))
        .unwrap_or_default();
    col = col
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(18.0).align_items(Align::Center).padding([0.0, 6.0]))
                .child(jewel(color, 22.0))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(2.0))
                        .child(display(design.name.clone(), 28.0, Colors::ink()))
                        .child(ink_caps(&format!(
                            "{} · {}",
                            school.name(),
                            if known.woven {
                                "Your weaving"
                            } else {
                                "Common spell"
                            }
                        ))),
                ),
        )
        .child(ink(about, 16.0, inner))
        .child(ink_caps("Made of"))
        .child(ink(made_of(&design), 16.0, inner));
    match caster.compile(&design, 0.0) {
        Ok(s) => {
            col = col.child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(6.0))
                    .child(stat(format!("{:.0}", s.cost.mana), "Mana", false))
                    .child(stat(format!("{:.1} s", s.cast_secs), "To cast", false))
                    .child(stat(
                        format!("{:.0}%", s.fizzle * 100.0),
                        "Fizzle",
                        s.fizzle > 0.2,
                    )),
            );
            if design.has(|m| matches!(m, Modifier::Overcharge)) {
                col = col.child(ink(
                    format!(
                        "Overcharged: it backfires {:.0} times in a hundred.",
                        s.backfire * 100.0
                    ),
                    14.0,
                    inner,
                ));
            }
        }
        Err(e) => col = col.child(ink(format!("It will not cast now: {e}"), 14.0, inner)),
    }
    // Keys.
    let mut keys = El::new()
        .class("row")
        .with_style(|s| s.gap(6.0).align_items(Align::Center));
    for k in 0..SLOTS {
        let holds = bar.and_then(|b| b.slots.get(k).copied().flatten());
        let on = holds == Some(i);
        let name = holds
            .and_then(|g| caster.grimoire.get(g))
            .map_or("Empty".to_string(), |k| k.design.name.clone());
        keys = keys.child(
            chip_as(
                format!("spells_key_{}", k + 1),
                format!("{ACTION}key:{}", k + 1),
                on,
            )
            .with_style(|s| s.size(36.0, 36.0).padding(0.0).center())
            .tooltip(format!("Key {}", k + 1), name)
            .child(bold(
                (k + 1).to_string(),
                16.0,
                if on {
                    Colors::accent_light()
                } else {
                    Colors::text()
                },
            )),
        );
    }
    col = col
        .child(meridian::divider(inner))
        .child(ink_caps("On key"))
        .child(keys);
    if known.woven {
        let button = |id: &str, action: &str, label: &str, class: &str| {
            El::new()
                .class(class)
                .id(id)
                .on_click(format!("{ACTION}{action}"))
                .focusable(true)
                .with_style(|s| s.height(42.0).padding([0.0, 18.0]).center())
                .child(bold(label, 15.0, Colors::text()))
        };
        col = col.child(meridian::divider(inner));
        col = if st.forgetting == Some(i) {
            col.child(ink(
                "Forgotten for good: it comes off its keys, and you would have to weave it \
                 again.",
                14.0,
                inner,
            ))
            .child(
                El::new()
                    .class("row")
                    .with_style(|s| s.gap(10.0))
                    .child(button(
                        "spells_forget_yes",
                        "forget",
                        "Forget it",
                        "m_button",
                    ))
                    .child(button("spells_keep", "keep", "Keep it", "m_button_dark")),
            )
        } else {
            col.child(El::new().class("row").child(button(
                "spells_forget",
                "ask",
                "Forget this weaving",
                "m_button_dark",
            )))
        };
    }
    col
}

pub(super) fn content(world: &mut World) -> El {
    let st = world.resource::<PageState>().clone();
    let h = hero(world);
    let caster = h.and_then(|h| world.get::<MagicCaster>(h).cloned());
    let bar_now = h.and_then(|h| world.get::<SpellBar>(h).cloned());
    let Some(caster) = caster else {
        return El::new();
    };
    let world: &World = world;
    let woven = crafter::woven(&caster);
    let mut list = El::new()
        .class("col")
        .with_style(|s| {
            s.gap(4.0)
                .width(LIST_W)
                .max_height(720.0)
                .overflow(Overflow::Scroll)
        })
        // The player's own first: they are few, and they are what the page is opened for.
        .child(caps(format!("Your weavings · {woven} of {MOST_WOVEN}")));
    if woven == 0 {
        list = list.child(text(
            "None yet. Weave one at a ring of weaving stones.",
            15.0,
            Colors::text_dim(),
        ));
    }
    for i in (0..caster.grimoire.len()).filter(|i| caster.grimoire[*i].woven) {
        list = list.child(row(
            world,
            &caster,
            bar_now.as_ref(),
            i,
            st.selected == Some(i),
        ));
    }
    list = list
        .child(El::new().with_style(|s| s.height(10.0)).pick_ignore())
        .child(caps("Common spells"));
    let common: Vec<usize> = (0..caster.grimoire.len())
        .filter(|i| !caster.grimoire[*i].woven)
        .collect();
    if common.is_empty() {
        list = list.child(text(
            "None yet. A teacher of a school, or the right book, is where they start.",
            15.0,
            Colors::text_dim(),
        ));
    }
    for i in common {
        list = list.child(row(
            world,
            &caster,
            bar_now.as_ref(),
            i,
            st.selected == Some(i),
        ));
    }
    let road = h.map_or(Vec::new(), |h| road_rows(world, h, &caster));
    if !road.is_empty() {
        list = list
            .child(El::new().with_style(|s| s.height(10.0)).pick_ignore())
            .child(caps("The road"));
        for r in road {
            list = list.child(r);
        }
    }
    let plate = meridian::plate()
        .class("col")
        .with_style(|s| s.padding([20.0, 20.0]).gap(10.0))
        .child(list);

    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(16.0)
                        .align_items(Align::Center)
                        .margin([0.0, 0.0, 14.0, 0.0])
                })
                .child(meridian::badge("spellbook", 54.0))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(2.0))
                        .child(display("Spells", 36.0, Colors::text()))
                        .child(text(
                            format!(
                                "{} known, {} on keys",
                                caster.grimoire.len(),
                                bar_now
                                    .as_ref()
                                    .map_or(0, |b| b.slots.iter().flatten().count())
                            ),
                            16.0,
                            Colors::accent_light(),
                        ))
                        // What the sky is doing to magic now, when it is doing anything.
                        .child_opt(
                            super::sky::line(world, h).map(|l| text(l, 15.0, Colors::text_dim())),
                        ),
                )
                .child(spacer()),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(18.0).align_items(Align::Start))
                .child(plate)
                .child(side(world, &caster, bar_now.as_ref(), &st)),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("Click", "A", "Read a spell"))
                .child(widgets::key_hint("1-8", "", "Keys it is cast from"))
                .child(widgets::key_hint("P", "B", "Close")),
        )
}

/// The grimoire's names and the bar's keys: what the page shows of the hero.
fn showing(world: &mut World) -> (Vec<String>, Vec<Option<usize>>) {
    let Some(h) = hero(world) else {
        return Default::default();
    };
    (
        world.get::<MagicCaster>(h).map_or(Vec::new(), |c| {
            c.grimoire.iter().map(|k| k.design.name.clone()).collect()
        }),
        world
            .get::<SpellBar>(h)
            .map_or(Vec::new(), |b| b.slots.clone()),
    )
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let drawn = showing(world);
    {
        let mut st = world.get_resource_or_insert_with(PageState::default);
        st.forgetting = None;
        if st.selected.is_none_or(|i| i >= drawn.0.len()) {
            st.selected = (!drawn.0.is_empty()).then_some(0);
        }
        st.drawn = drawn;
    }
    let el = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(el),
    )?;
    sp.root.ok_or_else(|| "the spells page is empty".into())
}

fn rebuild(world: &mut World) {
    if let Some(root) = screens::find_screen(world, SCREEN) {
        let el = El::new().class("screen").child(content(world));
        let _ = engine_ui::el::replace_children(world, root, &[el]);
    }
}

/// Runs one of the page's actions ("pick:2", "key:5", "ask", "keep", "forget"). True when
/// the page changed.
pub fn apply(world: &mut World, action: &str) -> bool {
    let Some(h) = hero(world) else { return false };
    let (verb, arg) = action.split_once(':').unwrap_or((action, ""));
    let selected = world.resource::<PageState>().selected;
    match verb {
        "pick" => {
            let Ok(i) = arg.parse::<usize>() else {
                return false;
            };
            let mut st = world.resource_mut::<PageState>();
            st.selected = Some(i);
            st.forgetting = None;
            true
        }
        "key" => {
            let (Some(slot), Some(g)) = (
                arg.parse::<usize>().ok().and_then(|n| n.checked_sub(1)),
                selected,
            ) else {
                return false;
            };
            let known = world
                .get::<MagicCaster>(h)
                .is_some_and(|c| g < c.grimoire.len());
            if !known {
                return false;
            }
            if let Some(mut bar) = world.get_mut::<SpellBar>(h) {
                toggle_key(&mut bar, slot, g);
            }
            true
        }
        "ask" => {
            world.resource_mut::<PageState>().forgetting = selected;
            true
        }
        "keep" => {
            world.resource_mut::<PageState>().forgetting = None;
            true
        }
        "forget" => {
            let Some(g) = selected.filter(|g| world.resource::<PageState>().forgetting == Some(*g))
            else {
                return false;
            };
            let Some(mut caster) = world.get::<MagicCaster>(h).cloned() else {
                return false;
            };
            let mut bar = world.get::<SpellBar>(h).cloned();
            let out = crafter::forget(&mut caster, bar.as_mut(), g);
            match out {
                Ok(name) => {
                    let left = caster.grimoire.len();
                    if let Some(mut c) = world.get_mut::<MagicCaster>(h) {
                        *c = caster;
                    }
                    if let Some(b) = bar
                        && let Some(mut m) = world.get_mut::<SpellBar>(h)
                    {
                        *m = b;
                    }
                    let mut st = world.resource_mut::<PageState>();
                    st.forgetting = None;
                    st.selected = if left == 0 {
                        None
                    } else {
                        Some(g.min(left - 1))
                    };
                    toast::notify(
                        world,
                        ToastKind::Info,
                        "spellbook",
                        &format!("Forgotten: {name}"),
                        "",
                        3.0,
                    );
                }
                Err(why) => {
                    world.resource_mut::<PageState>().forgetting = None;
                    toast::notify(world, ToastKind::Bad, "spellbook", "", &why, 3.0);
                }
            }
            true
        }
        _ => false,
    }
}

/// P opens and closes the page; its clicks (`Update`).
pub fn update(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    let playing = *world.resource::<Phase>() == Phase::Play
        && !crate::down::hero_down(world)
        && !crate::travel::on_the_road(world);
    let pressed = playing
        && world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|k| k.just_pressed(KeyCode::P));
    if pressed {
        if let Some(e) = screens::find_screen(world, SCREEN) {
            screens::close_screen(world, e, false);
        } else if !crate::flow::menu_open(world) {
            let _ = screens::show(world, SCREEN, &json!({}));
        }
    }
    if screens::find_screen(world, SCREEN).is_none() {
        return;
    }
    let mut changed = false;
    for ev in events {
        let UiEvent::Action { action, .. } = ev else {
            continue;
        };
        if let Some(a) = action.strip_prefix(ACTION) {
            changed |= apply(world, a);
        }
    }
    // A spell taken up or a key changed from elsewhere while the page is up.
    let now = showing(world);
    if world.resource::<PageState>().drawn != now {
        world.resource_mut::<PageState>().drawn = now;
        changed = true;
    }
    if changed {
        rebuild(world);
    }
}

pub fn register(app: &mut App) {
    if let Some(mut reg) = app.world.get_resource_mut::<ScreenRegistry>() {
        reg.add(
            SCREEN,
            "The Spells page (key P): the common spells and the player's own weavings, what \
             each is made of and costs, the keys, and forgetting a weaving.",
            "{}",
            build_screen,
        );
    }
    app.init_resource::<PageState>().add_systems(Update, update);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_takes_a_spell_and_gives_it_back() {
        // (A new bar has its first spells on its keys: start from bare keys.)
        let mut bar = SpellBar {
            slots: vec![None; SLOTS],
            ..Default::default()
        };
        toggle_key(&mut bar, 2, 4);
        assert_eq!(bar.slots.len(), SLOTS);
        assert_eq!(bar.slots[2], Some(4));
        assert_eq!(key_of(Some(&bar), 4), Some(2));
        // Another spell takes the key over; the same spell again clears it.
        toggle_key(&mut bar, 2, 1);
        assert_eq!(bar.slots[2], Some(1));
        toggle_key(&mut bar, 2, 1);
        assert_eq!(bar.slots[2], None);
        assert_eq!(key_of(Some(&bar), 1), None);
        // No ninth key.
        toggle_key(&mut bar, SLOTS, 1);
        assert_eq!(bar.slots.len(), SLOTS);
    }

    #[test]
    fn what_a_spell_is_made_of_reads_as_a_line() {
        let d = engine_magic::SpellDesign::new(&["fire", "frost"], engine_magic::CastType::Lob)
            .with(Modifier::Blast { radius_m: 2.5 });
        assert_eq!(made_of(&d), "Fire + Frost, cast as Lob, with Blast zone");
        let plain = engine_magic::SpellDesign::new(&["heal"], engine_magic::CastType::Touch);
        assert_eq!(made_of(&plain), "Heal, cast as Touch");
    }
}
