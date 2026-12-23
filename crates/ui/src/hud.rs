//! The in-game HUD and world markers.
//!
//! `ui.show {"screen": "hud"}` opens a HUD bound to [`UiData`] paths, so a game only writes
//! numbers (`ui.set_data {"path": "player.health", "value": 40}`) and the HUD follows:
//!
//! | Part | Data |
//! |---|---|
//! | Vitals (top left) | `player.{name, level, health, health_max, shield, shield_max, stamina, stamina_max, xp, xp_max}` |
//! | Compass (top) | `player.heading_deg`, plus the [`MapData`] waypoint and discovered places |
//! | Minimap (top right) | the player's planet and position in [`MapData`] |
//! | Quest tracker (right) | `quest.{title, step, progress, progress_max}`, distance from the waypoint |
//! | Hotbar (bottom) | `abilities[i].{icon, key, cooldown, total}`, `player.{mana, mana_max}` |
//! | Prompt (center) | `prompt.{key, pad, verb, target}` (hidden while `verb` is empty) |
//! | Time readout (bottom left) | the engine's time scale (shown while time is dilated), `player.speed` |
//! | Weapon (bottom right) | `weapon.{name, icon, ammo, reserve, grenades}` |
//!
//! The HUD writes `nav.waypoint_distance`, `nav.waypoint_text` and `time.scale` for other
//! layouts to bind to.
//!
//! World markers ([`Marker`] + [`WorldAnchor`]) are nameplates and objective icons pinned to
//! world positions or entities: `hud.marker {"title": "Relay Tower", "icon": "marker_quest",
//! "position": [120, 30, -800], "clamp": true}`.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::color::Color;
use crate::data::UiData;
use crate::draw::{DrawCtx, Painters};
use crate::el::{self, El};
use crate::map::{self, MapData};
use crate::node::*;
use crate::screens;
use crate::style::{Align, Corners, Fill, Justify, Pick, Position, Shadow, pct};
use crate::theme::Theme;
use crate::toast::{self, ToastKind};
use crate::widgets::{Bar, Cooldown, KeyHint};

// ------------------------------------------------------------------------------ components

/// A heading strip (`paint: "compass"`): ticks, cardinal letters, the waypoint and nearby
/// places by bearing.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Compass {
    /// Data path of the heading in degrees (0 = north, clockwise).
    pub bind: String,
    /// Degrees of heading visible across the strip.
    pub fov_deg: f32,
}

impl Default for Compass {
    fn default() -> Self {
        Self {
            bind: "player.heading_deg".into(),
            fov_deg: 150.0,
        }
    }
}

/// A round minimap (`paint: "minimap"`) of the player's planet around their position, north
/// up, with discovered places and the waypoint.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Minimap {
    /// Degrees of latitude across the map.
    pub span_deg: f32,
    /// Data path of the player's heading (turns the player arrow).
    pub heading: String,
}

impl Default for Minimap {
    fn default() -> Self {
        Self {
            span_deg: 9.0,
            heading: "player.heading_deg".into(),
        }
    }
}

/// A crosshair (`paint: "crosshair"`); `spread` 0..1 (or `bind`) opens the gap.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Crosshair {
    pub spread: f32,
    pub bind: String,
}

/// The grapple's sight (`paint: "grapple_sight"`): a small mark at the middle of the view
/// that says whether the grapple would hook what it points at, in the active preset's look.
/// It reads Movement's `GrappleAim` (`bind`, `$GrappleAim` by default: `active`, `ready`,
/// `charge`, `hooked`, `distance_m`, `range_m`), so a game drawing it turns Movement's own
/// reticle off (`$GrappleReticle.enabled = false`). In range the four ticks close in and a
/// ring lights in the accent with the distance under it; out of range they spread and dim;
/// while the grapple cools down the ring fills back in; with the hook out it stays lit.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrappleSight {
    pub bind: String,
    /// Eased 0..1 toward ready (drawn state, kept by the painter).
    #[serde(skip)]
    pub open: f32,
}

impl Default for GrappleSight {
    fn default() -> Self {
        Self {
            bind: "$GrappleAim".into(),
            open: 0.0,
        }
    }
}

/// A ring gauge of the engine's time scale (`paint: "time_gauge"`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct TimeGauge;

/// A world marker: icon, title and distance over a world point. Spawn it as a top-level node
/// with a [`WorldAnchor`] (see [`marker_el`] and `hud.marker`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub color: Color,
    pub show_distance: bool,
    /// Show it even while the HUD screen is closed. By default markers belong to the HUD and
    /// fade in and out with it.
    pub always: bool,
    /// The marker stands for the map's waypoint: while the waypoint is on the player's planet
    /// it shows the distance to it rather than to its anchor, so a beacon placed in the
    /// direction of a far place reads the same as the compass and quest tracker.
    pub waypoint: bool,
    /// `"speech"`: drawn as a speech bubble over its anchor (the title as the speaker's name,
    /// the subtitle as the words; [`crate::bubbles`]) instead of an icon and a title.
    /// `"map"`: nothing over its anchor; only the compass, minimaps and maps show it (a gilt
    /// picture as its icon is drawn as it is there: your horse).
    pub style: String,
}

impl Default for Marker {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            icon: "marker_quest".into(),
            color: Color::hex(0xe8b65a),
            show_distance: true,
            always: false,
            waypoint: false,
            style: String::new(),
        }
    }
}

/// The distance label inside a marker.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MarkerDistance;

/// The edge arrow inside a marker (shown while the marker is clamped to the screen edge).
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MarkerArrow;

// --------------------------------------------------------------------------------- helpers

/// "45 m", "1.2 km", "1,240 km".
pub fn format_distance(m: f64) -> String {
    if !m.is_finite() {
        return "-".into();
    }
    if m < 1000.0 {
        format!("{:.0} m", m.max(0.0))
    } else if m < 10_000.0 {
        format!("{:.1} km", m / 1000.0)
    } else {
        format!(
            "{} km",
            crate::data::group_thousands(format!("{:.0}", m / 1000.0))
        )
    }
}

fn data_f64(world: &World, path: &str) -> Option<f64> {
    if path.is_empty() {
        return None;
    }
    crate::data::lookup_f64(world, path)
}

#[allow(clippy::too_many_arguments)]
fn bar(
    bind: &str,
    max: &str,
    color: Color,
    color2: Color,
    height: f32,
    segments: u32,
    low: f32,
    label: bool,
) -> El {
    El::new()
        .class("bar_track")
        .paint("bar")
        .attach(
            "Bar",
            &Bar {
                segments,
                low,
                label,
                ..Bar::bound(bind, max, color, color2)
            },
        )
        .with_style(|s| {
            let s = s
                .width(pct(100.0))
                .height(height)
                .radius(Corners::all(height * 0.5));
            // A thin bar has no room for the track's border and padding: the fill would be
            // a hairline.
            if height < 9.0 {
                s.padding(0.0)
                    .border(0.0, Color::TRANSPARENT)
                    .background(Color::WHITE.fade(0.1))
            } else {
                s
            }
        })
}

fn hud_panel() -> El {
    El::new().class("hud_panel")
}

// ------------------------------------------------------------------------------------ HUD

