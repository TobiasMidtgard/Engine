//! Meridian: a modern, sleek, timeless look for role-playing games, made to sit in any city.
//!
//! Near-black smoked panels (warm, toward umber) with a soft blur and one deep shadow, ivory
//! type, gold hairline rules (the gilt filigree of [`crate::gilt`], Tobias's picture of
//! 12-07), fine corner ticks and a lozenge as the only ornament, inscriptional capitals
//! (Cinzel) for titles and labels, a book serif (Alegreya) for reading. No material, no
//! bevel, no metal: one quiet accent does the work, and the accent follows the place
//! ([`City`]: the Gilded Ascent's gold, Tessara's sea blue, the Second City's pewter...),
//! so the same screens feel at home from the desert to the ice.
//!
//! Builders keep the names of [`super::brass`]'s (`plate`, `parchment`, `divider`, `badge`,
//! `medallion`, `well`, `label`, `meter`, `switch`), so a game moves between the two by its
//! imports; the kit's own classes are `m_*` ([`install`]).

use std::sync::atomic::{AtomicU32, Ordering};

use crate::color::Color;
use crate::el::El;
use crate::style::{
    Align, Corners, Direction, Ease, Enter, Fill, Frame, Justify, Pick, Shadow, StylePatch,
};
use crate::text::{BOOK_FONT, TITLE_FONT};
use crate::theme::{ClassStyle, Palette, Theme};

/// The accent now (RGB), see [`set_accent`].
static ACCENT: AtomicU32 = AtomicU32::new(0xc9a86a);

/// Where the player is, for the accent: every city has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum City {
    /// The Gilded Ascent and the land round it (the Valley, the Tollands): old gold.
    GildedAscent,
    /// The Second City and the Grey Coast: pewter in sea fog.
    SecondCity,
    /// Tessara on the Sunward Coast: a warm sea blue.
    Tessara,
    /// Vantress on the Saltmire's delta: verdigris.
    Vantress,
    /// Keth Veyra in the Whitecrowns: glacier blue.
    KethVeyra,
    /// Arena City across the Black Steppe: red ochre.
    ArenaCity,
    /// Orath of the Pilgrim Hills, the glass city: rose glass.
    Orath,
    /// Oruvai in the Mirewood: lantern amber.
    Oruvai,
    /// Orravell under the great tree: moss.
    Orravell,
    /// Rillvault under the Hollow Downs: chalk and lamplight.
    Rillvault,
}

impl City {
    pub const ALL: [City; 10] = [
        City::GildedAscent,
        City::SecondCity,
        City::Tessara,
        City::Vantress,
        City::KethVeyra,
        City::ArenaCity,
        City::Orath,
        City::Oruvai,
        City::Orravell,
        City::Rillvault,
    ];

    pub fn name(self) -> &'static str {
        match self {
            City::GildedAscent => "The Gilded Ascent",
            City::SecondCity => "The Second City",
            City::Tessara => "Tessara",
            City::Vantress => "Vantress",
            City::KethVeyra => "Keth Veyra",
            City::ArenaCity => "Arena City",
            City::Orath => "Orath",
            City::Oruvai => "Oruvai",
            City::Orravell => "Orravell",
            City::Rillvault => "Rillvault",
        }
    }

    /// The city's accent: muted, light enough for hairlines and small capitals on black.
    pub fn accent(self) -> Color {
        Color::hex(match self {
            City::GildedAscent => 0xc9a86a,
            City::SecondCity => 0xa7b3bb,
            City::Tessara => 0x7fb3d1,
            City::Vantress => 0x74b39f,
            City::KethVeyra => 0xa9cfe6,
            City::ArenaCity => 0xcf8a5a,
            City::Orath => 0xd39ca6,
            City::Oruvai => 0xe0b15e,
            City::Orravell => 0x9fbb7c,
            City::Rillvault => 0xd8cdb4,
        })
    }

    /// The city a region belongs to (`the_valley`, `the-grey-coast`, `Sunward Coast`...).
    pub fn of_region(region: &str) -> City {
        let r = region.to_lowercase().replace(['-', '_'], " ");
        let has = |w: &str| r.contains(w);
        if has("grey coast") || has("second city") {
            City::SecondCity
        } else if has("sunward") || has("tessara") {
            City::Tessara
        } else if has("saltmire") || has("vantress") {
            City::Vantress
        } else if has("whitecrown") || has("veyra") {
            City::KethVeyra
        } else if has("steppe") || has("arena") {
            City::ArenaCity
        } else if has("pilgrim") || has("orath") {
            City::Orath
        } else if has("mirewood") || has("oruvai") {
            City::Oruvai
        } else if has("canopy") || has("orravell") {
            City::Orravell
        } else if has("hollow downs") || has("rillvault") {
            City::Rillvault
        } else {
            City::GildedAscent
        }
    }
}

