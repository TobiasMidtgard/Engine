//! The Spellcrafter in the game (magic round 23, engine-design/magic/round-23-plan.md): the
//! engine's crafter drawn in the game's gilt, at a ring of weaving stones ([`super::stones`]).
//!
//! * `engine_magic::crafter` keeps the state, the rules and the crystal's preview; this draws
//!   it as the screen [`SCREEN`] (`Crafter::host`). Every button sends one of the engine's own
//!   `magic.craft.*` actions and carries the id `crafter::press` looks for, so a script, a
//!   film and a hand on the mouse all weave the same way.
//! * A plate down the left third. The stones, the crystal and the straw man stay in view on
//!   the right, and the view swings round so they are ([`frame_view`]).
//! * The world goes on. Every other menu stops the game's clock; this one may not, because
//!   the crystal throwing the design at the straw man is the point ([`world_goes_on`]). So a
//!   blow closes it, and so does any other menu.
//! * What the hero has learnt is what they weave from (`SpellsKnown`), whatever their rank;
//!   the rank of the first effect's school is the budget. Effects still to learn are shown
//!   dimmed, so the player sees what a teacher or a book would open.
//! * A weaving learnt for the first time teaches its school what five casts of it would.
//!   The hero keeps [`MOST_WOVEN`]; the Spells page ([`super::page`]) forgets one.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::DamageEvent;
use engine_magic::crafter::{
    self, ACTION, Altar, CHARGE, Crafter, GROUPS, Note, OVERCHARGE, PALETTE, PREVIEW_EVERY, Part,
    Step,
};
use engine_magic::player::{SLOTS, SpellBar};
use engine_magic::{MagicCaster, Modifier, Spell, SpellDesign, weave};
use engine_movement::camera::PilotCamera;
use engine_rpg::SkillUse;
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{
    Align, CornerShape, Corners, Enter, Fill, Justify, Pick, Position, Shadow, StylePatch,
};
use engine_ui::text::TITLE_FONT;
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::flow::{MenuPause, hero};
use crate::view::{self, View};

/// The screen's key.
pub const SCREEN: &str = "rpg_weave";
/// The woven spells a character keeps.
pub const MOST_WOVEN: usize = 12;
/// A first weaving teaches its school what this many casts of it would.
pub const WEAVING_TEACHES_CASTS: f32 = 5.0;
/// The plate's width, logical px (the layouts are drawn for 1080 lines).
const PLATE_W: f32 = 610.0;
/// Where the plate stands from the left edge of the screen.
const PLATE_LEFT: f32 = 40.0;
/// The plate's right edge: the spell bar is drawn in what is left of the screen past it
/// while the weave screen is up (`bar.rs`), so no key hides behind the plate.
pub const PLATE_RIGHT: f32 = PLATE_LEFT + PLATE_W;
/// The view while weaving: the boom, the shoulder (left of the hero, so the hero stands right
/// of the plate), the pitch, and how far left of the straw man the view looks (rad).
const BOOM: f32 = 4.4;
const SHOULDER: f32 = -1.2;
const PITCH: f32 = -0.14;
const LOOK_LEFT: f32 = 0.10;
/// How fast the view swings there and back, 1/s.
const SWING: f32 = 4.0;

/// The chosen fill: umber, never gold alpha (a gold veil reads as a tan slab on the plate).
const UMBER: u32 = 0x35270fff;
const WELL: u32 = 0x0a0907d0;
const REFUSED: u32 = 0xff7a66ff;

/// What the screen last drew, and the view it borrowed.
#[derive(Resource, Debug, Clone, Default)]
pub struct Weaving {
    /// The screen was shown for the crafter as it is open now.
    up: bool,
    drawn: Option<Drawn>,
    /// The view to give back when the stones are left: the shoulder, and the boom the wheel
    /// had asked for.
    view: Option<(f32, f32)>,
    /// The view is swinging back.
    back: bool,
    /// Woven spells the weaver had at the last look: one more is a weaving just learnt.
    woven: usize,
}

/// Everything the plate shows: drawn again when any of it changes.
#[derive(Debug, Clone, PartialEq)]
struct Drawn {
    design: SpellDesign,
    step: Step,
    note: Option<Note>,
    refused: Option<u32>,
    learned: Option<usize>,
    slots: Vec<Option<usize>>,
    names: Vec<String>,
    budget: u32,
    known: usize,
}

/// The weave screen is the only menu up (the HUD aside): the world goes on behind it.
pub fn alone(world: &mut World) -> bool {
    let mut mine = false;
    let mut other = false;
    for (key, _, _, modal) in screens::open_screens(world) {
        if key == SCREEN {
            mine = true;
        } else if modal && key != "rpg_hud" && key != "hud" {
            other = true;
        }
    }
    mine && !other
}

// ---------------------------------------------------------------- pieces

/// A weave's colour (linear) as the UI's, its hue kept and lifted toward white by `lift`.
pub(super) fn tint(c: [f32; 3], lift: f32) -> Color {
    Color::parse(&crafter::hex(c, lift)).unwrap_or_else(|_| Colors::accent())
}

