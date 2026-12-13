//! The game's own screens, in the meridian kit: the title, the creation screen and the character
//! sheet (which takes the `skills` key, so the pause menu's Skills opens it). The inventory,
//! journal, saves, pause and settings are engine_ui's, fed by `mirror` and `saves`.

use engine::prelude::*;
use engine_character::AppearanceExt;
use engine_rpg::origins::{CREATION_CAP, FREE_POINTS};
use engine_rpg::skills::Rank;
use engine_rpg::{Attributes, Belongings, CharacterStats, Progress, RpgRecords, Skills, Vitals};
use engine_ui::color::Color;
use engine_ui::el::{self, El};
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Justify, Pick, Position};
use engine_ui::text::TITLE_FONT;
use engine_ui::widgets;
use serde_json::Value;

use crate::flow::{self, Draft};
use crate::mirror::icon_for;

/// Registers the game's screens (after the UI plugin).
pub fn register(app: &mut App) {
    let mut reg = app.world.resource_mut::<ScreenRegistry>();
    reg.add(
        "rpg_title",
        "The RPG's title: Continue, New Game, Load, Settings, Quit.",
        "{}",
        build_title,
    );
    reg.add(
        "rpg_create",
        "Making a character: origin, free points, keepsake, name and face.",
        "{}",
        build_create,
    );
    reg.add(
        "rpg_hud",
        "The RPG's HUD: vitals, level, time and place, the prompt.",
        "{}",
        crate::hud::build_screen,
    );
    reg.add(
        "skills",
        "The character sheet: level, attributes, vitals and the 42 skills by group.",
        "{}",
        build_sheet,
    );
    reg.add(
        crate::notices::SCREEN,
        "A notice board: the notices pinned on it; jobs and bounties can be taken.",
        r#"{"board": "halfbell"}"#,
        crate::notices::build_screen,
    );
}

/// Builds a screen's content again in place (after its data changed).
pub fn refresh(world: &mut World, key: &str) {
    let Some(root) = screens::find_screen(world, key) else {
        return;
    };
    let content = match key {
        "rpg_create" => create(world),
        "skills" => sheet(world),
        _ => return,
    };
    let _ = el::replace_children(world, root, &[content]);
}

fn spawn(
    world: &mut World,
    key: &str,
    layer: i32,
    closable: bool,
    content: El,
) -> Result<Entity, String> {
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: key.into(),
            modal: true,
            layer,
            closable,
            ..Default::default()
        },
        &El::new().class("screen").child(content),
    )?;
    sp.root.ok_or_else(|| format!("{key} is empty"))
}