/// Sets the accent the kit's colors and classes use from now on. Classes are baked when
/// installed: call [`retint`] to restyle a theme already installed.
pub fn set_accent(c: Color) {
    let [r, g, b, _] = c.to_srgb8();
    ACCENT.store(
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
        Ordering::Relaxed,
    );
}

/// [`set_accent`] and [`install`] again, for a new city.
pub fn retint(theme: &mut Theme, c: Color) {
    set_accent(c);
    install(theme);
}

/// The kit's colors. The names follow [`super::brass::Colors`]'s roles: `text` on the dark
/// panels, `ink` on the second surface ([`parchment`], here a lighter smoke), `accent` for
/// what brass was.
pub struct Colors;

impl Colors {
    pub fn panel_top() -> Color {
        Color::hexa(0x14100bec)
    }
    pub fn panel_bottom() -> Color {
        Color::hexa(0x090705f4)
    }
    /// Ivory.
    pub fn text() -> Color {
        Color::hex(0xefe7d6)
    }
    pub fn text_dim() -> Color {
        Color::hex(0xaaa397)
    }
    pub fn text_faint() -> Color {
        Color::hex(0x6f6a62)
    }
    /// The place's accent ([`set_accent`]).
    pub fn accent() -> Color {
        Color::hex(ACCENT.load(Ordering::Relaxed))
    }
    pub fn accent_light() -> Color {
        Self::accent().lerp(Color::hex(0xfff8ea), 0.45)
    }
    pub fn accent_dark() -> Color {
        Self::accent().lerp(Color::hex(0x0b0c0e), 0.45)
    }
    /// Hairlines: the filigree's gold at low alpha, whatever the city (its accent is for
    /// what is chosen, never the lines).
    pub fn line() -> Color {
        Color::hex(0xc9a86a).with_alpha(0.26)
    }
    pub fn line_strong() -> Color {
        Color::hex(0xc9a86a).with_alpha(0.55)
    }
    /// The second surface (cards, the side of a screen): smoke a shade lighter.
    pub fn paper_top() -> Color {
        Color::hexa(0x221d16f0)
    }
    pub fn paper_bottom() -> Color {
        Color::hexa(0x1a1611f0)
    }
    /// Text on the second surface.
    pub fn ink() -> Color {
        Self::text()
    }
    pub fn ink_dim() -> Color {
        Self::text_dim()
    }
    pub fn good() -> Color {
        Color::hex(0x93c48b)
    }
    pub fn bad() -> Color {
        Color::hex(0xe27c66)
    }
    pub fn warn() -> Color {
        Color::hex(0xe2b35c)
    }
    pub fn good_ink() -> Color {
        Self::good()
    }
    pub fn bad_ink() -> Color {
        Self::bad()
    }
    pub fn outline() -> Color {
        Color::hex(0x050506)
    }
}

fn s() -> StylePatch {
    StylePatch::default()
}

fn deep() -> Shadow {
    Shadow::new(Color::hexa(0x00000099), 44.0, 16.0)
}

/// A light veil for a row or a tile: the filigree's gold, never white (UI colours blend in
/// linear light, where even a faint white veil turns smoke grey).
fn warm(alpha: f32) -> Color {
    Color::hex(0xc9a86a).with_alpha(alpha)
}

/// One of the gilt frames (`assets/frames/gframe_*.svg`, drawn by `make_gilt.py`): `slice`
/// is its corner in the picture's units, `width` the corner on screen.
fn gframe(name: &str, slice: f32, width: f32, outset: f32, alpha: f32) -> Frame {
    Frame::new(name, slice, width)
        .outset(outset)
        .tint(Color::WHITE.with_alpha(alpha))
}

/// The big panel's frame: lines, brackets, a diamond and curls at each corner.
pub fn panel_frame() -> Frame {
    gframe("gframe_panel", 40.0, 30.0, 4.0, 1.0)
}

/// A chosen row's frame: gold top and foot thinning to the right, brackets on the left.
pub fn row_frame() -> Frame {
    gframe("gframe_row", 20.0, 16.0, 0.0, 1.0)
}

/// A quiet row's frame: one hairline at its foot, thinning at both ends.
pub fn rule_frame() -> Frame {
    gframe("gframe_rule", 20.0, 40.0, 0.0, 1.0)
}