pub(super) fn text(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.nowrap())
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

pub(super) fn bold(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.bold().nowrap())
        .with_style(move |s| s.font_size(size).color(color))
        .pick_ignore()
}

pub(super) fn display(t: impl Into<String>, size: f32, color: Color) -> El {
    El::text(t)
        .text_style(|t| t.bold().nowrap().shadow())
        .with_style(move |s| s.font_size(size).font_family(TITLE_FONT).color(color))
        .pick_ignore()
}

pub(super) fn caps(t: impl Into<String>) -> El {
    El::text(t)
        .class("m_label")
        .text_style(|t| t.nowrap().bold().caps(0.14))
        .with_style(|s| s.font_size(12.0))
        .pick_ignore()
}

/// Words that may run over lines, `width` px wide at most.
pub(super) fn words(t: impl Into<String>, size: f32, color: Color, width: f32) -> El {
    El::text(t)
        .with_style(move |s| s.font_size(size).color(color).max_width(width))
        .pick_ignore()
}

pub(super) fn spacer() -> El {
    El::new().with_style(|s| s.grow(1.0)).pick_ignore()
}

/// A cut jewel in a weave's colour: a square on its point, lit from inside.
pub(super) fn jewel(color: [f32; 3], size: f32) -> El {
    El::new()
        .with_style(move |s| {
            s.size(size, size)
                .shrink(0.0)
                .rotate_deg(45.0)
                .background(Fill::Radial {
                    inner: tint(color, 0.7),
                    outer: tint(color, 0.05),
                })
                .border(1.5, Colors::accent_light())
                .shadow(Shadow::glow(tint(color, 0.2).with_alpha(0.75), size * 0.7))
        })
        .pick_ignore()
}

/// A numeral on a small dark lozenge (the step's key, a spell key).
pub(super) fn lozenge(n: &str, size: f32, lit: bool) -> El {
    El::new()
        .with_style(move |s| {
            s.size(size, size)
                .shrink(0.0)
                .center()
                .rotate_deg(45.0)
                .bg(Color::hexa(if lit { UMBER } else { WELL }))
                .border(
                    1.0,
                    if lit {
                        Colors::accent_light()
                    } else {
                        Colors::accent().fade(0.55)
                    },
                )
        })
        .child(bold(
            n,
            size * 0.5,
            if lit {
                Colors::accent_light()
            } else {
                Colors::text_dim()
            },
        ))
        .pick_ignore()
}

fn act(a: &str) -> String {
    format!("{ACTION}{a}")
}

/// A part on the pickers: a cut-cornered chip that sends `action`, lit when the design has it.
fn chip(action: &str, on: bool) -> El {
    chip_as(crafter::id_of(action), act(action), on)
}

/// A cut-cornered chip under `id` that sends `action` as it stands, lit when `on`.
pub(super) fn chip_as(id: String, action: String, on: bool) -> El {
    El::new()
        .id(id)
        .on_click(action)
        .focusable(true)
        .selected(on)
        .with_style(|s| {
            s.row()
                .align_items(Align::Center)
                .gap(7.0)
                .padding([6.0, 11.0])
                .bg(Color::hexa(WELL))
                .border(1.0, Colors::accent().fade(0.45))
                .radius(Corners::all(6.0))
                .corner_shape(CornerShape::Chamfer)
                .transition(0.12)
        })
        .hover(
            StylePatch::default()
                .bg(Color::hexa(0x2c200ee6))
                .border(1.0, Colors::accent()),
        )
        .selected_style(
            StylePatch::default()
                .bg(Color::hexa(UMBER))
                .border(1.0, Colors::accent_light()),
        )
}

/// "+2" on a chip: what the part adds to the spell's complexity (red: it would go past).
fn cost(n: u32, over: bool) -> El {
    bold(
        format!("+{n}"),
        13.0,
        if over {
            Color::hexa(REFUSED)
        } else {
            Colors::accent()
        },
    )
}

fn chip_text(t: &str, on: bool) -> El {
    let color = if on {
        Colors::accent_light()
    } else {
        Colors::text()
    };
    if on {
        bold(t, 15.0, color)
    } else {
        text(t, 15.0, color)
    }
}

// ---------------------------------------------------------------- the pickers