fn vitals(p: &crate::theme::Palette, portrait: &str) -> El {
    let avatar = El::new()
        .with_style(|s| s.size(76.0, 76.0))
        .child(
            El::icon(portrait)
                .with_style(|s| {
                    s.size(76.0, 76.0)
                        .radius(Corners::all(38.0))
                        .background(Fill::Radial {
                            inner: p.info.fade(0.35),
                            outer: Color::hexa(0x0a1220ff),
                        })
                        .border(2.0, p.accent.fade(0.85))
                        .shadow(Shadow::glow(p.accent.fade(0.3), 10.0))
                })
                .component("Icon", json!({"name": portrait, "cover": true}))
                .pick_ignore(),
        )
        .child(
            El::text("{player.level}")
                .class("badge")
                .text_style(|t| t.tabular().nowrap())
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .right(-4.0)
                        .bottom(-2.0)
                        .min_width(26.0)
                        .height(22.0)
                        .radius(Corners::all(11.0))
                        .background(Fill::vertical(p.accent_light, p.accent_dark))
                        .border(1.5, Color::hex(0x0b1019))
                        .color(Color::hex(0x1a1206))
                        .font_size(12.0)
                })
                .pick_ignore(),
        );
    let bars = El::new()
        .class("col")
        .with_style(|s| s.gap(7.0).width(300.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.align_items(Align::End).gap(8.0))
                .child(
                    El::text("{player.name}")
                        .text_style(|t| t.bold().nowrap().shadow())
                        .with_style(|s| s.font_size(17.0).grow(1.0)),
                )
                .child(
                    El::text("[color=#8a94a8]SHIELD[/color] {player.shield:0}")
                        .text_style(|t| t.tabular().nowrap())
                        .with_style(|s| s.font_size(11.0).font_weight(700).color(p.info)),
                ),
        )
        .child(bar(
            "player.health",
            "player.health_max",
            Color::hex(0xd8433a),
            Color::hex(0xff8a5c),
            16.0,
            10,
            0.3,
            true,
        ))
        .child(bar(
            "player.shield",
            "player.shield_max",
            Color::hex(0x2f8fe0),
            Color::hex(0x7fe0ff),
            8.0,
            6,
            0.0,
            false,
        ))
        .child(bar(
            "player.stamina",
            "player.stamina_max",
            Color::hex(0x7fbf3f),
            Color::hex(0xd8e86a),
            5.0,
            0,
            0.0,
            false,
        ));
    hud_panel()
        .id("hud_vitals")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(32.0)
                .top(28.0)
                .row()
                .align_items(Align::Center)
                .gap(16.0)
                .padding([14.0, 18.0, 16.0, 14.0])
        })
        .child(avatar)
        .child(bars)
        .child(
            // Experience along the bottom edge.
            El::new()
                .class("bar_track")
                .paint("bar")
                .attach(
                    "Bar",
                    &Bar::bound("player.xp", "player.xp_max", p.accent_dark, p.accent_light),
                )
                .with_style(|s| {
                    s.position(Position::Absolute)
                        .left(14.0)
                        .right(14.0)
                        .bottom(-1.0)
                        .height(3.0)
                        .border(0.0, Color::TRANSPARENT)
                        .background(Color::WHITE.fade(0.06))
                        .padding(0.0)
                })
                .tooltip("Experience", "{player.xp:0} / {player.xp_max:0}"),
        )
}

fn compass() -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(22.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("hud_compass")
                .paint("compass")
                .attach("Compass", &Compass::default())
                .with_style(|s| s.size(620.0, 62.0).pick(Pick::Ignore)),
        )
}

fn minimap(p: &crate::theme::Palette) -> El {
    El::new()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(32.0)
                .top(26.0)
                .align_items(Align::Center)
                .gap(10.0)
        })
        .child(
            El::new()
                .id("hud_minimap")
                .paint("minimap")
                .attach("Minimap", &Minimap::default())
                .tooltip("Minimap", "[color=#8a94a8]M[/color] opens the map")
                .on_click("ui.show:map")
                .focusable(false)
                .with_style(|s| {
                    s.size(220.0, 220.0)
                        .radius(Corners::all(110.0))
                        .shadow(Shadow::new(Color::hexa(0x00000088), 18.0, 4.0))
                }),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.align_items(Align::Center).gap(1.0))
                .child(
                    El::text("{location.name}")
                        .text_style(|t| t.semibold().nowrap().shadow())
                        .with_style(|s| s.font_size(15.0)),
                )
                .child(
                    El::text("{location.region}  ·  {location.time}")
                        .text_style(|t| t.nowrap().shadow().tabular())
                        .with_style(|s| s.font_size(12.0).font_weight(600).color(p.text_dim)),
                ),
        )
}

fn quest_tracker(p: &crate::theme::Palette) -> El {
    El::new()
        .id("hud_quest")
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(32.0)
                .top(318.0)
                .width(300.0)
                .gap(7.0)
                .padding([14.0, 16.0])
                .radius(Corners::all(12.0))
                .background(Fill::Linear {
                    from: Color::hexa(0x080c1400),
                    to: Color::hexa(0x080c14b8),
                    angle_deg: 0.0,
                })
                .border(0.0, Color::TRANSPARENT)
        })
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0))
                .child(
                    El::icon("marker_quest")
                        .with_style(|s| s.size(16.0, 16.0))
                        .pick_ignore(),
                )
                .child(
                    El::text("QUEST")
                        .class("label_caps")
                        .text_style(|t| t.nowrap().shadow())
                        .with_style(|s| s.color(p.accent)),
                )
                .child(El::new().with_style(|s| s.grow(1.0)))
                .child(
                    El::text("{nav.waypoint_text}")
                        .text_style(|t| t.tabular().nowrap().shadow())
                        .with_style(|s| s.font_size(13.0).font_weight(700).color(p.accent_light)),
                ),
        )
        .child(
            El::text("{quest.title}")
                .text_style(|t| t.bold().shadow())
                .with_style(|s| s.font_size(18.0).color(p.accent_light)),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0).align_items(Align::Start))
                .child(El::new().with_style(|s| {
                    s.size(10.0, 10.0)
                        .margin([5.0, 0.0, 0.0, 2.0])
                        .radius(Corners::all(2.0))
                        .border(1.5, p.accent.fade(0.9))
                        .rotate_deg(45.0)
                }))
                .child(
                    El::text("{quest.step}")
                        .text_style(|t| t.shadow().line_height(1.35))
                        .with_style(|s| s.font_size(14.0).color(p.text).grow(1.0).shrink(1.0)),
                ),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(10.0).margin([2.0, 0.0, 0.0, 20.0]))
                .child(
                    El::new().with_style(|s| s.grow(1.0)).child(
                        El::new()
                            .class("bar_track")
                            .paint("bar")
                            .attach(
                                "Bar",
                                &Bar {
                                    unit_ticks: true,
                                    ..Bar::bound(
                                        "quest.progress",
                                        "quest.progress_max",
                                        p.accent_dark,
                                        p.accent,
                                    )
                                },
                            )
                            .with_style(|s| {
                                s.width(pct(100.0)).height(4.0).radius(Corners::all(2.0))
                            }),
                    ),
                )
                .child(
                    El::text("{quest.progress} / {quest.progress_max}")
                        .text_style(|t| t.tabular().nowrap())
                        .with_style(|s| s.font_size(12.0).font_weight(700).color(p.text_dim)),
                ),
        )
}

fn hotbar(p: &crate::theme::Palette, world: &World) -> El {
    let n = world
        .get_resource::<UiData>()
        .and_then(|d| d.get("abilities"))
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0)
        .clamp(1, 10);
    let mut slots = hud_panel().class("row").id("hud_hotbar").with_style(|s| {
        s.gap(10.0)
            .padding([9.0, 10.0, 15.0, 10.0])
            .radius(Corners::all(16.0))
    });
    for i in 0..n {
        let icon = world
            .get_resource::<UiData>()
            .and_then(|d| d.get_str(&format!("abilities.{i}.icon")).map(String::from))
            .unwrap_or_default();
        let key = world
            .get_resource::<UiData>()
            .and_then(|d| d.get_str(&format!("abilities.{i}.key")).map(String::from))
            .unwrap_or_else(|| (i + 1).to_string());
        let pad = ["X", "Y", "B", "A", "LB", "RB", "LT", "RT", "L3", "R3"][i];
        let slot = El::new()
            .class("slot")
            .id(format!("hud_ability:{i}"))
            .with_style(|s| {
                s.size(64.0, 64.0)
                    .radius(Corners::all(12.0))
                    .background(Fill::Radial {
                        inner: p.info.fade(0.1),
                        outer: Color::hexa(0x060910f0),
                    })
                    .border(1.0, Color::WHITE.fade(0.16))
            })
            .child(
                El::icon(icon)
                    .with_style(|s| s.size(48.0, 48.0))
                    .pick_ignore(),
            )
            .child(
                // The sweep and the seconds left draw over the icon.
                El::new()
                    .paint("cooldown")
                    .attach(
                        "Cooldown",
                        &Cooldown {
                            bind: format!("abilities.{i}.cooldown"),
                            bind_total: format!("abilities.{i}.total"),
                            ..Default::default()
                        },
                    )
                    .with_style(|s| {
                        s.position(Position::Absolute)
                            .left(0.0)
                            .top(0.0)
                            .right(0.0)
                            .bottom(0.0)
                            .radius(Corners::all(11.0))
                    })
                    .pick_ignore(),
            );
        // The key sits on the slot's bottom edge, clear of the icon.
        let key_chip = El::new()
            .class("row")
            .with_style(|s| {
                s.position(Position::Absolute)
                    .left(0.0)
                    .right(0.0)
                    .bottom(-9.0)
                    .justify(Justify::Center)
            })
            .pick_ignore()
            .child(
                El::new()
                    .class("kbd")
                    .attach(
                        "KeyHint",
                        &KeyHint {
                            key: key.clone(),
                            pad: pad.into(),
                        },
                    )
                    .text_style(|t| t.semibold().nowrap())
                    .with_style(|s| {
                        s.min_width(20.0)
                            .height(18.0)
                            .font_size(11.0)
                            .background(Fill::vertical(
                                Color::hexa(0x2a3348ff),
                                Color::hexa(0x121826ff),
                            ))
                            .border(1.0, Color::WHITE.fade(0.3))
                    })
                    .pick_ignore(),
            );
        slots = slots.child(
            El::new()
                .with_style(|s| s.size(64.0, 64.0))
                .child(slot)
                .child(key_chip),
        );
    }
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .bottom(26.0)
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.align_items(Align::Center).gap(8.0))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.width(380.0).gap(10.0).align_items(Align::Center))
                        .child(
                            El::text("[color=#8a94a8]MANA[/color] {player.mana:0}")
                                .text_style(|t| t.tabular().nowrap().shadow())
                                .with_style(|s| {
                                    s.font_size(11.0)
                                        .font_weight(700)
                                        .color(Color::hex(0xc8b8ff))
                                        .min_width(64.0)
                                }),
                        )
                        .child(El::new().with_style(|s| s.grow(1.0)).child(bar(
                            "player.mana",
                            "player.mana_max",
                            Color::hex(0x6b5cff),
                            Color::hex(0xb98cff),
                            8.0,
                            8,
                            0.0,
                            false,
                        ))),
                )
                .child(slots),
        )
}

