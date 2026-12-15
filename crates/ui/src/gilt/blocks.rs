//! The gilt HUD's blocks, built from the gilt painters: who the player is (top left), the
//! heading (top middle), the round map and the clock (top right), the quest followed under
//! it, and the menu down the left. A game places them on its HUD screen and feeds them data
//! paths; sizes are in logical px (1080 lines high), measured from Tobias's picture of 12-07.

use serde::Serialize;

use super::{
    GiltBar, GiltCast, GiltCompass, GiltDiamond, GiltGait, GiltMinimap, GiltPortrait, GiltRow,
    GiltSlot, GiltSmoke, GiltWide, bright, gold, gold_light, ivory, tan,
};
use crate::color::Color;
use crate::el::El;
use crate::style::{Align, Justify, Pick, Position};
use crate::text::BOOK_FONT;

/// Words in the gilt serif with a soft shadow.
pub fn words(text: &str, size: f32, color: Color) -> El {
    El::text(text)
        .text_style(|t| t.nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(BOOK_FONT).color(color))
        .pick_ignore()
}

fn painted<T: Serialize>(kind: &str, name: &str, component: &T) -> El {
    El::new()
        .paint(kind)
        .attach(name, component)
        .with_style(|s| s.pick(Pick::Ignore))
}

/// A band of smoke at `[left, top, width, height]` of its parent.
fn smoke_at(at: [f32; 4], fade: i8, alpha: f32, rule: u8) -> El {
    painted(
        "gilt_smoke",
        "GiltSmoke",
        &GiltSmoke::new(fade, alpha, rule),
    )
    .with_style(move |s| {
        s.position(Position::Absolute)
            .left(at[0])
            .top(at[1])
            .size(at[2], at[3])
    })
}

/// A gilt picture of `size` px, drawn as it is.
pub fn picture(icon: &str, size: f32) -> El {
    painted(
        "gilt_diamond",
        "GiltDiamond",
        &GiltDiamond {
            icon: icon.into(),
            lit: true,
            tint: Some(Color::WHITE),
        },
    )
    .with_style(move |s| s.size(size, size))
}

/// A status of `size` px: a gilt picture, dim until a game lights it
/// ([`GiltDiamond::lit`]).
pub fn status(icon: &str, size: f32) -> El {
    painted(
        "gilt_diamond",
        "GiltDiamond",
        &GiltDiamond {
            icon: icon.into(),
            ..Default::default()
        },
    )
    .with_style(move |s| s.size(size, size))
}

/// One vital: the data paths of its value and its most, its fill dark to lit.
#[derive(Debug, Clone, Copy)]
pub struct Vital<'a> {
    pub bind: &'a str,
    pub max: &'a str,
    pub dark: u32,
    pub lit: u32,
}

/// What [`vitals`] shows.
#[derive(Debug, Clone)]
pub struct Vitals<'a> {
    /// The block's id.
    pub id: &'a str,
    /// The portrait (`portrait:hood`, or a data path in braces).
    pub portrait: &'a str,
    /// The level's and the name's words (`Lv. {rpg.level}`, `{rpg.name}`).
    pub level: &'a str,
    pub name: &'a str,
    /// Words after the name in italic (a worn title, `{rpg.epithet}`), or empty.
    pub epithet: &'a str,
    /// Health, magic, stamina.
    pub bars: [Vital<'a>; 3],
    /// The statuses under the bars: (id, gilt picture). A game lights them
    /// ([`GiltDiamond::lit`]).
    pub statuses: &'a [(&'a str, &'a str)],
}