fn effects_picker(c: &Crafter, caster: &MagicCaster) -> El {
    let mut col = El::new().class("col").with_style(|s| s.gap(10.0));
    col = col.child(words(
        "Up to three. Together they weave into one spell: fire and frost make steam.",
        14.0,
        Colors::text_dim(),
        PLATE_W - 90.0,
    ));
    for (school, effects) in crafter::offered(caster, c.known.as_ref()) {
        let mut row = El::new().class("row").with_style(|s| s.wrap(true).gap(6.0));
        for (e, open) in effects {
            let on = c.design.effects.iter().any(|k| k == e.key);
            let color = weave(&[e.key.to_string()]).map_or([0.8, 0.8, 0.8], |w| w.color);
            let mut b = chip(&format!("effect:{}", e.key), on)
                .child(jewel(color, 9.0))
                .child(chip_text(e.name, on));
            b = if open {
                b.tooltip(e.name, e.description)
            } else {
                // Still to learn: shown, so the player knows what there is to find.
                b.tooltip(
                    format!("{}: not learnt", e.name),
                    format!(
                        "{} Effects are learnt from teachers and books.",
                        e.description
                    ),
                )
                .with_style(|s| s.opacity(0.38))
            };
            row = row.child(b);
        }
        col = col.child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(6.0))
                .child(caps(format!(
                    "{} · {}",
                    school.name(),
                    caster.mastery(school).name()
                )))
                .child(row),
        );
    }
    col
}

fn cast_picker(c: &Crafter, caster: &MagicCaster) -> El {
    let (now, budget, _) = crafter::budget_of(&c.design, caster);
    let over_ok = c.design.has(|m| matches!(m, Modifier::Overcharge));
    let mut row = El::new().class("row").with_style(|s| s.wrap(true).gap(6.0));
    for t in crafter::cast_types() {
        let extra = u32::from(t.area_like());
        let mut d = c.design.clone();
        d.cast = t;
        let over = d.complexity() > budget && d.complexity() > now && !over_ok;
        let on = c.design.cast == t;
        let mut b =
            chip(&format!("cast:{}", t.name().to_lowercase()), on).child(chip_text(t.name(), on));
        if extra > 0 {
            b = b.child(cost(extra, over));
        }
        if over {
            b = b.with_style(|s| s.opacity(0.45));
        }
        row = row.child(b);
    }
    El::new()
        .class("col")
        .with_style(|s| s.gap(10.0))
        .child(words(
            "How it leaves your hand. Areas cost one more.",
            14.0,
            Colors::text_dim(),
            PLATE_W - 90.0,
        ))
        .child(row)
}

fn modifier_chip(c: &Crafter, caster: &MagicCaster, p: &Part) -> El {
    let (now, budget, _) = crafter::budget_of(&c.design, caster);
    let over_ok = c.design.has(|m| matches!(m, Modifier::Overcharge));
    let dark = c.design.is_dark();
    let have = crafter::find(&c.design, p);
    let points = have.unwrap_or(p.default).complexity(dark);
    let mut d = c.design.clone();
    if have.is_none() {
        d.modifiers.push(p.default);
    }
    let over = have.is_none() && d.complexity() > budget && d.complexity() > now && !over_ok;
    let label = match have.and_then(|m| crafter::count_of(&m)) {
        Some(n) => format!("{} {n}", p.default.name()),
        None => p.default.name().to_string(),
    };
    let mut b = chip(&format!("mod:{}", p.key), have.is_some())
        .child(chip_text(&label, have.is_some()))
        .child(cost(points, over))
        .tooltip(p.default.name(), p.blurb);
    if over {
        b = b.with_style(|s| s.opacity(0.45));
    }
    if have.is_none() || p.counts.is_none() {
        return b;
    }
    // A count steps with − and +.
    let step = |verb: &str, glyph: &str| {
        chip(&format!("{verb}:{}", p.key), false)
            .with_style(|s| s.padding([6.0, 9.0]))
            .child(bold(glyph, 15.0, Colors::accent_light()))
    };
    El::new()
        .class("row")
        .with_style(|s| s.gap(3.0))
        .child(step("less", "−"))
        .child(b)
        .child(step("more", "+"))
}

fn modifiers_picker(c: &Crafter, caster: &MagicCaster) -> El {
    let mut col = El::new().class("col").with_style(|s| s.gap(9.0));
    for g in GROUPS {
        let mut row = El::new().class("row").with_style(|s| s.wrap(true).gap(6.0));
        let mut any = false;
        for p in PALETTE
            .iter()
            .filter(|p| p.group == g && crafter::fits_design(p, &c.design))
        {
            row = row.child(modifier_chip(c, caster, p));
            any = true;
        }
        if any {
            col = col.child(
                El::new()
                    .class("col")
                    .with_style(|s| s.gap(5.0))
                    .child(caps(g))
                    .child(row),
            );
        }
    }
    col
}

