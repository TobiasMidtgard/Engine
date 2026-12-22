//! Your body (the rules are `engine_rpg::wounds`): the wounds you carry on a figure, part by
//! part (a scratch amber, an injury orange, a crippled part red, a cut-off one hollow, a
//! bleeding one ringed in red), the linen and the splints on them, the scars; what each wound
//! costs and what mends it; the wear on what you carry and wear; and the healer or the smith
//! beside you. O opens it; inside, B binds the wounds with a bandage, P splints the worst
//! joint, H asks the healer near you, M mends your gear (a smith near you, your own forge, a
//! repair kit or a whetstone).
//!
//! Also: the combat module judges melee on its own armour per part
//! (`engine_combat::rules::Armor`), so the game hands it the armour the rules worked out (each
//! piece's rating over [`PLATE_RATING`], a foe's own hide where it wears nothing better); and
//! the rules' wound moments show as cards and toasts, with a word when a part of you is hurt
//! badly.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationEvent, AnimationParams, AnimationTrigger};
use engine::world::combat::{BodyInjuries, BodyZone, ZoneInjury};
use engine_combat::rules::Armor;
use engine_rpg::foes::FoeLevel;
use engine_rpg::wounds::{self, Care, WoundMoment, ZoneCare};
use engine_rpg::{CharacterStats, RpgRecords};
use engine_script::quest_world::Talk;
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Corners, Justify, Pick};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::beyond::{Card, card};
use crate::flow::hero;
use crate::people::Person;
use crate::standing::{display, heading, line, small};

pub const SCREEN: &str = "rpg_body";
/// A piece's rating the combat module counts as full plate (a cuirass is 28, a helm 24).
pub const PLATE_RATING: f32 = 30.0;
/// The most of a blow armour can stop in the combat module's reckoning (it always lets a
/// little through, as the rules do).
pub const MOST_ARMOUR: f32 = 0.9;
/// A healer or a smith this near can be asked from the screen, m (the rules' reach).
pub const ASK_M: f64 = wounds::HANDS_M;

/// What the screen said last (the result of a key), and whether it went well.
#[derive(Resource, Debug, Clone, Default)]
pub struct BodyScreen {
    pub said: String,
    pub good: bool,
}

fn call(world: &mut World, name: &str, args: Value) -> Value {
    engine::core::registry::call_api(world, name, args).unwrap_or_else(|e| json!({"why": e}))
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "heart", title, text, 4.5);
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- armour for combat

/// The combat module's armour per part for a body: what the rules' pieces stop, as a share of
/// plate.
pub fn combat_armour(stats: Option<&CharacterStats>, hide: f32) -> Armor {
    let mut zones = [0.0f32; 16];
    for z in BodyZone::ALL {
        let rating = stats
            .map_or(0.0, |s| s.armour[wounds::piece_of(z)])
            .max(hide);
        zones[z.index()] = (rating / PLATE_RATING).clamp(0.0, MOST_ARMOUR);
    }
    Armor { zones }
}

type Armoured<'a> = (
    Entity,
    Option<&'a CharacterStats>,
    Option<&'a FoeLevel>,
    Option<&'a Armor>,
);

/// Bodies whose armour may have changed: what they wear, or a foe just made.
type ArmourChanged = Or<(Changed<CharacterStats>, Added<FoeLevel>)>;

/// Hands the combat module the armour the rules worked out, whenever it changes (`Update`,
/// after the rules' equipment).
fn armour_for_combat(
    mut commands: Commands,
    records: Option<Res<RpgRecords>>,
    bodies: Query<Armoured, ArmourChanged>,
) {
    for (e, stats, foe, had) in &bodies {
        let hide = foe
            .and_then(|f| records.as_ref()?.foes.get(&f.kind))
            .map_or(0.0, |d| wounds::bestiary_armour(&d.armour));
        let new = combat_armour(stats, hide);
        if had.is_none() && new.zones.iter().all(|z| *z <= 0.0) {
            continue;
        }
        if had != Some(&new) {
            commands.entity(e).insert(new);
        }
    }
}

// ---------------------------------------------------------------- who is near

/// The nearest person within [`ASK_M`] whose talk tags say `tag` ("healer", "smith").
fn near_tagged(world: &mut World, who: Entity, tag: &str) -> Option<(Entity, String)> {
    let at = world.get::<Transform>(who)?.translation;
    let mut q = world.query::<(Entity, &Person, &Transform, &Talk, Option<&Name>)>();
    let mut near: Vec<(Entity, String, f64)> = q
        .iter(world)
        .filter(|(e, _, t, talk, _)| {
            *e != who && talk.tags.iter().any(|x| x == tag) && t.translation.distance(at) <= ASK_M
        })
        .map(|(e, _, t, _, n)| {
            (
                e,
                n.map_or("Someone".to_string(), |n| n.as_str().to_string()),
                t.translation.distance(at),
            )
        })
        .collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    near.into_iter().next().map(|(e, n, _)| (e, n))
}

