//! A thief's hands: the lock screen and the pockets screen, over the rules in
//! [`engine_rpg::thievery`].
//!
//! * **Locks.** E on a locked door or box that has a [`Lock`] opens it with its key if the
//!   player carries one, else the lock screen (`rpg_lock`) when there are picks: a cutaway of
//!   the lock, its pins in their chambers under springs, the shear line across them, the
//!   tension wrench in the keyway and the pick under one pin. A and D (or the arrows) move the
//!   pick, W (or Up, Space) lifts. Loose pins spring up and drop back; the binding one lifts
//!   stiffly, and let go with its top at the shear line it sets, the plug turning a hair. Push
//!   it past and every pin drops; the pick may snap. All set, the plug turns: a door unlocks, a
//!   box opens and is searched. Esc steps back. A door the story locks without a [`Lock`] stays
//!   shut to E, as before.
//! * **Pockets.** Crouched behind someone (or by them asleep), E reaches into their pockets
//!   (`rpg_pockets`): what they carry, worn things dimmed, each with its chance in this moment
//!   (behind them, the light on you, how alert they are). Lift takes it; a hand felt takes
//!   nothing, and they raise the hue. Under them, SLIP IN: what you carry loose, stolen things
//!   first, to leave on them instead ([`crate::blame`]).

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::MoveIntent;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::Portal;
use engine_npc::days::{Activity, Phase as DayPhase, ResidentState};
use engine_rpg::thievery::{self, Lock, Moment, PickNote, PickSession};
use engine_rpg::{Belongings, RpgEvent, RpgEvents, RpgRecords};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::kit::meridian::Colors;
use engine_ui::node::{Node, Screen, Text};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Fill, Material, MaterialKind, Pick, Shadow, Val};
use engine_ui::text::{BOOK_FONT, TITLE_FONT};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::doors::Hinged;
use crate::flow::hero;
use crate::people::{Fallen, Person};

/// The lock screen.
pub const LOCK_SCREEN: &str = "rpg_lock";
/// The pockets screen.
pub const POCKETS_SCREEN: &str = "rpg_pockets";

// ---------------------------------------------------------------------------- the lock screen

/// The cutaway's size, logical px.
const STAGE: [f32; 2] = [940.0, 450.0];
/// The housing's top and the plug's top (the shear line), the keyway's top.
const CHAMBER_TOP: f32 = 66.0;
const SHEAR_Y: f32 = 206.0;
const KEYWAY_TOP: f32 = 302.0;
/// A pin's full travel, px.
const TRAVEL: f32 = 72.0;
const DRIVER_LEN: f32 = 66.0;
const PIN_W: f32 = 26.0;
const CHAMBER_W: f32 = 38.0;
/// The pick's rest line in the keyway.
const PICK_Y: f32 = 320.0;

/// A lock being picked.
#[derive(Resource, Debug, Clone)]
pub struct Picking {
    pub target: Entity,
    pub name: String,
    pub session: PickSession,
    /// Seconds of shake left (an overset), of glow at the line (a set), pick gone (a snap).
    pub shake: f32,
    pub glow: f32,
    pub pick_gone: f32,
    /// Seconds until the screen closes on its own (opened, or the last pick gone).
    pub closing: Option<f32>,
    /// What the hands feel, in words.
    pub said: String,
    pub said_tone: i8,
    /// Held as it is (a still for the tour): the keys do nothing and nothing moves.
    pub still: bool,
    /// Seconds the screen has been up.
    pub t: f32,
    /// The screen's nodes by id.
    nodes: HashMap<String, Entity>,
}

/// A name as a title: its first letter capital ("halfbell cell door" reads "Halfbell cell door").
pub(crate) fn first_up(name: String) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => name,
    }
}

/// The pin centres across the stage.
fn pin_x(pins: usize, i: usize) -> f32 {
    let spacing = if pins > 1 {
        (560.0 / (pins - 1) as f32).min(116.0)
    } else {
        0.0
    };
    520.0 - spacing * (pins.saturating_sub(1)) as f32 * 0.5 + spacing * i as f32
}

/// A key pin's length: its top at the shear line when lifted by its shear height.
fn key_len(shear: f32) -> f32 {
    KEYWAY_TOP - SHEAR_Y - shear * TRAVEL
}

fn steel(lit: bool) -> Fill {
    if lit {
        Fill::Linear {
            from: Color::hex(0xf4e3a2),
            to: Color::hex(0xb08a38),
            angle_deg: 0.0,
        }
    } else {
        Fill::Linear {
            from: Color::hex(0xe2e5e8),
            to: Color::hex(0x7d838a),
            angle_deg: 0.0,
        }
    }
}

fn block(id: &str, x: f32, y: f32, w: f32, h: f32) -> El {
    El::new()
        .id(id)
        .with_style(move |s| s.at(x, y).size(w, h))
        .pick_ignore()
}

/// The cutaway: housing, plug, keyway, chambers with springs, drivers and key pins, the shear
/// line, the wrench and the pick.
fn stage(p: &Picking) -> El {
    let s = &p.session;
    let n = s.pins();
    let mut stage = El::new()
        .id("lock_stage")
        .with_style(|st| st.size(STAGE[0], STAGE[1]).pick(Pick::Ignore));
    // The housing: a plate of dark old iron in a gold edge (engine_ui's gilt plate), the
    // chambers bored down through it.
    stage = stage.child(block("lock_housing", 104.0, 18.0, 822.0, 402.0).paint("gilt_plate"));
    // The plug, turned in the housing: worn bronze, its top the shear line.
    stage = stage.child(
        block("lock_plug", 138.0, SHEAR_Y, 754.0, 150.0).with_style(|st| {
            st.radius(Corners::all(8.0))
                .background(Fill::Linear {
                    from: Color::hex(0x5e4826),
                    to: Color::hex(0x1c140a),
                    angle_deg: 90.0,
                })
                .material(Material::new(MaterialKind::Metal).strength(0.7))
                .border(1.0, Color::hex(0xc9a86a).with_alpha(0.45))
                .shadow(Shadow::new(Color::hexa(0x000000a0), 10.0, 2.0))
        }),
    );
    // The keyway, where the pick and the wrench go in.
    stage = stage.child(
        block("lock_keyway", 138.0, KEYWAY_TOP, 754.0, 38.0).with_style(|st| {
            st.radius(Corners::all(5.0)).background(Fill::Linear {
                from: Color::hex(0x070504),
                to: Color::hex(0x1e150b),
                angle_deg: 90.0,
            })
        }),
    );
    for i in 0..n {
        let x = pin_x(n, i);
        // The chamber, bored through housing and plug.
        stage = stage.child(
            block(
                &format!("lock_chamber_{i}"),
                x - CHAMBER_W * 0.5,
                CHAMBER_TOP,
                CHAMBER_W,
                KEYWAY_TOP - CHAMBER_TOP,
            )
            .with_style(|st| {
                st.radius(Corners::all(4.0))
                    .background(Fill::Linear {
                        from: Color::hex(0x0b0806),
                        to: Color::hex(0x241a0e),
                        angle_deg: 0.0,
                    })
                    .border(1.0, Color::hexa(0x00000090))
            }),
        );
        // The spring: coils that close up as the pin rises.
        let mut spring = block(
            &format!("lock_spring_{i}"),
            x - 11.0,
            CHAMBER_TOP + 2.0,
            22.0,
            40.0,
        )
        .with_style(|st| {
            st.column()
                .justify(engine_ui::style::Justify::SpaceBetween)
                .align_items(Align::Center)
        });
        for _ in 0..7 {
            spring = spring.child(
                El::new()
                    .with_style(|st| {
                        st.size(20.0, 3.0)
                            .radius(Corners::all(1.5))
                            .background(Color::hex(0xb9bec4))
                            .rotate_deg(-8.0)
                    })
                    .pick_ignore(),
            );
        }
        stage = stage.child(spring);
        // The driver pin (steel) on the key pin (brass, rounded at the bottom).
        stage = stage.child(
            block(
                &format!("lock_driver_{i}"),
                x - PIN_W * 0.5,
                0.0,
                PIN_W,
                DRIVER_LEN,
            )
            .with_style(|st| {
                st.radius(Corners::all(3.0))
                    .background(steel(false))
                    .border(1.0, Color::hexa(0x00000070))
            }),
        );
        stage = stage.child(
            block(
                &format!("lock_key_{i}"),
                x - PIN_W * 0.5,
                0.0,
                PIN_W,
                key_len(s.shear[i]),
            )
            .with_style(|st| {
                st.radius(Corners([3.0, 3.0, 13.0, 13.0]))
                    .background(Fill::Linear {
                        from: Color::hex(0xf0cd78),
                        to: Color::hex(0x9c7428),
                        angle_deg: 0.0,
                    })
                    .border(1.0, Color::hexa(0x00000070))
            }),
        );
    }
    // The shear line across the chambers.
    stage = stage.child(
        block("lock_shear", 138.0, SHEAR_Y - 1.5, 754.0, 3.0).with_style(|st| {
            st.background(Color::hexa(0xf5cf6a70)).shadow(Shadow::new(
                Color::hexa(0xf5cf6a00),
                12.0,
                0.0,
            ))
        }),
    );
    // The tension wrench: its foot in the bottom of the keyway, its arm hanging out below.
    stage = stage
        .child(
            block("lock_wrench_foot", 128.0, 330.0, 64.0, 9.0)
                .with_style(|st| st.radius(Corners::all(2.0)).background(steel(false))),
        )
        .child(
            block("lock_wrench_arm", 128.0, 330.0, 10.0, 104.0)
                .with_style(|st| st.radius(Corners::all(2.0)).background(steel(false))),
        );
    // The pick: its handle out of the lock, the shaft along the keyway, the hook up.
    stage = stage
        .child(
            block("lock_pick_handle", 0.0, PICK_Y - 8.0, 120.0, 20.0).with_style(|st| {
                st.radius(Corners::all(8.0))
                    .background(Fill::Linear {
                        from: Color::hex(0x3a2b1c),
                        to: Color::hex(0x120c07),
                        angle_deg: 90.0,
                    })
                    .border(1.0, Color::hex(0x5e4630))
            }),
        )
        .child(
            block("lock_pick_shaft", 116.0, PICK_Y - 2.0, 300.0, 6.0)
                .with_style(|st| st.radius(Corners::all(3.0)).background(steel(false))),
        )
        .child(
            block("lock_pick_hook", 300.0, KEYWAY_TOP, 9.0, 20.0).with_style(|st| {
                st.radius(Corners([4.5, 4.5, 1.0, 1.0]))
                    .background(steel(false))
            }),
        );
    stage
}

