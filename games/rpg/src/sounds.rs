//! What the player does with their things and what the rules tell them, heard: the menus
//! click and turn their pages, things taken go into the pack by what they are, clothes and
//! armour are put on, a blade drawn and sheathed, food eaten and draughts drunk, books read,
//! a level's drum and bells, the pick in a lock pin by pin, a theft and being caught. The
//! sounds are the audio module's ([`engine_audio::UiSound`]); this only says what happened.

use std::collections::BTreeSet;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::StoryEvent;
use engine_audio::{Handled, Rise, Tone, Tumbler, UiSound};
use engine_rpg::{Belongings, RpgEvent, RpgRecords};
use engine_ui::input::UiEvent;
use engine_ui::style::Fill;
use engine_ui::theme::Theme;
use engine_ui::toast::Toast;

use crate::thief::Picking;
use crate::{Hero, Phase};

/// Frames after start before the menus are heard (the first screens building themselves).
const SETTLE_FRAMES: u32 = 30;
/// A toast this soon after a moment was heard is that moment's: its chime would say it twice.
const TOAST_AFTER_MOMENT_S: f64 = 0.6;

/// When a moment of the player's was last heard (real seconds).
#[derive(Resource, Default)]
pub struct Heard {
    moment_at: f64,
}

pub fn register(app: &mut App) {
    app.init_resource::<Heard>()
        .add_systems(Update, (moments, voiced, worn, lock, menus).chain());
}

/// Story words the audio module voices with a stinger of its own (`engine_audio::beyond`,
/// `::blood` and `::enchant`): the toast about one is that stinger's moment, so its chime stays quiet.
const VOICED_WORDS: [&str; 24] = [
    "title",
    "awakened",
    "ascended",
    "surge",
    "cheated_death",
    "sovereignty",
    "sovereignty_ended",
    "technique",
    "fell_ill",
    "afflicted",
    "change",
    "change_end",
    "thirst",
    "fed",
    "cured",
    "recovered",
    "corruption",
    "enchanted",
    "unmade",
    "enchantment_learned",
    "recharged",
    "curse_lifted",
    "scroll_read",
    "wand_used",
];

/// A voiced story word of the player's counts as a moment heard (`Update`).
fn voiced(
    stories: Option<MessageReader<StoryEvent>>,
    heroes: Query<Entity, With<Hero>>,
    time: Res<Time>,
    mut heard: ResMut<Heard>,
) {
    let Some(mut stories) = stories else { return };
    let h = heroes.single().ok();
    let words = stories
        .read()
        .filter(|s| s.actor.is_some() && s.actor == h && VOICED_WORDS.contains(&s.kind.as_str()))
        .count();
    if words > 0 {
        heard.moment_at = time.real_elapsed_secs_f64();
    }
}

/// What a thing in the records is made of, for its sound.
fn made_of(records: &RpgRecords, item: &str) -> Handled {
    match records.items.get(item) {
        Some(d) => Handled::of(&d.category, &d.type_name, &d.id),
        None => Handled::of("", "", item),
    }
}

/// Screens that come and go by themselves, or whose own sounds say it.
fn quiet_screen(key: &str) -> bool {
    key == "toasts"
        || key.contains("tip")
        || key == "rpg_hud"
        || key == "rpg_prompt"
        || key == "rpg_notices"
        || key == "dialogue"
        || key.starts_with("rpg_down")
}

/// What a toast is about, from its accent bar's colour.
fn tone_of(theme: &Theme, bar: Option<&Fill>) -> Tone {
    let p = &theme.palette;
    match bar {
        Some(Fill::Solid(c)) if *c == p.good => Tone::Good,
        Some(Fill::Solid(c)) if *c == p.bad => Tone::Bad,
        Some(Fill::Solid(c)) if *c == p.warn => Tone::Warn,
        Some(Fill::Solid(c)) if *c == p.accent => Tone::Loot,
        _ => Tone::Info,
    }
}