// ---------------------------------------------------------------- the screen

/// Opens the body screen (closing it first if it is open, so it shows what is new).
pub fn open(world: &mut World) {
    if !world.contains_resource::<BodyScreen>() {
        world.insert_resource(BodyScreen {
            said: String::new(),
            good: true,
        });
    }
    if let Some(e) = screens::find_screen(world, SCREEN) {
        screens::close_screen(world, e, true);
    }
    if world.contains_resource::<ScreenRegistry>()
        && let Err(e) = screens::show(world, SCREEN, &json!({}))
    {
        tracing::warn!("body screen: {e}");
    }
}

/// Where each part sits on the figure (seen from the front: your right on the left), left,
/// top, width, height and corner, logical px in a [`FIGURE`] box.
const PARTS: [(BodyZone, &str, [f32; 4]); 16] = [
    (BodyZone::Head, "head", [121.0, 6.0, 58.0, 72.0]),
    (BodyZone::Neck, "neck", [134.0, 80.0, 32.0, 23.0]),
    (BodyZone::Chest, "chest", [88.0, 106.0, 124.0, 94.0]),
    (BodyZone::Belly, "belly", [94.0, 204.0, 112.0, 68.0]),
    (
        BodyZone::UpperArmR,
        "upper_arm_r",
        [58.0, 112.0, 31.0, 94.0],
    ),
    (
        BodyZone::UpperArmL,
        "upper_arm_l",
        [211.0, 112.0, 31.0, 94.0],
    ),
    (BodyZone::ForearmR, "forearm_r", [50.0, 210.0, 32.0, 88.0]),
    (BodyZone::ForearmL, "forearm_l", [218.0, 210.0, 32.0, 88.0]),
    (BodyZone::HandR, "hand_r", [42.0, 302.0, 32.0, 48.0]),
    (BodyZone::HandL, "hand_l", [226.0, 302.0, 32.0, 48.0]),
    (BodyZone::ThighR, "thigh_r", [96.0, 278.0, 52.0, 104.0]),
    (BodyZone::ThighL, "thigh_l", [152.0, 278.0, 52.0, 104.0]),
    (BodyZone::KneeR, "knee_r", [106.0, 386.0, 38.0, 32.0]),
    (BodyZone::KneeL, "knee_l", [156.0, 386.0, 38.0, 32.0]),
    (BodyZone::ShinR, "shin_r", [106.0, 422.0, 38.0, 118.0]),
    (BodyZone::ShinL, "shin_l", [156.0, 422.0, 38.0, 118.0]),
];
/// The margin round each zone's pictures (engine_ui's make_gilt.py, BODY_M).
const PART_M: f32 = 10.0;
/// The figure's box, logical px.
const FIGURE: [f32; 2] = [300.0, 545.0];

/// The colour a wound's state shows in.
pub fn state_colour(state: &str) -> Color {
    match state {
        "scratch" => Color::hexa(0xd9b75ad0),
        "injured" => Color::hexa(0xe2782ee0),
        "crippled" => Color::hexa(0xc6302ae8),
        "severed" => Color::hexa(0x00000000),
        _ => Color::hexa(0x4a3e2aff),
    }
}

/// One part of the figure: a shaded plate coloured by its wound inside a gold line (red and
/// haloed while it bleeds), with linen across it once dressed, splints down its sides, and
/// a pale line where it scarred (pictures from engine_ui's make_gilt.py).
fn part(z: BodyZone, w: &ZoneInjury, c: &ZoneCare, scarred: bool, splinted: bool) -> El {
    let (name, rect) = PARTS
        .iter()
        .find(|(p, _, _)| *p == z)
        .map_or(("head", [0.0; 4]), |(_, n, r)| (*n, *r));
    let [x, y, wd, ht] = rect;
    let st = wounds::state(w);
    let bleeding = w.bleeding > 0.0;
    let severed = st == "severed";
    let edge = if bleeding {
        Color::hexa(0xff4a3cff)
    } else if severed {
        Color::hexa(0xc6302ad0)
    } else if st.is_empty() {
        Color::hexa(0xc9a86ac0)
    } else {
        Color::hexa(0xf2dca8ff)
    };
    let layer = move |kind: &str, tint: Color| {
        El::icon(format!("gilt_body_{name}_{kind}"))
            .icon_tint(tint)
            .with_style(move |s| {
                s.at(-PART_M, -PART_M)
                    .size(wd + 2.0 * PART_M, ht + 2.0 * PART_M)
                    .pick(Pick::Ignore)
            })
    };
    let mut el = El::new().with_style(move |s| s.at(x, y).size(wd, ht));
    if bleeding {
        el = el.child(layer("glow", Color::hexa(0xff3b30c0)));
    }
    if !severed {
        el = el.child(layer("fill", state_colour(st)));
    }
    el = el.child(layer("edge", edge));
    if scarred {
        el = el.child(El::new().with_style(move |s| {
            s.at(wd * 0.18, ht * 0.46)
                .size(wd * 0.64, 2.5)
                .bg(Color::hexa(0xf0d2bcdd))
                .radius(Corners::all(1.0))
                .rotate_deg(-24.0)
        }));
    }
    if c.dressed && !w.severed && (w.wound > 0.005 || splinted) {
        el = el.child(El::new().with_style(move |s| {
            s.at(1.0, ht * 0.36)
                .size(wd - 2.0, ht * 0.26)
                .bg(Color::hexa(0xece2cce8))
                .border(1.0, Color::hexa(0x9c8a6aff))
                .radius(Corners::all(3.0))
        }));
    }
    if splinted {
        for left in [-3.0, wd - 2.0] {
            el = el.child(El::new().with_style(move |s| {
                s.at(left, -6.0)
                    .size(5.0, ht + 12.0)
                    .bg(Color::hexa(0x8d6a40ff))
                    .border(1.0, Color::hexa(0x3b2a18ff))
                    .radius(Corners::all(2.0))
            }));
        }
    }
    el
}