/// Top left: the portrait in its frame, the level and the name, three bars that close on
/// the frame's corner, the statuses under them, all on smoke.
pub fn vitals(v: &Vitals) -> El {
    // The frame's right corner is at (228, 118): the first bar leans back over it, the two
    // under it lean the other way.
    const BARS: [(f32, f32, f32); 3] = [
        (88.0, 353.0, -1.0),
        (121.0, 330.0, 1.0),
        (154.0, 308.0, 1.0),
    ];
    let mut root = El::new()
        .id(v.id)
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .top(0.0)
                .size(660.0, 250.0)
                .pick(Pick::Ignore)
        })
        .child(smoke_at([96.0, 6.0, 650.0, 244.0], 1, 0.80, 0))
        .child(smoke_at([214.0, 84.0, 330.0, 2.0], 1, 0.0, 1));
    for (bar, (top, width, slant)) in v.bars.iter().zip(BARS) {
        root = root.child(
            painted(
                "gilt_bar",
                "GiltBar",
                &GiltBar::bound(bar.bind, bar.max, bar.dark, bar.lit).slant(slant),
            )
            .with_style(move |s| {
                s.position(Position::Absolute)
                    .left(206.0)
                    .top(top)
                    .size(width, 27.0)
            }),
        );
    }
    let statuses = v.statuses.iter().fold(
        El::new().class("row").with_style(|s| {
            s.position(Position::Absolute)
                .left(216.0)
                .top(194.0)
                .gap(15.0)
                .pick(Pick::Ignore)
        }),
        |row, (id, icon)| row.child(status(icon, 40.0).id(*id)),
    );
    root.child(
        El::new()
            .class("row")
            .with_style(|s| {
                s.position(Position::Absolute)
                    .left(218.0)
                    .top(47.0)
                    .gap(15.0)
                    .align_items(Align::End)
                    .pick(Pick::Ignore)
            })
            .child(words(v.level, 27.0, bright()))
            .child(words(v.name, 27.0, bright()))
            .child(if v.epithet.is_empty() {
                El::new()
            } else {
                El::text(v.epithet)
                    .text_style(|t| t.nowrap().italic().shadow())
                    .with_style(|s| {
                        s.font_size(21.0)
                            .font_family(BOOK_FONT)
                            .color(gold_light())
                            .margin([0.0, 0.0, 2.0, 0.0])
                    })
                    .pick_ignore()
            }),
    )
    .child(statuses)
    .child(
        painted(
            "gilt_portrait",
            "GiltPortrait",
            &GiltPortrait {
                picture: v.portrait.into(),
            },
        )
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(6.0)
                .top(0.0)
                .size(236.0, 236.0)
        }),
    )
}

/// Under the vitals while riding: the horseshoe, the horse's name and gait in words, its
/// wind as a pale bar and the gait as four diamonds (`prefix.name`, `prefix.gait_word`,
/// `prefix.wind` of `prefix.wind_max`, `prefix.gait` 0..4, `prefix.blown` 0/1). A game shows
/// and hides it by `id`'s opacity.
pub fn mount(id: &str, prefix: &str) -> El {
    let name = format!("{{{prefix}.name}}");
    let gait_word = format!("{{{prefix}.gait_word}}");
    let bar = GiltBar {
        numbers: false,
        ..GiltBar::bound(
            &format!("{prefix}.wind"),
            &format!("{prefix}.wind_max"),
            0x4a4436,
            0xc9bf9f,
        )
        .slant(1.0)
    };
    let gait = GiltGait {
        bind: format!("{prefix}.gait"),
        blown: format!("{prefix}.blown"),
    };
    El::new()
        .id(id)
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .top(238.0)
                .size(640.0, 72.0)
                .pick(Pick::Ignore)
        })
        .child(smoke_at([40.0, -44.0, 600.0, 150.0], 1, 0.5, 0))
        .child(
            painted(
                "gilt_diamond",
                "GiltDiamond",
                &GiltDiamond {
                    icon: "gilt_status_mount".into(),
                    lit: true,
                    tint: None,
                },
            )
            .id(format!("{id}_shoe"))
            .with_style(|s| s.size(44.0, 44.0))
            .with_style(|s| s.position(Position::Absolute).left(214.0).top(12.0)),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(272.0)
                        .top(4.0)
                        .gap(12.0)
                        .align_items(Align::End)
                        .pick(Pick::Ignore)
                })
                .child(words(&name, 23.0, bright()))
                .child(
                    El::text(&gait_word)
                        .text_style(|t| t.nowrap().italic().shadow())
                        .with_style(|s| s.font_size(19.0).font_family(BOOK_FONT).color(tan()))
                        .pick_ignore(),
                ),
        )
        .child(painted("gilt_bar", "GiltBar", &bar).with_style(|s| {
            s.position(Position::Absolute)
                .left(266.0)
                .top(40.0)
                .size(236.0, 18.0)
        }))
        .child(painted("gilt_gait", "GiltGait", &gait).with_style(|s| {
            s.position(Position::Absolute)
                .left(514.0)
                .top(38.0)
                .size(92.0, 22.0)
        }))
}