fn lock_content(world: &World, p: &Picking) -> El {
    let level = p.session.level;
    let lockcraft = hero_skill(world, "lockcraft");
    let picks = hero_of(world).map_or(0, |h| thievery::picks(world, h));
    // Gilt: spaced gold capitals, the lock's name in inscriptional capitals, the flourish.
    let header = El::new()
        .class("col")
        .with_style(|s| s.align_items(Align::Center).gap(2.0))
        .child(
            El::text("PICKING THE LOCK")
                .text_style(|t| t.nowrap().caps(0.3).shadow())
                .with_style(|s| {
                    s.font_size(14.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::gold_light())
                })
                .pick_ignore(),
        )
        .child(
            El::text(&p.name)
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(40.0)
                        .font_family(TITLE_FONT)
                        .color(Color::hex(0xf2e2b6))
                })
                .pick_ignore(),
        )
        .child(
            El::text(format!(
                "{} lock  ·  {} pins  ·  Lockcraft {lockcraft}",
                thievery::lock_word(level),
                p.session.pins()
            ))
            .text_style(|t| t.nowrap().shadow())
            .with_style(|s| {
                s.font_size(17.0)
                    .font_family(BOOK_FONT)
                    .color(engine_ui::gilt::tan())
            })
            .pick_ignore(),
        )
        .child(
            El::icon("gilt_flourish")
                .with_style(|s| s.size(360.0, 45.0))
                .pick_ignore(),
        );
    let note = El::text(&p.said)
        .id("lock_note")
        .text_style(|t| t.italic().nowrap().shadow())
        .with_style(|s| {
            s.font_size(25.0)
                .font_family(BOOK_FONT)
                .color(Colors::text())
                .min_height(32.0)
        })
        .pick_ignore();
    let picks_row = El::new()
        .class("row")
        .with_style(|s| s.gap(8.0).align_items(Align::Center))
        .child(
            El::icon("lockpick")
                .with_style(|s| s.size(26.0, 26.0))
                .pick_ignore(),
        )
        .child(
            El::text(format!("Lockpicks ×{picks}"))
                .id("lock_picks")
                .text_style(|t| t.bold().nowrap())
                .with_style(|s| {
                    s.font_size(17.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::ivory())
                })
                .pick_ignore(),
        );
    let hints = El::new()
        .class("row")
        .with_style(|s| s.gap(26.0).align_items(Align::Center))
        .child(picks_row)
        .child(widgets::key_hint2(["A", "D"], ["", ""], "Move the pick"))
        .child(widgets::key_hint("W", "", "Lift (let go at the line)"))
        .child(widgets::key_hint("Esc", "", "Step back"));
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .center()
                .gap(14.0)
                .pick(Pick::Ignore)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.78)))
        .child(header)
        .child(stage(p))
        .child(note)
        .child(hints)
}

fn hero_of(world: &World) -> Option<Entity> {
    let mut q = world.try_query_filtered::<Entity, With<crate::Hero>>()?;
    q.iter(world).next()
}

fn hero_skill(world: &World, skill: &str) -> u32 {
    hero_of(world)
        .and_then(|h| world.get::<engine_rpg::Skills>(h))
        .map_or(0, |s| s.level(skill))
}

/// `rpg_lock {}` (the lock in [`Picking`]).
pub fn build_lock_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let p = world
        .get_resource::<Picking>()
        .cloned()
        .ok_or("no lock being picked")?;
    let content = lock_content(world, &p);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: LOCK_SCREEN.into(),
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(content),
    )?;
    let nodes = sp.ids.clone();
    if let Some(mut p) = world.get_resource_mut::<Picking>() {
        p.nodes = nodes;
    }
    let mut p = world.resource::<Picking>().clone();
    draw(world, &mut p);
    sp.root.ok_or_else(|| "the lock screen is empty".into())
}

/// Puts the lock screen up for `target` in the player's hands.
pub fn open_lock_screen(world: &mut World, target: Entity) -> Result<(), String> {
    let h = hero(world).ok_or("no player")?;
    let session = thievery::session(world, h, target).ok_or("no lock there")?;
    world.insert_resource(Picking {
        target,
        name: first_up(thievery::lock_name(world, target)),
        session,
        shake: 0.0,
        glow: 0.0,
        pick_gone: 0.0,
        closing: None,
        said: "Turn the wrench a hair. Feel for the pin that binds.".into(),
        said_tone: 0,
        still: false,
        t: 0.0,
        nodes: HashMap::new(),
    });
    if let Some(e) = screens::find_screen(world, LOCK_SCREEN) {
        screens::close_screen(world, e, true);
    }
    // Down on one knee at it, the picks in hand (delve.rs's cues).
    crate::delve::kneel_at_lock(world, target);
    screens::show(world, LOCK_SCREEN, &json!({})).map(|_| ())
}

fn set_box(
    world: &mut World,
    nodes: &HashMap<String, Entity>,
    id: &str,
    f: impl FnOnce(&mut Node),
) {
    if let Some(&e) = nodes.get(id)
        && let Some(mut n) = world.get_mut::<Node>(e)
    {
        f(&mut n);
    }
}

fn px(v: f32) -> Option<Val> {
    Some(Val::Px(v))
}

