//! Reputation in the game: the rules' [`Regions`] filled from the story's places (each place's
//! region, and the one the player is in), everyone's [`Opinion`] given at spawn (by
//! [`crate::people`]), and the reputation screen (`rpg_standing`, R): fame and infamy, the
//! regions that know you, the guilds and companies with your rank and standing, what is said
//! of you (the deeds people know, with how many saw them) and who among the people round you
//! thinks what.

use std::collections::BTreeMap;

use engine::prelude::*;
use engine_rpg::RpgRecords;
use engine_rpg::reputation::{self, Deed, FAME_LEVELS, Opinion, Regions, Tier, View};
use engine_script::quest_world::StoryWorld;
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Justify, Pick};
use engine_ui::text::TITLE_FONT;
use engine_ui::widgets;
use serde_json::Value;

use crate::flow;

/// The reputation screen's key.
pub const STANDING_SCREEN: &str = "rpg_standing";

/// How many people the screen lists under "Who knows you".
const PEOPLE_SHOWN: usize = 7;
/// How many deeds it lists.
const DEEDS_SHOWN: usize = 7;

/// The rules' regions from the story's places, and the player's region now (`Update`).
pub fn regions(world: &mut World, mut last: Local<(u64, usize)>) {
    let Some(sw) = world.get_resource::<StoryWorld>() else {
        return;
    };
    let key = (sw.version, sw.places.len());
    let inside = sw
        .inside
        .iter()
        .filter_map(|id| sw.place(id))
        .filter(|p| !p.region.is_empty())
        .min_by(|a, b| a.radius_m().total_cmp(&b.radius_m()));
    let here = inside.map(|p| (p.region.clone(), p.id.clone()));
    let fill = (*last != key).then(|| {
        let mut of = BTreeMap::new();
        let mut names = BTreeMap::new();
        for p in &sw.places {
            if !p.region.is_empty() {
                of.insert(p.id.clone(), p.region.clone());
            }
            names.insert(p.id.clone(), p.title());
        }
        (of, names)
    });
    let mut r = world.resource_mut::<Regions>();
    if let Some((of, names)) = fill {
        r.of_place = of;
        r.names = names;
        *last = key;
    }
    if let Some((region, place)) = here {
        if r.here != region {
            r.here = region;
        }
        if r.here_place != place {
            r.here_place = place;
        }
    }
}

/// The faction and outlook a person record makes: a `faction.<id>` group of theirs (the
/// village watch) before their record's faction; the outlook is their faction's.
pub fn opinion_for(
    records: Option<&RpgRecords>,
    faction: &str,
    groups: &[String],
    place: &str,
) -> Opinion {
    let known = |f: &str| records.is_some_and(|r| r.factions.contains_key(f));
    let faction = groups
        .iter()
        .filter_map(|g| g.strip_prefix("faction."))
        .find(|f| known(f))
        .unwrap_or(faction);
    let outlook = records
        .and_then(|r| r.factions.get(faction))
        .map_or("folk", |f| f.outlook.as_str());
    Opinion::new(faction, outlook, place)
}

fn tier_color(t: Tier) -> Color {
    match t {
        Tier::Hated => Color::hex(0xd8553f),
        Tier::Distrusted => Color::hex(0xe5926a),
        Tier::Unknown => Colors::text_dim(),
        Tier::Known => Color::hex(0xdcc79e),
        Tier::Respected => Color::hex(0xa6d27f),
        Tier::Honoured => Color::hex(0x86d8b4),
        Tier::Revered => Color::hex(0xf2d27a),
    }
}