fn power_picker(c: &Crafter, caster: &MagicCaster) -> El {
    let dark = c.design.is_dark();
    let mut row = El::new()
        .class("row")
        .with_style(|s| s.gap(10.0).align_items(Align::Stretch));
    for p in [&CHARGE, &OVERCHARGE] {
        let on = crafter::find(&c.design, p).is_some();
        row = row.child(
            chip(&format!("mod:{}", p.key), on)
                .with_style(|s| {
                    s.column()
                        .align_items(Align::Start)
                        .gap(5.0)
                        .padding([12.0, 14.0])
                        .grow(1.0)
                        .basis(0.0)
                })
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(8.0).align_items(Align::Center))
                        .child(display(
                            p.default.name(),
                            19.0,
                            if on {
                                Colors::accent_light()
                            } else {
                                Colors::text()
                            },
                        ))
                        .child(cost(p.default.complexity(dark), false))
                        .child(caps(if on { "On" } else { "Off" }))
                        .pick_ignore(),
                )
                .child(words(p.blurb, 13.0, Colors::text_dim(), 240.0)),
        );
    }
    let power = caster.power();
    El::new()
        .class("col")
        .with_style(|s| s.gap(10.0))
        .child(words(
            format!(
                "Your level sets its strength: level {:.0}, {:.0} J a cast.",
                caster.level, power.energy_j
            ),
            14.0,
            Colors::text_dim(),
            PLATE_W - 90.0,
        ))
        .child(row)
}

// ---------------------------------------------------------------- the plate

/// The four steps: what is chosen in each and what it adds.
fn recipe(c: &Crafter) -> El {
    let d = &c.design;
    let rows = crafter::rows(d);
    let effects: Vec<&str> = d
        .effects
        .iter()
        .map(|k| engine_magic::effects::effect(k).map_or(k.as_str(), |e| e.name))
        .collect();
    let power = |m: &Modifier| matches!(m, Modifier::Charge { .. } | Modifier::Overcharge);
    let mods: Vec<String> = d
        .modifiers
        .iter()
        .filter(|m| !power(m))
        .map(|m| match crafter::count_of(m) {
            Some(n) => format!("{} {n}", m.name()),
            None => m.name().to_string(),
        })
        .collect();
    let powers: Vec<&str> = d
        .modifiers
        .iter()
        .filter(|m| power(m))
        .map(|m| m.name())
        .collect();
    let values = [
        effects.join(" + "),
        d.cast.name().to_string(),
        if mods.is_empty() {
            "None".into()
        } else {
            mods.join(", ")
        },
        if powers.is_empty() {
            "Plain".into()
        } else {
            powers.join(", ")
        },
    ];
    let mut col = El::new().class("col").with_style(|s| s.gap(4.0));
    for (i, step) in Step::ALL.into_iter().enumerate() {
        let on = c.step == step;
        let action = format!("step:{}", step.key());
        col = col.child(
            El::new()
                .class("m_tile")
                .id(crafter::id_of(&action))
                .on_click(act(&action))
                .focusable(true)
                .selected(on)
                .with_style(|s| {
                    s.row()
                        .align_items(Align::Center)
                        .gap(16.0)
                        .padding([7.0, 16.0])
                })
                .child(lozenge(&(i + 1).to_string(), 19.0, on))
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(1.0).grow(1.0))
                        .child(caps(step.title()))
                        .child(bold(
                            values[i].clone(),
                            17.0,
                            if on {
                                Colors::accent_light()
                            } else {
                                Colors::text()
                            },
                        ))
                        .pick_ignore(),
                )
                .child(bold(
                    format!("+{}", rows[i]),
                    16.0,
                    if rows[i] > 0 {
                        Colors::accent()
                    } else {
                        Colors::text_dim().fade(0.6)
                    },
                )),
        );
    }
    col
}

/// The budget as cut stones, one a point: spent in gold, past the budget red, and the points
/// a refused part would have taken ringed in red.
fn pips(cx: u32, budget: u32, refused: Option<u32>) -> El {
    let n = budget.max(cx).max(refused.unwrap_or(0)).max(1);
    let mut row = El::new()
        .class("row")
        .with_style(|s| s.gap(9.0).align_items(Align::Center).padding([4.0, 4.0]));
    for i in 1..=n {
        let (fill, edge) = if i <= cx && i <= budget {
            (
                Fill::Radial {
                    inner: Colors::accent_light(),
                    outer: Colors::accent_dark(),
                },
                Colors::accent_light(),
            )
        } else if i <= cx {
            (Fill::Solid(Color::hexa(REFUSED)), Color::hexa(0xffb0a0ff))
        } else if refused.is_some_and(|r| i <= r) {
            (Fill::Solid(Color::hexa(0xff7a6630)), Color::hexa(REFUSED))
        } else {
            (Fill::Solid(Color::hexa(WELL)), Colors::accent().fade(0.5))
        };
        // The budget's edge: a wider step before the points past it.
        let gap = if i == budget + 1 { 8.0 } else { 0.0 };
        row = row.child(
            El::new()
                .with_style(move |s| {
                    s.size(13.0, 13.0)
                        .shrink(0.0)
                        .rotate_deg(45.0)
                        .margin([0.0, 0.0, 0.0, gap])
                        .background(fill)
                        .border(1.5, edge)
                })
                .pick_ignore(),
        );
    }
    row
}

/// A number over its name.
pub(super) fn stat(value: String, name: &str, bad: bool) -> El {
    El::new()
        .class("col")
        .with_style(|s| s.align_items(Align::Center).gap(1.0).min_width(82.0))
        .child(display(
            value,
            21.0,
            if bad {
                Color::hexa(REFUSED)
            } else {
                Colors::text()
            },
        ))
        .child(caps(name))
        .pick_ignore()
}