fn figure(inj: &BodyInjuries, care: &Care, now: f64) -> El {
    let mut fig = El::new().with_style(|s| s.size(FIGURE[0], FIGURE[1]));
    for (z, _, _) in PARTS {
        let c = &care.zones[z.index()];
        let scarred = care.scars.iter().any(|s| s.zone == z);
        let splinted = c.splint_until_h.is_some_and(|u| u > now);
        fig = fig.child(part(z, inj.get(z), c, scarred, splinted));
    }
    // Which side is which (seen from the front).
    fig.child(small("R", 15.0, Colors::accent()).with_style(|s| s.at(6.0, 6.0)))
        .child(small("L", 15.0, Colors::accent()).with_style(|s| s.at(282.0, 6.0)))
}

/// A wound colour in the key: a small lit diamond.
fn key_swatch(state: &str, text: &str) -> El {
    let fill = state_colour(state);
    El::new()
        .class("row")
        .with_style(|s| s.gap(8.0).align_items(Align::Center))
        .child(El::new().with_style(move |s| {
            s.size(11.0, 11.0)
                .bg(fill)
                .border(1.0, Color::hexa(0xe8cf98ff))
                .rotate_deg(45.0)
        }))
        .child(small(text.to_string(), 14.0, Colors::text_dim()))
}

fn plate(title: &str, width: f32) -> El {
    meridian::plate()
        .class("col")
        .with_style(move |s| s.width(width).padding([18.0, 22.0]).gap(6.0))
        .child(heading(title))
}

/// "In your blood": what is on the hero, each with its time left; bars building; the
/// coating on the blade and its cuts.
fn blood(world: &mut World, mut list: El) -> El {
    let fx = call(world, "rpg.effects", json!({}));
    let on = fx["on"].as_array().cloned().unwrap_or_default();
    let build = fx["build"].as_array().cloned().unwrap_or_default();
    let coat = fx["coat"].clone();
    if on.is_empty() && build.is_empty() && coat.is_null() {
        return list;
    }
    list = list.child(heading("In your blood"));
    for x in on.iter().take(6) {
        let bad = x["harmful"] == true;
        let colour = if bad {
            Color::hexa(0x9fe07aff)
        } else {
            Color::hexa(0xc9b8ffff)
        };
        let name = x["name"].as_str().unwrap_or("");
        let from = x["item_name"].as_str().unwrap_or("");
        let left = x["left"].as_str().unwrap_or("");
        let catch = if x["catch"] == true {
            ", the catch"
        } else {
            ""
        };
        list = list.child(
            El::new()
                .with_style(|s| s.column().gap(1.0).margin([3.0, 0.0, 3.0, 0.0]))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(10.0).justify(Justify::SpaceBetween))
                        .child(line(name.to_string(), 17.0, colour))
                        .child(small(format!("{left} left"), 13.0, Colors::text_faint())),
                )
                .child(small(
                    format!(
                        "{}. From {}{catch}.",
                        x["does"].as_str().unwrap_or(""),
                        from
                    ),
                    14.0,
                    Colors::text_dim(),
                )),
        );
    }
    for b in build.iter().take(3) {
        let bar = b["bar"].as_f64().unwrap_or(0.0) as f32;
        list = list.child(
            El::new()
                .with_style(|s| s.column().gap(2.0).margin([3.0, 0.0, 3.0, 0.0]))
                .child(small(
                    format!("{} building", b["name"].as_str().unwrap_or("")),
                    14.0,
                    Color::hexa(0x9fe07aff),
                ))
                .child(meridian::meter(500.0, bar)),
        );
    }
    if let Some(n) = coat["doses"].as_u64() {
        list = list.child(small(
            format!(
                "{} on the {}: {n} cut{} left.",
                coat["name"].as_str().unwrap_or(""),
                coat["weapon_name"]
                    .as_str()
                    .unwrap_or("blade")
                    .to_lowercase(),
                if n == 1 { "" } else { "s" }
            ),
            15.0,
            Color::hexa(0xb6e39aff),
        ));
    }
    list
}