pub(crate) fn display(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

pub(crate) fn small(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

pub(crate) fn line(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.nowrap())
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

pub(crate) fn heading(text: &str) -> El {
    El::text(text.to_uppercase())
        .class("m_label")
        .text_style(|t| t.nowrap().bold())
        .with_style(|s| s.font_size(13.0).margin([12.0, 0.0, 4.0, 0.0]))
        .pick_ignore()
}

/// A bar from -100 to 100 out of its middle: red to the left, the tier's colour to the right.
pub(crate) fn bar(width: f32, points: f32, color: Color) -> El {
    let half = (width - 2.0) / 2.0;
    let f = (points / 100.0).clamp(-1.0, 1.0);
    let left = half * (-f).max(0.0);
    let right = half * f.max(0.0);
    let track = Color::hexa(0xffffff16);
    El::new()
        .class("row")
        .with_style(move |s| s.size(width, 12.0).align_items(Align::Center))
        .child(
            El::new()
                .class("row")
                .with_style(move |s| {
                    s.size(half, 7.0)
                        .justify(Justify::End)
                        .radius(Corners::all(3.5))
                        .background(track)
                })
                .child(El::new().with_style(move |s| {
                    s.size(left, 7.0)
                        .radius(Corners::all(3.5))
                        .background(color)
                }))
                .pick_ignore(),
        )
        .child(
            El::new()
                .with_style(|s| s.size(2.0, 12.0).background(Colors::line_strong()))
                .pick_ignore(),
        )
        .child(
            El::new()
                .class("row")
                .with_style(move |s| {
                    s.size(half, 7.0)
                        .radius(Corners::all(3.5))
                        .background(track)
                })
                .child(El::new().with_style(move |s| {
                    s.size(right, 7.0)
                        .radius(Corners::all(3.5))
                        .background(color)
                }))
                .pick_ignore(),
        )
        .pick_ignore()
}

/// Four pips for a fame level (0..4).
fn pips(level: usize, color: Color) -> El {
    let mut row = El::new()
        .class("row")
        .with_style(|s| s.gap(6.0).align_items(Align::Center));
    for i in 1..FAME_LEVELS.len() {
        let on = i <= level;
        row = row.child(
            El::new()
                .with_style(move |s| {
                    s.size(26.0, 7.0)
                        .radius(Corners::all(3.5))
                        .background(if on { color } else { Color::hexa(0xffffff16) })
                })
                .pick_ignore(),
        );
    }
    row.pick_ignore()
}

fn fame_row(icon: &str, title: &str, level: usize, color: Color) -> El {
    El::new()
        .class("row")
        .with_style(|s| s.gap(12.0).align_items(Align::Center).height(44.0))
        .child(meridian::badge(icon, 36.0))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(5.0).grow(1.0))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(8.0).align_items(Align::Center))
                        .child(line(title, 17.0, Colors::text()))
                        .child(line(
                            FAME_LEVELS[level].1,
                            15.0,
                            if level > 0 { color } else { Colors::text_dim() },
                        )),
                )
                .child(pips(level, color)),
        )
}

/// One region or faction: its name and tier, the bar, and a line under it.
fn standing_row(name: &str, points: f32, note: &str, width: f32) -> El {
    let tier = Tier::of(points);
    let color = tier_color(tier);
    let mut col = El::new()
        .class("col")
        .with_style(|s| s.gap(3.0).padding([5.0, 0.0]))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0).align_items(Align::Center))
                .child(
                    El::text(name)
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(16.0).grow(1.0).color(Colors::text()))
                        .pick_ignore(),
                )
                .child(
                    El::text(tier.name())
                        .text_style(|t| t.bold().nowrap())
                        .with_style(move |s| s.font_size(15.0).color(color))
                        .pick_ignore(),
                ),
        )
        .child(bar(width, points, color));
    if !note.is_empty() {
        col = col.child(line(note, 13.0, Colors::text_dim()));
    }
    col
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// A deed's line under it: where, how many know, answered.
fn deed_note(d: &Deed) -> String {
    let mut parts = vec![capital(&d.region)];
    match (d.seen_by, d.told_to, d.public) {
        (0, 0, true) => parts.push("known to all there".into()),
        (s, t, _) => {
            if s > 0 {
                parts.push(format!("seen by {s}"));
            }
            if t > 0 {
                parts.push(format!("told to {t}"));
            }
        }
    }
    if d.answered {
        parts.push("answered for".into());
    }
    parts.retain(|p| !p.is_empty());
    parts.join("  ·  ")
}