fn stats(spell: &Spell) -> El {
    let mut row = El::new()
        .class("row")
        .with_style(|s| s.gap(6.0).justify(Justify::SpaceBetween))
        .child(stat(format!("{:.0}", spell.cost.mana), "Mana", false));
    if spell.cost.health > 0.0 {
        row = row.child(stat(format!("{:.0}", spell.cost.health), "Health", true));
    }
    row = row
        .child(stat(format!("{:.1} s", spell.cast_secs), "To cast", false))
        .child(stat(
            format!("{:.0}%", spell.fizzle * 100.0),
            "Fizzle",
            spell.fizzle > 0.2,
        ))
        .child(stat(
            format!("{:.0}%", spell.backfire * 100.0),
            "Backfire",
            spell.backfire > 0.0,
        ));
    if spell.dark {
        row = row.child(stat(
            format!("+{:.1}", spell.cost.corruption),
            "Corruption",
            true,
        ));
    }
    row
}

/// The whole plate, from the crafter's state.
fn plate(c: &Crafter, caster: &MagicCaster, bar: Option<&SpellBar>, first: bool) -> El {
    let compiled = caster.compile(&c.design, 0.0);
    let spell = compiled.as_ref().ok();
    let w = weave(&c.design.effects);
    let color = w.as_ref().map_or([0.8, 0.8, 0.8], |w| w.color);
    let name = match c.learned.and_then(|i| caster.grimoire.get(i)) {
        Some(k) => k.design.name.clone(),
        None => crafter::auto_name(&c.design, spell.map(|s| s.as_ref())),
    };
    let description = w.as_ref().map_or(String::new(), |w| w.description.clone());
    let school = MagicCaster::subclass_of(&c.design);
    let (cx, budget, mastery) = crafter::budget_of(&c.design, caster);
    let inner = PLATE_W - 52.0;

    let header = El::new()
        .class("row")
        .with_style(|s| s.gap(20.0).align_items(Align::Center).padding([0.0, 6.0]))
        .child(jewel(color, 26.0))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(3.0).grow(1.0))
                .child(caps(format!(
                    "Weaving stones · {} · {}",
                    school.name(),
                    mastery.name()
                )))
                .child(
                    display(name, 34.0, tint(color, 0.55))
                        .id("craft_name")
                        .with_style(|s| s.max_width(inner - 70.0)),
                )
                .child(words(description, 14.0, Colors::text_dim(), inner - 70.0)),
        );

    let picker = match c.step {
        Step::Effects => effects_picker(c, caster),
        Step::Cast => cast_picker(c, caster),
        Step::Modifiers => modifiers_picker(c, caster),
        Step::Power => power_picker(c, caster),
    };
    let well = El::new()
        .class("col")
        .with_style(|s| {
            s.padding([10.0, 16.0])
                .bg(Color::hexa(0x00000066))
                .border(1.0, Colors::line())
                .radius(Corners::all(8.0))
                .corner_shape(CornerShape::Chamfer)
                .min_height(150.0)
        })
        .child(picker);

    let over = cx > budget;
    let overcharged = c.design.has(|m| matches!(m, Modifier::Overcharge));
    let mut readout = El::new()
        .class("col")
        .with_style(|s| s.gap(8.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0).align_items(Align::End))
                .child(caps("Complexity"))
                .child(
                    display(
                        cx.to_string(),
                        24.0,
                        if over {
                            Color::hexa(REFUSED)
                        } else {
                            Colors::accent_light()
                        },
                    )
                    .id("craft_complexity"),
                )
                .child(text(
                    format!("of {}'s {budget}", crafter::with_article(mastery)),
                    15.0,
                    Colors::text_dim(),
                ))
                .child(spacer())
                .child_opt(overcharged.then(|| caps("Overcharged"))),
        )
        .child(pips(cx, budget, c.refused));
    match &compiled {
        Ok(s) => readout = readout.child(stats(s)),
        Err(e) => {
            readout = readout.child(words(e.to_string(), 14.0, Color::hexa(REFUSED), inner));
        }
    }
    let crystal = match crafter::preview_blocked(&c.design) {
        Some(why) => why.to_string(),
        None if c.altar.is_some() => {
            format!("The crystal throws it at the straw man every {PREVIEW_EVERY} seconds.")
        }
        None => String::new(),
    };
    if !crystal.is_empty() {
        readout = readout.child(words(crystal, 13.0, Colors::text_dim().fade(0.8), inner));
    }
    if let Some(n) = &c.note {
        readout = readout.child(
            El::text(n.text.clone())
                .id("craft_note")
                .text_style(|t| t.bold())
                .with_style(move |s| {
                    s.font_size(15.0).max_width(inner).color(if n.ok {
                        Colors::good()
                    } else {
                        Color::hexa(REFUSED)
                    })
                })
                .pick_ignore(),
        );
    }

    // Keys: lit where this spell sits; the tooltip names what a key holds now.
    let on_key = |slot: usize| {
        c.learned.is_some() && bar.and_then(|b| b.slots.get(slot).copied().flatten()) == c.learned
    };
    let mut keys = El::new()
        .class("row")
        .with_style(|s| s.gap(7.0).align_items(Align::Center))
        .child(caps("Put on key"))
        .child(El::new().with_style(|s| s.width(4.0)).pick_ignore());
    for i in 0..SLOTS {
        let holds = bar
            .and_then(|b| b.slots.get(i).copied().flatten())
            .and_then(|g| caster.grimoire.get(g))
            .map_or("Empty".to_string(), |k| k.design.name.clone());
        let on = on_key(i);
        keys = keys.child(
            chip(&format!("key:{}", i + 1), on)
                .with_style(|s| s.size(36.0, 36.0).padding(0.0).center())
                .tooltip(format!("Key {}", i + 1), holds)
                .child(bold(
                    (i + 1).to_string(),
                    16.0,
                    if on {
                        Colors::accent_light()
                    } else {
                        Colors::text()
                    },
                )),
        );
    }
    let button = |action: &str, label: &str, class: &str, width: f32| {
        El::new()
            .class(class)
            .id(crafter::id_of(action))
            .on_click(act(action))
            .focusable(true)
            .with_style(move |s| s.width(width).height(44.0).center())
            .child(bold(label, 16.0, Colors::text()))
    };
    let kept = crafter::woven(caster);
    let actions = El::new()
        .class("row")
        .with_style(|s| s.gap(10.0).align_items(Align::Center))
        .child(
            button(
                "learn",
                if c.learned.is_some() {
                    "Learnt"
                } else {
                    "Learn it"
                },
                "m_button",
                170.0,
            )
            .disabled(spell.is_none())
            .selected(c.learned.is_some()),
        )
        .child(button("clear", "Start over", "m_button_dark", 140.0))
        .child(spacer())
        .child(text(
            format!("Your weavings: {kept} of {MOST_WOVEN}"),
            14.0,
            Colors::text_dim(),
        ));

    let mut plate = meridian::plate()
        .class("col")
        .id("craft_panel")
        .with_style(|s| s.width(PLATE_W).padding([18.0, 26.0]).gap(10.0));
    if first {
        plate = plate.with_style(|s| s.enter(Enter::slide(0.28, -36.0)));
    }
    plate
        .child(header)
        .child(meridian::divider(inner))
        .child(recipe(c))
        .child(well)
        .child(readout)
        .child(actions)
        .child(keys)
}