/// Moves the pins, springs and pick to the session, and the words.
/// Where pin `i`'s key pin and driver tops are drawn. A set pin's driver rests on the plug's edge
/// above the line and its key pin falls back to the keyway, unless the pick is still under it.
fn pin_tops(s: &PickSession, i: usize) -> (f32, f32) {
    let set = s.set[i];
    let key_lift = if set && i != s.at { 0.0 } else { s.lift[i] };
    let key_top = SHEAR_Y + (s.shear[i] - key_lift) * TRAVEL;
    let driver_top = if set {
        SHEAR_Y - DRIVER_LEN
    } else {
        key_top - DRIVER_LEN
    };
    (key_top, driver_top)
}

fn draw(world: &mut World, p: &mut Picking) {
    let s = &p.session;
    let n = s.pins();
    let nodes = p.nodes.clone();
    for i in 0..n {
        let x = pin_x(n, i);
        let set = s.set[i];
        let (key_top, driver_top) = pin_tops(s, i);
        set_box(world, &nodes, &format!("lock_key_{i}"), |nd| {
            nd.style.top = px(key_top);
        });
        set_box(world, &nodes, &format!("lock_driver_{i}"), |nd| {
            nd.style.top = px(driver_top);
            nd.style.background = Some(steel(set));
        });
        set_box(world, &nodes, &format!("lock_spring_{i}"), |nd| {
            nd.style.height = px((driver_top - CHAMBER_TOP - 3.0).max(8.0));
        });
        let glow = if set {
            Fill::Linear {
                from: Color::hex(0x1a1408),
                to: Color::hex(0x4a3c12),
                angle_deg: 0.0,
            }
        } else {
            Fill::Linear {
                from: Color::hex(0x0b0806),
                to: Color::hex(0x241a0e),
                angle_deg: 0.0,
            }
        };
        set_box(world, &nodes, &format!("lock_chamber_{i}"), |nd| {
            nd.style.background = Some(glow);
        });
        let _ = x;
    }
    // The pick under its pin, the hook up to the pin's foot.
    let x = pin_x(n, s.at);
    let foot = KEYWAY_TOP - s.lift[s.at] * TRAVEL;
    let gone = p.pick_gone > 0.0;
    let alpha = if gone { 0.0 } else { 1.0 };
    set_box(world, &nodes, "lock_pick_hook", |nd| {
        nd.style.left = px(x - 4.5);
        nd.style.top = px(foot);
        nd.style.height = px((PICK_Y + 2.0 - foot).max(6.0));
        nd.style.opacity = Some(alpha);
    });
    set_box(world, &nodes, "lock_pick_shaft", |nd| {
        nd.style.width = px((x - 112.0).max(10.0));
        nd.style.opacity = Some(alpha);
    });
    set_box(world, &nodes, "lock_pick_handle", |nd| {
        nd.style.opacity = Some(alpha);
    });
    // The line glows when the binding pin is at it, and on a set.
    let at_line = s.note == Some(PickNote::AtLine) && s.lifting;
    let glow = if at_line { 1.0 } else { p.glow.clamp(0.0, 1.0) };
    let a = (0x60 as f32 + glow * 0x9f as f32) as u32;
    set_box(world, &nodes, "lock_shear", |nd| {
        nd.style.background = Some(Fill::Solid(Color::hexa(0xf5cf6a00 | a)));
        nd.style.shadow = Some(Shadow::new(
            Color::hexa(0xf5cf6a00 | (glow * 200.0) as u32),
            14.0 + glow * 10.0,
            0.0,
        ));
    });
    // An overset shakes the whole lock.
    let shake = if p.shake > 0.0 {
        (p.t * 70.0).sin() * 7.0 * (p.shake / 0.35)
    } else {
        0.0
    };
    set_box(world, &nodes, "lock_stage", |nd| {
        nd.style.translate = Some([shake, 0.0]);
    });
    let tone = match p.said_tone {
        1 => engine_ui::gilt::gold_light(),
        -1 => Color::hex(0xe0907a),
        _ => engine_ui::gilt::ivory(),
    };
    let said = p.said.clone();
    if let Some(&e) = nodes.get("lock_note") {
        if let Some(mut t) = world.get_mut::<Text>(e)
            && t.text != said
        {
            t.text = said;
        }
        if let Some(mut nd) = world.get_mut::<Node>(e) {
            nd.style.color = Some(tone);
        }
    }
    let picks = hero_of(world).map_or(0, |h| thievery::picks(world, h));
    if let Some(&e) = nodes.get("lock_picks")
        && let Some(mut t) = world.get_mut::<Text>(e)
    {
        let want = format!("Lockpicks ×{picks}");
        if t.text != want {
            t.text = want;
        }
    }
}

/// The hands at the lock (`Update`): keys move and lift the pick, the session feels it, the
/// screen shows it; an open lock opens its door or box.
pub fn pick_update(world: &mut World) {
    let Some(mut p) = world.get_resource::<Picking>().cloned() else {
        return;
    };
    if screens::find_screen(world, LOCK_SCREEN).is_none() {
        world.remove_resource::<Picking>();
        return;
    }
    let Some(h) = hero(world) else {
        return;
    };
    let dt = world
        .resource::<Time>()
        .real_delta_secs()
        .clamp(0.0, 1.0 / 20.0);
    p.t += dt;
    p.shake = (p.shake - dt).max(0.0);
    p.glow = (p.glow - dt * 1.5).max(0.0);
    p.pick_gone = (p.pick_gone - dt).max(0.0);
    if let Some(left) = p.closing.as_mut() {
        *left -= dt;
        if *left <= 0.0 {
            let target = p.target;
            let opened = p.session.opened;
            world.remove_resource::<Picking>();
            screens::hide(world, LOCK_SCREEN, false);
            if opened {
                after_open(world, h, target);
            }
            return;
        }
    }
    let (left, right, lift) =
        world
            .get_resource::<ButtonInput<KeyCode>>()
            .map_or((false, false, false), |k| {
                (
                    k.just_pressed(KeyCode::A) || k.just_pressed(KeyCode::ArrowLeft),
                    k.just_pressed(KeyCode::D) || k.just_pressed(KeyCode::ArrowRight),
                    k.pressed(KeyCode::W)
                        || k.pressed(KeyCode::ArrowUp)
                        || k.pressed(KeyCode::Space),
                )
            });
    if p.still {
        draw(world, &mut p);
        world.insert_resource(p);
        return;
    }
    let busy = p.closing.is_some() || p.pick_gone > 0.0;
    if !busy {
        let n = p.session.pins();
        if left && p.session.at > 0 {
            let to = p.session.at - 1;
            p.session.move_to(to);
        }
        if right && p.session.at + 1 < n {
            let to = p.session.at + 1;
            p.session.move_to(to);
        }
    }
    let felt = p.session.step(dt, lift && !busy);
    hands_feel(world, &mut p, h, felt);
    draw(world, &mut p);
    world.insert_resource(p);
}

/// The words for what the pick felt, and what follows from it.
fn hands_feel(world: &mut World, p: &mut Picking, h: Entity, felt: Option<PickNote>) {
    let say = |p: &mut Picking, s: &str, tone: i8| {
        p.said = s.into();
        p.said_tone = tone;
    };
    match felt {
        Some(PickNote::Set) => {
            p.glow = 1.0;
            let left = p.session.pins() - p.session.set_count();
            say(
                p,
                &format!("Click. It sets, and the plug gives a hair. {left} to go."),
                1,
            );
        }
        Some(PickNote::Opened) => {
            p.glow = 1.0;
            say(p, "The plug turns. The lock is open.", 1);
            p.closing = Some(1.0);
            let _ = call(
                world,
                "rpg.picked",
                json!({"target": p.target.to_bits(), "opened": true}),
            );
        }
        Some(PickNote::Overset) => {
            p.shake = 0.35;
            say(p, "Too far. The plug slips back and every pin drops.", -1);
        }
        Some(PickNote::Broke) => {
            p.shake = 0.35;
            p.pick_gone = 0.8;
            crate::delve::pick_snapped(world);
            let _ = call(
                world,
                "rpg.picked",
                json!({"target": p.target.to_bits(), "broken": 1}),
            );
            if thievery::picks(world, h) == 0 {
                say(p, "The pick snaps. That was your last.", -1);
                p.closing = Some(1.4);
            } else {
                say(
                    p,
                    "The pick snaps, and the pins drop. You take another.",
                    -1,
                );
            }
        }
        _ => {
            if p.session.lifting && p.closing.is_none() {
                match p.session.note {
                    Some(PickNote::Loose) => {
                        say(p, "Loose. It springs up and drops back: not this one.", 0)
                    }
                    Some(PickNote::Binding) => say(p, "Stiff. This one binds...", 0),
                    Some(PickNote::AtLine) => say(p, "It gives at the line. Let go.", 1),
                    _ => {}
                }
            }
        }
    }
}