fn deed_row(d: &Deed, value: f32) -> El {
    let good = d.weight > 0.0;
    let color = if good {
        Color::hex(0xa6d27f)
    } else {
        Color::hex(0xe07a5c)
    };
    El::new()
        .class("row")
        .with_style(|s| s.gap(10.0).align_items(Align::Start).padding([4.0, 0.0]))
        .child(
            El::new()
                .with_style(move |s| {
                    s.size(9.0, 9.0)
                        .margin([6.0, 0.0, 0.0, 0.0])
                        .radius(Corners::all(2.0))
                        .background(color)
                })
                .pick_ignore(),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(2.0).grow(1.0))
                .child(small(&d.text, 16.0, Colors::text()))
                .child(line(deed_note(d), 13.0, Colors::text_dim())),
        )
        .child(
            El::text(format!("{:+.0}", value))
                .text_style(|t| t.bold().tabular().nowrap())
                .with_style(move |s| s.font_size(15.0).color(color))
                .pick_ignore(),
        )
}

fn person_row(name: &str, points: f32, why: &str) -> El {
    let tier = Tier::of(points);
    let color = tier_color(tier);
    El::new()
        .class("col")
        .with_style(|s| s.gap(1.0).padding([3.0, 0.0]))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(6.0).align_items(Align::Center))
                .child(line(name, 16.0, Colors::text()))
                .child(line(tier.person(), 15.0, color)),
        )
        .child(line(why, 13.0, Colors::text_dim()))
}