fn display(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

fn small(text: impl Into<String>, size: f32, color: Color) -> El {
    El::text(text)
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

fn heading(text: &str) -> El {
    El::text(text.to_uppercase())
        .class("m_label")
        .text_style(|t| t.nowrap().bold())
        .with_style(|s| s.font_size(13.0).margin([10.0, 0.0, 2.0, 0.0]))
        .pick_ignore()
}

fn button(label: &str, action: &str, dark: bool) -> El {
    El::new()
        .class(if dark { "m_button_dark" } else { "m_button" })
        .on_click(action)
        .focusable(true)
        .child(
            El::text(label)
                .text_style(|t| t.semibold().nowrap())
                .pick_ignore(),
        )
}

fn title_cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------------ title

fn title(world: &mut World) -> El {
    let has_save = crate::saves::newest(world).is_some();
    let item = |label: &str, action: &str, icon: &str| {
        El::new()
            .class("row m_tile")
            .on_click(action)
            .focusable(true)
            .with_style(|s| {
                s.gap(14.0)
                    .padding([10.0, 18.0])
                    .width(360.0)
                    .align_items(Align::Center)
            })
            .child(El::icon(icon).with_style(|s| s.size(22.0, 22.0).pick(Pick::Ignore)))
            .child(
                El::text(label)
                    .text_style(|t| t.semibold().nowrap())
                    .with_style(|s| s.font_size(20.0).color(Colors::ink()))
                    .pick_ignore(),
            )
    };
    let mut menu = El::new().class("col").with_style(|s| s.gap(8.0));
    if has_save {
        menu = menu.child(item("Continue", "rpg.title.continue", "ui_arrow_right"));
    }
    menu = menu
        .child(item("New Game", "rpg.title.new", "star"))
        .child(item("Load Game", "rpg.title.load", "map_scroll"))
        .child(item("Settings", "rpg.title.settings", "ui_settings"))
        .child(item("Quit", "rpg.title.quit", "ui_close"));
    let logo = El::new()
        .class("col")
        .with_style(|s| s.gap(10.0))
        .child(small(
            "EVERY STORY STARTS IN THE VALLEY",
            15.0,
            Colors::accent_light(),
        ))
        .child(display("The Valley", 112.0, Colors::text()))
        .child(meridian::divider(320.0))
        .child(small(
            "A working title. The world, its cities and its people are in the wiki.",
            17.0,
            Colors::text_dim(),
        ));
    let left = El::new()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(140.0)
                .top(0.0)
                .bottom(0.0)
                .justify(Justify::Center)
                .gap(46.0)
        })
        .child(logo)
        .child(menu);
    let shade = El::new().with_style(|s| {
        s.fill_parent()
            .background(engine_ui::Fill::Linear {
                from: Color::hexa(0x0b0c0ee0),
                to: Color::hexa(0x0b0c0e00),
                angle_deg: 0.0,
            })
            .pick(Pick::Ignore)
    });
    El::new()
        .with_style(|s| s.fill_parent())
        .child(shade)
        .child(left)
}

fn build_title(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = title(world);
    spawn(world, "rpg_title", 18, false, c)
}

// --------------------------------------------------------------------------------- creation

fn attribute_name(a: &str) -> String {
    title_cap(a)
}