/// A screen's head, centred: the kicker in spaced gold capitals, the name in the title face,
/// the flourish, and a note in italic under it (empty: none).
pub fn crest(kicker: &str, name: &str, size: f32, note: &str) -> El {
    let mut col = El::new()
        .class("col")
        .with_style(|s| s.align_items(Align::Center).gap(0.0).pick(Pick::Ignore));
    if !kicker.is_empty() {
        col = col.child(
            El::text(kicker.to_uppercase())
                .text_style(|t| t.nowrap().caps(0.32).shadow())
                .with_style(|s| {
                    s.font_size(14.0)
                        .font_family(BOOK_FONT)
                        .color(gold_light())
                        .margin([0.0, 0.0, 2.0, 0.0])
                })
                .pick_ignore(),
        );
    }
    col = col
        .child(
            El::text(name)
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(move |s| {
                    s.font_size(size)
                        .font_family(crate::text::TITLE_FONT)
                        .color(Color::hex(0xf2e2b6))
                })
                .pick_ignore(),
        )
        .child(
            El::icon("gilt_flourish")
                .with_style(move |s| s.size(size * 6.0, size * 0.75))
                .pick_ignore(),
        );
    if !note.is_empty() {
        col = col.child(
            El::text(note)
                .text_style(|t| t.italic().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(18.0)
                        .font_family(BOOK_FONT)
                        .color(tan())
                        .margin([2.0, 0.0, 0.0, 0.0])
                })
                .pick_ignore(),
        );
    }
    col
}

/// A small gold diamond mark: lit (worn, chosen), plain (had), or dim (not yet).
pub fn mark(state: u8, size: f32) -> El {
    painted(
        "gilt_diamond",
        "GiltDiamond",
        &GiltDiamond {
            icon: String::new(),
            lit: state >= 2,
            tint: None,
        },
    )
    .with_style(move |s| {
        s.size(size, size)
            .opacity(if state == 0 { 0.4 } else { 1.0 })
    })
}

/// What [`moment`] shows.
#[derive(Debug, Clone, Default)]
pub struct Moment<'a> {
    /// The small gold word above (`A name the world gives you`).
    pub kicker: &'a str,
    /// The name across the screen.
    pub name: &'a str,
    /// The name's colour (`None`: pale gold).
    pub name_color: Option<Color>,
    /// A change: the old value struck through in its colour, a diamond, the new one.
    pub struck: Option<(&'a str, &'a str, Color)>,
    /// Lines under it: the first plain and bright, the rest in italic.
    pub lines: &'a [String],
    /// A faint line at the foot.
    pub foot: &'a str,
}