/// The rules' news of the player, heard (`Update`).
#[allow(clippy::too_many_arguments)]
fn moments(
    events: Option<Res<Messages<RpgEvent>>>,
    mut cursor: Local<MessageCursor<RpgEvent>>,
    phase: Res<Phase>,
    records: Option<Res<RpgRecords>>,
    heroes: Query<Entity, With<Hero>>,
    picking: Option<Res<Picking>>,
    time: Res<Time>,
    mut heard: ResMut<Heard>,
    mut out: MessageWriter<UiSound>,
) {
    let Some(events) = events else { return };
    let evs: Vec<RpgEvent> = cursor.read(&events).cloned().collect();
    let (Some(records), Ok(h)) = (records, heroes.single()) else {
        return;
    };
    if *phase != Phase::Play {
        return;
    }
    let mine: Vec<&RpgEvent> = evs.iter().filter(|e| e.who() == h).collect();
    let levelled = mine.iter().any(|e| matches!(e, RpgEvent::LevelUp { .. }));
    let at_lock = picking.is_some();
    let mut said = Vec::new();
    for ev in mine {
        match ev {
            RpgEvent::LevelUp { .. } => said.push(UiSound::Rise(Rise::Level)),
            // A level says its skills with it.
            RpgEvent::SkillRaised { .. } if !levelled => said.push(UiSound::Rise(Rise::Skill)),
            RpgEvent::PerkGained { .. } | RpgEvent::Breakthrough { .. } => {
                said.push(UiSound::Rise(Rise::Perk))
            }
            RpgEvent::Trained { chits, .. } => {
                said.push(UiSound::Coins {
                    amount: *chits as f32,
                });
                if !levelled {
                    said.push(UiSound::Rise(Rise::Skill));
                }
            }
            RpgEvent::Rank { .. } => said.push(UiSound::Rise(Rise::Rank)),
            RpgEvent::Standing { rose: false, .. } | RpgEvent::Regard { rose: false, .. } => {
                said.push(UiSound::Rise(Rise::Fall))
            }
            RpgEvent::Fame { kind, rose, .. } if (kind == "fame") != *rose => {
                said.push(UiSound::Rise(Rise::Fall))
            }
            RpgEvent::Took { item, .. } => said.push(UiSound::Take(made_of(&records, item))),
            RpgEvent::Stole { item, .. } => {
                said.push(UiSound::Take(made_of(&records, item)));
                said.push(UiSound::Crime { seen: false });
            }
            RpgEvent::Caught { .. } => said.push(UiSound::Crime { seen: true }),
            RpgEvent::Locked { .. } => said.push(UiSound::Lock(Tumbler::Rattle)),
            // At the lock, the pick says these itself.
            RpgEvent::Unlocked { .. } if !at_lock => said.push(UiSound::Lock(Tumbler::Turn)),
            RpgEvent::PickBroke { .. } if !at_lock => said.push(UiSound::Lock(Tumbler::Snap)),
            RpgEvent::Bought { item, chits, .. } => {
                said.push(UiSound::Coins {
                    amount: *chits as f32,
                });
                said.push(UiSound::Take(made_of(&records, item)));
            }
            RpgEvent::Sold { chits, .. } => said.push(UiSound::Coins {
                amount: *chits as f32,
            }),
            RpgEvent::Used {
                item,
                stopped_bleeding,
                ..
            } => said.push(UiSound::Use(if *stopped_bleeding {
                Handled::Cloth
            } else {
                made_of(&records, item)
            })),
            RpgEvent::Read { item, .. } => {
                let h = match made_of(&records, item) {
                    Handled::Paper => Handled::Paper,
                    _ => Handled::Book,
                };
                said.push(UiSound::Use(h));
            }
            _ => {}
        }
    }
    if !said.is_empty() {
        heard.moment_at = time.real_elapsed_secs_f64();
        out.write_batch(said);
    }
}

/// What the player wears and holds, heard as it changes (`Update`).
fn worn(
    heroes: Query<&Belongings, With<Hero>>,
    phase: Res<Phase>,
    records: Option<Res<RpgRecords>>,
    mut was: Local<Option<BTreeSet<(String, String)>>>,
    mut out: MessageWriter<UiSound>,
) {
    let (Ok(bag), Some(records)) = (heroes.single(), records) else {
        *was = None;
        return;
    };
    let now: BTreeSet<(String, String)> = bag
        .stacks
        .iter()
        .filter_map(|s| s.worn.map(|slot| (s.item.clone(), format!("{slot:?}"))))
        .collect();
    let Some(before) = was.replace(now.clone()) else {
        return;
    };
    if *phase != Phase::Play {
        return;
    }
    let on: Vec<_> = now.difference(&before).collect();
    let off: Vec<_> = before
        .difference(&now)
        .filter(|(item, _)| !now.iter().any(|(i, _)| i == item))
        .collect();
    // A whole outfit changing at once is a load or a story's doing, not the player's hands.
    if on.len() + off.len() > 3 {
        return;
    }
    let mut said = Vec::new();
    for (item, _) in on {
        said.push(UiSound::Equip(made_of(&records, item)));
    }
    // Something swapped for something else: the new one is enough.
    if said.is_empty() {
        for (item, _) in off {
            said.push(UiSound::Unequip(made_of(&records, item)));
        }
    }
    out.write_batch(said);
}