fn create(world: &mut World) -> El {
    let records = world.resource::<RpgRecords>().clone();
    let d = world.resource::<Draft>().clone();
    let origin = records.origins.get(&d.origin).cloned().unwrap_or_default();
    // Origins, in the wiki's order.
    let mut list = El::new().class("col").with_style(|s| s.gap(4.0));
    let mut origins: Vec<_> = records.origins.values().collect();
    let order = [
        "valley_hand",
        "raft_runner",
        "lapsed_porter",
        "pit_sweeper",
        "hostel_child",
        "washed_out_recruit",
        "warren_gleaner",
        "rookery_groom",
        "quarry_hauler",
        "pattern_tiler",
        "colony_keepers_hand",
        "lamplighter",
        "dismissed_servant",
    ];
    origins.sort_by_key(|o| order.iter().position(|x| *x == o.id).unwrap_or(99));
    for o in origins {
        list = list.child(
            El::new()
                .class("col m_tile")
                .id(format!("origin_{}", o.id))
                .on_click(format!("rpg.create.origin:{}", o.id))
                .focusable(true)
                .selected(o.id == d.origin)
                .with_style(|s| s.padding([7.0, 14.0]).gap(1.0))
                .child(
                    El::text(&o.name)
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(|s| s.font_size(17.0).color(Colors::ink()))
                        .pick_ignore(),
                )
                .child(small(&o.home, 13.0, Colors::ink_dim())),
        );
    }
    let left = meridian::plate()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(44.0)
                .top(44.0)
                .bottom(44.0)
                .width(380.0)
                .padding([22.0, 18.0])
                .gap(10.0)
        })
        .child(display("Who were you?", 30.0, Colors::text()))
        .child(small(
            "Where you come from: what you know, what you carry, and how your story starts.",
            14.0,
            Colors::text_dim(),
        ))
        .child(list);

    // The character: name, story, attributes, skills, kit, keepsake, face.
    let mut attrs = Attributes::default();
    for a in &origin.attributes {
        if let Some(v) = attrs.get_mut(a) {
            *v += 1;
        }
    }
    let base = attrs;
    for p in &d.points {
        if let Some(v) = attrs.get_mut(p) {
            *v += 1;
        }
    }
    let left_points = FREE_POINTS - d.points.len() as i32;
    let mut attr_rows = El::new().class("col").with_style(|s| s.gap(3.0));
    for a in Attributes::NAMES {
        let v = attrs.get(a).unwrap_or(4);
        let from_origin = origin.attributes.iter().any(|x| x == a);
        let spent = d.points.iter().filter(|p| *p == a).count();
        let can_add = left_points > 0 && v < CREATION_CAP;
        let mut row = El::new()
            .class("row")
            .with_style(|s| s.gap(10.0).align_items(Align::Center).height(30.0))
            .child(
                El::text(attribute_name(a))
                    .with_style(|s| s.font_size(16.0).color(Colors::text()).width(130.0))
                    .pick_ignore(),
            )
            .child(
                El::text(v.to_string())
                    .text_style(|t| t.bold().tabular())
                    .with_style(move |s| {
                        s.font_size(18.0)
                            .width(28.0)
                            .color(if v > base.get(a).unwrap_or(4) {
                                Colors::good()
                            } else {
                                Colors::accent_light()
                            })
                    })
                    .pick_ignore(),
            )
            .child(meridian::meter(150.0, v as f32 / 10.0));
        row = row.child(if spent > 0 {
            button("−", &format!("rpg.create.unpoint:{a}"), true)
        } else {
            El::new().with_style(|s| s.width(34.0))
        });
        if can_add {
            row = row.child(button("+", &format!("rpg.create.point:{a}"), false));
        }
        if from_origin {
            row = row.child(small("origin", 12.0, Colors::accent()));
        }
        attr_rows = attr_rows.child(row);
    }
    let skills = origin
        .skills
        .iter()
        .map(|s| records.skills.get(s).map_or(s.clone(), |d| d.name.clone()))
        .collect::<Vec<_>>()
        .join("  ·  ");
    let mut kit_items: Vec<String> = origin.kit.iter().map(|k| k.item.clone()).collect();
    if let Some(k) = records.keepsakes.get(&d.keepsake)
        && let Some(i) = &k.item
    {
        kit_items.push(i.clone());
    }
    let mut kit = El::new().class("row").with_style(|s| s.gap(8.0).wrap(true));
    for id in &kit_items {
        let Some(def) = records.items.get(id) else {
            continue;
        };
        kit = kit.child(
            El::new()
                .class("row m_well")
                .tooltip(&def.name, &def.type_name)
                .with_style(|s| s.gap(6.0).padding([3.0, 10.0, 3.0, 4.0]))
                .child(meridian::badge(icon_for(def), 26.0))
                .child(small(&def.name, 14.0, Colors::text())),
        );
    }
    let mut keepsakes = El::new().class("row").with_style(|s| s.gap(6.0).wrap(true));
    let mut ks: Vec<_> = records.keepsakes.values().collect();
    ks.sort_by(|a, b| a.name.cmp(&b.name));
    for k in ks {
        keepsakes = keepsakes.child(
            El::new()
                .class("m_tile")
                .on_click(format!("rpg.create.keepsake:{}", k.id))
                .focusable(true)
                .selected(k.id == d.keepsake)
                .tooltip(&k.name, &k.text)
                .with_style(|s| s.padding([5.0, 10.0]))
                .child(
                    El::text(&k.name)
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(13.0).color(Colors::ink()))
                        .pick_ignore(),
                ),
        );
    }
    let face_name = d
        .preset
        .and_then(|i| engine_character::Appearance::presets().into_iter().nth(i))
        .map_or_else(|| "A face of their own".to_string(), |(n, _)| title_cap(n));
    let story = meridian::parchment()
        .class("col")
        .with_style(|s| s.padding([12.0, 16.0]).gap(4.0))
        .child(
            El::text(format!("{}, of {}", origin.name, origin.home))
                .class("ink_title")
                .text_style(|t| t.nowrap())
                .pick_ignore(),
        )
        .child(
            El::text(sentence(&origin.story))
                .class("ink")
                .with_style(|s| s.font_size(14.0))
                .pick_ignore(),
        );
    // How this origin came to the Valley, where its game begins (the data marks it STAND-IN).
    let why = origin.why_here.trim_start_matches("STAND-IN.").trim();
    let story = if why.is_empty() {
        story
    } else {
        story.child(
            El::text(why.to_string())
                .class("ink")
                .with_style(|s| s.font_size(13.0).margin([4.0, 0.0, 0.0, 0.0]))
                .text_style(|t| t.italic())
                .pick_ignore(),
        )
    };
    let right = meridian::plate()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(44.0)
                .top(44.0)
                .bottom(44.0)
                .width(520.0)
                .padding([22.0, 22.0])
                .gap(6.0)
        })
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(12.0).align_items(Align::Center))
                .child(display(&d.name, 38.0, Colors::text()))
                .child(El::new().with_style(|s| s.grow(1.0)))
                .child(button("Another name", "rpg.create.name", true)),
        )
        .child(story)
        .child(heading(&format!(
            "Attributes  ·  {left_points} of {FREE_POINTS} free points left"
        )))
        .child(attr_rows)
        .child(heading("Skills at 10"))
        .child(small(&skills, 16.0, Colors::text()))
        .child(heading("What you carry"))
        .child(kit)
        .child(heading("Keepsake"))
        .child(keepsakes)
        .child(heading("Face"))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0).align_items(Align::Center))
                .child(button("‹", "rpg.create.face:prev", true))
                .child(button("Random", "rpg.create.face:random", true))
                .child(button("›", "rpg.create.face:next", true))
                .child(small(&face_name, 15.0, Colors::text_dim())),
        );
    let foot = El::new()
        .class("row")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .bottom(48.0)
                .justify(Justify::Center)
                .gap(16.0)
        })
        .child(button("Back", "rpg.create.back", true))
        .child(
            El::new()
                .class("m_button")
                .id("create_begin")
                .on_click("rpg.create.begin")
                .focusable(true)
                .with_style(|s| s.padding([12.0, 46.0]))
                .child(
                    El::text("Begin")
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| s.font_size(22.0))
                        .pick_ignore(),
                ),
        );
    El::new()
        .with_style(|s| s.fill_parent())
        .child(left)
        .child(right)
        .child(foot)
}