/// A moment across the top of the screen (a title earned, a breakthrough, an Awakening): a
/// wide band of smoke, the kicker in spaced gold capitals, the name in the title face, the
/// flourish, an old value struck through to the new, the lines in the book face.
pub fn moment(m: &Moment) -> El {
    let mut col = El::new()
        .class("col")
        .with_style(|s| {
            s.width(1100.0)
                .align_items(Align::Center)
                .gap(0.0)
                .padding([30.0, 0.0, 34.0, 0.0])
                .pick(Pick::Ignore)
        })
        .child(
            painted("gilt_smoke", "GiltSmoke", &GiltSmoke::new(0, 0.78, 0)).with_style(|s| {
                s.position(Position::Absolute)
                    .left(-90.0)
                    .right(-90.0)
                    .top(-40.0)
                    .bottom(-40.0)
            }),
        )
        .child(
            El::text(m.kicker.to_uppercase())
                .text_style(|t| t.nowrap().caps(0.32).shadow())
                .with_style(|s| {
                    s.font_size(16.0)
                        .font_family(BOOK_FONT)
                        .color(gold_light())
                        .margin([0.0, 0.0, 4.0, 0.0])
                })
                .pick_ignore(),
        );
    let name_color = m.name_color.unwrap_or(Color::hex(0xf2e2b6));
    col = col
        .child(
            El::text(m.name)
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(move |s| {
                    s.font_size(70.0)
                        .font_family(crate::text::TITLE_FONT)
                        .color(name_color)
                })
                .pick_ignore(),
        )
        .child(
            El::icon("gilt_flourish")
                .with_style(|s| s.size(440.0, 55.0).margin([0.0, 0.0, 6.0, 0.0]))
                .pick_ignore(),
        );
    if let Some((was, now, c)) = m.struck {
        let old = El::new()
            .with_style(|s| s.pick(Pick::Ignore))
            .child(
                El::text(was)
                    .text_style(|t| t.bold().nowrap().shadow())
                    .with_style(|s| {
                        s.font_size(42.0)
                            .font_family(crate::text::TITLE_FONT)
                            .color(tan().with_alpha(0.7))
                    })
                    .pick_ignore(),
            )
            .child(El::new().with_style(move |s| {
                s.position(Position::Absolute)
                    .left(-8.0)
                    .right(-8.0)
                    .top(27.0)
                    .height(3.0)
                    .background(c)
                    .pick(Pick::Ignore)
            }));
        col = col.child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(26.0)
                        .align_items(Align::Center)
                        .margin([0.0, 0.0, 8.0, 0.0])
                        .pick(Pick::Ignore)
                })
                .child(old)
                .child(
                    painted(
                        "gilt_diamond",
                        "GiltDiamond",
                        &GiltDiamond {
                            icon: String::new(),
                            lit: true,
                            tint: None,
                        },
                    )
                    .with_style(|s| s.size(20.0, 20.0)),
                )
                .child(
                    El::text(now)
                        .text_style(|t| t.bold().nowrap().shadow())
                        .with_style(move |s| {
                            s.font_size(54.0)
                                .font_family(crate::text::TITLE_FONT)
                                .color(c.lerp(Color::WHITE, 0.25))
                        })
                        .pick_ignore(),
                ),
        );
    }
    for (i, l) in m.lines.iter().enumerate() {
        let first = i == 0;
        col = col.child(
            El::text(l.clone())
                .text_style(move |t| {
                    let t = t.center().shadow();
                    if first { t } else { t.italic() }
                })
                .with_style(move |s| {
                    s.font_size(if first { 23.0 } else { 19.0 })
                        .font_family(BOOK_FONT)
                        .color(if first { bright() } else { tan() })
                        .max_width(1000.0)
                        .margin([if first { 2.0 } else { 6.0 }, 0.0, 0.0, 0.0])
                })
                .pick_ignore(),
        );
    }
    if !m.foot.is_empty() {
        col = col.child(
            El::text(m.foot)
                .text_style(|t| t.italic().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(16.0)
                        .font_family(BOOK_FONT)
                        .color(tan().with_alpha(0.75))
                        .margin([12.0, 0.0, 0.0, 0.0])
                })
                .pick_ignore(),
        );
    }
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .justify(Justify::Start)
                .align_items(Align::Center)
                .padding([200.0, 0.0, 0.0, 0.0])
                .pick(Pick::Ignore)
        })
        .child(col)
}

/// Top middle: the heading as a gold line on smoke (`id` on the painted element).
pub fn compass(id: &str) -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(0.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            painted("gilt_compass", "GiltCompass", &GiltCompass::default())
                .id(id)
                .with_style(|s| s.size(720.0, 128.0)),
        )
}