fn state_word(st: &str) -> &'static str {
    match st {
        "scratch" => "a scratch",
        "injured" => "injured",
        "crippled" => "crippled",
        "severed" => "cut off",
        _ => "bleeding",
    }
}

fn screen_content(world: &mut World) -> El {
    let Some(h) = hero(world) else {
        return El::new();
    };
    let said = world
        .get_resource::<BodyScreen>()
        .cloned()
        .unwrap_or_default();
    let info = call(world, "rpg.wounds", json!({}));
    let inj = world.get::<BodyInjuries>(h).copied().unwrap_or_default();
    let care = world.get::<Care>(h).cloned().unwrap_or_default();
    let now = engine_rpg::reputation::game_hours(world);
    let healer = near_tagged(world, h, "healer");
    let smith = near_tagged(world, h, "smith");
    let zones = info["zones"].as_array().cloned().unwrap_or_default();
    let scars = info["scars"].as_array().cloned().unwrap_or_default();
    let gear = info["gear"].as_array().cloned().unwrap_or_default();

    // The figure.
    let mut body = plate("Where it hurts", 360.0)
        .child(figure(&inj, &care, now))
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(12.0).margin([8.0, 0.0, 0.0, 0.0]))
                .child(key_swatch("scratch", "scratch"))
                .child(key_swatch("injured", "injured"))
                .child(key_swatch("crippled", "crippled")),
        );
    body = body.with_style(|s| s.align_items(Align::Center));

    // The wounds.
    let mut list = plate("Wounds", 560.0);
    if zones.is_empty() {
        list = list.child(small("None. Whole and well.", 16.0, Colors::text_faint()));
    }
    for z in zones.iter().take(8) {
        let st = z["state"].as_str().unwrap_or("");
        let colour = match st {
            "crippled" | "severed" => Color::hexa(0xff7a6eff),
            "injured" => Color::hexa(0xf2a25cff),
            _ => Color::hexa(0xe8cf86ff),
        };
        let mut what = format!(
            "{}: {}",
            capital(z["zone"].as_str().unwrap_or("")),
            state_word(st)
        );
        if z["bleeding"].as_f64().unwrap_or(0.0) > 0.0 && !st.is_empty() {
            what.push_str(", bleeding");
        }
        if z["locked"] == true {
            what.push_str(", the joint locked");
        }
        let by = z["by"].as_str().unwrap_or("");
        let how = z["how"].as_str().unwrap_or("");
        let from = match (by.is_empty(), how.is_empty()) {
            (false, false) => format!("{} from {by}", capital(how)),
            (true, false) => capital(how),
            _ => String::new(),
        };
        let mut care_line = match (z["dressed"] == true, z["splint_h"].as_f64()) {
            (_, Some(h)) if h > 0.0 => format!("Splinted, {h:.0} h left. Healing."),
            (true, _) => "Bound. Healing.".to_string(),
            _ => format!("Needs {}.", z["needs"].as_str().unwrap_or("time")),
        };
        if !from.is_empty() {
            care_line = format!("{from}. {care_line}");
        }
        let mut item = El::new()
            .with_style(|s| s.column().gap(2.0).margin([4.0, 0.0, 4.0, 0.0]))
            .child(line(what, 18.0, colour))
            .child(small(care_line, 14.0, Colors::text_dim()));
        if let Some(does) = z["does"].as_str().filter(|d| !d.is_empty()) {
            item = item.child(small(does.to_string(), 14.0, Colors::text_faint()));
        }
        list = list.child(item);
    }
    if !scars.is_empty() {
        list = list.child(heading("Scars"));
        for s in scars.iter().take(4) {
            list = list.child(small(
                format!(
                    "{}, day {}",
                    s["text"].as_str().unwrap_or(""),
                    s["day"].as_u64().unwrap_or(0)
                ),
                14.0,
                Color::hexa(0xf0d2bcff),
            ));
        }
    }
    let fx = &info["effects"];
    let mut costs = Vec::new();
    let pct = |v: f64| ((1.0 - v) * 100.0).round();
    if fx["fizzle"].as_f64().unwrap_or(0.0) > 0.0 {
        costs.push(format!(
            "spells fizzle {:.0}% more",
            fx["fizzle"].as_f64().unwrap_or(0.0) * 100.0
        ));
    }
    for (k, what) in [
        ("damage", "blows hit {}% softer"),
        ("swing", "swings come {}% slower"),
        ("stamina_regen", "breath comes back {}% slower"),
        ("mana_regen", "mana comes back {}% slower"),
    ] {
        let v = fx[k].as_f64().unwrap_or(1.0);
        if v < 0.999 {
            costs.push(what.replace("{}", &format!("{:.0}", pct(v))));
        }
    }
    if !costs.is_empty() {
        list = list.child(heading("What it costs you")).child(small(
            capital(&costs.join("; ")) + ".",
            15.0,
            Colors::bad(),
        ));
    }

    // Potions and poisons in the blood, bars filling, the coating on the blade
    // (engine_rpg::potions).
    list = blood(world, list);

    // The gear, and who can mend things.
    let mut kit = plate("What you wear and carry", 440.0);
    if gear.is_empty() {
        kit = kit.child(small(
            "Nothing worn that wears.",
            15.0,
            Colors::text_faint(),
        ));
    }
    let records = world.resource::<RpgRecords>().clone();
    for g in gear.iter().take(9) {
        let c = g["condition"].as_f64().unwrap_or(1.0) as f32;
        let word = g["word"].as_str().unwrap_or("");
        let colour = if c <= 0.0 {
            Colors::bad()
        } else if c < wounds::WORN_BELOW {
            Colors::warn()
        } else {
            Colors::text()
        };
        let price = records
            .items
            .get(g["item"].as_str().unwrap_or(""))
            .map_or(1, |d| {
                ((f64::from(d.value_chits) * wounds::SMITH_SHARE).ceil() as u64).max(1)
            });
        kit = kit.child(
            El::new()
                .with_style(|s| s.column().gap(3.0).margin([3.0, 0.0, 3.0, 0.0]))
                .child(
                    El::new()
                        .class("row")
                        .with_style(|s| s.gap(10.0).justify(Justify::SpaceBetween))
                        .child(line(
                            format!(
                                "{}{}",
                                g["name"].as_str().unwrap_or(""),
                                if g["worn"] == true {
                                    ""
                                } else {
                                    " (in the pack)"
                                }
                            ),
                            16.0,
                            colour,
                        ))
                        .child(small(
                            if c < 1.0 {
                                format!("{word}, {price} chits to mend")
                            } else {
                                word.to_string()
                            },
                            13.0,
                            Colors::text_faint(),
                        )),
                )
                .child(meridian::meter(390.0, c)),
        );
    }
    kit = kit.child(heading("Who can help"));
    let price = info["healer_price"].as_u64().unwrap_or(0);
    kit = kit.child(small(
        match &healer {
            Some((_, n)) if price > 0 => {
                format!("{n} can close every wound for {price} chits, and leave no scar.")
            }
            Some((_, n)) if !scars.is_empty() => format!(
                "{n} can take your scars off, {} chits each.",
                wounds::SCAR_CHITS
            ),
            Some((_, n)) => format!("{n} is here, but there's nothing to mend."),
            None if price > 0 => format!(
                "No healer here. One would close it all for about {price} chits (Una Vell, \
                 in the West End)."
            ),
            None => "No healer here.".to_string(),
        },
        14.0,
        if healer.is_some() {
            Colors::good()
        } else {
            Colors::text_dim()
        },
    ));
    kit = kit.child(small(
        match &smith {
            Some((_, n)) => format!("{n} mends anything to good as new, a tenth of its worth."),
            None => {
                "No smith here: a forge, a repair kit or a whetstone mends on the road.".to_string()
            }
        },
        14.0,
        if smith.is_some() {
            Colors::good()
        } else {
            Colors::text_dim()
        },
    ));

    let worst = zones.iter().filter(|z| z["state"] != "scratch").count();
    let open = zones
        .iter()
        .filter(|z| z["state"] != "scratch" && z["dressed"] != true)
        .count();
    let header = El::new()
        .with_style(|s| s.column().align_items(Align::Center).gap(4.0))
        .child(display("Your body", 40.0, Colors::accent_light()))
        .child(small(
            match (zones.len(), worst, open) {
                (0, _, _) => "Whole and well.".to_string(),
                (n, 0, _) => format!(
                    "{n} scratch{}: it fades on its own.",
                    if n == 1 { "" } else { "es" }
                ),
                (_, n, 0) => format!(
                    "{n} wound{} bound and healing; sleep heals faster.",
                    if n == 1 { "" } else { "s" },
                ),
                (_, _, n) => format!(
                    "{n} wound{} that won't heal until {} treated.",
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "it is" } else { "they are" }
                ),
            },
            17.0,
            Colors::text_dim(),
        ));
    let said_line = small(
        said.said.clone(),
        18.0,
        if said.good {
            Colors::good()
        } else {
            Colors::bad()
        },
    );
    let hints = El::new()
        .class("row")
        .with_style(|s| s.gap(22.0).align_items(Align::Center))
        .child(widgets::key_hint("B", "", "Bandage"))
        .child(widgets::key_hint("P", "", "Splint"))
        .child(widgets::key_hint("H", "", "Healer"))
        .child(widgets::key_hint("M", "", "Mend gear"))
        .child(widgets::key_hint("Esc", "", "Leave"));
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .justify(Justify::Center)
                .align_items(Align::Center)
                .gap(16.0)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.78)))
        .child(header)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(22.0).align_items(Align::Start))
                .child(body)
                .child(list)
                .child(kit),
        )
        .child(said_line)
        .child(hints)
}