/// Ivory and smoke, the accent for selection.
pub fn palette() -> Palette {
    let a = Colors::accent();
    Palette {
        panel_top: Colors::panel_top(),
        panel_bottom: Colors::panel_bottom(),
        line: Colors::line(),
        surface: Color::hexa(0x00000038),
        surface_hover: warm(0.07),
        well: Color::hexa(0x000000a0),
        text: Colors::text(),
        text_dim: Colors::text_dim(),
        text_faint: Colors::text_faint(),
        accent: a,
        accent_light: Colors::accent_light(),
        accent_dark: Colors::accent_dark(),
        // Notices and tracking in pale gold, beside the filigree (not a cold blue).
        info: Color::hex(0xd8c79e),
        good: Colors::good(),
        bad: Colors::bad(),
        warn: Colors::warn(),
        rarity: [
            Color::hex(0xb9b3a7),
            Color::hex(0x8fc08a),
            Color::hex(0x7fa9df),
            Color::hex(0xb48ad8),
            Color::hex(0xe2b35c),
        ],
    }
}

/// A big panel: smoke, a blur behind, a hairline, the accent's corner ticks.
fn panel() -> StylePatch {
    s().background(Fill::vertical(Colors::panel_top(), Colors::panel_bottom()))
        .material(crate::style::Material::default())
        .bevel(crate::style::Bevel::default())
        .corner_shape(crate::style::CornerShape::Round)
        .backdrop_blur(14.0)
        .radius(Corners::all(2.0))
        .border(1.0, Color::TRANSPARENT)
        .shadow(deep())
        .shadow2(Shadow::new(Color::hexa(0x00000000), 0.0, 0.0))
        // Gilt lines round it, and at each corner a bracket, a diamond, curls and a sparkle
        // in the filigree's gold, whatever the city: the accent is for what is chosen.
        .frame(panel_frame())
        .color(Colors::text())
}

/// Clears what another kit put on a small element (bevels, metal, frames, chamfers).
fn plain() -> StylePatch {
    s().material(crate::style::Material::default())
        .bevel(crate::style::Bevel::default())
        .corner_shape(crate::style::CornerShape::Round)
        .frame(Frame::default())
        .sheen(0.0)
        .shadow(Shadow::new(Color::hexa(0x00000000), 0.0, 0.0))
        .shadow2(Shadow::new(Color::hexa(0x00000000), 0.0, 0.0))
        .inset_shadow(Shadow::new(Color::hexa(0x00000000), 0.0, 0.0))
}

/// A selected row: the accent washing in from the left, a hairline in the accent.
fn selected_row() -> StylePatch {
    s().background(Fill::Linear {
        // Umber lit from the bracketed left, darkening to the right (a gold veil at any
        // alpha blends to a pale tan slab in linear light).
        from: Color::hexa(0x35270fec),
        to: Color::hexa(0x080604c0),
        angle_deg: 0.0,
    })
    .border_color(Color::TRANSPARENT)
    // No glow: the base theme's accent glow showed through the smoke as a pale tan slab.
    .shadow(Shadow::new(Color::hexa(0x00000000), 0.0, 0.0))
    .frame(row_frame())
    .color(Colors::text())
}