/// Top right: the round map under its ring, the clock on a band over its shoulder with the
/// sun or the moon (`sky_id`: its icon, [`picture`]'s `GiltDiamond`), the place under it.
pub fn map_block(id: &str, map_id: &str, sky_id: &str, time: &str, place: &str) -> El {
    El::new()
        .id(id)
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(0.0)
                .top(0.0)
                .size(400.0, 320.0)
                .pick(Pick::Ignore)
        })
        .child(
            painted("gilt_minimap", "GiltMinimap", &GiltMinimap::default())
                .id(map_id)
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(36.0)
                        .top(34.0)
                        .size(258.0, 258.0)
                }),
        )
        .child(smoke_at([210.0, 10.0, 250.0, 58.0], -1, 0.86, 0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(24.0)
                        .top(18.0)
                        .height(42.0)
                        .gap(11.0)
                        .align_items(Align::Center)
                        .pick(Pick::Ignore)
                })
                .child(picture("gilt_sun", 30.0).id(sky_id))
                .child(
                    El::text(time)
                        .text_style(|t| t.nowrap().shadow().tabular())
                        .with_style(|s| s.font_size(23.0).font_family(BOOK_FONT).color(bright()))
                        .pick_ignore(),
                ),
        )
        .child(
            El::new()
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(36.0)
                        .top(290.0)
                        .width(258.0)
                        .row()
                        .justify(Justify::Center)
                        .pick(Pick::Ignore)
                })
                .child(
                    El::new()
                        .with_style(|s| s.padding([1.0, 22.0, 3.0, 22.0]).pick(Pick::Ignore))
                        .child(
                            painted("gilt_smoke", "GiltSmoke", &GiltSmoke::new(0, 0.55, 0))
                                .with_style(|s| {
                                    s.position(Position::Absolute)
                                        .left(0.0)
                                        .right(0.0)
                                        .top(0.0)
                                        .bottom(0.0)
                                }),
                        )
                        .child(words(place, 16.0, ivory())),
                ),
        )
}

/// The quest followed, under the map: its diamond and title in gold on a band with a rule
/// under it, what to do next after a ring, how far after a small diamond (`dist_id`: that
/// line). Starts unseen; a game fades it in (`opacity`) while a quest is followed.
pub fn quest(id: &str, dist_id: &str, title: &str, step: &str, dist: &str) -> El {
    let line = |bullet: &str, text: El| {
        El::new()
            .class("row")
            .with_style(|s| {
                s.gap(13.0)
                    .align_items(Align::Center)
                    .padding([0.0, 0.0, 0.0, 44.0])
                    .pick(Pick::Ignore)
            })
            .child(picture(bullet, 17.0))
            .child(text)
    };
    El::new()
        .id(id)
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(0.0)
                .top(322.0)
                .width(392.0)
                .gap(9.0)
                .padding([0.0, 0.0, 12.0, 0.0])
                .opacity(0.0)
                .transition(0.3)
                .pick(Pick::Ignore)
        })
        .child(
            painted("gilt_smoke", "GiltSmoke", &GiltSmoke::new(-1, 0.70, 0)).with_style(|s| {
                s.position(Position::Absolute)
                    .left(-120.0)
                    .right(-80.0)
                    .top(-8.0)
                    .bottom(-6.0)
            }),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.height(50.0)
                        .gap(9.0)
                        .align_items(Align::Center)
                        .padding([0.0, 16.0, 0.0, 4.0])
                        .pick(Pick::Ignore)
                })
                .child(
                    painted("gilt_smoke", "GiltSmoke", &GiltSmoke::new(-1, 0.62, 2)).with_style(
                        |s| {
                            s.position(Position::Absolute)
                                .left(-90.0)
                                .right(-80.0)
                                .top(0.0)
                                .bottom(0.0)
                        },
                    ),
                )
                .child(picture("gilt_quest", 46.0))
                .child(
                    El::text(title)
                        .text_style(|t| t.shadow().nowrap())
                        .with_style(|s| {
                            s.font_size(24.0).font_family(BOOK_FONT).color(gold_light())
                        })
                        .pick_ignore(),
                ),
        )
        .child(line(
            "gilt_bullet_ring",
            El::text(step)
                .text_style(|t| t.shadow())
                .with_style(|s| {
                    s.font_size(19.5)
                        .font_family(BOOK_FONT)
                        .color(bright())
                        .max_width(306.0)
                })
                .pick_ignore(),
        ))
        .child(line("gilt_bullet_diamond", words(dist, 19.5, gold_light())).id(dist_id))
}