fn time_and_speed(p: &crate::theme::Palette) -> El {
    El::new()
        .class("col")
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(32.0)
                .bottom(30.0)
                .gap(10.0)
        })
        .child(
            hud_panel()
                .id("hud_time")
                .class("row")
                .with_style(|s| {
                    s.gap(12.0)
                        .padding([10.0, 16.0, 10.0, 10.0])
                        .border_color(p.info.fade(0.45))
                        .transition(0.3)
                })
                .child(
                    El::new()
                        .paint("time_gauge")
                        .attach("TimeGauge", &TimeGauge)
                        .with_style(|s| s.size(46.0, 46.0)),
                )
                .child(
                    El::new()
                        .class("col")
                        .with_style(|s| s.gap(0.0))
                        .child(
                            El::text("TIME")
                                .class("label_caps")
                                .text_style(|t| t.nowrap()),
                        )
                        .child(
                            El::text("{time.scale_text}")
                                .text_style(|t| t.bold().tabular().nowrap())
                                .with_style(|s| s.font_size(24.0).color(p.info)),
                        ),
                ),
        )
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(8.0).align_items(Align::End).padding([0.0, 4.0]))
                .child(
                    El::text("{player.speed:1}")
                        .text_style(|t| t.bold().tabular().nowrap().shadow())
                        .with_style(|s| s.font_size(28.0)),
                )
                .child(
                    El::text("m/s")
                        .text_style(|t| t.nowrap().shadow())
                        .with_style(|s| {
                            s.font_size(13.0)
                                .font_weight(700)
                                .color(p.text_dim)
                                .margin([0.0, 0.0, 5.0, 0.0])
                        }),
                ),
        )
}

fn weapon(p: &crate::theme::Palette) -> El {
    hud_panel()
        .id("hud_weapon")
        .class("row")
        .with_style(|s| {
            s.position(Position::Absolute)
                .right(32.0)
                .bottom(30.0)
                .gap(16.0)
                .padding([12.0, 20.0, 12.0, 14.0])
                .align_items(Align::Center)
        })
        .child(
            El::new()
                .with_style(|s| {
                    s.size(64.0, 64.0)
                        .center()
                        .radius(Corners::all(12.0))
                        .background(Fill::Radial {
                            inner: p.accent.fade(0.2),
                            outer: p.accent.fade(0.0),
                        })
                })
                .child(
                    El::icon("pistol")
                        .id("hud_weapon_icon")
                        .with_style(|s| s.size(54.0, 54.0))
                        .pick_ignore(),
                ),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.gap(0.0))
                .child(
                    El::text("{weapon.name}")
                        .class("label_caps")
                        .text_style(|t| t.nowrap()),
                )
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(6.0).align_items(Align::End))
                        .child(
                            El::text("{weapon.ammo}")
                                .text_style(|t| t.bold().tabular().nowrap())
                                .with_style(|s| s.font_size(34.0)),
                        )
                        .child(
                            El::text("/ {weapon.reserve}")
                                .text_style(|t| t.tabular().nowrap())
                                .with_style(|s| {
                                    s.font_size(16.0)
                                        .font_weight(600)
                                        .color(p.text_dim)
                                        .margin([0.0, 0.0, 6.0, 0.0])
                                }),
                        ),
                ),
        )
        .child(El::new().with_style(|s| {
            s.width(1.0)
                .height(44.0)
                .background(Color::WHITE.fade(0.12))
        }))
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.align_items(Align::Center).gap(2.0))
                .child(
                    El::icon("grenade")
                        .with_style(|s| s.size(28.0, 28.0))
                        .pick_ignore(),
                )
                .child(
                    El::text("×{weapon.grenades}")
                        .text_style(|t| t.bold().tabular().nowrap())
                        .with_style(|s| s.font_size(14.0)),
                ),
        )
}

fn prompt(p: &crate::theme::Palette) -> El {
    El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(pct(60.0))
                .row()
                .justify(Justify::Center)
                .pick(Pick::Ignore)
        })
        .child(
            El::new()
                .id("hud_prompt")
                .class("row")
                .with_style(|s| {
                    s.gap(10.0)
                        .padding([8.0, 16.0, 8.0, 10.0])
                        .radius(Corners::all(999.0))
                        .background(Color::hexa(0x070b12b0))
                        .border(1.0, Color::WHITE.fade(0.12))
                        .transition(0.2)
                })
                .child(
                    El::new()
                        .class("kbd")
                        .id("hud_prompt_key")
                        .attach(
                            "KeyHint",
                            &KeyHint {
                                key: "E".into(),
                                pad: "X".into(),
                            },
                        )
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(|s| s.min_width(26.0).height(26.0).font_size(13.0)),
                )
                .child(
                    El::text("{prompt.verb}")
                        .text_style(|t| t.semibold().nowrap())
                        .with_style(|s| s.font_size(16.0)),
                )
                .child(
                    El::text("{prompt.target}")
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(16.0).color(p.accent_light)),
                ),
        )
}

fn build(world: &World, args: &Value) -> El {
    let theme = world.resource::<Theme>();
    let p = &theme.palette;
    let portrait = args
        .get("portrait")
        .and_then(Value::as_str)
        .unwrap_or("portrait:pilot");
    El::new()
        .class("screen")
        .with_style(|s| s.pick(Pick::Ignore))
        .child(El::new().id("hud_vignette").with_style(|s| {
            s.fill_parent()
                .background(Fill::Radial {
                    inner: Color::hexa(0xff202000),
                    outer: Color::hexa(0xc0101070),
                })
                .opacity(0.0)
                .transition(0.4)
                .pick(Pick::Ignore)
        }))
        .child(vitals(p, portrait))
        .child(compass())
        .child(minimap(p))
        .child(quest_tracker(p))
        .child(
            El::new()
                .with_style(|s| s.fill_parent().center().pick(Pick::Ignore))
                .child(
                    El::new()
                        .paint("crosshair")
                        .attach("Crosshair", &Crosshair::default())
                        .with_style(|s| s.size(56.0, 56.0).pick(Pick::Ignore)),
                ),
        )
        .child(prompt(p))
        .child(hotbar(p, world))
        .child(time_and_speed(p))
        .child(weapon(p))
}

/// Builder for `ui.show {"screen": "hud"}`; `portrait` names the player's portrait icon.
pub fn build_screen(world: &mut World, args: &Value) -> Result<Entity, String> {
    let el = build(world, args);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: "hud".into(),
            modal: false,
            layer: 5,
            closable: false,
            ..Default::default()
        },
        &el,
    )?;
    sp.root.ok_or_else(|| "The HUD is empty.".into())
}

// ------------------------------------------------------------------------------- systems