fn build_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = screen_content(world);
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
    sp.root.ok_or_else(|| "the body screen is empty".into())
}

/// What a key on the screen did: said on the screen, and the screen shown again.
pub fn said(world: &mut World, r: &Value, done: &str) {
    let good = r["ok"] == true;
    let text = if good {
        done.to_string()
    } else {
        r["why"].as_str().unwrap_or("That didn't work.").to_string()
    };
    world.insert_resource(BodyScreen { said: text, good });
    open(world);
}

/// Mends the worst-kept thing worn or carried: by the smith near you, else at your forge,
/// else with a kit or a whetstone.
pub fn mend_worst(world: &mut World) -> Value {
    let Some(h) = hero(world) else {
        return json!({"ok": false, "why": "No one to mend for."});
    };
    let gear = call(world, "rpg.wounds", json!({}))["gear"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let Some(worst) = gear
        .iter()
        .filter(|g| g["condition"].as_f64().unwrap_or(1.0) < 1.0)
        .min_by(|a, b| {
            a["condition"]
                .as_f64()
                .unwrap_or(1.0)
                .total_cmp(&b["condition"].as_f64().unwrap_or(1.0))
        })
        .cloned()
    else {
        return json!({"ok": false, "why": "Nothing needs mending."});
    };
    let item = worst["item"].as_str().unwrap_or("").to_string();
    if let Some((s, _)) = near_tagged(world, h, "smith") {
        return call(
            world,
            "rpg.repair",
            json!({"item": item, "how": "smith", "smith": s.to_bits()}),
        );
    }
    let mut last = json!({"ok": false, "why": "No smith, forge, kit or whetstone to mend it."});
    for how in ["forge", "kit", "whetstone"] {
        let r = call(world, "rpg.repair", json!({"item": item, "how": how}));
        if r["ok"] == true {
            // Along the edge with the stone (the animation module's `whetstone`).
            if how == "whetstone" {
                cue(world, h, "whetstone");
            }
            return r;
        }
        if how == "forge" && r["why"].as_str().is_some_and(|w| w.starts_with("Mending")) {
            last = r;
        }
    }
    last
}

/// Keys on the screen (`Update`): B bandage, P splint, H the healer, M mend.
fn body_keys(world: &mut World) {
    if screens::find_screen(world, SCREEN).is_none() {
        return;
    }
    let pressed = |world: &World, k: KeyCode| {
        world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|i| i.just_pressed(k))
    };
    let Some(h) = hero(world) else { return };
    if pressed(world, KeyCode::B) {
        let r = call(world, "rpg.treat", json!({"how": "bandage"}));
        said(
            world,
            &r,
            &format!("Bound: {} wound(s) will heal now.", r["dressed"]),
        );
    } else if pressed(world, KeyCode::P) {
        let r = call(world, "rpg.treat", json!({"how": "splint"}));
        let z = r["zone"].as_str().unwrap_or("joint").to_string();
        said(world, &r, &format!("The {z} splinted: it holds for a day."));
    } else if pressed(world, KeyCode::H) {
        let Some((healer, name)) = near_tagged(world, h, "healer") else {
            said(world, &json!({"ok": false, "why": "No healer here."}), "");
            return;
        };
        let inj = world.get::<BodyInjuries>(h).copied().unwrap_or_default();
        let care = world.get::<Care>(h).cloned().unwrap_or_default();
        let scars = wounds::healer_price(&inj, &care, false) == 0 && !care.scars.is_empty();
        let r = call(
            world,
            "rpg.treat",
            json!({"how": "healer", "healer": healer.to_bits(), "scars": scars}),
        );
        said(world, &r, &format!("{name} is done: {} chits.", r["price"]));
    } else if pressed(world, KeyCode::M) {
        let r = mend_worst(world);
        said(
            world,
            &r,
            &format!(
                "Mended to {:.0}%.",
                r["condition"].as_f64().unwrap_or(1.0) * 100.0
            ),
        );
    }
}