/// The screen's content for the player `h`.
fn content(world: &mut World) -> El {
    let Some(h) = flow::hero(world) else {
        return small("No character yet.", 18.0, Colors::text());
    };
    if world.get::<reputation::Reputation>(h).is_none() {
        world
            .entity_mut(h)
            .insert(reputation::Reputation::default());
    }
    let now = reputation::game_hours(world);
    let here = world.get::<GlobalTransform>(h).map(|t| t.translation());
    // Those who know anything, nearest first.
    let mut knowing: Vec<(f64, String, Opinion)> = {
        let mut q = world.query::<(&Opinion, &Name, Option<&GlobalTransform>)>();
        q.iter(world)
            .filter(|(op, _, _)| !op.beliefs.is_empty() || op.dealt > 0.0)
            .map(|(op, n, t)| {
                let d = match (t, here) {
                    (Some(t), Some(h)) => t.translation().distance(h),
                    _ => f64::MAX,
                };
                (d, n.as_str().to_string(), op.clone())
            })
            .collect()
    };
    knowing.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(v) = View::of(world, h, now) else {
        return small("No reputation yet.", 18.0, Colors::text());
    };
    let (fame, infamy) = v.fame();
    let (regions, factions) = v.keys();
    let here_region = v.regions.map(|r| r.here.clone()).unwrap_or_default();

    // Left: fame, infamy and the regions.
    let mut left = meridian::plate()
        .class("col")
        .with_style(|s| s.width(400.0).padding([20.0, 22.0]).gap(4.0))
        .child(heading("Fame and infamy"))
        .child(fame_row(
            "star",
            "Fame",
            reputation::fame_level(fame),
            Color::hex(0xf2d27a),
        ))
        .child(fame_row(
            "dagger",
            "Infamy",
            reputation::fame_level(infamy),
            Color::hex(0xe07a5c),
        ))
        .child(heading("Where you are known"));
    for r in &regions {
        let mut notes = Vec::new();
        if r.eq_ignore_ascii_case(&v.home) {
            notes.push("your home");
        }
        if r.eq_ignore_ascii_case(&here_region) {
            notes.push("you are here");
        }
        left = left.child(standing_row(
            &capital(r),
            v.standing(r),
            &notes.join(", "),
            354.0,
        ));
    }

    // Middle: the guilds and companies (yours first, then those that know you, then the rest).
    let records = v.records;
    let mut shown: Vec<(u8, &str)> = records
        .factions
        .values()
        .filter(|f| f.shown() && (f.group == "guild" || factions.contains(&f.id)))
        .map(|f| {
            let order = if v.rank(&f.id).is_some() {
                0
            } else if factions.contains(&f.id) {
                1
            } else {
                2
            };
            (order, f.id.as_str())
        })
        .collect();
    shown.sort();
    let mut middle = meridian::plate()
        .class("col")
        .with_style(|s| s.width(440.0).padding([20.0, 22.0]).gap(0.0))
        .child(heading("Guilds and companies"));
    for (_, id) in shown {
        let f = &records.factions[id];
        let points = v.standing(id);
        let note = match v.rank(id) {
            Some(r) => {
                let rank = f.ranks.get(r as usize).map_or("", |x| x.name.as_str());
                match f.ranks.get(r as usize + 1) {
                    Some(n) => format!("{rank}  ·  next: {} at {:.0}", n.name, n.standing),
                    None => rank.to_string(),
                }
            }
            None if f.joinable && f.group == "guild" => {
                format!("{}  ·  not a member", f.kind)
            }
            None => f.kind.clone(),
        };
        middle = middle.child(standing_row(&f.name, points, &note, 396.0));
    }

    // Right: what is said, and who says it.
    let mut deeds: Vec<&Deed> = v.rep.deeds.iter().filter(|d| d.known()).collect();
    deeds.sort_by(|a, b| b.at_h.total_cmp(&a.at_h));
    let mut right = meridian::plate()
        .class("col")
        .with_style(|s| s.width(470.0).padding([20.0, 22.0]).gap(2.0))
        .child(heading("What they say about you"));
    if deeds.is_empty() {
        right = right.child(small(
            "Nothing yet. Nobody has seen you do anything worth the telling.",
            15.0,
            Colors::text_dim(),
        ));
    }
    for d in deeds.iter().take(DEEDS_SHOWN) {
        right = right.child(deed_row(d, d.value(now) * d.spread()));
    }
    right = right.child(heading("Who knows you"));
    if knowing.is_empty() {
        right = right.child(small(
            "Nobody has made up their mind about you yet.",
            15.0,
            Colors::text_dim(),
        ));
    }
    for (_, name, op) in knowing.iter().take(PEOPLE_SHOWN) {
        let parts = v.opinion_parts(op, name);
        let points = parts
            .iter()
            .map(|(p, _)| p)
            .sum::<f32>()
            .clamp(-100.0, 100.0);
        // The part that weighs most, in words.
        let why = parts
            .iter()
            .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
            .map_or(String::new(), |(_, w)| capital(w));
        right = right.child(person_row(name, points, &why));
    }

    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.78)))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(14.0))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(16.0).align_items(Align::Center))
                        .child(display("Reputation", 34.0, Colors::text()))
                        .child(small(
                            "What people say of you, and why: what they saw, what they were told.",
                            15.0,
                            Colors::text_dim(),
                        )),
                )
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(16.0).align_items(Align::Start))
                        .child(left)
                        .child(middle)
                        .child(right),
                )
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(22.0).margin([10.0, 0.0, 0.0, 0.0]))
                        .child(widgets::key_hint("R", "", "Close"))
                        .child(widgets::key_hint("K", "", "Skills"))
                        .child(widgets::key_hint("J", "", "Journal")),
                ),
        )
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: STANDING_SCREEN.into(),
            modal: true,
            layer: 20,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root
        .ok_or_else(|| "the reputation screen is empty".into())
}

/// The reputation screen and the regions.
pub fn register(app: &mut App) {
    app.world.resource_mut::<ScreenRegistry>().add(
        STANDING_SCREEN,
        "Reputation: fame and infamy, standing in each region and guild (rank), what people \
         say of you and who knows you.",
        "{}",
        build_screen,
    );
    app.add_systems(Update, regions);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watchman_of_the_village_weighs_deeds_as_the_watch() {
        let records = RpgRecords::base();
        let harl = opinion_for(
            Some(&records),
            "villager",
            &["faction.village_watch".to_string()],
            "westend.brand",
        );
        assert_eq!(harl.faction, "village_watch");
        assert_eq!(harl.outlook, "watch");
        let sorrel = opinion_for(Some(&records), "bandit", &[], "burnt_mill");
        assert_eq!(sorrel.outlook, "bandits");
        let kit = opinion_for(Some(&records), "chartered_road", &[], "tavern");
        assert_eq!(kit.outlook, "merchants");
        let nobody = opinion_for(None, "", &[], "");
        assert_eq!(nobody.outlook, "folk");
    }
}