/// The menu's rows down the left: (id, gilt picture, word, action). `group_at` starts a new
/// group (a plain rule over that row); the first row starts selected. A game keeps one row
/// selected (the one under the pointer or the keys).
pub fn menu(id: &str, rows: &[(&str, &str, &str, &str)], group_at: usize) -> El {
    rows.iter().enumerate().fold(
        El::new().id(id).class("col").with_style(|s| {
            s.position(Position::Absolute)
                .left(23.0)
                .top(342.25)
                .gap(0.0)
        }),
        |col, (i, (id, icon, word, action))| {
            col.child(
                El::new()
                    .id(*id)
                    .on_click(*action)
                    .selected(i == 0)
                    .with_style(|s| s.size(304.0, 61.5))
                    .paint("gilt_row")
                    .attach(
                        "GiltRow",
                        &GiltRow {
                            icon: (*icon).into(),
                            word: (*word).into(),
                            rule: match i {
                                0 => 0,
                                i if i == group_at => 2,
                                _ => 1,
                            },
                        },
                    ),
            )
        },
    )
}

/// The dark the menu stands on: smoke down the left edge under the vitals, and a panel
/// behind the rows.
pub fn menu_ground(rows: usize) -> El {
    let h = rows as f32 * 61.5 + 34.0;
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .top(0.0)
                .bottom(0.0)
                .width(620.0)
                .pick(Pick::Ignore)
        })
        .child(
            painted("gilt_smoke", "GiltSmoke", &GiltSmoke::new(1, 0.66, 0)).with_style(|s| {
                s.position(Position::Absolute)
                    .left(-90.0)
                    .top(262.0)
                    .bottom(-120.0)
                    .width(700.0)
            }),
        )
        .child(smoke_at([-60.0, 325.0, 520.0, h], 1, 0.55, 0))
}

/// Bottom middle: a spell or ability bar of `slots` gilt slots (keys 1-8), each reading the
/// data under `{bind_prefix}.N` ([`GiltSlot`]: icon, key, cooldown, total, flash, short,
/// held; `{bind_prefix}.count` hides the slots past it), on a band of smoke with a gold rule,
/// and the name of the spell just cast over it ([`GiltCast`]: `{bind_prefix}.N.name`).
pub fn hotbar(id: &str, bind_prefix: &str, slots: usize) -> El {
    // A slot's square is 72 px; its painted rect keeps 10 px round it and 16 px under it
    // for the key.
    const SLOT: f32 = 92.0;
    let row = (0..slots).fold(
        El::new()
            .class("row")
            .with_style(|s| s.gap(0.0).pick(Pick::Ignore)),
        |row, i| {
            row.child(
                painted(
                    "gilt_slot",
                    "GiltSlot",
                    &GiltSlot {
                        bind: format!("{bind_prefix}.{i}"),
                    },
                )
                .id(format!("{id}:{i}"))
                .with_style(|s| s.size(SLOT, SLOT + 16.0)),
            )
        },
    );
    let w = SLOT * slots as f32;
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .bottom(14.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id(id)
                .class("col")
                .with_style(move |s| {
                    s.size(w, 160.0)
                        .gap(0.0)
                        .align_items(Align::Center)
                        .pick(Pick::Ignore)
                })
                .child(smoke_at([-120.0, 58.0, w + 240.0, 104.0], 0, 0.62, 0))
                .child(
                    painted(
                        "gilt_cast",
                        "GiltCast",
                        &GiltCast {
                            bind: bind_prefix.into(),
                            slots: slots as u32,
                        },
                    )
                    .with_style(move |s| s.size(w, 52.0)),
                )
                .child(row),
        )
}

/// A long gilt bar of `width` x `height` px bound to `{prefix}.health` / `{prefix}.max`.
fn wide(prefix: &str, width: f32, height: f32, numbers: bool) -> El {
    painted(
        "gilt_wide",
        "GiltWide",
        &GiltWide {
            bind: format!("{prefix}.health"),
            max: format!("{prefix}.max"),
            numbers,
            ..Default::default()
        },
    )
    .with_style(move |s| s.size(width + 28.0, height + 8.0))
}