fn call(world: &mut World, api: &str, args: Value) -> Result<Value, String> {
    engine::core::registry::call_api(world, api, args)
}

/// An opened lock: a door unlocks and swings open, a box is searched.
fn after_open(world: &mut World, h: Entity, target: Entity) {
    if let Some(mut hinged) = world.get_mut::<Hinged>(target) {
        hinged.locked = false;
        if let Some(mut portal) = world.get_mut::<Portal>(target) {
            portal.open = 1.0;
        }
        return;
    }
    if world.get::<engine_rpg::ItemContainer>(target).is_some() {
        let from = world
            .get::<GlobalTransform>(h)
            .map_or(DVec3::ZERO, |g| g.translation());
        world.write_message(Interact {
            actor: h,
            target,
            from,
        });
    }
}

// ------------------------------------------------------------------------------- doors

/// A door's lock is its door's: locked, it stays shut (`Update`, before the doors swing).
pub fn sync_locks(mut doors: Query<(&Lock, &mut Hinged), Changed<Lock>>) {
    for (lock, mut h) in &mut doors {
        if h.locked != lock.locked {
            h.locked = lock.locked;
        }
    }
}

/// A locked door with a lock says what E does: unlock it (its key carried) or pick it
/// (`Update`, after the doors swing).
pub fn door_verbs(world: &mut World) {
    let Some(h) = hero(world) else {
        return;
    };
    let mut q = world.query::<(Entity, &Lock, &Hinged, &Interactable)>();
    let doors: Vec<(Entity, Lock, Hinged, String)> = q
        .iter(world)
        .map(|(e, l, hg, i)| (e, l.clone(), *hg, i.verb.clone()))
        .collect();
    for (e, lock, hg, verb) in doors {
        // Knocked at (the household in): knock.rs says so.
        if world.get::<crate::knock::KnockHere>(e).is_some() {
            continue;
        }
        let want = if hg.locked {
            if thievery::has_key(world, h, &lock) {
                "Unlock".to_string()
            } else {
                format!("Pick the lock ({})", thievery::lock_word(lock.level))
            }
        } else if hg.angle > 0.5 {
            "Shut".into()
        } else {
            "Open".into()
        };
        if verb != want
            && let Some(mut i) = world.get_mut::<Interactable>(e)
        {
            i.verb = want;
        }
    }
}

/// E on a locked door with a lock: its key opens it, else the lock is felt for
/// ([`RpgEvent::Locked`], which opens the lock screen) (`Update`).
pub fn use_locked_doors(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let (Some(lock), Some(hg)) = (
            world.get::<Lock>(u.target).cloned(),
            world.get::<Hinged>(u.target).copied(),
        ) else {
            continue;
        };
        if !hg.locked
            || world.get::<crate::knock::KnockHere>(u.target).is_some()
            || world.get::<Unlocking>(u.target).is_some()
        {
            continue;
        }
        // Trespass: no lock keeps an Ascendant of it out.
        if engine_rpg::ascension::trespass(world, u.actor, u.target) {
            if let Some(mut h) = world.get_mut::<Hinged>(u.target) {
                h.locked = false;
            }
            continue;
        }
        if thievery::has_key(world, u.actor, &lock) && unlock_by_hand(world, u.target, u.actor) {
            continue;
        }
        if thievery::has_key(world, u.actor, &lock) {
            let _ = call(
                world,
                "rpg.unlock",
                json!({"who": u.actor.to_bits(), "target": u.target.to_bits()}),
            );
            // Unlocked now, the doors' own use opens it this same press.
            if let Some(mut h) = world.get_mut::<Hinged>(u.target) {
                h.locked = false;
            }
        } else {
            world.resource_mut::<RpgEvents>().push(RpgEvent::Locked {
                who: u.actor,
                target: u.target,
                lock: lock.level,
            });
        }
    }
}

/// The key being turned in a door by hand (the animation's `unlock_door`), then the door
/// pushed open (`open_door`).
#[derive(Component, Debug, Clone, Copy)]
pub struct Unlocking {
    pub by: Entity,
    pub t: f32,
    turned: bool,
}

/// The hero turns their key in `door` from where they stand, where the door clips fit: square
/// to it, the key from the belt into the lock and turned twice, then the door pushed open.
/// False if the clip doesn't fit from their side (the key then opens it at once).
pub fn unlock_by_hand(world: &mut World, door: Entity, by: Entity) -> bool {
    if world.get::<crate::Hero>(by).is_none() || world.get::<Unlocking>(door).is_some() {
        return false;
    }
    let Some(at) = world
        .get::<Transform>(by)
        .map(|t| t.translation - DVec3::Y * 0.95)
    else {
        return false;
    };
    let k = crate::takedown::scale(world, by);
    let Some((feet, face, true)) = crate::doors::door_spot(world, door, at, k) else {
        return false;
    };
    crate::flow::place_hero(world, by, feet, face);
    world.write_message(engine::world::animation::AnimationTrigger {
        entity: by,
        name: engine_anim::build::humanoid::UNLOCK_DOOR.into(),
    });
    world.entity_mut(door).insert(Unlocking {
        by,
        t: 0.0,
        turned: false,
    });
    true
}

/// The key turns home at the clip's `unlocked`, and once it is put away the door is pushed
/// open (`Update`).
pub fn unlocking(world: &mut World) {
    use engine_anim::build::humanoid::{UNLOCK_SECS, UNLOCKED_AT};
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Unlocking)> = world
        .query::<(Entity, &Unlocking)>()
        .iter(world)
        .map(|(e, u)| (e, *u))
        .collect();
    for (door, mut u) in all {
        u.t += dt;
        if !u.turned && u.t >= UNLOCKED_AT {
            u.turned = true;
            let _ = call(
                world,
                "rpg.unlock",
                json!({"who": u.by.to_bits(), "target": door.to_bits()}),
            );
            if let Some(mut h) = world.get_mut::<Hinged>(door) {
                h.locked = false;
            }
            if let Some(mut l) = world.get_mut::<Lock>(door) {
                l.locked = false;
            }
        }
        if u.t >= UNLOCK_SECS {
            world.entity_mut(door).remove::<Unlocking>();
            if !crate::doors::push_open(world, door, u.by)
                && let Some(mut p) = world.get_mut::<Portal>(door)
            {
                p.open = 1.0;
            }
        } else {
            world.entity_mut(door).insert(u);
        }
    }
}

/// A lock felt by the player: the lock screen, if there are picks to try it with (`Update`).
pub fn locked_events(world: &mut World, mut cursor: Local<MessageCursor<RpgEvent>>) {
    let evs: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => cursor.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else {
        return;
    };
    for ev in evs {
        let RpgEvent::Locked { who, target, .. } = ev else {
            continue;
        };
        if who != h || world.contains_resource::<Picking>() {
            continue;
        }
        let at_once = {
            let skills = world.get::<engine_rpg::Skills>(h);
            thievery::lock_on(world, target)
                .is_some_and(|l| thievery::opens_at_once(skills, l.level))
        };
        if at_once {
            let _ = call(
                world,
                "rpg.pick_lock",
                json!({"who": h.to_bits(), "target": target.to_bits()}),
            );
            after_open(world, h, target);
            continue;
        }
        if thievery::picks(world, h) == 0 {
            toast::notify(
                world,
                ToastKind::Info,
                "lockpick",
                "",
                "You have no lockpicks",
                2.4,
            );
            continue;
        }
        if let Err(e) = open_lock_screen(world, target) {
            tracing::warn!("lock screen: {e}");
        }
    }
}

// ------------------------------------------------------------------------------- pockets