/// Keeps derived HUD data (`nav.*`, `time.*`) fresh, shows or hides the prompt, the time
/// readout and the low-health vignette, and updates world markers.
pub fn hud_system(world: &mut World) {
    // Derived data.
    let scale = world
        .get_resource::<Time>()
        .map(|t| t.scale())
        .unwrap_or(1.0);
    let nav = world
        .get_resource::<MapData>()
        .and_then(|m| m.waypoint_nav());
    if let Some(mut data) = world.get_resource_mut::<UiData>() {
        let s = (scale as f64 * 100.0).round() / 100.0;
        if data.get_f64("time.scale") != Some(s) {
            data.set("time.scale", s);
            data.set("time.scale_text", format!("×{s:.2}"));
        }
        match nav {
            Some((dist_m, bearing)) => {
                let d = (dist_m / 10.0).round() * 10.0;
                if data.get_f64("nav.waypoint_distance") != Some(d) {
                    data.set("nav.waypoint_distance", d);
                    data.set("nav.waypoint_text", format_distance(d));
                }
                let b = bearing.round();
                if data.get_f64("nav.waypoint_bearing") != Some(b) {
                    data.set("nav.waypoint_bearing", b);
                }
            }
            None => {
                if data.get_str("nav.waypoint_text") != Some("") {
                    data.set("nav.waypoint_text", "");
                }
            }
        }
    }

    if let Some(root) = screens::find_screen(world, "hud") {
        // The interaction prompt sits where the wheel's middle is.
        let wheel_open = screens::find_screen(world, "wheel").is_some();
        let prompt_on = !wheel_open
            && world
                .get_resource::<UiData>()
                .and_then(|d| d.get_str("prompt.verb"))
                .is_some_and(|v| !v.is_empty());
        let health = match (
            data_f64(world, "player.health"),
            data_f64(world, "player.health_max"),
        ) {
            (Some(h), Some(m)) if m > 0.0 => (h / m) as f32,
            _ => 1.0,
        };
        let dilated = (scale - 1.0).abs() > 0.02;
        let key = world
            .get_resource::<UiData>()
            .and_then(|d| d.get_str("prompt.key").map(String::from));
        let pad = world
            .get_resource::<UiData>()
            .and_then(|d| d.get_str("prompt.pad").map(String::from));
        let quest_on = world
            .get_resource::<UiData>()
            .and_then(|d| d.get_str("quest.title"))
            .is_some_and(|t| !t.is_empty());
        set_opacity(world, root, "hud_prompt", if prompt_on { 1.0 } else { 0.0 });
        set_opacity(world, root, "hud_quest", if quest_on { 1.0 } else { 0.0 });
        set_opacity(world, root, "hud_time", if dilated { 1.0 } else { 0.0 });
        set_opacity(
            world,
            root,
            "hud_vignette",
            ((0.35 - health) / 0.35).clamp(0.0, 1.0),
        );
        let weapon_icon = world
            .get_resource::<UiData>()
            .and_then(|d| d.get_str("weapon.icon"))
            .filter(|i| !i.is_empty())
            .map(String::from);
        if let Some(name) = weapon_icon
            && let Some(e) = screens::find_in(world, root, "hud_weapon_icon")
            && let Some(mut icon) = world.get_mut::<Icon>(e)
            && icon.name != name
        {
            icon.name = name;
        }
        if let Some(e) = screens::find_in(world, root, "hud_prompt_key")
            && let Some(mut k) = world.get_mut::<KeyHint>(e)
        {
            if let Some(key) = key
                && k.key != key
            {
                k.key = key;
            }
            if let Some(pad) = pad
                && k.pad != pad
            {
                k.pad = pad;
            }
        }
    }

    step_aside_for_menus(world);
    markers_update(world);
}

fn set_opacity(world: &mut World, root: Entity, id: &str, opacity: f32) {
    if let Some(e) = screens::find_in(world, root, id)
        && let Some(mut n) = world.get_mut::<Node>(e)
        && n.style.opacity != Some(opacity)
    {
        n.style.opacity = Some(opacity);
    }
}

/// The HUD fades out while a menu (any other modal screen: dialogue, shop, inventory, map,
/// settings) is open, and back in when it closes. It stays up under the quick-select wheel,
/// so the ammo and the slow-motion gauge read while choosing; only the interaction prompt,
/// which would sit in the wheel's middle, hides (in `hud_system`).
fn step_aside_for_menus(world: &mut World) {
    let Some(root) = screens::find_screen(world, "hud") else {
        return;
    };
    let menu_open = screens::open_screens(world)
        .iter()
        .any(|(key, _, _, modal)| *modal && !matches!(key.as_str(), "hud" | "wheel"));
    let dt = world.resource::<Time>().real_delta_secs().min(0.1);
    let Some(mut n) = world.get_mut::<Node>(root) else {
        return;
    };
    let current = n.style.opacity.unwrap_or(1.0);
    let target = if menu_open { 0.0 } else { 1.0 };
    let next = if (target - current).abs() < 0.01 {
        target
    } else {
        current + (target - current) * (dt * 10.0).min(1.0)
    };
    if n.style.opacity != Some(next) {
        n.style.opacity = Some(next);
    }
}

/// Which HUD screen the world markers belong to: they fade in and out with it and behind its
/// panels. A game with its own HUD names it here (`host`) with the ids of its panels.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkerSettings {
    /// The HUD screen's key.
    pub host: String,
    /// Ids of the elements in it that markers fade behind.
    pub panels: Vec<String>,
    /// How much of a marker still shows behind a panel (0.2). Solid panels hide the rest;
    /// a HUD whose blocks are see-through (smoke, no panel) sets 0 so no ghost shows.
    pub covered: f32,
}

impl Default for MarkerSettings {
    fn default() -> Self {
        Self {
            host: "hud".into(),
            panels: HUD_PANELS.iter().map(|s| s.to_string()).collect(),
            covered: 0.2,
        }
    }
}

/// HUD panels world markers fade behind.
const HUD_PANELS: [&str; 7] = [
    "hud_vitals",
    "hud_minimap",
    "hud_quest",
    "hud_weapon",
    "hud_time",
    "hud_hotbar",
    "hud_prompt",
];