/// The screen: the plate at the left, the way out at the foot. The right two thirds are the
/// world's.
pub(super) fn content(world: &mut World, first: bool) -> El {
    let c = world.resource::<Crafter>().clone();
    let Some(w) = c.weaver else { return El::new() };
    let Some(caster) = world.get::<MagicCaster>(w).cloned() else {
        return El::new();
    };
    let bar = world.get::<SpellBar>(w).cloned();
    El::new()
        .with_style(|s| s.fill_parent().pick(Pick::Ignore))
        .child(
            El::new()
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(PLATE_LEFT)
                        .top(0.0)
                        .bottom(0.0)
                        .column()
                        .justify(Justify::Center)
                        .gap(12.0)
                        .pick(Pick::Ignore)
                })
                .child(plate(&c, &caster, bar.as_ref(), first))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(22.0).padding([0.0, 10.0]))
                        .child(widgets::key_hint("Click", "A", "Choose a part"))
                        .child(widgets::key_hint("Esc", "B", "Leave the stones")),
                ),
        )
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    if !world.resource::<Crafter>().open {
        return Err("no one is weaving: use the table stone of a ring of weaving stones".into());
    }
    let el = content(world, true);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SCREEN.into(),
            // The keyboard is the screen's and the hero stands still; the clock is kept
            // going by `world_goes_on`.
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(el),
    )?;
    sp.root.ok_or_else(|| "the weave screen is empty".into())
}

fn rebuild(world: &mut World) {
    if let Some(root) = screens::find_screen(world, SCREEN) {
        let el = El::new().class("screen").child(content(world, false));
        let _ = engine_ui::el::replace_children(world, root, &[el]);
    }
}

fn drawn(world: &World, c: &Crafter) -> Option<Drawn> {
    let w = c.weaver?;
    let caster = world.get::<MagicCaster>(w)?;
    Some(Drawn {
        design: c.design.clone(),
        step: c.step,
        note: c.note.clone(),
        refused: c.refused,
        learned: c.learned,
        slots: world
            .get::<SpellBar>(w)
            .map_or(Vec::new(), |b| b.slots.clone()),
        names: caster
            .grimoire
            .iter()
            .map(|k| k.design.name.clone())
            .collect(),
        budget: crafter::budget_of(&c.design, caster).1,
        known: c.known.as_ref().map_or(0, |k| k.len()),
    })
}