/// The one reach into someone's pockets: an entity at their waist, offered while the player is
/// crouched behind them (or by them asleep).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Pockets {
    pub victim: Option<Entity>,
    /// The victim whose own use (talk) this reach hushed, to give back when it moves on.
    pub hushed: Option<Entity>,
}

/// Someone's pockets on the screen.
#[derive(Resource, Debug, Clone)]
pub struct Pocketing {
    pub victim: Entity,
    pub name: String,
    pub moment: Moment,
}

/// How many of the hero's things the pockets screen offers to slip in.
const SLIPS_SHOWN: usize = 3;
/// How near, m, and how far round behind them the player must be.
const POCKET_REACH: f64 = 1.5;
/// How much further an offered reach holds (m), so it doesn't flicker at its edge.
const POCKET_SLACK: f64 = 0.3;
const BEHIND_DOT: f32 = -0.25;

/// The player is crouched.
fn crouched(world: &World, h: Entity) -> bool {
    world.get::<MoveIntent>(h).is_some_and(|m| m.crouch)
}

/// Whether `victim` sleeps (in their bed, or a potion's sleep), or lies out cold.
fn asleep(world: &World, victim: Entity) -> bool {
    world
        .get::<ResidentState>(victim)
        .is_some_and(|s| s.activity == Activity::Sleep && s.phase == DayPhase::Using)
        || engine_rpg::takedowns::senseless(world, victim)
}

/// How alert someone is by what they are doing (and by what their mind is at: fighting,
/// searching, suspicious), 0..1.
fn alert(world: &World, victim: Entity) -> f32 {
    let mind: f32 = world
        .get::<engine_npc::NpcBrain>(victim)
        .map_or(0.0, |b| match b.alert {
            engine_npc::AlertLevel::Combat => 1.0,
            engine_npc::AlertLevel::Searching => 0.85,
            engine_npc::AlertLevel::Suspicious => 0.55,
            engine_npc::AlertLevel::Relaxed => 0.0,
        });
    // A place roused by a body found is watchful all night.
    let roused = world
        .get::<Transform>(victim)
        .map_or(0.0, |t| crate::bodies::roused_at(world, t.translation));
    // One who doesn't forget (watch.rs): watchful, and more so while looking round.
    let wary = crate::watch::aware(world, victim);
    (mind.max(by_day(world, victim)) + roused + wary).min(1.0)
}

/// How alert someone is by what they are doing in their day, 0..1.
fn by_day(world: &World, victim: Entity) -> f32 {
    match world.get::<ResidentState>(victim).map(|s| s.activity) {
        Some(Activity::Sleep) => 0.0,
        Some(Activity::Hue | Activity::Wary | Activity::Roused | Activity::Fire) => 1.0,
        Some(Activity::Guard | Activity::Hide) => 0.5,
        Some(Activity::Work | Activity::Eat | Activity::Worship) => 0.1,
        Some(Activity::Inn | Activity::Chat) => 0.2,
        _ => 0.25,
    }
}

/// The moment of a lift from `victim`, as it stands.
pub fn moment(world: &World, h: Entity, victim: Entity) -> Moment {
    moment_from(world, h, victim, 0.0)
}

/// [`moment`], counting the player behind `victim` up to `slack` further round their side.
fn moment_from(world: &World, h: Entity, victim: Entity, slack: f32) -> Moment {
    let (Some(me), Some(them)) = (world.get::<Transform>(h), world.get::<Transform>(victim)) else {
        return Moment::default();
    };
    let to_me = (me.translation - them.translation).as_vec3();
    let to_me = Vec3::new(to_me.x, 0.0, to_me.z).normalize_or_zero();
    let facing = them.rotation * Vec3::NEG_Z;
    let facing = Vec3::new(facing.x, 0.0, facing.z).normalize_or_zero();
    let sleeping = asleep(world, victim);
    Moment {
        aware: alert(world, victim),
        asleep: sleeping,
        behind: facing.dot(to_me) < BEHIND_DOT + slack,
        light: crate::sneak::light_on(world, h),
    }
}

/// Offers the back of whoever the crouched player is behind (their pockets and the
/// takedowns; a foe's takedowns alone), or of a sleeper (`Update`).
pub fn pocket_prompt(world: &mut World) {
    let Some(h) = hero(world) else {
        return;
    };
    let me = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    // The reach itself: made once, moved to the victim's waist.
    let mut q = world.query::<(Entity, &Pockets)>();
    let reach = q.iter(world).next().map(|(e, p)| (e, *p));
    let offered = reach.and_then(|r| r.1.victim);
    let mut best: Option<(f64, Entity)> = None;
    // Not while the hands are full: mid-takedown, a body over the shoulder or by the arms.
    let hands_full = crate::takedown::busy(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::strip::stripping(world).is_some();
    if crouched(world, h) && !hands_full {
        let mut q = world.query_filtered::<(Entity, &Transform), (
            Or<(With<Person>, With<engine_npc::NpcWeapon>)>,
            Without<Fallen>,
            Without<crate::Hero>,
        )>();
        let near: Vec<(Entity, DVec3)> = q
            .iter(world)
            .map(|(e, t)| (e, t.translation))
            .filter(|(e, at)| {
                // Whoever is offered keeps it a little further (no flicker at the edge).
                let slack = if offered == Some(*e) {
                    POCKET_SLACK
                } else {
                    0.0
                };
                let d = *at - me;
                DVec2::new(d.x, d.z).length() < POCKET_REACH + slack && d.y.abs() < 1.2
            })
            .collect();
        for (e, at) in near {
            let m = moment_from(world, h, e, if offered == Some(e) { 0.2 } else { 0.0 });
            if !(m.behind || m.asleep)
                || (!m.asleep && m.aware >= engine_rpg::takedowns::ON_GUARD)
                || world
                    .get::<engine_rpg::Vitals>(e)
                    .is_some_and(|v| v.health <= 0.0)
            {
                continue;
            }
            let d = (at - me).length();
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, e));
            }
        }
    }
    let victim = best.map(|b| b.1);
    let reach = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("pockets"),
                    Pockets::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Pick their pockets".into(),
                        reach_m: 1.6,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, Pockets::default())
        }
    };
    let (pe, was) = reach;
    // The person's own use (talk) steps aside while their pockets are offered: hushed every frame
    // (their talk may come after the offer), given back when the offer moves on.
    let mut hushed = was.hushed;
    if let Some(old) = was.hushed
        && victim != Some(old)
    {
        if let Some(mut i) = world.get_mut::<Interactable>(old) {
            i.enabled = true;
        }
        hushed = None;
    }
    if let Some(v) = victim
        && let Some(mut i) = world.get_mut::<Interactable>(v)
        && i.enabled
    {
        i.enabled = false;
        hushed = Some(v);
    }
    if hushed != was.hushed
        && let Some(mut p) = world.get_mut::<Pockets>(pe)
    {
        p.hushed = hushed;
    }
    if was.victim != victim {
        let name = victim
            .and_then(|v| world.get::<Name>(v))
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        if let Some(mut p) = world.get_mut::<Pockets>(pe) {
            p.victim = victim;
        }
        let pockets = victim.is_some_and(|v| world.get::<Belongings>(v).is_some());
        if let Some(mut i) = world.get_mut::<Interactable>(pe) {
            i.enabled = victim.is_some();
            i.verb = if pockets {
                format!("Steal from or take down {name}")
            } else {
                format!("Take {name} down")
            };
        }
    }
    if let Some(v) = victim {
        let at = world
            .get::<Transform>(v)
            .map_or(DVec3::ZERO, |t| t.translation);
        let waist = at + DVec3::Y * 0.95;
        let t = Transform::from_translation(waist);
        world.entity_mut(pe).insert((t, GlobalTransform::from(t)));
    }
}

/// E on the reach opens the pockets screen (`Update`).
pub fn use_pockets(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let Some(victim) = world.get::<Pockets>(u.target).and_then(|p| p.victim) else {
            continue;
        };
        if let Err(e) = open_pockets(world, victim) {
            tracing::warn!("pockets: {e}");
        }
    }
}