fn build_create(world: &mut World, _args: &Value) -> Result<Entity, String> {
    if world.get_resource::<Draft>().is_none() {
        world.insert_resource(Draft::default());
    }
    let c = create(world);
    spawn(world, "rpg_create", 18, false, c)
}

// ------------------------------------------------------------------------------------ sheet

fn sheet(world: &mut World) -> El {
    let records = world.resource::<RpgRecords>().clone();
    let settings = world.resource::<engine_rpg::RpgSettings>().clone();
    let Some(h) = flow::hero(world) else {
        return small("No character yet.", 18.0, Colors::text());
    };
    let p = world.get::<Progress>(h).cloned().unwrap_or_default();
    let a = world.get::<Attributes>(h).cloned().unwrap_or_default();
    let v = world.get::<Vitals>(h).cloned().unwrap_or_default();
    let sk = world.get::<Skills>(h).cloned().unwrap_or_default();
    let cs = world.get::<CharacterStats>(h).cloned().unwrap_or_default();
    let chits = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    // Survival: warmth, the air as felt, and the needs that are bad now (the HUD's icons).
    let needs = world
        .get::<engine_rpg::survival::Needs>(h)
        .cloned()
        .unwrap_or_default();
    let bad: Vec<String> = crate::hud::bad_needs(world)
        .into_iter()
        .map(|(_, words)| words)
        .collect();
    let origin = records
        .origins
        .get(&p.origin)
        .map_or(p.origin.clone(), |o| o.name.clone());

    let stat = |label: &str, value: String| {
        El::new()
            .class("row")
            .with_style(|s| s.gap(8.0).height(26.0).align_items(Align::Center))
            .child(
                El::text(label)
                    .with_style(|s| s.font_size(15.0).color(Colors::text_dim()).grow(1.0))
                    .pick_ignore(),
            )
            .child(
                El::text(value)
                    .text_style(|t| t.bold().tabular().nowrap())
                    .with_style(|s| s.font_size(16.0).color(Colors::text()))
                    .pick_ignore(),
            )
    };
    let mut attrs = El::new().class("col").with_style(|s| s.gap(2.0));
    for n in Attributes::NAMES {
        let val = a.get(n).unwrap_or(0);
        attrs = attrs.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).height(28.0).align_items(Align::Center))
                .child(
                    El::text(attribute_name(n))
                        .with_style(|s| s.font_size(16.0).color(Colors::text()).width(120.0))
                        .pick_ignore(),
                )
                .child(meridian::meter(140.0, val as f32 / 10.0))
                .child(
                    El::text(val.to_string())
                        .text_style(|t| t.bold().tabular())
                        .with_style(|s| s.font_size(17.0).color(Colors::accent_light()))
                        .pick_ignore(),
                ),
        );
    }
    // The hero's picture in the HUD's gilt diamond beside the name, the level under it.
    let portrait = world
        .resource::<engine_ui::UiData>()
        .get_str("player.portrait")
        .unwrap_or("portrait:hood")
        .to_string();
    let left = meridian::plate()
        .class("col")
        .with_style(|s| s.width(400.0).padding([22.0, 22.0]).gap(6.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(14.0).align_items(Align::Center))
                .child(
                    El::new()
                        .paint("gilt_portrait")
                        .attach(
                            "GiltPortrait",
                            &engine_ui::gilt::GiltPortrait { picture: portrait },
                        )
                        .with_style(|s| s.size(112.0, 112.0).shrink(0.0))
                        .pick_ignore(),
                )
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(4.0).grow(1.0))
                        .child(display(
                            if p.name.is_empty() { "Wren" } else { &p.name },
                            36.0,
                            Colors::text(),
                        ))
                        .child(small(
                            format!(
                                "{origin}  ·  {}",
                                title_cap(&format!("{:?}", p.being).to_lowercase())
                            ),
                            15.0,
                            Colors::accent_light(),
                        ))
                        .child(small(format!("Level {}", p.level), 18.0, Colors::text()))
                        .child(meridian::meter(200.0, p.fraction())),
                ),
        )
        .child(stat("Attribute points", p.attribute_points.to_string()))
        .child(stat("Training this level", p.training_points.to_string()))
        .child(heading("Attributes"))
        .child(attrs)
        .child(heading("Body"))
        .child(stat(
            "Health",
            format!("{:.0} / {:.0}", v.health, v.max_health),
        ))
        .child(stat(
            "Stamina",
            format!("{:.0} / {:.0}", v.stamina, v.max_stamina),
        ))
        .child(stat("Magic", format!("{:.0} / {:.0}", v.mana, v.max_mana)))
        .child(stat("Poise", format!("{:.0}", v.max_poise)))
        .child(stat(
            "Carrying",
            format!("{:.1} / {:.0} kg", cs.carried_kg, cs.carry_limit_kg),
        ))
        .child(stat("Money", engine_rpg::items::money_text(chits)))
        .child(heading("Condition"))
        .child(stat("Warmth of clothes", format!("{:.0}", needs.warmth)))
        .child(stat("The air feels", format!("{:.0} °C", needs.feel_c)))
        .child(stat(
            "How you are",
            if bad.is_empty() {
                "Well".to_string()
            } else {
                bad.join(", ")
            },
        ));

    // Skills by group, in the wiki's order.
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for id in &records.skill_order {
        let Some(def) = records.skills.get(id) else {
            continue;
        };
        match groups.iter_mut().find(|(g, _)| *g == def.group) {
            Some((_, v)) => v.push(id.clone()),
            None => groups.push((def.group.clone(), vec![id.clone()])),
        }
    }
    // Three columns, each group going to the shortest so far (Combat's thirteen skills stand
    // alone; the short groups stack beside it), so the sheet fits a 16:9 screen.
    let mut columns: Vec<(usize, El)> = (0..3)
        .map(|_| (0, El::new().class("col").with_style(|s| s.gap(14.0))))
        .collect();
    for (group, ids) in &groups {
        let mut card = meridian::plate()
            .class("col")
            .with_style(|s| s.padding([14.0, 16.0]).gap(3.0).width(300.0))
            .child(display(title_cap(group), 20.0, Colors::accent_light()));
        for id in ids {
            let def = &records.skills[id];
            let st = sk.skills.get(id).cloned().unwrap_or_default();
            let next = engine_rpg::skills::cost(st.level, &settings);
            let frac = if next > 0.0 { st.xp / next } else { 0.0 };
            let rank = Rank::of(st.level, st.ascended).name();
            let trained = st.level > 0;
            card = card.child(
                El::new()
                    .class("col")
                    .tooltip(
                        &def.name,
                        format!(
                            "{rank}. Rises with {}; leans on {}.",
                            def.name.to_lowercase(),
                            title_cap(&def.attribute)
                        ),
                    )
                    .with_style(|s| s.gap(2.0).padding([3.0, 0.0]))
                    .child(
                        El::new()
                            .class("row")
                            .with_style(|s| s.gap(6.0).align_items(Align::Center))
                            .child(
                                El::text(&def.name)
                                    .text_style(|t| t.nowrap())
                                    .with_style(move |s| {
                                        s.font_size(15.0).grow(1.0).color(if trained {
                                            Colors::text()
                                        } else {
                                            Colors::text_dim()
                                        })
                                    })
                                    .pick_ignore(),
                            )
                            .child(
                                El::text(st.level.to_string())
                                    .text_style(|t| t.bold().tabular())
                                    .with_style(move |s| {
                                        s.font_size(16.0).color(if trained {
                                            Colors::accent_light()
                                        } else {
                                            Colors::text_dim()
                                        })
                                    })
                                    .pick_ignore(),
                            ),
                    )
                    .child(meridian::meter(268.0, frac)),
            );
        }
        let shortest = (0..columns.len())
            .min_by_key(|&i| columns[i].0)
            .unwrap_or(0);
        let (height, col) = std::mem::take(&mut columns[shortest]);
        columns[shortest] = (height + ids.len() + 2, col.child(card));
    }
    let mut grid = El::new()
        .class("row")
        .with_style(|s| s.gap(14.0).align_items(Align::Start));
    for (_, col) in columns {
        grid = grid.child(col);
    }
    let right = El::new()
        .class("col")
        .with_style(|s| s.gap(12.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(14.0).align_items(Align::Center))
                .child(display("Skills", 32.0, Colors::text()))
                .child(small(
                    "Every skill rises by use: harder uses teach more, new ones most.",
                    15.0,
                    Colors::text_dim(),
                )),
        )
        .child(grid);
    El::new()
        .with_style(|s| s.fill_parent().column().center().pick(Pick::Ignore))
        .child(El::new().with_style(|_| widgets::scrim(0.78)))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).align_items(Align::Start))
                .child(left)
                .child(right),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).margin([16.0, 0.0, 0.0, 0.0]))
                .child(widgets::key_hint("K", "", "Close"))
                .child(widgets::key_hint("I", "", "Inventory"))
                .child(widgets::key_hint("J", "", "Journal")),
        )
}

fn build_sheet(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = sheet(world);
    spawn(world, "skills", 20, true, c)
}

/// `text` with its first letter capitalized (the records write stories to follow a name).
fn sentence(text: &str) -> String {
    let mut c = text.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