// ---------------------------------------------------------------- the view

/// `angle` moved toward `to` the short way round, by `k` of the gap.
fn toward(angle: f32, to: f32, k: f32) -> f32 {
    let gap = (to - angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    angle + gap * k
}

/// The yaw that looks from `from` at `to` (the pilot camera's: 0 looks toward -Z).
fn yaw_to(from: DVec3, to: DVec3) -> f32 {
    let d = to - from;
    (-d.x as f32).atan2(-d.z as f32)
}

/// While weaving the view swings to stand left of the hero and look past them at the table
/// and the straw man, so all three are right of the plate.
fn frame_view(world: &mut World, weaver: Entity, altar: Option<Entity>) {
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let k = 1.0 - (-SWING * dt).exp();
    let from = world.get::<Transform>(weaver).map(|t| t.translation);
    let at = altar
        .and_then(|a| world.get::<Altar>(a))
        .map(|a| a.stand + DVec3::Y);
    let yaw = from.zip(at).map(|(f, a)| yaw_to(f, a) + LOOK_LEFT);
    let mut q = world.query::<&mut PilotCamera>();
    for mut cam in q.iter_mut(world) {
        if let Some(yaw) = yaw {
            cam.yaw = toward(cam.yaw, yaw, k);
        }
        cam.pitch += (PITCH - cam.pitch) * k;
        cam.shoulder += (SHOULDER - cam.shoulder) * k;
        cam.distance += (BOOM - cam.distance) * k;
    }
}

/// Leaving: the shoulder and the boom swing back to where they were (the boom to the wheel's,
/// should the wheel turn meanwhile). True once there.
fn give_view_back(world: &mut World, shoulder: f32) -> bool {
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let k = 1.0 - (-SWING * dt).exp();
    let boom = world.resource::<View>().boom;
    let mut there = true;
    let mut q = world.query::<&mut PilotCamera>();
    for mut cam in q.iter_mut(world) {
        cam.shoulder += (shoulder - cam.shoulder) * k;
        cam.distance += (boom - cam.distance) * k;
        if (cam.shoulder - shoulder).abs() > 0.01 || (cam.distance - boom).abs() > 0.01 {
            there = false;
        } else {
            cam.shoulder = shoulder;
            cam.distance = boom;
        }
    }
    there
}

// ---------------------------------------------------------------- systems

/// Shows the screen while the hero weaves, draws it again when the crafter changes, swings
/// the view, and closes the crafter on a blow or another menu (`Update`, after the crafter
/// has run).
pub fn update(world: &mut World, mut hurts: Local<MessageCursor<DamageEvent>>) {
    let h = hero(world);
    let hurt = world
        .get_resource::<Messages<DamageEvent>>()
        .is_some_and(|m| {
            hurts
                .read(m)
                .filter(|d| Some(d.target) == h && d.amount > 0.0)
                .count()
                > 0
        });
    // Turned away: nothing learnt to weave from.
    let turned_away = world.resource_mut::<Crafter>().turned_away.take();
    if turned_away.is_some() && turned_away == h {
        toast::notify(
            world,
            ToastKind::Info,
            "spellbook",
            "The stones are silent",
            "You know no magic to weave. Effects are learnt from teachers and books.",
            4.5,
        );
    }
    let c = world.resource::<Crafter>().clone();
    let weaving = c.open && c.weaver.is_some() && c.weaver == h;
    if !weaving {
        let st = world.resource::<Weaving>().clone();
        if st.up {
            screens::hide(world, SCREEN, false);
            // The wheel's boom is the wheel's again; the camera swings back to it below.
            if let Some((_, boom)) = st.view {
                world.resource_mut::<View>().boom = boom;
            }
            let mut st = world.resource_mut::<Weaving>();
            st.up = false;
            st.drawn = None;
            st.back = st.view.is_some();
        }
        if world.resource::<Weaving>().back {
            let shoulder = world
                .resource::<Weaving>()
                .view
                .map_or(view::SHOULDER, |v| v.0);
            // (Into the eyes meanwhile: the view module has set its own shoulder.)
            let first = world.resource::<View>().first;
            if first || give_view_back(world, shoulder) {
                let mut st = world.resource_mut::<Weaving>();
                st.back = false;
                st.view = None;
            }
        }
        return;
    }
    let Some(w) = c.weaver else { return };
    let up = world.resource::<Weaving>().up;
    if !up {
        // Stepping up to the table: out of the eyes, the view borrowed. The boom the wheel
        // asked for is kept to give back, and set to this view's meanwhile, so the view
        // module and this one pull the camera the same way.
        view::third_person(world);
        let shoulder = {
            let mut q = world.query::<&PilotCamera>();
            q.iter(world).next().map_or(view::SHOULDER, |c| c.shoulder)
        };
        let boom = world.resource::<View>().boom;
        world.resource_mut::<View>().boom = BOOM;
        if let Err(e) = screens::show(world, SCREEN, &json!({})) {
            tracing::warn!("weave screen: {e}");
        }
        let woven = world.get::<MagicCaster>(w).map_or(0, crafter::woven);
        let now = drawn(world, &c);
        let mut st = world.resource_mut::<Weaving>();
        st.up = true;
        st.drawn = now;
        // (Back at the table before the view had swung back: the shoulder it was swinging
        // to is still the one to give back.)
        let shoulder = st.view.filter(|_| st.back).map_or(shoulder, |v| v.0);
        st.view = Some((shoulder, boom));
        st.back = false;
        st.woven = woven;
        return;
    }
    // Esc closed the screen, a blow landed, or another menu came up: the weaving is over.
    let gone = screens::find_screen(world, SCREEN).is_none();
    if gone || hurt || (crate::flow::menu_open(world) && !alone(world)) {
        crafter::act_now(world, "close");
        return;
    }
    // A weaving just learnt teaches its school.
    let woven = world.get::<MagicCaster>(w).map_or(0, crafter::woven);
    let before = world.resource::<Weaving>().woven;
    if woven != before {
        world.resource_mut::<Weaving>().woven = woven;
    }
    if woven > before
        && let Some(caster) = world.get::<MagicCaster>(w)
        && let Some(k) = caster.grimoire.iter().rev().find(|k| k.woven)
        && let Ok(spell) = caster.compile(&k.design, 0.0)
    {
        let school = MagicCaster::subclass_of(&k.design);
        let xp = (spell.cost.mana * super::CAST_XP_PER_MANA * WEAVING_TEACHES_CASTS)
            .clamp(1.0, super::MOST_A_SPELL_TEACHES);
        let u = SkillUse::new(w, school.id(), xp).on(format!("weave:{}", k.design.name));
        world.write_message(u);
    }
    let now = drawn(world, &c);
    if world.resource::<Weaving>().drawn != now {
        world.resource_mut::<Weaving>().drawn = now;
        rebuild(world);
    }
    frame_view(world, w, c.altar);
}

/// The world goes on behind the weave screen (`Last`, after the game has stopped its clock for
/// the menu): the clock the menu pause took is given back while this is the only menu up, and
/// taken again if another opens over it. When the screen closes, the menu pause restores the
/// same scale it kept.
pub fn world_goes_on(world: &mut World) {
    if screens::find_screen(world, SCREEN).is_none() {
        return;
    }
    let Some(kept) = world.get_resource::<MenuPause>().and_then(|p| p.resume) else {
        return;
    };
    let alone = alone(world);
    let scale = world.resource::<Time>().base_scale();
    if alone && scale == 0.0 {
        world.resource_mut::<Time>().set_base_scale(kept);
    } else if !alone && scale > 0.0 {
        world.resource_mut::<Time>().set_base_scale(0.0);
    }
}

/// The crafter made the game's (this screen its host, the cap), the screen known to the UI,
/// and [`update`] run. [`register`] adds the clock's part, which needs the game's flow.
pub fn setup(app: &mut App) {
    {
        let mut c = app.world.get_resource_or_insert_with(Crafter::default);
        c.host = Some(SCREEN.into());
        c.most_woven = MOST_WOVEN;
    }
    if let Some(mut reg) = app.world.get_resource_mut::<ScreenRegistry>() {
        reg.add(
            SCREEN,
            "The Spellcrafter at a ring of weaving stones: the spell being woven, its four steps, \
             the parts of the step shown, complexity against the budget, cost, Learn and the \
             keys. Opens by itself while the hero weaves (E at the table stone).",
            "{}",
            build_screen,
        );
    }
    app.init_resource::<Weaving>()
        .add_systems(Update, update.after(crafter::run_crafter));
}

pub fn register(app: &mut App) {
    setup(app);
    app.add_systems(Last, world_goes_on.after(crate::flow::menu_pause));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_turns_the_short_way_and_looks_where_the_camera_does() {
        // Yaw 0 looks toward -Z; a quarter turn left looks toward -X.
        assert!(yaw_to(DVec3::ZERO, DVec3::new(0.0, 0.0, -5.0)).abs() < 1e-6);
        let left = yaw_to(DVec3::ZERO, DVec3::new(-5.0, 0.0, 0.0));
        assert!((left - std::f32::consts::FRAC_PI_2).abs() < 1e-6, "{left}");
        // From just short of a half turn to just past it goes through the half turn, not
        // back round through zero.
        let a = toward(3.0, -3.0, 0.5);
        assert!(a > 3.0, "{a}");
    }

    #[test]
    fn a_weaves_colour_keeps_its_hue_on_the_plate() {
        let fire = tint([1.0, 0.3, 0.05], 0.0).to_srgb8();
        assert!(fire[0] > fire[1] && fire[1] > fire[2], "{fire:?}");
        let lifted = tint([1.0, 0.3, 0.05], 0.6).to_srgb8();
        assert!(lifted[2] > fire[2], "lifted toward white");
    }
}