/// Puts `victim`'s pockets on the screen, in this moment.
pub fn open_pockets(world: &mut World, victim: Entity) -> Result<(), String> {
    let h = hero(world).ok_or("no player")?;
    let name = world
        .get::<Name>(victim)
        .map_or("Someone".into(), |n| n.as_str().to_string());
    let m = moment(world, h, victim);
    world.insert_resource(Pocketing {
        victim,
        name,
        moment: m,
    });
    if let Some(e) = screens::find_screen(world, POCKETS_SCREEN) {
        screens::close_screen(world, e, true);
    }
    screens::show(world, POCKETS_SCREEN, &json!({})).map(|_| ())
}

/// A chance as a word and its colour.
fn chance_look(c: f32) -> (Color, &'static str) {
    if c <= 0.0 {
        (Color::hex(0x6d6a66), "")
    } else if c >= 0.6 {
        (Color::hex(0x8fc27a), "likely")
    } else if c >= 0.3 {
        (Color::hex(0xe2b85a), "a risk")
    } else {
        (Color::hex(0xe0715c), "unlikely")
    }
}

/// The line under a thing in someone's pockets: why it can't be taken, else its weight and worth
/// (a purse's worth is in its name; a thing of no worth shows none).
fn pocket_detail(p: &thievery::InPocket, records: &RpgRecords) -> String {
    let weapon = records
        .items
        .get(&p.item)
        .is_some_and(|d| d.category == "weapon");
    if p.worn {
        "worn: only the perk Strip takes that".into()
    } else if p.chance <= 0.0 && weapon {
        "a weapon: only the perk Lift weapons and components takes that".into()
    } else if p.chance <= 0.0 {
        "your hands can't take that yet".into()
    } else if p.item == "chit" || p.value_chits == 0 {
        format!("{:.2} kg", p.weight_kg)
    } else {
        format!(
            "{:.2} kg  ·  {}",
            p.weight_kg,
            engine_rpg::items::money_text(p.value_chits)
        )
    }
}

/// What a thing of the hero's to slip in is: whose it was, its weight.
fn slip_detail(world: &World, p: &thievery::InPocket) -> String {
    let whose = hero_of(world)
        .and_then(|h| world.get::<Belongings>(h))
        .and_then(|b| {
            b.stacks
                .iter()
                .filter(|s| s.item == p.item && s.worn.is_none())
                .find_map(|s| s.stolen_from.clone())
        });
    match whose {
        Some(o) => format!(
            "stolen from {}  ·  {:.2} kg",
            engine_rpg::owner_words(&o),
            p.weight_kg
        ),
        None if p.chance <= 0.0 => "your hands can't slip that in yet".into(),
        None => format!("yours  ·  {:.2} kg", p.weight_kg),
    }
}

/// One thing in their pockets to lift, or (`slip`) one of the hero's to slip in.
fn pocket_row(world: &World, p: &thievery::InPocket, records: &RpgRecords, slip: bool) -> El {
    let (color, word) = chance_look(p.chance);
    let icon = if p.item == "chit" {
        "coins"
    } else {
        records
            .items
            .get(&p.item)
            .map_or("backpack", crate::mirror::icon_for)
    };
    let name = if p.item == "chit" {
        format!("Purse ({})", engine_rpg::items::money_text(p.value_chits))
    } else if p.count > 1 {
        format!("{} ×{}", p.name, p.count)
    } else {
        p.name.clone()
    };
    let detail = if slip {
        slip_detail(world, p)
    } else {
        pocket_detail(p, records)
    };
    let dim = p.chance <= 0.0;
    let pct = (p.chance * 100.0).round() as u32;
    let mut row = El::new()
        .class("row m_tile")
        .with_style(move |s| {
            s.width(620.0)
                .gap(14.0)
                .padding([10.0, 14.0, 10.0, 14.0])
                .align_items(Align::Center)
                .opacity(if dim { 0.55 } else { 1.0 })
        })
        .child(
            El::icon(icon)
                .with_style(|s| s.size(34.0, 34.0))
                .pick_ignore(),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.grow(1.0).gap(2.0))
                .child(
                    El::text(name)
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| {
                            s.font_size(19.0)
                                .font_family(BOOK_FONT)
                                .color(engine_ui::gilt::ivory())
                        })
                        .pick_ignore(),
                )
                .child(
                    El::text(detail)
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(13.0).color(Colors::text_dim()))
                        .pick_ignore(),
                ),
        );
    if !dim {
        // The chance: a bar and its number.
        row = row.child(
            El::new()
                .class("col")
                .with_style(|s| s.width(130.0).gap(4.0).align_items(Align::End))
                .child(
                    El::text(format!("{pct}%  {word}"))
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(move |s| s.font_size(15.0).color(color))
                        .pick_ignore(),
                )
                .child(
                    El::new()
                        .with_style(|s| {
                            s.size(130.0, 6.0)
                                .radius(Corners::all(3.0))
                                .background(Color::hexa(0xffffff18))
                        })
                        .child(
                            El::new()
                                .with_style(move |s| {
                                    s.size(130.0 * p_clamp(pct), 6.0)
                                        .radius(Corners::all(3.0))
                                        .background(color)
                                })
                                .pick_ignore(),
                        )
                        .pick_ignore(),
                ),
        );
        let (id, action, verb) = if slip {
            ("slip", "rpg.pocket.plant", "Slip in")
        } else {
            ("lift", "rpg.pocket.lift", "Lift")
        };
        row = row.child(
            El::new()
                .class("m_button_dark")
                .id(format!("{id}_{}", p.item))
                .on_click(format!("{action}:{}", p.item))
                .focusable(true)
                .child(
                    El::text(verb)
                        .text_style(|t| t.semibold().nowrap())
                        .pick_ignore(),
                ),
        );
    }
    row
}

fn p_clamp(pct: u32) -> f32 {
    (pct as f32 / 100.0).clamp(0.02, 1.0)
}

/// The moment in words: "Behind her · in the dark · unaware".
fn moment_words(m: &Moment) -> String {
    let mut out = Vec::new();
    out.push(if m.asleep {
        "asleep"
    } else if m.behind {
        "behind them"
    } else {
        "in front of them"
    });
    out.push(match m.light {
        l if l < 0.2 => "in the dark",
        l if l < 0.45 => "in shadow",
        l if l < 0.75 => "in the light",
        _ => "in full light",
    });
    if !m.asleep {
        out.push(match m.aware {
            a if a < 0.15 => "busy with their own",
            a if a < 0.4 => "unaware",
            a if a < 0.8 => "watchful",
            _ => "on their guard",
        });
    }
    out.join("  ·  ")
}

/// A small gilt label over a part of the screen.
fn section_label(text: &str) -> El {
    El::text(text)
        .text_style(|t| t.nowrap().caps(0.25).shadow())
        .with_style(|s| {
            s.font_size(12.0)
                .font_family(BOOK_FONT)
                .color(engine_ui::gilt::gold_light())
                .margin([6.0, 0.0, 0.0, 0.0])
        })
        .pick_ignore()
}

/// One takedown on the screen: what, with what, the chance, how loud and the crime; dimmed
/// with why not when it can't be done.
fn takedown_tile(o: &engine_rpg::takedowns::Odds) -> El {
    let can = o.can();
    let (color, word) = chance_look(o.chance);
    let pct = (o.chance * 100.0).round() as u32;
    let line = if can {
        let mut parts = vec![o.noise.to_string()];
        if o.hours[1] > 0.0 {
            parts.push(format!("out {:.0} to {:.0} h", o.hours[0], o.hours[1]));
        }
        if !o.crime.is_empty() {
            parts.push(format!("seen: {}", o.crime));
        }
        parts.join("  ·  ")
    } else {
        first_up(o.why_not.clone())
    };
    let mut tile = El::new()
        .class("col m_tile")
        .id(format!("takedown_{}", o.how.id()))
        .with_style(move |s| {
            s.width(196.0)
                .gap(3.0)
                .padding([10.0, 12.0, 10.0, 12.0])
                .opacity(if can { 1.0 } else { 0.5 })
        })
        .child(
            El::text(o.how.word())
                .text_style(|t| t.bold().nowrap())
                .with_style(|s| {
                    s.font_size(20.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::ivory())
                })
                .pick_ignore(),
        )
        .child(
            El::text(first_up(o.with.clone()))
                .text_style(|t| t.nowrap())
                .with_style(|s| s.font_size(13.0).color(engine_ui::gilt::tan()))
                .pick_ignore(),
        );
    if can {
        tile = tile.child(
            El::text(format!("{pct}%  {word}"))
                .text_style(|t| t.semibold().nowrap())
                .with_style(move |s| s.font_size(15.0).color(color))
                .pick_ignore(),
        );
    }
    tile = tile.child(
        El::text(line)
            .with_style(|s| s.font_size(12.0).color(Colors::text_dim()))
            .pick_ignore(),
    );
    if can {
        tile = tile
            .on_click(format!("rpg.takedown:{}", o.how.id()))
            .focusable(true);
    }
    tile
}