/// The built-in screens' classes in Meridian. Kept apart from the kit's own classes, which
/// [`install`] adds on top.
pub fn restyled() -> Theme {
    let mut t = Theme::from_palette(palette());
    let mut patch = |name: &str, f: &dyn Fn(&mut ClassStyle)| {
        let c = t.classes.entry(name.to_string()).or_default();
        f(c);
    };
    for name in ["panel", "glass"] {
        patch(name, &|c| c.base.merge(&panel()));
    }
    patch("dialogue_box", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Color::TRANSPARENT)
                    .backdrop_blur(0.0)
                    .radius(Corners::all(0.0))
                    .border(1.0, Color::TRANSPARENT)
                    .frame(gframe("gframe_band", 44.0, 40.0, 4.0, 1.0))
                    .color(Colors::text()),
            ),
        )
    });
    // A conversation's answers (used without `list_item` in gilt): no rule under each one,
    // only the chosen one boxed like the menu's chosen row.
    patch("choice", &|c| {
        c.base.merge(
            &s().row()
                .align_items(Align::Center)
                .gap(14.0)
                .padding([8.0, 18.0, 8.0, 14.0])
                .radius(Corners::all(0.0))
                .border(1.0, Color::TRANSPARENT)
                .background(Color::TRANSPARENT)
                .color(Colors::text_dim())
                .transition(0.12),
        );
        c.hover.merge(
            &s().background(Fill::Linear {
                from: Color::hexa(0x2c200ee6),
                to: Color::hexa(0x00000000),
                angle_deg: 0.0,
            })
            .frame(row_frame().tint(Color::WHITE.with_alpha(0.6)))
            .color(Colors::text()),
        );
        c.focused.merge(&selected_row());
        c.selected.merge(&selected_row());
    });
    patch("hud_panel", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Fill::vertical(
                    Color::hexa(0x0f0c09b0),
                    Color::hexa(0x090705c8),
                ))
                .backdrop_blur(10.0)
                .radius(Corners::all(2.0))
                .border(1.0, Colors::line().with_alpha(0.08)),
            ),
        )
    });
    for name in ["card", "list_item", "menu_item", "setting_row"] {
        patch(name, &|c| {
            c.base.merge(
                &plain().merged(
                    &s().background(Color::hexa(0x0000002e))
                        .radius(Corners::all(0.0))
                        .border(1.0, Color::TRANSPARENT)
                        .frame(rule_frame())
                        .transition(0.14),
                ),
            );
            c.hover.merge(
                &s().background(Fill::Linear {
                    // Deep umber, not a gold veil: gold at any alpha blends pale.
                    from: Color::hexa(0x2c200ee6),
                    to: Color::hexa(0x0000002e),
                    angle_deg: 0.0,
                })
                .frame(row_frame().tint(Color::WHITE.with_alpha(0.6))),
            );
            c.focused.merge(&selected_row());
            c.selected.merge(&selected_row());
        });
    }
    patch("slot", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Fill::Radial {
                    inner: Color::hexa(0x1a140d90),
                    outer: Color::hexa(0x030202b0),
                })
                .radius(Corners::all(0.0))
                .border(1.0, Color::TRANSPARENT)
                .inset_shadow(Shadow::new(Color::hexa(0x000000a0), 10.0, 0.0))
                .frame(gframe("gframe_slot", 14.0, 12.0, 0.0, 0.7)),
            ),
        );
        c.hover
            .merge(&s().frame(gframe("gframe_slot", 14.0, 12.0, 0.0, 1.0)));
        c.selected.merge(
            &s().background(Fill::Radial {
                inner: Colors::accent().with_alpha(0.22),
                outer: Color::hexa(0x030202b0),
            })
            .frame(gframe("gframe_slot", 14.0, 14.0, 1.0, 1.0)),
        );
    });
    patch("button", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Fill::vertical(
                    Color::hexa(0x1a140de4),
                    Color::hexa(0x0a0806ec),
                ))
                .radius(Corners::all(0.0))
                .border(1.0, Color::TRANSPARENT)
                .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 0.8))
                .font_family(TITLE_FONT)
                .font_weight(700)
                .color(Colors::text())
                .transition(0.14),
            ),
        );
        c.hover.merge(
            &s().background(Fill::vertical(
                Color::hexa(0x5e4721ec),
                Color::hexa(0x1a130af0),
            ))
            .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 1.0))
            .color(Color::hex(0xfff8ea)),
        );
    });
    // The main button: dark gold under the button's frame at full strength, ivory words.
    patch("primary", &|c| {
        c.base.merge(
            &plain().merged(
                // Opaque: a gold veil this light blends pale in linear light.
                &s().background(Fill::vertical(
                    Color::hexa(0x6a5024f4),
                    Color::hexa(0x261b0cf8),
                ))
                .radius(Corners::all(0.0))
                .border(1.0, Color::TRANSPARENT)
                .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 1.0))
                .color(Color::hex(0xfff8ea)),
            ),
        );
        c.hover.merge(&s().background(Fill::vertical(
            Color::hexa(0x8a6a30f6),
            Color::hexa(0x342512f8),
        )));
    });
    // A row of tabs: no box, a hairline under it.
    patch("tab_bar", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Color::TRANSPARENT)
                    .border(1.0, Color::TRANSPARENT)
                    .radius(Corners::all(0.0))
                    .frame(rule_frame()),
            ),
        )
    });
    patch("ghost", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Color::hexa(0x00000000))
                    .border(1.0, Colors::line().with_alpha(0.16)),
            ),
        )
    });
    patch("danger", &|c| {
        c.base
            .merge(&s().border_color(Colors::bad().with_alpha(0.7)))
    });
    patch("tab", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Color::hexa(0x00000000))
                    .radius(Corners::all(0.0))
                    .border(1.0, Color::hexa(0x00000000))
                    .font_family(TITLE_FONT)
                    .font_weight(700)
                    .color(Colors::text_dim()),
            ),
        );
        c.hover.merge(&s().color(Colors::text()));
        c.selected.merge(
            &s().background(Fill::vertical(
                Color::hexa(0x00000000),
                Color::hexa(0x35270fd8),
            ))
            .border_color(Color::TRANSPARENT)
            .frame(gframe("gframe_tab", 16.0, 14.0, 0.0, 1.0))
            .color(Colors::accent_light()),
        );
    });
    for name in ["chip", "kbd", "badge", "icon_button", "header_icon"] {
        patch(name, &|c| {
            c.base.merge(
                &plain().merged(
                    &s().background(Color::hexa(0x00000066))
                        .radius(Corners::all(2.0))
                        .border(1.0, Colors::line_strong())
                        .color(Colors::text()),
                ),
            );
            c.hover.merge(&s().border_color(Colors::accent()));
            c.selected.merge(&selected_row());
        });
    }
    patch("bar_track", &|c| {
        c.base.merge(
            &plain().merged(
                &s().background(Color::hexa(0x00000080))
                    .radius(Corners::all(1.0))
                    .border(1.0, Colors::line().with_alpha(0.16)),
            ),
        )
    });
    patch("bar_fill", &|c| {
        c.base
            .merge(&plain().merged(&s().radius(Corners::all(1.0))))
    });
    for name in ["title", "heading"] {
        patch(name, &|c| {
            c.base.merge(
                &s().font_family(TITLE_FONT)
                    .font_weight(700)
                    .color(Colors::text()),
            )
        });
    }
    patch("label_caps", &|c| {
        c.base.merge(
            &s().font_family(TITLE_FONT)
                .font_weight(700)
                .color(Colors::accent()),
        )
    });
    patch("divider", &|c| {
        c.base.merge(&s().background(Colors::line()))
    });
    t
}