/// Under the compass: the foe in hand, its level in tan and its name in gold serif over a
/// slim health bar, on smoke. Reads `{prefix}.name`, `.level`, `.health`, `.max`. Starts
/// unseen; a game fades it in (`opacity`) while there is a foe to show.
pub fn foe_frame(id: &str, prefix: &str) -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(132.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id(id)
                .class("col")
                .with_style(|s| {
                    s.gap(2.0)
                        .align_items(Align::Center)
                        .opacity(0.0)
                        .transition(0.25)
                        .pick(Pick::Ignore)
                })
                .child(smoke_at([-80.0, -6.0, 568.0, 82.0], 0, 0.62, 0))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(12.0).align_items(Align::End).pick(Pick::Ignore))
                        .child(words(&format!("Lv. {{{prefix}.level}}"), 19.0, tan()))
                        .child(words(&format!("{{{prefix}.name}}"), 25.0, gold_light())),
                )
                .child(wide(prefix, 380.0, 13.0, false)),
        )
}

/// Across the top under the compass: a boss's name in the display serif's capitals between
/// two gold rules, its level, and a long health bar with "now / most". Reads
/// `{prefix}.name`, `.level`, `.health`, `.max`; starts unseen.
pub fn boss_bar(id: &str, prefix: &str) -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(128.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id(id)
                .class("col")
                .with_style(|s| {
                    s.gap(4.0)
                        .align_items(Align::Center)
                        .opacity(0.0)
                        .transition(0.4)
                        .pick(Pick::Ignore)
                })
                .child(smoke_at([-140.0, -10.0, 1168.0, 122.0], 0, 0.70, 0))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(16.0).align_items(Align::Center).pick(Pick::Ignore))
                        .child(rule_piece(-1))
                        .child(
                            El::text(format!("{{{prefix}.name}}"))
                                .text_style(|t| t.nowrap().shadow())
                                .with_style(|s| {
                                    s.font_size(32.0)
                                        .font_family(crate::text::TITLE_FONT)
                                        .font_weight(700)
                                        .color(gold_light())
                                })
                                .pick_ignore(),
                        )
                        .child(rule_piece(1)),
                )
                .child(wide(prefix, 860.0, 20.0, true))
                .child(words(&format!("Lv. {{{prefix}.level}}"), 18.0, ivory())),
        )
}

/// A short gold rule beside a title, fading away from it (`toward` -1: the title is on its
/// right).
fn rule_piece(toward: i8) -> El {
    painted("gilt_smoke", "GiltSmoke", &GiltSmoke::new(toward, 0.0, 1))
        .with_style(|s| s.size(180.0, 2.0))
}

/// What the title screen's Continue picks up, shown under the menu.
#[derive(Debug, Clone, Default)]
pub struct Resume {
    /// Who and how far ("Wren, level 3").
    pub who: String,
    /// Where and when ("Day 4, 7:30 at Ostrow farm").
    pub at: String,
    /// Time played ("2 h 14 min").
    pub played: String,
    /// The save's picture file, if it has one.
    pub picture: String,
}