fn pockets_content(world: &World, p: &Pocketing) -> El {
    let Some(h) = hero_of(world) else {
        return El::new();
    };
    let records = world.resource::<RpgRecords>().clone();
    let has_pockets = world.get::<Belongings>(p.victim).is_some();
    let list = thievery::pockets(world, h, p.victim, p.moment);
    let mut rows = El::new().class("col").with_style(|s| s.gap(8.0));
    // The takedowns: choke, knock out, kill, each with its chance, noise and crime.
    let odds = engine_rpg::takedowns::odds(world, h, p.victim, p.moment);
    rows = rows.child(section_label("TAKE THEM DOWN"));
    let mut strip = El::new()
        .class("row")
        .with_style(|s| s.gap(16.0).width(620.0));
    for o in &odds {
        strip = strip.child(takedown_tile(o));
    }
    rows = rows.child(strip);
    if has_pockets {
        rows = rows.child(section_label("POCKETS"));
        for item in &list {
            rows = rows.child(pocket_row(world, item, &records, false));
        }
        if list.is_empty() {
            rows = rows.child(
                El::text("Nothing in them but lint.")
                    .with_style(|s| s.font_size(17.0).color(Colors::text_dim()))
                    .pick_ignore(),
            );
        }
        // What the hero could slip in (blame.rs): stolen things first, a few.
        let slips = thievery::slips(world, h, p.victim, p.moment);
        if !slips.is_empty() {
            rows = rows.child(section_label("SLIP IN"));
            for item in slips.iter().take(SLIPS_SHOWN) {
                rows = rows.child(pocket_row(world, item, &records, true));
            }
        }
    }
    let skill = hero_skill(world, "pickpocket");
    // A gilt plate: spaced gold capitals, whose pockets in inscriptional capitals, the
    // moment in the serif, the flourish, then the rows.
    let pouch = engine_ui::kit::meridian::plate()
        .class("col")
        .with_style(|s| {
            s.padding([26.0, 32.0, 26.0, 32.0])
                .gap(6.0)
                .align_items(Align::Center)
        })
        .child(
            El::text("FROM BEHIND")
                .text_style(|t| t.nowrap().caps(0.3).shadow())
                .with_style(|s| {
                    s.font_size(13.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::gold_light())
                })
                .pick_ignore(),
        )
        .child(
            El::text(p.name.clone())
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(34.0)
                        .font_family(TITLE_FONT)
                        .color(Color::hex(0xf2e2b6))
                })
                .pick_ignore(),
        )
        .child(
            El::text(moment_words(&p.moment))
                .text_style(|t| t.italic().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(17.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::tan())
                })
                .pick_ignore(),
        )
        .child(
            El::icon("gilt_flourish")
                .with_style(|s| s.size(320.0, 40.0).margin([0.0, 0.0, 8.0, 0.0]))
                .pick_ignore(),
        )
        .child(rows);
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .center()
                .gap(14.0)
                .pick(Pick::Ignore)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.6)))
        .child(pouch)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(26.0).align_items(Align::Center))
                .child(
                    El::text(format!("Pickpocket {skill}"))
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(|s| s.font_size(15.0).color(Colors::text_dim()))
                        .pick_ignore(),
                )
                .child(widgets::key_hint("Esc", "", "Step back")),
        )
}

/// `rpg_pockets {}` (the pockets in [`Pocketing`]).
pub fn build_pockets_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let p = world
        .get_resource::<Pocketing>()
        .cloned()
        .ok_or("no pockets open")?;
    let content = pockets_content(world, &p);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: POCKETS_SCREEN.into(),
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(content),
    )?;
    sp.root.ok_or_else(|| "the pockets screen is empty".into())
}

/// Lift from the pockets on the screen (the screen's `rpg.pocket.lift:<item>`).
pub fn lift(world: &mut World, item: &str) -> Result<(), String> {
    let p = world
        .get_resource::<Pocketing>()
        .cloned()
        .ok_or("no pockets open")?;
    let h = hero(world).ok_or("no player")?;
    let r = thievery::pickpocket(world, h, p.victim, item, p.moment, None)?;
    if r["caught"].as_bool() == Some(true) {
        // Felt: the hand comes away empty and the screen goes.
        world.remove_resource::<Pocketing>();
        screens::hide(world, POCKETS_SCREEN, false);
        return Ok(());
    }
    if r["ok"].as_bool() == Some(false) {
        return Err(r["why"].as_str().unwrap_or("can't").to_string());
    }
    // Lifted: the pockets again, lighter.
    if let Some(root) = screens::find_screen(world, POCKETS_SCREEN) {
        let content = pockets_content(world, &p);
        let _ = engine_ui::el::replace_children(
            world,
            root,
            &[El::new().class("screen").child(content)],
        );
    }
    Ok(())
}

/// Slip a thing of the hero's into the pockets on the screen (the screen's
/// `rpg.pocket.plant:<item>`): unfelt it is theirs to carry (story event `planted`: actor the
/// hero, target them, item the thing, place whose it was); felt, the screen goes as for a lift.
pub fn plant(world: &mut World, item: &str) -> Result<(), String> {
    let p = world
        .get_resource::<Pocketing>()
        .cloned()
        .ok_or("no pockets open")?;
    let h = hero(world).ok_or("no player")?;
    let r = thievery::plant(world, h, p.victim, item, p.moment, None)?;
    after_plant(world, h, &p, item, &r)
}

/// What a plant's result `r` does to the screen and the story.
pub fn after_plant(
    world: &mut World,
    h: Entity,
    p: &Pocketing,
    item: &str,
    r: &Value,
) -> Result<(), String> {
    if r["caught"].as_bool() == Some(true) {
        world.remove_resource::<Pocketing>();
        screens::hide(world, POCKETS_SCREEN, false);
        return Ok(());
    }
    if r["ok"].as_bool() == Some(false) {
        return Err(r["why"].as_str().unwrap_or("can't").to_string());
    }
    world.write_message(engine::world::StoryEvent {
        kind: "planted".into(),
        actor: Some(h),
        target: Some(p.victim),
        item: item.into(),
        place: r["stolen_from"].as_str().unwrap_or_default().into(),
        ..Default::default()
    });
    if let Some(root) = screens::find_screen(world, POCKETS_SCREEN) {
        let content = pockets_content(world, p);
        let _ = engine_ui::el::replace_children(
            world,
            root,
            &[El::new().class("screen").child(content)],
        );
    }
    Ok(())
}