fn markers_update(world: &mut World) {
    let settings = world
        .get_resource::<MarkerSettings>()
        .cloned()
        .unwrap_or_default();
    let hud = screens::find_screen(world, &settings.host).map_or(0.0, |e| {
        let presence = world.get::<Screen>(e).map_or(0.0, |s| s.presence);
        let shown = world
            .get::<Node>(e)
            .and_then(|n| n.style.opacity)
            .unwrap_or(1.0);
        presence * shown
    });
    // Markers step aside while the quick-select wheel covers the middle of the screen.
    let wheel = screens::find_screen(world, "wheel").map_or(1.0, |e| {
        1.0 - world.get::<Screen>(e).map_or(1.0, |s| s.presence)
    });
    let hud = hud * wheel;
    // HUD panels in front of a marker: the marker fades so the panel stays readable.
    let panels: Vec<Rect> = screens::find_screen(world, &settings.host)
        .map(|root| {
            settings
                .panels
                .iter()
                .filter_map(|id| screens::find_in(world, root, id))
                .filter_map(|e| world.get::<ComputedNode>(e).map(|c| c.rect))
                .filter(|r| !r.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let nav = world
        .get_resource::<MapData>()
        .and_then(|m| m.waypoint_nav())
        .map(|(d, _)| d);
    let mut q = world.query::<(Entity, &Marker, &WorldAnchor)>();
    let items: Vec<(Entity, bool, f32, bool, Vec2, f32)> = q
        .iter(world)
        .map(|(e, m, a)| {
            (
                e,
                m.show_distance,
                match nav {
                    Some(d) if m.waypoint => d as f32,
                    _ => a.distance,
                },
                !a.on_screen && a.clamp_to_edges,
                a.edge_direction,
                if m.always { 1.0 } else { hud },
            )
        })
        .collect();
    let items: Vec<_> = items
        .into_iter()
        .map(|(e, show, distance, clamped, dir, opacity)| {
            let covered = world.get::<ComputedNode>(e).is_some_and(|c| {
                !c.rect.is_empty() && panels.iter().any(|p| !p.intersect(&c.rect).is_empty())
            });
            let opacity = if covered {
                opacity * settings.covered.clamp(0.0, 1.0)
            } else {
                opacity
            };
            (e, show, distance, clamped, dir, opacity)
        })
        .collect();
    for (e, show, distance, clamped, dir, opacity) in items {
        if let Some(mut n) = world.get_mut::<Node>(e)
            && n.style.opacity != Some(opacity)
        {
            n.style.opacity = Some(opacity);
        }
        // A gilt marker pushed to the screen's edge shows only its diamond, its arrow and its
        // distance: its words would run off the screen.
        let gilt = screens::subtree(world, e)
            .iter()
            .any(|c| world.get::<crate::gilt::GiltDiamond>(*c).is_some());
        for c in screens::subtree(world, e) {
            if gilt
                && world.get::<MarkerDistance>(c).is_none()
                && (world.get::<Text>(c).is_some()
                    || world.get::<crate::gilt::GiltSmoke>(c).is_some())
                && let Some(mut n) = world.get_mut::<Node>(c)
            {
                let op = if clamped { Some(0.0) } else { None };
                if n.style.opacity != op {
                    n.style.opacity = op;
                }
                continue;
            }
            if world.get::<MarkerDistance>(c).is_some() {
                let text = if show {
                    format_distance(distance as f64)
                } else {
                    String::new()
                };
                if let Some(mut t) = world.get_mut::<Text>(c)
                    && t.text != text
                {
                    t.text = text;
                }
            } else if world.get::<MarkerArrow>(c).is_some()
                && let Some(mut n) = world.get_mut::<Node>(c)
            {
                let (op, rot) = if clamped {
                    (1.0, dir.x.atan2(-dir.y).to_degrees())
                } else {
                    (0.0, 0.0)
                };
                if n.style.opacity != Some(op) {
                    n.style.opacity = Some(op);
                }
                if n.style.rotate_deg != Some(rot) && clamped {
                    n.style.rotate_deg = Some(rot);
                }
            }
        }
    }
}

// ------------------------------------------------------------------------------ painters

fn paint_compass(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(c) = world.get::<Compass>(e).cloned() else {
        return;
    };
    let heading = data_f64(world, &c.bind).unwrap_or(0.0) as f32;
    let p = world.resource::<Theme>().palette.clone();
    let r = ctx.rect;
    let px = ctx.px;
    let cx = r.x + r.w * 0.5;
    let strip_h = 30.0 * px;
    let top = r.y + 2.0 * px;
    let fov = c.fov_deg.max(20.0);
    let x_of = |deg: f32| {
        let mut d = (deg - heading) % 360.0;
        if d > 180.0 {
            d -= 360.0;
        }
        if d < -180.0 {
            d += 360.0;
        }
        (cx + d / fov * r.w, d)
    };
    // Backing: dark in the middle, fading out to the sides.
    let back = Rect::new(r.x, top, r.w, strip_h);
    ctx.rect_fill(
        Rect::new(r.x, top, r.w * 0.5, strip_h),
        Fill::Linear {
            from: Color::hexa(0x070b1200),
            to: Color::hexa(0x070b12a8),
            angle_deg: 0.0,
        },
        [0.0; 4],
        0.0,
        Color::TRANSPARENT,
    );
    ctx.rect_fill(
        Rect::new(cx, top, r.w * 0.5, strip_h),
        Fill::Linear {
            from: Color::hexa(0x070b12a8),
            to: Color::hexa(0x070b1200),
            angle_deg: 0.0,
        },
        [0.0; 4],
        0.0,
        Color::TRANSPARENT,
    );
    let fade = |x: f32| (1.0 - ((x - cx).abs() / (r.w * 0.5)).powf(2.2)).clamp(0.0, 1.0);
    ctx.with_clip(back, |ctx| {
        let start = ((heading - fov * 0.5) / 5.0).floor() as i32 * 5;
        let end = ((heading + fov * 0.5) / 5.0).ceil() as i32 * 5;
        for deg in (start..=end).step_by(5) {
            let d = deg.rem_euclid(360);
            let (x, _) = x_of(deg as f32);
            let a = fade(x);
            if a <= 0.0 {
                continue;
            }
            let (label, major) = match d {
                0 => (Some("N"), 2),
                90 => (Some("E"), 2),
                180 => (Some("S"), 2),
                270 => (Some("W"), 2),
                45 => (Some("NE"), 1),
                135 => (Some("SE"), 1),
                225 => (Some("SW"), 1),
                315 => (Some("NW"), 1),
                _ if d % 15 == 0 => (None, 1),
                _ => (None, 0),
            };
            let len = [5.0, 8.0, 10.0][major] * px;
            let col = Color::WHITE.with_alpha(0.25 + 0.35 * major as f32);
            ctx.faded(a, |ctx| {
                ctx.line(
                    Vec2::new(x, top + 1.0 * px),
                    Vec2::new(x, top + 1.0 * px + len),
                    if major == 2 { 2.0 * px } else { 1.2 * px },
                    col,
                    0.0,
                );
                let y = top + 20.0 * px;
                if let Some(l) = label {
                    let cardinal = l.len() == 1;
                    ctx.text(
                        l,
                        if cardinal { 15.0 } else { 11.0 },
                        if cardinal { 800 } else { 700 },
                        if l == "N" {
                            p.accent_light
                        } else if cardinal {
                            Color::WHITE
                        } else {
                            Color::WHITE.with_alpha(0.7)
                        },
                        Vec2::new(x, y),
                        Vec2::splat(0.5),
                    );
                } else if major == 1 {
                    ctx.text(
                        &d.to_string(),
                        10.0,
                        600,
                        Color::WHITE.with_alpha(0.5),
                        Vec2::new(x, y),
                        Vec2::splat(0.5),
                    );
                }
            });
        }
    });
    // Places and the waypoint by bearing.
    if let Some(map) = world.get_resource::<MapData>() {
        let mut marks: Vec<(f32, String, Color, bool)> = Vec::new();
        if let Some(pl) = map.player_planet() {
            // The waypoint's own place shows as the waypoint.
            for poi in pl
                .pois
                .iter()
                .filter(|q| q.discovered && !map.is_waypoint(&pl.id, q))
            {
                let (dist, bearing) =
                    map::great_circle(map.player.lon, map.player.lat, poi.lon, poi.lat);
                if dist.to_degrees() < 12.0 && dist > 1e-6 {
                    marks.push((
                        bearing as f32,
                        poi.kind.icon().to_string(),
                        poi.kind.color(),
                        false,
                    ));
                }
            }
        }
        if let Some((_, bearing)) = map.waypoint_nav() {
            marks.push((bearing as f32, "marker_waypoint".into(), p.accent, true));
        }
        for (bearing, icon, color, quest) in marks {
            let (mut x, d) = x_of(bearing);
            let off = d.abs() > fov * 0.5;
            if off && !quest {
                continue;
            }
            x = x.clamp(r.x + 12.0 * px, r.x + r.w - 12.0 * px);
            let size = if quest { 20.0 } else { 15.0 } * px;
            let y = top + strip_h * 0.5 - 2.0 * px;
            if quest {
                ctx.glow(Vec2::new(x, y), 16.0 * px, color.with_alpha(0.45), 1.5);
            }
            ctx.faded(if quest { 1.0 } else { 0.85 * fade(x).max(0.3) }, |ctx| {
                ctx.icon(
                    &icon,
                    Rect::new(x - size * 0.5, y - size * 0.5, size, size),
                    Color::WHITE,
                );
            });
        }
    }
    // Center notch and the heading readout.
    let notch_y = top + strip_h;
    ctx.line(
        Vec2::new(cx, top - 1.0 * px),
        Vec2::new(cx, top + strip_h),
        1.5 * px,
        p.accent.with_alpha(0.9),
        0.0,
    );
    let label = format!("{:03.0}°", heading.rem_euclid(360.0).round() % 360.0);
    let box_w = 50.0 * px;
    let box_h = 20.0 * px;
    let b = Rect::new(cx - box_w * 0.5, notch_y + 6.0 * px, box_w, box_h);
    ctx.rect(
        b,
        Color::hexa(0x0b1019e0),
        box_h * 0.5,
        1.0 * px,
        p.accent.fade(0.6),
    );
    ctx.text(
        &label,
        12.0,
        700,
        p.accent_light,
        b.center(),
        Vec2::splat(0.5),
    );
    // Little triangle on top of the readout.
    ctx.line(
        Vec2::new(cx - 4.0 * px, notch_y + 6.0 * px),
        Vec2::new(cx, notch_y + 1.0 * px),
        1.5 * px,
        p.accent,
        0.0,
    );
    ctx.line(
        Vec2::new(cx + 4.0 * px, notch_y + 6.0 * px),
        Vec2::new(cx, notch_y + 1.0 * px),
        1.5 * px,
        p.accent,
        0.0,
    );
}

fn paint_minimap(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(mm) = world.get::<Minimap>(e).cloned() else {
        return;
    };
    let heading = data_f64(world, &mm.heading).unwrap_or(0.0) as f32;
    let p = world.resource::<Theme>().palette.clone();
    let Some(map) = world.get_resource::<MapData>().cloned() else {
        return;
    };
    let r = ctx.rect;
    let px = ctx.px;
    let c = r.center();
    let rad = r.w.min(r.h) * 0.5;
    // Backdrop and the terrain window around the player (north up).
    ctx.rect(r, Color::hex(0x081018), rad, 0.0, Color::TRANSPARENT);
    let Some(planet) = map.player_planet() else {
        ctx.text("No signal", 13.0, 700, p.text_faint, c, Vec2::splat(0.5));
        return;
    };
    let span = mm.span_deg.max(0.1) as f64;
    let (lon, lat) = (map.player.lon, map.player.lat);
    let lon_span = span / lat.to_radians().cos().max(0.2);
    ctx.planet_flat(
        r,
        planet.look(),
        [
            (lon - lon_span * 0.5).to_radians() as f32,
            (lon + lon_span * 0.5).to_radians() as f32,
        ],
        [
            (lat + span * 0.5).to_radians() as f32,
            (lat - span * 0.5).to_radians() as f32,
        ],
        0.0,
        0.6,
        rad,
    );
    // Darken toward the rim.
    ctx.ring(
        c,
        Vec2::splat(rad - 14.0 * px),
        28.0 * px,
        Color::hexa(0x05080e70),
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    // Range rings.
    ctx.ring(
        c,
        Vec2::splat(rad * 0.5),
        1.0 * px,
        Color::WHITE.with_alpha(0.12),
        0.0,
        std::f32::consts::TAU,
        24.0,
    );
    let to_px = |plon: f64, plat: f64| {
        let mut dl = plon - lon;
        if dl > 180.0 {
            dl -= 360.0;
        }
        if dl < -180.0 {
            dl += 360.0;
        }
        Vec2::new(
            c.x + (dl / lon_span) as f32 * r.w,
            c.y - ((plat - lat) / span) as f32 * r.h,
        )
    };
    for poi in planet
        .pois
        .iter()
        .filter(|q| q.discovered && !map.is_waypoint(&planet.id, q))
    {
        let q = to_px(poi.lon, poi.lat);
        if (q - c).length() > rad - 16.0 * px {
            continue;
        }
        let s = 20.0 * px;
        ctx.glow(q, 12.0 * px, poi.kind.color().with_alpha(0.35), 1.6);
        ctx.icon(
            poi.kind.icon(),
            Rect::new(q.x - s * 0.5, q.y - s * 0.5, s, s),
            Color::WHITE,
        );
    }
    if let Some(w) = &map.waypoint
        && w.planet == planet.id
    {
        let mut q = to_px(w.lon, w.lat);
        let d = q - c;
        let edge = rad - 14.0 * px;
        let outside = d.length() > edge;
        if outside {
            q = c + d.normalize_or_zero() * edge;
        }
        // The pin stands on the spot; off the map, its head sits on the rim the way to go.
        let s = 24.0 * px;
        let tip = if outside { q + Vec2::Y * (s * 0.6) } else { q };
        map::waypoint_pin(ctx, tip, s, p.accent);
    }
    // The player: a view cone and the arrow.
    let cone = 22.0 * px;
    let hr = heading.to_radians();
    for k in [-1.0f32, 1.0] {
        let a = hr + k * 0.45;
        ctx.line(
            c,
            c + Vec2::new(a.sin(), -a.cos()) * cone * 2.2,
            1.0 * px,
            Color::WHITE.with_alpha(0.25),
            0.0,
        );
    }
    ctx.glow(c, 18.0 * px, p.info.with_alpha(0.35), 1.5);
    let s = 26.0 * px;
    ctx.icon_rotated(
        "marker_player",
        Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
        Color::WHITE,
        hr,
    );
    // Frame, north mark.
    ctx.ring(
        c,
        Vec2::splat(rad - 1.0 * px),
        2.0 * px,
        p.accent.with_alpha(0.75),
        0.0,
        std::f32::consts::TAU,
        0.0,
    );
    ctx.ring(
        c,
        Vec2::splat(rad - 5.0 * px),
        1.0 * px,
        Color::WHITE.with_alpha(0.15),
        0.0,
        std::f32::consts::TAU,
        72.0,
    );
    let n = Vec2::new(c.x, r.y + 1.0 * px);
    ctx.rect(
        Rect::new(n.x - 11.0 * px, n.y - 11.0 * px, 22.0 * px, 22.0 * px),
        Color::hex(0x0b1019),
        11.0 * px,
        1.5 * px,
        p.accent,
    );
    ctx.text("N", 11.0, 800, p.accent_light, n, Vec2::splat(0.5));
    // Scale: the inner ring's radius.
    let km = span / 4.0 * planet.radius_km * std::f64::consts::PI / 180.0;
    ctx.text(
        &format_distance(km * 1000.0),
        10.0,
        700,
        Color::WHITE.with_alpha(0.6),
        Vec2::new(c.x, c.y + rad * 0.5 + 9.0 * px),
        Vec2::splat(0.5),
    );
}

fn paint_crosshair(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(ch) = world.get::<Crosshair>(e).cloned() else {
        return;
    };
    let spread = data_f64(world, &ch.bind)
        .map(|v| v as f32)
        .unwrap_or(ch.spread)
        .clamp(0.0, 1.0);
    let c = ctx.rect.center();
    let px = ctx.px;
    let gap = (5.0 + spread * 16.0) * px;
    let len = 7.0 * px;
    let dark = Color::hexa(0x00000080);
    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        let a = c + d * gap;
        let b = c + d * (gap + len);
        ctx.line(a, b, 3.5 * px, dark, 0.0);
        ctx.line(a, b, 1.6 * px, Color::WHITE.with_alpha(0.92), 0.0);
    }
    ctx.rect(
        Rect::new(c.x - 2.0 * px, c.y - 2.0 * px, 4.0 * px, 4.0 * px),
        Color::WHITE,
        2.0 * px,
        1.0 * px,
        dark,
    );
}

/// What the grapple sight shows, from its binding.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GrappleState {
    pub active: bool,
    pub ready: bool,
    pub hooked: bool,
    pub charge: f32,
    pub distance_m: f32,
}

/// The grapple's state under `bind` (`$GrappleAim`), when something writes it.
pub fn grapple_state(world: &World, bind: &str) -> Option<GrappleState> {
    let f = |k: &str| data_f64(world, &format!("{bind}.{k}"));
    let active = f("active")?;
    Some(GrappleState {
        active: active != 0.0,
        ready: f("ready").unwrap_or(0.0) != 0.0,
        hooked: f("hooked").unwrap_or(0.0) != 0.0,
        charge: f("charge").unwrap_or(1.0).clamp(0.0, 1.0) as f32,
        distance_m: f("distance_m").unwrap_or(0.0) as f32,
    })
}

fn paint_grapple_sight(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(sight) = world.get::<GrappleSight>(e).cloned() else {
        return;
    };
    let Some(g) = grapple_state(world, &sight.bind) else {
        return;
    };
    if !g.active {
        return;
    }
    let dt = world
        .get_resource::<Time>()
        .map_or(1.0 / 60.0, |t| t.real_delta_secs())
        .min(0.1);
    let want = if g.ready || g.hooked { 1.0 } else { 0.0 };
    let open = sight.open + (want - sight.open) * (1.0 - (-dt * 16.0).exp());
    if let Some(mut s) = world.get_mut::<GrappleSight>(e) {
        s.open = open;
    }
    let p = world.resource::<Theme>().palette.clone();
    let meridian = crate::kit::active(world) == crate::kit::Preset::Meridian;
    let (ink, accent) = if meridian {
        (
            Color::hex(0xece6da),
            crate::kit::meridian::Colors::accent_light(),
        )
    } else {
        (Color::WHITE, p.accent_light)
    };
    let shade = Color::hexa(0x00000070);
    let c = ctx.rect.center();
    let px = ctx.px;
    let tau = std::f32::consts::TAU;
    // Four ticks on the diagonals (a lozenge's corners in Meridian, a cross elsewhere).
    let gap = (13.0 - 6.0 * open) * px;
    let len = (5.0 + 1.5 * open) * px;
    let alpha = 0.42 + 0.53 * open;
    let dirs: [Vec2; 4] = if meridian {
        [
            Vec2::new(1.0, 1.0),
            Vec2::new(-1.0, 1.0),
            Vec2::new(1.0, -1.0),
            Vec2::new(-1.0, -1.0),
        ]
        .map(|d| d.normalize())
    } else {
        [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y]
    };
    for d in dirs {
        let a = c + d * gap;
        let b = c + d * (gap + len);
        ctx.line(a, b, 3.2 * px, shade, 0.0);
        ctx.line(a, b, 1.4 * px, ink.with_alpha(alpha), 0.0);
    }
    let r = 15.0 * px;
    if g.charge < 0.999 && !g.hooked {
        // Cooling down: the ring fills back in from the top.
        ctx.ring(
            c,
            Vec2::splat(r),
            1.0 * px,
            ink.with_alpha(0.18),
            0.0,
            tau,
            0.0,
        );
        ctx.ring(
            c,
            Vec2::splat(r),
            1.6 * px,
            ink.with_alpha(0.7),
            0.0,
            g.charge * tau,
            0.0,
        );
    } else if open > 0.02 {
        ctx.ring(
            c,
            Vec2::splat(r + 2.0 * px),
            3.0 * px,
            shade.fade(open),
            0.0,
            tau,
            0.0,
        );
        ctx.ring(
            c,
            Vec2::splat(r),
            1.4 * px,
            accent.with_alpha(open),
            0.0,
            tau,
            0.0,
        );
        ctx.glow(c, r * 1.4, accent.with_alpha(0.12 * open), 1.4);
    }
    // The centre: a dot (a small lozenge in Meridian).
    let dot = if meridian { 2.2 } else { 2.0 } * px;
    ctx.rect(
        Rect::new(c.x - dot, c.y - dot, dot * 2.0, dot * 2.0),
        ink.with_alpha(0.55 + 0.4 * open),
        if meridian { 0.3 * px } else { dot },
        0.8 * px,
        shade,
    );
    if g.ready && !g.hooked && g.distance_m > 0.0 && open > 0.3 {
        let spec = crate::text::TextSpec {
            text: format!("{:.0} m", g.distance_m),
            size: 12.0 * px,
            weight: 600,
            color: ink.with_alpha(0.85 * open),
            letter_spacing: if meridian { 0.12 } else { 0.0 },
            family: meridian.then(|| crate::text::TITLE_FONT.to_string()),
            tabular: true,
            wrap: false,
            ..Default::default()
        };
        ctx.text_spec(
            &spec,
            Vec2::new(c.x, c.y + r + 6.0 * px),
            Vec2::new(0.5, 0.0),
        );
    }
}

fn paint_time_gauge(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let scale = world
        .get_resource::<Time>()
        .map(|t| t.scale())
        .unwrap_or(1.0);
    let p = world.resource::<Theme>().palette.clone();
    let r = ctx.rect;
    let c = r.center();
    let rad = r.w.min(r.h) * 0.5 - 3.0 * ctx.px;
    let tau = std::f32::consts::TAU;
    ctx.ring(
        c,
        Vec2::splat(rad),
        4.0 * ctx.px,
        Color::WHITE.with_alpha(0.12),
        0.0,
        tau,
        0.0,
    );
    let frac = scale.clamp(0.0, 1.0);
    ctx.ring(
        c,
        Vec2::splat(rad),
        4.0 * ctx.px,
        p.info,
        0.0,
        frac * tau,
        0.0,
    );
    ctx.ring(
        c,
        Vec2::splat(rad - 6.0 * ctx.px),
        1.0 * ctx.px,
        Color::WHITE.with_alpha(0.25),
        0.0,
        tau,
        12.0,
    );
    ctx.glow(c, rad, p.info.with_alpha(0.18 * (1.0 - frac)), 1.2);
    let s = rad * 1.05;
    ctx.icon(
        "ability_time_slow",
        Rect::new(c.x - s * 0.5, c.y - s * 0.5, s, s),
        Color::WHITE,
    );
}

/// Register the HUD painters.
pub fn add_painters(p: &mut Painters) {
    p.add("compass", paint_compass);
    p.add("minimap", paint_minimap);
    p.add("crosshair", paint_crosshair);
    p.add("grapple_sight", paint_grapple_sight);
    p.add("time_gauge", paint_time_gauge);
}

// ------------------------------------------------------------------------------- markers

/// A marker node: edge arrow, icon disc, title, subtitle and distance. Insert a
/// [`WorldAnchor`] on the spawned root to place it.
pub fn marker_el(m: &Marker) -> El {
    if m.style == "speech" || m.style == "map" {
        // Drawn by the bubble layer at this node's spot, or only on the maps.
        return El::new()
            .attach("Marker", m)
            .with_style(|s| s.size(0.0, 0.0).pick(Pick::Ignore));
    }
    let c = m.color;
    let mut col = El::new()
        .class("col")
        .attach("Marker", m)
        .with_style(|s| s.align_items(Align::Center).gap(3.0).pick(Pick::Ignore))
        .child(
            El::icon("ui_arrow_up")
                .attach("MarkerArrow", &MarkerArrow)
                .with_style(|s| s.size(16.0, 16.0).color(c).opacity(0.0).transition(0.15))
                .pick_ignore(),
        )
        .child(
            El::new()
                .with_style(|s| {
                    s.size(34.0, 34.0)
                        .center()
                        .radius(Corners::all(17.0))
                        .background(Fill::Radial {
                            inner: c.fade(0.4),
                            outer: Color::hexa(0x070b12d8),
                        })
                        .border(1.5, c.fade(0.9))
                        .shadow(Shadow::glow(c.fade(0.45), 12.0))
                })
                .child(
                    El::icon(m.icon.clone())
                        .with_style(|s| s.size(22.0, 22.0))
                        .pick_ignore(),
                ),
        );
    if !m.title.is_empty() {
        col = col.child(
            El::text(m.title.clone())
                .text_style(|t| t.semibold().nowrap().shadow())
                .with_style(|s| s.font_size(15.0)),
        );
    }
    if !m.subtitle.is_empty() {
        col = col.child(
            El::text(m.subtitle.clone())
                .text_style(|t| t.nowrap().shadow())
                .with_style(|s| {
                    s.font_size(12.0)
                        .font_weight(600)
                        .color(c.lerp(Color::WHITE, 0.4))
                }),
        );
    }
    col.child(
        El::text("")
            .attach("MarkerDistance", &MarkerDistance)
            .text_style(|t| t.tabular().nowrap().shadow())
            .with_style(|s| {
                s.font_size(12.0)
                    .font_weight(700)
                    .color(Color::WHITE.with_alpha(0.8))
            }),
    )
}

/// A world marker in the gilt look (the RPG's Meridian preset): the picture in a gilt diamond
/// (a quest's mark drawn in gilt itself, a plain dot as a small jewel), the name in the book
/// serif over a soft band of smoke, what it is in gold capitals, and the distance in tan. A
/// marker whose colour is not a warm gold (a roll's green or red, a fallback's blue) keeps
/// it on its diamond and its line.
pub fn marker_el_gilt(m: &Marker) -> El {
    use crate::gilt::{GiltDiamond, GiltSmoke, gold, gold_light, ivory, tan};
    use crate::text::{BOOK_FONT, TITLE_FONT};
    let c = m.color;
    let warm = c.r >= c.g * 0.95 && c.g >= c.b && c.r - c.b > 0.15 && c.g > c.r * 0.6;
    let accent = if warm { gold() } else { c };
    let (icon, size) = match m.icon.as_str() {
        "marker_quest" => ("gilt_quest_mark".to_string(), 46.0),
        "dot" | "" => (String::new(), 18.0),
        other => (other.to_string(), 38.0),
    };
    let tint = if icon.starts_with("gilt_") {
        (!warm).then_some(c)
    } else if warm {
        Some(gold_light())
    } else {
        Some(c.lerp(Color::WHITE, 0.25))
    };
    let mut col = El::new()
        .class("col")
        .attach("Marker", m)
        .with_style(|s| s.align_items(Align::Center).gap(2.0).pick(Pick::Ignore))
        .child(
            El::icon("ui_arrow_up")
                .attach("MarkerArrow", &MarkerArrow)
                .with_style(move |s| {
                    s.size(16.0, 16.0)
                        .color(accent)
                        .opacity(0.0)
                        .transition(0.15)
                })
                .pick_ignore(),
        )
        .child(
            El::new()
                .paint("gilt_diamond")
                .attach(
                    "GiltDiamond",
                    &GiltDiamond {
                        icon,
                        lit: true,
                        tint,
                    },
                )
                .with_style(move |s| s.size(size, size).pick(Pick::Ignore)),
        );
    let mut words = El::new().class("col").with_style(|s| {
        s.align_items(Align::Center)
            .gap(1.0)
            .padding([3.0, 10.0])
            .pick(Pick::Ignore)
    });
    let mut any = false;
    // The distance first, under the diamond: at the screen's edge only these two show.
    words = words.child(
        El::text("")
            .attach("MarkerDistance", &MarkerDistance)
            .text_style(|t| t.tabular().nowrap().shadow())
            .with_style(|s| s.font_size(13.0).font_family(BOOK_FONT).color(tan())),
    );
    if !m.title.is_empty() {
        any = true;
        words = words.child(
            El::text(m.title.clone())
                .text_style(|t| t.semibold().nowrap().shadow())
                .with_style(|s| s.font_size(17.0).font_family(BOOK_FONT).color(ivory())),
        );
    }
    if !m.subtitle.is_empty() {
        any = true;
        words = words.child(
            El::text(m.subtitle.to_uppercase())
                .text_style(|t| t.nowrap().caps(0.1).shadow())
                .with_style(move |s| {
                    s.font_size(11.5).font_family(TITLE_FONT).color(if warm {
                        gold_light()
                    } else {
                        accent
                    })
                }),
        );
    }
    if any {
        // Smoke under the words so they read on a bright sky; no box round them.
        words = El::new()
            .with_style(|s| s.pick(Pick::Ignore))
            .child(
                El::new()
                    .paint("gilt_smoke")
                    .attach("GiltSmoke", &GiltSmoke::new(0, 0.42, 0))
                    .with_style(|s| {
                        s.position(Position::Absolute)
                            .left(-26.0)
                            .right(-26.0)
                            .top(-6.0)
                            .bottom(-6.0)
                            .pick(Pick::Ignore)
                    }),
            )
            .child(words);
    }
    col = col.child(words);
    col
}

/// Spawn a world marker at `anchor`; returns its root.
pub fn spawn_marker(world: &mut World, m: &Marker, anchor: WorldAnchor) -> Result<Entity, String> {
    let gilt = crate::kit::active(world) == crate::kit::Preset::Meridian;
    let el = if gilt && m.style != "speech" && m.style != "map" {
        marker_el_gilt(m)
    } else {
        marker_el(m)
    };
    let sp = el::spawn(world, None, &el)?;
    let root = sp.root.ok_or("empty marker")?;
    world
        .entity_mut(root)
        .insert((anchor, UiId(format!("marker:{}", m.title))));
    Ok(root)
}

/// The UI test area's markers: the trader over `trader` (relative to `origin`), a quest
/// beacon off in the distance (clamped to the screen edge) and a lookout.
pub fn spawn_world_markers(world: &mut World, origin: DVec3, trader: DVec3) {
    let p = world.resource::<Theme>().palette.clone();
    let items = [
        (
            Marker {
                title: "Old Brannoc".into(),
                subtitle: "Trader".into(),
                icon: "marker_vendor".into(),
                color: p.accent,
                show_distance: false,
                always: false,
                waypoint: false,
                ..Default::default()
            },
            trader,
            false,
            [8.0, 45.0],
        ),
        (
            Marker {
                title: "Relay Tower".into(),
                subtitle: "The Silent Relay".into(),
                icon: "marker_quest".into(),
                color: p.accent_light,
                show_distance: true,
                always: false,
                waypoint: true,
                ..Default::default()
            },
            DVec3::new(-140.0, 40.0, -900.0),
            true,
            [0.0, 0.0],
        ),
        (
            Marker {
                title: "Ridge Lookout".into(),
                subtitle: String::new(),
                icon: "marker_outpost".into(),
                color: p.info,
                show_distance: true,
                always: false,
                waypoint: false,
                ..Default::default()
            },
            DVec3::new(60.0, 12.0, -180.0),
            false,
            [20.0, 400.0],
        ),
    ];
    for (m, offset, clamp, fade) in items {
        let anchor = WorldAnchor {
            position: origin + offset,
            clamp_to_edges: clamp,
            fade_distance: fade,
            ..Default::default()
        };
        if let Err(e) = spawn_marker(world, &m, anchor) {
            tracing::warn!("marker: {e}");
        }
    }
}

// ----------------------------------------------------------------------------------- API

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

/// `ui.notify`, `hud.marker`, `hud.markers`, `hud.remove_marker`.
pub fn register_api(app: &mut App) {
    app.register_api(
        "ui.notify",
        "Show a toast: text (markup), title, kind (info, good, bad, warn, loot), icon, duration (s).",
        r#"{"title": "Quest updated", "text": "Reach the relay tower", "kind": "info"}"#,
        |world, args| {
            let kind = match str_arg(&args, "kind").unwrap_or("info") {
                "good" => ToastKind::Good,
                "bad" => ToastKind::Bad,
                "warn" => ToastKind::Warn,
                "loot" => ToastKind::Loot,
                "info" => ToastKind::Info,
                other => {
                    return Err(format!(
                        "There is no toast kind \"{other}\". Use info, good, bad, warn or loot."
                    ));
                }
            };
            let text = str_arg(&args, "text").unwrap_or("");
            let title = str_arg(&args, "title").unwrap_or("");
            if text.is_empty() && title.is_empty() {
                return Err("Give the toast a \"text\" or a \"title\".".into());
            }
            let duration = args.get("duration").and_then(Value::as_f64).unwrap_or(3.5) as f32;
            toast::notify(world, kind, str_arg(&args, "icon").unwrap_or(""), title, text, duration);
            Ok(json!({"ok": true}))
        },
    );
    app.register_api(
        "hud.marker",
        "Pin a marker to the world: title, subtitle, icon, color, and position [x, y, z] or entity (a name) with offset [x, y, z]; clamp keeps it on the screen edge; fade [near, far] m; always shows it without the HUD; waypoint shows the distance to the map waypoint; style \"speech\" draws it as a speech bubble (title = who, subtitle = the words); style \"map\" shows it only on the compass and maps.",
        r#"{"title": "Relay Tower", "icon": "marker_quest", "position": [120, 30, -800], "clamp": true}"#,
        |world, args| {
            let mut m = Marker {
                title: str_arg(&args, "title").unwrap_or("").into(),
                subtitle: str_arg(&args, "subtitle").unwrap_or("").into(),
                ..Default::default()
            };
            if let Some(i) = str_arg(&args, "icon") {
                m.icon = i.into();
            }
            if let Some(c) = str_arg(&args, "color") {
                m.color = Color::parse(c)?;
            }
            if let Some(b) = args.get("distance").and_then(Value::as_bool) {
                m.show_distance = b;
            }
            m.always = args.get("always").and_then(Value::as_bool).unwrap_or(false);
            m.waypoint = args.get("waypoint").and_then(Value::as_bool).unwrap_or(false);
            if let Some(st) = str_arg(&args, "style") {
                if !matches!(st, "" | "icon" | "speech" | "map") {
                    return Err(format!("There is no marker style \"{st}\". Use icon (the default), speech or map."));
                }
                m.style = if st == "icon" { String::new() } else { st.into() };
            }
            let v3 = |v: Option<&Value>| -> Option<[f64; 3]> {
                let a = v?.as_array()?;
                Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
            };
            let mut anchor = WorldAnchor {
                clamp_to_edges: args.get("clamp").and_then(Value::as_bool).unwrap_or(false),
                ..Default::default()
            };
            if let Some(f) = args.get("fade").and_then(Value::as_array)
                && f.len() == 2
            {
                anchor.fade_distance = [
                    f[0].as_f64().unwrap_or(0.0) as f32,
                    f[1].as_f64().unwrap_or(0.0) as f32,
                ];
            }
            if let Some(name) = str_arg(&args, "entity") {
                anchor.entity = Some(engine_core::registry::find_by_name(world, name)?);
                if let Some(o) = v3(args.get("offset")) {
                    anchor.offset = Vec3::new(o[0] as f32, o[1] as f32, o[2] as f32);
                }
            } else if let Some(pos) = v3(args.get("position")) {
                anchor.position = DVec3::from_array(pos);
            } else {
                return Err("Give the marker a \"position\" [x, y, z] or an \"entity\" name.".into());
            }
            let e = spawn_marker(world, &m, anchor)?;
            Ok(json!({"id": format!("marker:{}", m.title), "entity": e.to_bits()}))
        },
    );
    app.register_api(
        "hud.markers",
        "World markers: id, title, distance (m), on screen.",
        "{}",
        |world, _| {
            let mut q = world.query::<(&UiId, &Marker, &WorldAnchor)>();
            let v: Vec<Value> = q
                .iter(world)
                .map(|(id, m, a)| json!({"id": id.0, "title": m.title, "distance": a.distance, "on_screen": a.on_screen}))
                .collect();
            Ok(json!(v))
        },
    );
    app.register_api(
        "hud.remove_marker",
        "Remove a world marker by id (from hud.markers).",
        r#"{"id": "marker:Relay Tower"}"#,
        |world, args| {
            let id = str_arg(&args, "id").ok_or("Pass the marker's \"id\".")?;
            let mut q = world.query_filtered::<(Entity, &UiId), With<Marker>>();
            let found: Vec<Entity> = q
                .iter(world)
                .filter(|(_, i)| i.0 == id)
                .map(|(e, _)| e)
                .collect();
            if found.is_empty() {
                return Err(format!(
                    "There is no marker \"{id}\". hud.markers lists them."
                ));
            }
            for e in &found {
                for c in screens::subtree(world, *e).into_iter().rev() {
                    if let Ok(ent) = world.get_entity_mut(c) {
                        ent.despawn();
                    }
                }
            }
            Ok(json!({"removed": found.len()}))
        },
    );
}