/// A game's title screen in gilt: smoke down the left, a line of spaced gold capitals over
/// the game's name in inscriptional capitals, the gold flourish, the menu rows ((id, gilt
/// picture, word, action), the first lit) and the save Continue picks up; `note` sits small
/// at the foot. The game lights one row at a time with [`light_rows`].
pub fn title(
    kicker: &str,
    name: &str,
    note: &str,
    rows: &[(&str, &str, &str, &str)],
    resume: Option<&Resume>,
) -> El {
    let ground = El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .top(0.0)
                .bottom(0.0)
                .width(1100.0)
                .pick(Pick::Ignore)
        })
        .child(El::new().with_style(|s| {
            s.fill_parent()
                .background(crate::style::Fill::Linear {
                    from: Color::hex(0x050403).with_alpha(0.93),
                    to: Color::hex(0x050403).with_alpha(0.0),
                    angle_deg: 0.0,
                })
                .pick(Pick::Ignore)
        }))
        .child(smoke_at([-160.0, -80.0, 1020.0, 1240.0], 1, 0.6, 0));
    let crest = El::new()
        .class("col")
        .with_style(|s| s.align_items(Align::Center).gap(0.0).width(640.0))
        .child(
            El::text(kicker.to_uppercase())
                .text_style(|t| t.nowrap().caps(0.32).shadow())
                .with_style(|s| {
                    s.font_size(15.0)
                        .font_family(BOOK_FONT)
                        .color(gold_light())
                        .margin([0.0, 0.0, 6.0, 0.0])
                })
                .pick_ignore(),
        )
        .child(
            El::text(name)
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(104.0)
                        .font_family(crate::text::TITLE_FONT)
                        .color(Color::hex(0xf2e2b6))
                })
                .pick_ignore(),
        )
        .child(
            El::icon("gilt_flourish")
                .with_style(|s| s.size(480.0, 60.0).margin([2.0, 0.0, 0.0, 0.0]))
                .pick_ignore(),
        );
    let menu = rows.iter().enumerate().fold(
        El::new()
            .class("col")
            .with_style(|s| s.gap(0.0).margin([34.0, 0.0, 0.0, 0.0])),
        |col, (i, (id, icon, word, action))| {
            col.child(
                El::new()
                    .id(*id)
                    .on_click(*action)
                    .focusable(true)
                    .selected(i == 0)
                    .with_style(|s| s.size(340.0, 61.5))
                    .paint("gilt_row")
                    .attach(
                        "GiltRow",
                        &GiltRow {
                            icon: (*icon).into(),
                            word: (*word).into(),
                            rule: if i == 0 { 0 } else { 1 },
                        },
                    ),
            )
        },
    );
    let mut column = El::new()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(110.0)
                .top(0.0)
                .bottom(0.0)
                .width(640.0)
                .justify(Justify::Center)
                .align_items(Align::Center)
        })
        .child(crest)
        .child(menu);
    if let Some(r) = resume {
        column = column.child(
            El::new()
                .class("col")
                .with_style(|s| {
                    s.align_items(Align::Center)
                        .gap(3.0)
                        .margin([26.0, 0.0, 0.0, 0.0])
                })
                .child(if r.picture.is_empty() {
                    El::new()
                } else {
                    El::new()
                        .paint("save_thumb")
                        .attach(
                            "SaveThumb",
                            &crate::saves::SaveThumb {
                                scene: "valley".into(),
                                seed: 0.0,
                                picture: r.picture.clone(),
                            },
                        )
                        .with_style(|s| {
                            s.size(256.0, 144.0)
                                .margin([0.0, 0.0, 8.0, 0.0])
                                .border(1.0, gold().with_alpha(0.7))
                                .pick(Pick::Ignore)
                        })
                })
                .child(
                    El::text("CONTINUE")
                        .text_style(|t| t.nowrap().caps(0.3).shadow())
                        .with_style(|s| {
                            s.font_size(12.0)
                                .font_family(BOOK_FONT)
                                .color(gold().with_alpha(0.9))
                        })
                        .pick_ignore(),
                )
                .child(words(&r.who, 19.0, ivory()))
                .child(words(&r.at, 16.0, tan()))
                .child(words(&r.played, 14.5, tan().with_alpha(0.8))),
        );
    }
    let foot = El::text(note)
        .text_style(|t| t.italic().shadow())
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(56.0)
                .bottom(34.0)
                .max_width(520.0)
                .font_size(14.0)
                .font_family(BOOK_FONT)
                .color(tan().with_alpha(0.7))
        })
        .pick_ignore();
    El::new()
        .with_style(|s| s.fill_parent().pick(Pick::Ignore))
        .child(ground)
        .child(column)
        .child(foot)
}

/// Lights one of a menu's gilt rows (by id, under `root`): the one with the keys, else the
/// one under the pointer, else the one lit last. Run it every frame the menu is open.
pub fn light_rows(
    world: &mut bevy_ecs::world::World,
    root: bevy_ecs::entity::Entity,
    ids: &[&str],
) {
    use crate::node::Interaction;
    let rows: Vec<(bevy_ecs::entity::Entity, Interaction)> = ids
        .iter()
        .filter_map(|id| {
            let e = crate::screens::find_in(world, root, id)?;
            Some((e, world.get::<Interaction>(e).copied()?))
        })
        .collect();
    let Some(&(want, _)) = rows
        .iter()
        .find(|(_, i)| i.focused)
        .or_else(|| rows.iter().find(|(_, i)| i.hovered))
    else {
        return;
    };
    for (e, i) in rows {
        let lit = e == want;
        if i.selected != lit
            && let Some(mut i) = world.get_mut::<Interaction>(e)
        {
            i.selected = lit;
        }
    }
}