/// What the pick felt last frame.
#[derive(Default, Clone, PartialEq)]
struct Felt {
    at: usize,
    lifting: bool,
    note: Option<engine_rpg::thievery::PickNote>,
    set: usize,
    oversets: u32,
    broken: u32,
    opened: bool,
}

/// The pick in a lock, pin by pin (`Update`).
fn lock(
    picking: Option<Res<Picking>>,
    mut was: Local<Option<Felt>>,
    mut out: MessageWriter<UiSound>,
) {
    use engine_rpg::thievery::PickNote;
    let Some(p) = picking.filter(|p| !p.still) else {
        *was = None;
        return;
    };
    let s = &p.session;
    let now = Felt {
        at: s.at,
        lifting: s.lifting,
        note: s.note,
        set: s.set_count(),
        oversets: s.oversets,
        broken: s.broken,
        opened: s.opened,
    };
    let Some(before) = was.replace(now.clone()) else {
        return;
    };
    let mut said = Vec::new();
    if now.opened && !before.opened {
        said.push(Tumbler::Turn);
    } else if now.broken > before.broken {
        said.push(Tumbler::Snap);
    } else if now.oversets > before.oversets {
        said.push(Tumbler::Drop);
    } else if now.set > before.set {
        said.push(Tumbler::Set);
    } else if now.lifting && (!before.lifting || now.note != before.note) {
        match now.note {
            Some(PickNote::Loose) => said.push(Tumbler::Spring),
            Some(PickNote::Binding) => said.push(Tumbler::Bind),
            Some(PickNote::AtLine) => said.push(Tumbler::Give),
            _ => {}
        }
    }
    if now.at != before.at {
        said.push(Tumbler::Slide);
    }
    out.write_batch(said.into_iter().map(UiSound::Lock));
}

/// The menus: buttons, tabs, screens, drags and toasts (`Update`).
#[allow(clippy::too_many_arguments)]
fn menus(
    mut events: MessageReader<UiEvent>,
    theme: Option<Res<Theme>>,
    toasts: Query<&Children, Added<Toast>>,
    nodes: Query<&engine_ui::node::Node>,
    time: Res<Time>,
    heard: Res<Heard>,
    mut out: MessageWriter<UiSound>,
    mut frames: Local<u32>,
) {
    let ready = *frames >= SETTLE_FRAMES;
    *frames = frames.saturating_add(1);
    let mut said: Vec<UiSound> = Vec::new();
    let mut opened = Vec::new();
    let mut closed = Vec::new();
    for ev in events.read() {
        match ev {
            UiEvent::Action { alt, .. } => said.push(UiSound::Click { alt: *alt }),
            UiEvent::Highlighted { id: Some(_), .. } => said.push(UiSound::Hover),
            UiEvent::Tab { .. } => said.push(UiSound::Tab),
            UiEvent::Adjust { .. } => said.push(UiSound::Adjust),
            UiEvent::DragStarted { .. } => said.push(UiSound::Pick),
            UiEvent::Dropped { .. } => said.push(UiSound::Drop),
            UiEvent::DragCancelled { .. } => said.push(UiSound::Cancel),
            UiEvent::ScreenOpened { screen } if !quiet_screen(screen) => opened.push(screen),
            UiEvent::ScreenClosed { screen } if !quiet_screen(screen) => closed.push(screen),
            _ => {}
        }
    }
    // A screen closed and opened again in one frame is redrawn, not opened.
    let opens = opened.iter().filter(|k| !closed.contains(k)).count();
    let closes = closed.iter().filter(|k| !opened.contains(k)).count();
    if opens > 0 {
        said.push(UiSound::Open);
    } else if closes > 0 {
        said.push(UiSound::Close);
    }
    // A click that opens something: the paper is enough.
    if opens + closes > 0 {
        said.retain(|s| !matches!(s, UiSound::Click { .. } | UiSound::Hover));
    }
    let moment = time.real_elapsed_secs_f64() - heard.moment_at < TOAST_AFTER_MOMENT_S;
    if let Some(theme) = theme
        && !moment
    {
        for kids in &toasts {
            let bar = kids
                .first()
                .and_then(|b| nodes.get(*b).ok())
                .and_then(|n| n.style.background.as_ref());
            said.push(UiSound::Notify(tone_of(&theme, bar)));
        }
    }
    if ready {
        out.write_batch(said);
    }
}