// ---------------------------------------------------------------- the body's motions

/// A splint on the hero's leg: its parts (the animation module's props) and the zone.
#[derive(Resource, Debug, Default, Clone)]
pub struct SplintOn {
    pub side: Option<usize>,
    pub zone: Option<BodyZone>,
    pub parts: Vec<Entity>,
}

fn cue(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

/// Left (0) or right (1) for a leg zone.
fn leg_side(z: BodyZone) -> Option<usize> {
    match z {
        BodyZone::ThighL | BodyZone::KneeL | BodyZone::ShinL => Some(0),
        BodyZone::ThighR | BodyZone::KneeR | BodyZone::ShinR => Some(1),
        _ => None,
    }
}

/// The splint stays on the leg once the clip sets it, and comes off when the splint is done
/// (`Update`).
fn splint_props(world: &mut World, mut seen: Local<MessageCursor<AnimationEvent>>) {
    let evs: Vec<AnimationEvent> = match world.get_resource::<Messages<AnimationEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    world.init_resource::<SplintOn>();
    let mut on = world.resource::<SplintOn>().clone();
    for ev in evs
        .iter()
        .filter(|e| e.entity == h && e.name == "splint_set")
    {
        let _ = ev;
        if let Some(side) = on.side
            && on.parts.is_empty()
        {
            on.parts = engine_anim::props::spawn_splint(world, h, side);
        }
    }
    // Off when the splint's day is up or the wound healed.
    let still = on.zone.is_some_and(|z| {
        world
            .get::<Care>(h)
            .is_some_and(|c| c.zones[z.index()].splint_until_h.is_some())
    });
    if !still && (!on.parts.is_empty() || on.zone.is_some()) {
        for p in std::mem::take(&mut on.parts) {
            if world.get_entity(p).is_ok() {
                world.despawn(p);
            }
        }
        on = SplintOn::default();
    }
    *world.resource_mut::<SplintOn>() = on;
}

// ---------------------------------------------------------------- moments

/// The rules' wound moments for the hero, shown (`Update`, after the rules' tend).
fn moments(world: &mut World, mut seen: Local<MessageCursor<WoundMoment>>) {
    let ms: Vec<WoundMoment> = match world.get_resource::<Messages<WoundMoment>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in ms.into_iter().filter(|m| m.who == h) {
        let item = world
            .resource::<RpgRecords>()
            .items
            .get(&m.item)
            .map_or(String::new(), |d| d.name.clone());
        match m.what.as_str() {
            "dressed" => note(world, ToastKind::Good, "Bound", &m.text),
            "splinted" => {
                note(world, ToastKind::Good, "Splinted", &m.text);
                // Down on the sound knee to bind the shin (the animation module's `splint`).
                if let Some(side) = m.zone.and_then(leg_side) {
                    let mut p = world.get::<AnimationParams>(h).cloned().unwrap_or_default();
                    p.set("splint_side", if side == 0 { -1.0 } else { 1.0 });
                    world.entity_mut(h).insert(p);
                    cue(world, h, "splint");
                    world.insert_resource(SplintOn {
                        side: Some(side),
                        zone: m.zone,
                        parts: Vec::new(),
                    });
                }
            }
            "closed" => note(world, ToastKind::Good, "The potion takes", &m.text),
            "repaired" => note(world, ToastKind::Good, "Mended", &m.text),
            "worn" => note(world, ToastKind::Warn, &item, &m.text),
            "healed" => {
                // The healer's hands on the hero (the animation module's `lay_hands`).
                if let Some((healer, _)) = near_tagged(world, h, "healer") {
                    cue(world, healer, "lay_hands");
                }
                card(
                    world,
                    Card {
                        kicker: "Healed".into(),
                        title: "Whole again".into(),
                        struck: None,
                        lines: vec![m.text.clone()],
                        colour: [0.55, 0.9, 0.6],
                    },
                );
            }
            "regrown" => card(
                world,
                Card {
                    kicker: "Regrown".into(),
                    title: "What was lost comes back".into(),
                    struck: None,
                    lines: vec![m.text.clone()],
                    colour: [0.6, 0.95, 0.7],
                },
            ),
            "scarred" => card(
                world,
                Card {
                    kicker: "Scarred".into(),
                    title: m.text.split(':').next().unwrap_or("A scar").to_string(),
                    struck: None,
                    lines: vec![
                        "It closed without a healer and left its mark.".into(),
                        format!("A healer can take it off for {} chits.", wounds::SCAR_CHITS),
                    ],
                    colour: [0.94, 0.82, 0.74],
                },
            ),
            "broke" => card(
                world,
                Card {
                    kicker: "Broken".into(),
                    title: item.clone(),
                    struck: None,
                    lines: vec![
                        m.text.clone(),
                        "It does nothing until a smith mends it.".into(),
                    ],
                    colour: [0.95, 0.5, 0.4],
                },
            ),
            _ => {}
        }
    }
}

/// A word when a part of the hero gets badly hurt: injured, crippled or cut off (`Update`).
fn hurt_news(world: &mut World, mut was: Local<[u8; 16]>) {
    let Some(h) = hero(world) else { return };
    let Some(inj) = world.get::<BodyInjuries>(h).copied() else {
        *was = [0; 16];
        return;
    };
    let level = |w: &ZoneInjury| match wounds::state(w) {
        "injured" => 2u8,
        "crippled" => 3,
        "severed" => 4,
        "scratch" => 1,
        _ => 0,
    };
    let mut worse = Vec::new();
    for z in BodyZone::ALL {
        let l = level(inj.get(z));
        if l >= 2 && l > was[z.index()] {
            worse.push((z, wounds::state(inj.get(z))));
        }
        was[z.index()] = l;
    }
    for (z, st) in worse {
        let does = wounds::what_it_does(z, st);
        let title = format!("Your {} is {}", wounds::zone_name(z), state_word(st));
        note(
            world,
            if st == "injured" {
                ToastKind::Warn
            } else {
                ToastKind::Bad
            },
            &title,
            does,
        );
    }
}

pub fn register(app: &mut App) {
    if let Some(mut r) = app.world.get_resource_mut::<ScreenRegistry>() {
        r.add(
            SCREEN,
            "Your body: the wounds on a figure, part by part, with bandages, splints and scars; \
             what each costs and what mends it; the wear on your gear; the healer and smith \
             near you (engine_rpg::wounds).",
            "{}",
            build_screen,
        );
    }
    app.init_resource::<BodyScreen>();
    app.add_systems(
        Update,
        (
            armour_for_combat,
            body_keys,
            moments,
            hurt_news,
            splint_props,
        )
            .chain()
            .after(wounds::tend),
    );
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
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.world
            .insert_resource(engine::world::GameClock::at(1, 12.0));
        crate::beyond::register(&mut app);
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::default(),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    /// A helm worn hands the combat module plate on the head; a mail shirt mail on the chest
    /// and belly; the legs stay bare.
    #[test]
    fn worn_armour_reaches_the_combat_module_part_by_part() {
        let (mut app, h) = app();
        for item in ["helm", "mail_shirt"] {
            call_api(&mut app.world, "rpg.give", json!({"item": item})).unwrap();
            call_api(&mut app.world, "rpg.equip", json!({"item": item})).unwrap();
        }
        app.update_n(3);
        let a = *app.world.get::<Armor>(h).expect("armour handed over");
        assert!(
            (a.on(BodyZone::Head) - 24.0 / PLATE_RATING).abs() < 0.05,
            "{a:?}"
        );
        assert!(
            a.on(BodyZone::Chest) > 0.4 && a.on(BodyZone::Belly) > 0.4,
            "{a:?}"
        );
        assert_eq!(a.on(BodyZone::ShinL), 0.0);
        // Battered, the helm stops a quarter less.
        call_api(
            &mut app.world,
            "rpg.wear",
            json!({"item": "helm", "condition": 0.3}),
        )
        .unwrap();
        app.update_n(3);
        let b = *app.world.get::<Armor>(h).unwrap();
        assert!(b.on(BodyZone::Head) < a.on(BodyZone::Head) * 0.8, "{b:?}");
    }

    /// A crippled knee says so; a bandage's moment and a scar's card show.
    #[test]
    fn a_bad_wound_says_so_and_a_scar_brings_its_card() {
        let (mut app, _h) = app();
        call_api(
            &mut app.world,
            "rpg.hurt_zone",
            json!({"zone": "right knee", "wound": 0.3, "by": "a wolf", "how": "bite"}),
        )
        .unwrap();
        app.update_n(2);
        call_api(&mut app.world, "rpg.give", json!({"item": "bandage"})).unwrap();
        let r = call_api(&mut app.world, "rpg.treat", json!({"how": "bandage"})).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        app.update_n(2);
        // Two days on, it has closed and left its scar.
        app.world.resource_mut::<engine::world::GameClock>().seconds += 48.0 * 3600.0;
        app.update_n(3);
        let cards = app.world.resource::<crate::beyond::Cards>();
        let kickers: Vec<&str> = cards
            .showing
            .iter()
            .map(|(c, _)| c)
            .chain(cards.queue.iter())
            .map(|c| c.kicker.as_str())
            .collect();
        assert!(kickers.contains(&"Scarred"), "{kickers:?}");
        let title = cards
            .showing
            .iter()
            .map(|(c, _)| c)
            .chain(cards.queue.iter())
            .find(|c| c.kicker == "Scarred")
            .map(|c| c.title.clone())
            .unwrap();
        assert_eq!(title, "A wolf's bite on the right knee");
    }
}