/// The thief's screens and systems.
pub fn register(app: &mut App) {
    {
        let mut reg = app.world.resource_mut::<ScreenRegistry>();
        reg.add(
            LOCK_SCREEN,
            "Picking a lock: its pins in a cutaway, the shear line, the pick and the wrench.",
            "{}",
            build_lock_screen,
        );
        reg.add(
            POCKETS_SCREEN,
            "Someone's pockets: what they carry and the chance at each, Lift to take it; what \
             you carry, Slip in to leave it on them.",
            "{}",
            build_pockets_screen,
        );
    }
    app.add_systems(
        Update,
        (
            sync_locks.before(crate::doors::swing_doors),
            use_locked_doors.before(crate::doors::use_doors),
            unlocking.after(crate::doors::swing_doors),
            locked_events,
            pick_update,
            door_verbs.after(crate::doors::swing_doors),
            pocket_prompt,
            use_pockets,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::halfbell::{CELL_DOOR, CELL_KEY, HALFBELL};
    use crate::stage::Site;
    use engine::core::time::TimeSource;
    use engine::world::Interactor;

    fn app() -> App {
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
        app.insert_resource(Site::VALLEY);
        crate::doors::register(&mut app);
        app.add_systems(
            Update,
            (
                sync_locks.before(crate::doors::swing_doors),
                use_locked_doors.before(crate::doors::use_doors),
                unlocking.after(crate::doors::swing_doors),
                door_verbs.after(crate::doors::swing_doors),
            ),
        );
        app.add_systems(Startup, crate::halfbell::build);
        app.update_n(3);
        app
    }

    fn door(app: &mut App) -> Entity {
        let mut q = app.world.query::<(Entity, &Name)>();
        q.iter(&app.world)
            .find(|(_, n)| n.as_str() == CELL_DOOR)
            .map(|(e, _)| e)
            .expect("the cell door")
    }

    fn press_e(app: &mut App, actor: Entity, target: Entity) {
        app.world.write_message(Interact {
            actor,
            target,
            from: DVec3::ZERO,
        });
        app.update_n(2);
    }

    #[test]
    fn a_locked_cell_door_offers_its_lock_and_opens_to_its_key() {
        let mut app = app();
        let records = app.world.resource::<RpgRecords>().clone();
        let mut bag = Belongings::default();
        bag.add(&records, "lockpicks", 3, None).unwrap();
        let inside = Site::VALLEY.at(HALFBELL + DVec3::new(1.75, 0.0, -9.3));
        let hero = app
            .world
            .spawn((
                crate::Hero,
                Interactor,
                Name::new("Wren"),
                Transform::from_translation(inside),
                bag,
            ))
            .id();
        let cell = door(&mut app);
        engine::core::registry::call_api(
            &mut app.world,
            "game.door",
            json!({"name": CELL_DOOR, "open": false, "locked": true}),
        )
        .unwrap();
        app.update_n(60);
        let use_it = app.world.get::<Interactable>(cell).unwrap().clone();
        assert!(use_it.enabled, "a door with a lock can be tried");
        assert_eq!(use_it.verb, "Pick the lock (Adept)");

        // E without the key: the lock is felt (and the lock screen opens in the game).
        press_e(&mut app, hero, cell);
        let felt = app.world.resource::<engine_rpg::RpgLog>().events.iter().any(|(_, ev)| {
            matches!(ev, RpgEvent::Locked { target, lock: 55, .. } if *target == cell)
        });
        assert!(felt, "the lock is felt");
        assert!(app.world.get::<Hinged>(cell).unwrap().locked);
        assert!(app.world.get::<Portal>(cell).unwrap().open < 0.5);

        // With the key: Unlock, and the door swings open on the same press.
        app.world
            .get_mut::<Belongings>(hero)
            .unwrap()
            .add(&records, CELL_KEY, 1, None)
            .unwrap();
        app.update();
        assert_eq!(app.world.get::<Interactable>(cell).unwrap().verb, "Unlock");
        press_e(&mut app, hero, cell);
        // (By hand where the door clips fit: the key turned, then the door pushed.)
        app.update_n(300);
        assert!(!app.world.get::<Lock>(cell).unwrap().locked);
        assert!(!app.world.get::<Hinged>(cell).unwrap().locked);
        assert!(app.world.get::<Portal>(cell).unwrap().open > 0.5, "open");
        assert_eq!(app.world.get::<Interactable>(cell).unwrap().verb, "Shut");
    }

    #[test]
    fn the_cutaway_puts_every_pin_across_the_line_at_rest() {
        for pins in 2..=6 {
            let xs: Vec<f32> = (0..pins).map(|i| pin_x(pins, i)).collect();
            assert!(xs.windows(2).all(|w| w[1] - w[0] > CHAMBER_W));
            assert!(xs[0] > 200.0 && xs[pins - 1] < 860.0, "{xs:?}");
        }
        for shear in [0.35_f32, 0.8] {
            // At rest the driver crosses the shear line (the plug can't turn) ...
            let key_top = SHEAR_Y + shear * TRAVEL;
            assert!(key_top - DRIVER_LEN < SHEAR_Y && key_top > SHEAR_Y);
            // ... and lifted to its line, the key pin's top is on it.
            assert!((key_top - shear * TRAVEL - SHEAR_Y).abs() < 1e-3);
            assert!(key_len(shear) > 30.0);
            // Fully lifted, the spring still has room.
            assert!(SHEAR_Y + (shear - 1.0) * TRAVEL - DRIVER_LEN > CHAMBER_TOP + 8.0);
        }
    }

    #[test]
    fn crouched_behind_someone_their_pockets_are_offered_in_place_of_their_talk() {
        let mut world = World::new();
        let hero = world
            .spawn((
                crate::Hero,
                Transform::from_translation(DVec3::new(0.8, 0.0, 0.0)),
                MoveIntent {
                    crouch: true,
                    ..Default::default()
                },
            ))
            .id();
        // Facing -X (forward is -Z turned a quarter), the player at +X behind him.
        let guard = world
            .spawn((
                Person { id: "hob".into() },
                Name::new("Hob Garrow"),
                Belongings::default(),
                Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            ))
            .id();
        let offer = |world: &mut World| {
            pocket_prompt(world);
            let mut q = world.query::<(&Pockets, &Interactable)>();
            q.iter(world)
                .next()
                .map(|(p, i)| (p.victim, i.enabled, i.verb.clone()))
        };
        assert_eq!(
            offer(&mut world),
            Some((
                Some(guard),
                true,
                "Steal from or take down Hob Garrow".into()
            ))
        );
        // His talk comes a frame later (the story gives it): it steps aside too.
        world.entity_mut(guard).insert(Interactable::new("Talk"));
        offer(&mut world);
        assert!(!world.get::<Interactable>(guard).unwrap().enabled);
        // A step back past the reach holds the offer a little ...
        world.get_mut::<Transform>(hero).unwrap().translation.x = 1.65;
        assert_eq!(offer(&mut world).unwrap().0, Some(guard));
        // ... and round in front of him it goes, and his talk comes back.
        world.get_mut::<Transform>(hero).unwrap().translation = DVec3::new(-0.8, 0.0, 0.0);
        assert_eq!(offer(&mut world).unwrap().0, None);
        assert!(world.get::<Interactable>(guard).unwrap().enabled);
        // Standing up, nobody's pockets are offered.
        world.get_mut::<Transform>(hero).unwrap().translation.x = 0.8;
        assert_eq!(offer(&mut world).unwrap().0, Some(guard));
        world.get_mut::<MoveIntent>(hero).unwrap().crouch = false;
        assert_eq!(offer(&mut world).unwrap().0, None);
    }

    #[test]
    fn a_set_pin_holds_its_driver_above_the_line_and_drops_its_key_pin() {
        let mut s = PickSession::new(55, 7, 0, false, 1.0);
        let first = s.binding().unwrap();
        s.set[first] = true;
        s.lift[first] = s.shear[first];
        // With the pick still under it, the key pin's top is on the line under its driver.
        s.at = first;
        let (key, driver) = pin_tops(&s, first);
        assert!((key - SHEAR_Y).abs() < 1e-3 && (driver + DRIVER_LEN - SHEAR_Y).abs() < 1e-3);
        // The pick gone, the key pin falls back to the keyway and the driver stays up.
        s.at = (first + 1) % s.pins();
        let (key, driver) = pin_tops(&s, first);
        assert!(
            (key + key_len(s.shear[first]) - KEYWAY_TOP).abs() < 1e-3,
            "{key}"
        );
        assert!((driver + DRIVER_LEN - SHEAR_Y).abs() < 1e-3);
        // A pin not set rides on its key pin.
        let other = s.at;
        let (key, driver) = pin_tops(&s, other);
        assert!((key - DRIVER_LEN - driver).abs() < 1e-3);
    }
}