/// Restyle the built-in classes ([`restyled`]) and add the kit's classes to `theme`, with
/// the humanist sans as the body face. Classes a game added itself are kept.
pub fn install(theme: &mut Theme) {
    let r = restyled();
    theme.palette = r.palette;
    for (k, v) in r.classes {
        theme.classes.insert(k, v);
    }
    theme.font_family = BOOK_FONT.into();
    theme.font_size = 16.0;
    let c = &mut theme.classes;
    let mut add = |name: &str, style: ClassStyle| {
        c.insert(name.to_string(), style);
    };
    let paper = Fill::vertical(Colors::paper_top(), Colors::paper_bottom());

    add(
        "m_plate",
        ClassStyle::base(
            panel()
                .padding([24.0, 30.0])
                .pick(Pick::Block)
                .enter(Enter::rise(0.35, 16.0).ease(Ease::Out)),
        ),
    );
    add(
        "m_bar",
        ClassStyle::base(
            plain()
                .merged(&panel())
                .frame(Frame::default())
                .pick(Pick::Block)
                .enter(Enter::rise(0.3, -14.0)),
        ),
    );
    // The second surface: cards, the side of a screen, tooltips.
    add(
        "parchment",
        ClassStyle::base(
            plain()
                .merged(
                    &s().background(paper)
                        .radius(Corners::all(2.0))
                        .border(1.0, Colors::line())
                        .shadow(Shadow::new(Color::hexa(0x00000080), 20.0, 8.0))
                        .color(Colors::ink()),
                )
                .pick(Pick::Block),
        ),
    );
    // The second surface in gilt: the side of a screen, framed like the panels but lighter.
    add(
        "m_folio",
        ClassStyle::base(
            plain()
                .merged(
                    &s().background(paper)
                        .radius(Corners::all(2.0))
                        .border(1.0, Color::TRANSPARENT)
                        .frame(gframe("gframe_panel", 40.0, 22.0, 3.0, 0.85))
                        .shadow(Shadow::new(Color::hexa(0x00000080), 20.0, 8.0))
                        .color(Colors::ink()),
                )
                .pick(Pick::Block),
        ),
    );
    add(
        "cartouche",
        ClassStyle::base(
            plain()
                .merged(
                    &s().background(Color::hexa(0x0c0a08d0))
                        .radius(Corners::all(2.0))
                        .border(1.0, Colors::accent().with_alpha(0.45))
                        .color(Colors::text())
                        .padding([4.0, 22.0]),
                )
                .direction(Direction::Column)
                .align_items(Align::Center),
        ),
    );
    add(
        "m_tile",
        ClassStyle {
            // A gilt row: smoke fading to the right over a gold hairline at its foot; the
            // pointer warms it and lights its brackets, the chosen one is lit in full.
            base: plain().merged(
                &s().background(Fill::Linear {
                    from: Color::hexa(0x000000a0),
                    to: Color::hexa(0x00000030),
                    angle_deg: 0.0,
                })
                .radius(Corners::all(0.0))
                .border(1.0, Color::TRANSPARENT)
                .frame(rule_frame())
                .color(Colors::text())
                .transition(0.18)
                .ease(Ease::Out),
            ),
            hover: s()
                .translate([4.0, 0.0])
                .background(Fill::Linear {
                    from: Color::hexa(0x2c200ee6),
                    to: Color::hexa(0x00000030),
                    angle_deg: 0.0,
                })
                .frame(row_frame().tint(Color::WHITE.with_alpha(0.7))),
            pressed: s().translate([2.0, 0.0]),
            focused: selected_row(),
            selected: selected_row(),
            disabled: s().opacity(0.5),
        },
    );
    // A round button: a dark disc, a hairline ring that turns to the accent.
    add(
        "m_medal",
        ClassStyle {
            base: plain().merged(
                &s().background(Color::hexa(0x0c0a08d8))
                    .radius(Corners::all(999.0))
                    .border(1.0, Colors::line_strong())
                    .justify(Justify::Center)
                    .align_items(Align::Center)
                    .color(Colors::text())
                    .transition(0.16)
                    .ease(Ease::Out),
            ),
            hover: s()
                .border_color(Colors::accent())
                .background(Colors::accent().with_alpha(0.14)),
            pressed: s().scale(0.96),
            selected: s()
                .border_color(Colors::accent_light())
                .background(Colors::accent().with_alpha(0.24)),
            ..Default::default()
        },
    );
    add(
        "m_alert",
        ClassStyle {
            base: plain().merged(
                &s().row()
                    .gap(12.0)
                    .align_items(Align::Center)
                    .padding([10.0, 14.0, 10.0, 16.0])
                    .background(Fill::Linear {
                        from: Color::hexa(0x17140fee),
                        to: Color::hexa(0x0c0a08c0),
                        angle_deg: 0.0,
                    })
                    .radius(Corners::all(2.0))
                    .border(1.0, Colors::line())
                    .color(Colors::text())
                    .pick(Pick::Block)
                    .transition(0.15)
                    .enter(Enter::slide(0.3, -40.0)),
            ),
            hover: s().border_color(Colors::accent().with_alpha(0.6)),
            ..Default::default()
        },
    );
    add(
        "toast",
        ClassStyle::base(
            plain()
                .merged(
                    &s().row()
                        .align_items(Align::Center)
                        .gap(12.0)
                        .padding([10.0, 18.0])
                        .min_width(300.0)
                        .max_width(440.0)
                        // A smoke band like the quest tracker's, fading out to the left,
                        // between two gold rules with diamonds: news, not a box.
                        .background(Fill::Linear {
                            from: Color::hexa(0x08060400),
                            to: Color::hexa(0x080604d8),
                            angle_deg: 0.0,
                        })
                        .radius(Corners::all(0.0))
                        .border(1.0, Color::TRANSPARENT)
                        .color(Colors::text())
                        .transition(0.2),
                )
                .frame(gframe("gframe_band", 44.0, 26.0, 2.0, 0.9)),
        ),
    );
    add(
        "toast_badge",
        ClassStyle::base(
            plain().merged(
                &s().background(Color::hexa(0x00000000))
                    .radius(Corners::all(999.0))
                    .border(1.0, Colors::accent().with_alpha(0.7))
                    .justify(Justify::Center)
                    .align_items(Align::Center)
                    .shrink(0.0)
                    .pick(Pick::Ignore),
            ),
        ),
    );
    add(
        "toast_title",
        ClassStyle::base(s().font_family(TITLE_FONT).font_weight(700).font_size(15.0)),
    );
    // The main button: outlined in the accent, the accent fills in on hover.
    add(
        "m_button",
        ClassStyle {
            base: plain().merged(
                &s().row()
                    .center()
                    .gap(8.0)
                    .padding([7.0, 18.0])
                    // Smoked gold under the button's gilt line and corner diamonds.
                    .background(Fill::vertical(
                        Color::hexa(0x3c2d15d8),
                        Color::hexa(0x17110ae8),
                    ))
                    .radius(Corners::all(0.0))
                    .border(1.0, Color::TRANSPARENT)
                    .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 0.85))
                    .color(Colors::accent_light())
                    .font_family(TITLE_FONT)
                    .font_weight(700)
                    .font_size(15.0)
                    .transition(0.14)
                    .ease(Ease::Out),
            ),
            hover: s()
                .background(Fill::vertical(
                    Color::hexa(0x5e4721ec),
                    Color::hexa(0x261c0ef0),
                ))
                .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 1.0))
                .color(Color::hex(0xfff8ea)),
            pressed: s().background(Fill::vertical(
                Color::hexa(0x6e5428f0),
                Color::hexa(0x2e2210f4),
            )),
            disabled: s().opacity(0.45),
            ..Default::default()
        },
    );
    add(
        "m_button_dark",
        ClassStyle {
            base: plain().merged(
                &s().row()
                    .center()
                    .gap(8.0)
                    .padding([7.0, 18.0])
                    .background(Fill::vertical(
                        Color::hexa(0x1a140de4),
                        Color::hexa(0x0a0806ec),
                    ))
                    .radius(Corners::all(0.0))
                    .border(1.0, Color::TRANSPARENT)
                    .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 0.8))
                    .color(Colors::text())
                    .font_family(TITLE_FONT)
                    .font_weight(700)
                    .font_size(15.0)
                    .transition(0.14)
                    .ease(Ease::Out),
            ),
            hover: s()
                .background(Fill::vertical(
                    Color::hexa(0x3c2d15e8),
                    Color::hexa(0x17110af0),
                ))
                .frame(gframe("gframe_button", 14.0, 11.0, 2.0, 1.0)),
            pressed: s().background(Fill::vertical(
                Color::hexa(0x5e4721ec),
                Color::hexa(0x261c0ef0),
            )),
            disabled: s().opacity(0.45),
            ..Default::default()
        },
    );
    add(
        "m_well",
        ClassStyle {
            base: plain().merged(
                &s().row()
                    .align_items(Align::Center)
                    .gap(6.0)
                    .padding([3.0, 12.0, 3.0, 3.0])
                    .background(Color::hexa(0x00000070))
                    .radius(Corners::all(999.0))
                    .border(1.0, Colors::line().with_alpha(0.16))
                    .transition(0.15),
            ),
            hover: s().border_color(Colors::accent().with_alpha(0.6)),
            ..Default::default()
        },
    );
    add(
        "m_badge",
        ClassStyle::base(
            plain().merged(
                &s().background(Fill::Radial {
                    inner: Color::hexa(0x26282df0),
                    outer: Color::hexa(0x0c0a08f0),
                })
                .radius(Corners::all(999.0))
                .border(1.0, Colors::accent().with_alpha(0.55))
                .justify(Justify::Center)
                .align_items(Align::Center)
                .padding(3.0)
                .pick(Pick::Ignore),
            ),
        ),
    );
    add(
        "m_track",
        ClassStyle::base(
            plain().merged(
                &s().height(6.0)
                    .radius(Corners::all(1.0))
                    .background(Color::hexa(0x00000090))
                    .border(1.0, Colors::line().with_alpha(0.16))
                    .padding(1.0),
            ),
        ),
    );
    add(
        "m_fill",
        ClassStyle::base(
            s().height(crate::style::pct(100.0))
                .radius(Corners::all(0.5))
                .background(Fill::Linear {
                    from: Colors::accent_dark(),
                    to: Colors::accent_light(),
                    angle_deg: 0.0,
                })
                .transition(0.4)
                .ease(Ease::Out),
        ),
    );

    // Type.
    add(
        "m_title",
        ClassStyle::base(
            s().font_family(TITLE_FONT)
                .font_weight(700)
                .font_size(24.0)
                .color(Colors::text()),
        ),
    );
    add(
        "m_number",
        ClassStyle::base(
            s().font_family(BOOK_FONT)
                .font_weight(700)
                .font_size(26.0)
                .color(Colors::text()),
        ),
    );
    add(
        "m_label",
        ClassStyle::base(
            s().font_family(TITLE_FONT)
                .font_weight(700)
                .font_size(12.0)
                .color(Colors::accent()),
        ),
    );
    add(
        "ink_title",
        ClassStyle::base(
            s().font_family(TITLE_FONT)
                .font_weight(700)
                .font_size(21.0)
                .color(Colors::ink()),
        ),
    );
    add(
        "ink_label",
        ClassStyle::base(
            s().font_family(TITLE_FONT)
                .font_weight(700)
                .font_size(12.0)
                .color(Colors::ink_dim()),
        ),
    );
    add(
        "ink",
        ClassStyle::base(s().font_size(15.0).color(Colors::ink())),
    );
    add(
        "tooltip",
        ClassStyle::base(
            plain().merged(
                &s().column()
                    .gap(6.0)
                    .padding([14.0, 18.0])
                    .max_width(360.0)
                    .background(Fill::vertical(
                        Color::hexa(0x17120cf6),
                        Color::hexa(0x0b0907f8),
                    ))
                    .backdrop_blur(10.0)
                    .radius(Corners::all(0.0))
                    .border(1.0, Color::TRANSPARENT)
                    .frame(gframe("gframe_panel", 40.0, 20.0, 5.0, 1.0))
                    .shadow(Shadow::new(Color::hexa(0x000000b0), 24.0, 8.0))
                    .color(Colors::text())
                    .pick(Pick::Ignore)
                    .z_index(100)
                    .enter(Enter::rise(0.16, 6.0)),
            ),
        ),
    );
    add(
        "tooltip_title",
        ClassStyle::base(
            s().font_family(TITLE_FONT)
                .font_weight(700)
                .font_size(17.0)
                .color(Colors::text()),
        ),
    );
    add(
        "tooltip_body",
        ClassStyle::base(s().font_size(15.0).color(Colors::text_dim())),
    );
}

/// A big smoked panel with the accent's corner ticks.
pub fn plate() -> El {
    El::new().class("m_plate")
}

/// The second surface: a card a shade lighter than the panels.
pub fn parchment() -> El {
    El::new().class("parchment")
}

/// The second surface in gilt corners: the side panel of a screen.
pub fn folio() -> El {
    El::new().class("m_folio")
}

/// A round button `size` px across with `icon` in its middle.
pub fn medallion(icon: &str, size: f32, action: &str) -> El {
    El::new()
        .class("m_medal")
        .on_click(action)
        .with_style(move |s| s.size(size, size).padding(size * 0.2))
        .child(El::icon(icon).with_style(move |s| {
            s.size(size * 0.6, size * 0.6)
                .color(Colors::text())
                .pick(Pick::Ignore)
        }))
}

/// An icon on a round dark badge `size` px across, ringed in the accent.
pub fn badge(icon: &str, size: f32) -> El {
    El::new()
        .class("m_badge")
        .with_style(move |s| s.size(size, size))
        .child(
            El::icon(icon).with_style(move |s| s.size(size * 0.74, size * 0.74).pick(Pick::Ignore)),
        )
}

/// A counter: a badge with `icon` and a number (`text` may hold a `{binding}`).
pub fn well(icon: &str, text: &str) -> El {
    El::new().class("m_well").child(badge(icon, 28.0)).child(
        El::text(text)
            .text_style(|t| t.nowrap().tabular().bold().size(17.0))
            .with_style(|s| s.color(Colors::text()).min_width(22.0))
            .pick_ignore(),
    )
}

/// A hairline rule with a lozenge in the middle, `width` px wide, in the accent.
pub fn divider(width: f32) -> El {
    El::icon("meridian_rule").with_style(move |s| {
        s.size(width, width / 10.0)
            .color(Colors::accent().with_alpha(0.85))
            .pick(Pick::Ignore)
    })
}

/// A label in spaced capitals: the accent on the panels, dim ivory on the second surface.
pub fn label(text: &str, on_paper: bool) -> El {
    El::text(text)
        .class(if on_paper { "ink_label" } else { "m_label" })
        .text_style(|t| t.nowrap().caps(0.16))
        .pick_ignore()
}

/// A thin progress track and its fill.
pub fn meter(width: f32, frac: f32) -> El {
    El::new()
        .class("m_track")
        .with_style(move |s| s.width(width))
        .child(
            El::new()
                .class("m_fill")
                .with_style(move |s| s.width(crate::style::pct(frac.clamp(0.0, 1.0) * 100.0))),
        )
}

/// An on/off switch with `text` beside it: a slim track that fills with the accent when on,
/// its knob at the left (off) or right (on). Clicking it or its words sends `action`.
pub fn switch(on: bool, text: &str, action: &str, _on_paper: bool) -> El {
    El::new()
        .class("row")
        .on_click(action)
        .with_style(|s| s.gap(10.0).align_items(Align::Center))
        .child(
            El::new()
                .with_style(move |s| {
                    s.size(40.0, 20.0)
                        .radius(10.0)
                        .padding(3.0)
                        .direction(Direction::Row)
                        .align_items(Align::Center)
                        .justify(if on { Justify::End } else { Justify::Start })
                        .background(if on {
                            Colors::accent().with_alpha(0.35)
                        } else {
                            Color::hexa(0x00000080)
                        })
                        .border(
                            1.0,
                            if on {
                                Colors::accent()
                            } else {
                                Colors::line_strong()
                            },
                        )
                        .pick(Pick::Ignore)
                })
                .child(El::new().with_style(move |s| {
                    s.size(14.0, 14.0)
                        .radius(7.0)
                        .background(if on {
                            Colors::accent_light()
                        } else {
                            Colors::text_dim()
                        })
                        .pick(Pick::Ignore)
                })),
        )
        .child(
            El::text(text)
                .text_style(|t| t.nowrap().size(15.0))
                .with_style(|s| s.color(Colors::text()))
                .pick_ignore(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_city_has_its_own_accent_and_regions_find_their_city() {
        let mut seen = std::collections::BTreeSet::new();
        for c in City::ALL {
            assert!(seen.insert(c.accent().to_srgb8()), "{} repeats", c.name());
        }
        assert_eq!(City::of_region("the-grey-coast"), City::SecondCity);
        assert_eq!(City::of_region("the_valley"), City::GildedAscent);
        assert_eq!(City::of_region("Sunward Coast"), City::Tessara);
    }

    #[test]
    fn the_accent_follows_the_city_into_the_classes() {
        set_accent(City::Tessara.accent());
        let mut t = Theme::plain();
        install(&mut t);
        assert_eq!(
            t.palette.accent.to_srgb8(),
            City::Tessara.accent().to_srgb8()
        );
        assert!(t.classes.contains_key("m_button"));
        set_accent(City::GildedAscent.accent());
    }
}
