//! Breakthroughs, and past the human limit, in the game (the rules in `engine_rpg::skills`'s
//! breakthroughs and `engine_rpg::ascension`; the roads and domains from the wiki):
//!
//! * **A breakthrough** (wiki progression.md: "Time slows, your old limits appear crossed out,
//!   and the screen shows exactly what changed, while the people around you react"): the world
//!   slows for a moment, a card shows the skill, the old number struck through and the new one,
//!   and how it was proved; the people about say so.
//! * **Awakening and Ascension**: the card (the road's gift and price, or the domain and what it
//!   does early and late) and light round the body in the road's or the domain's colour.
//! * **What the powers do, seen**: a surge bursts out of the body; a death stepped back from
//!   flares; things called fly to the hand on a thread of light; a lock cut at a distance; a
//!   door that let a Trespasser in; the quarry marked wherever it goes; the Sovereignty's field
//!   standing over the land till dawn; the Empty Vault's marks on every valuable, door and
//!   watcher for thirty seconds; Unbroken's glow.
//! * **The Beyond screen** (U): the road, its gift and price; the domain, early and late; the
//!   Sovereignty; the techniques and who has seen them; the roads and domains not taken.
//!
//! The light is the magic contract's (`SpellLook` on a carrier, `SpellCue` for a burst), drawn
//! by vfx in the colour asked for.

use std::collections::VecDeque;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::magic::{SpellCue, SpellLook, SpellRole};
use engine::world::{LineKind, SpokenLine};
use engine_rpg::afflictions::Afflicted;
use engine_rpg::ascension::{self, Beyond, BeyondMoment};
use engine_rpg::skills::Rank;
use engine_rpg::stats::{Being, Progress};
use engine_rpg::{RpgEvent, RpgRecords, Skills};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::gilt;
use engine_ui::gilt::blocks::{self, Moment};
use engine_ui::kit::meridian::{self, Colors};
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Justify};
use engine_ui::text::BOOK_FONT;
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::flow::hero;
use crate::standing::{display, line, small};

/// The moment's card, and the Beyond screen (U).
pub const CARD: &str = "rpg_beyond_moment";
pub const SCREEN: &str = "rpg_beyond";
/// A card stays this long, s (real time).
pub const CARD_S: f32 = 6.5;
/// A breakthrough slows the world to this, for this long (real s).
pub const SLOW: f32 = 0.25;
pub const SLOW_S: f32 = 1.6;
/// People this near react, m; this many of them.
const REACT_M: f64 = 15.0;
const REACTS: usize = 2;
/// The Empty Vault reaches this far, m, marks at most this many, for this long (real s).
const VAULT_M: f64 = 25.0;
const VAULT_MARKS: usize = 24;
const VAULT_S: f32 = 30.0;

/// What people say when they see a breakthrough (STAND-IN until the story's).
const BREAKTHROUGH_SAYS: [&str; 3] = [
    "Did you see that?",
    "Gods. Nobody does that.",
    "I've never seen it done like that.",
];
/// What they say when they see a technique, the first time and after (STAND-IN).
const TECHNIQUE_SAYS: [&str; 2] = ["What was that?", "That's the {name}! I've heard of it."];

/// A card: a word above, the name, a change struck through, lines below, in a colour.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub kicker: String,
    pub title: String,
    pub struck: Option<(String, String)>,
    pub lines: Vec<String>,
    pub colour: [f32; 3],
}

/// Cards waiting, and the one shown with its seconds left.
#[derive(Resource, Debug, Default)]
pub struct Cards {
    pub queue: VecDeque<Card>,
    pub showing: Option<(Card, f32)>,
}

/// A carrier of light: following a body (or standing), for so long (real s), of a kind.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    pub follow: Option<Entity>,
    /// Over what it follows, m.
    pub lift: f32,
    pub left: f32,
    pub kind: GlowKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowKind {
    /// Round the body: an Awakening, an Ascension, Unbroken.
    Aura,
    /// Over the quarry.
    Quarry,
    /// The Sovereignty's field.
    Field,
    /// An Empty Vault mark.
    Vault,
}

fn records(world: &World) -> &RpgRecords {
    world.resource::<RpgRecords>()
}

fn to_colour(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2], 1.0)
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn glow(
    world: &mut World,
    at: DVec3,
    g: Glow,
    look: &str,
    role: SpellRole,
    scale: f32,
    c: [f32; 3],
) {
    world.spawn((
        Name::new(format!("Light: {look}")),
        Transform::from_translation(at),
        SpellLook {
            look: look.into(),
            role,
            scale,
            color: c,
            power_j: 4000.0,
        },
        g,
    ));
}

fn burst(world: &mut World, at: DVec3, look: &str, scale: f32, c: [f32; 3]) {
    world.write_message(SpellCue::Impact {
        at,
        normal: Vec3::Y,
        look: look.into(),
        scale,
        color: c,
    });
}

fn beam(world: &mut World, from: DVec3, to: DVec3, look: &str, width: f32) {
    world.write_message(SpellCue::Beam {
        from,
        to,
        look: look.into(),
        width_m: width,
        secs: 0.45,
    });
}

/// Up to [`REACTS`] people near `who` say one of `says` (`{name}` filled), as barks to them.
fn react(world: &mut World, who: Entity, says: &[&str], name: &str, key: &str) {
    let at = at_of(world, who);
    let mut near: Vec<(f64, Entity, String)> = {
        let mut q = world.query::<(Entity, &crate::people::Person, &Transform, Option<&Name>)>();
        q.iter(world)
            .filter_map(|(p, _, t, n)| {
                let d = t.translation.distance(at);
                (d <= REACT_M && p != who).then(|| {
                    (
                        d,
                        p,
                        n.map_or("Someone".to_string(), |n| n.as_str().to_string()),
                    )
                })
            })
            .collect()
    };
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (k, (_, p, speaker)) in near.into_iter().take(REACTS).enumerate() {
        let text = says[k % says.len()].replace("{name}", name);
        world.write_message(SpokenLine {
            line_id: format!("beyond:{key}:{k}"),
            kind: LineKind::Bark,
            to: Some(who),
            ..SpokenLine::new(p, speaker, text)
        });
    }
}

pub(crate) fn card(world: &mut World, c: Card) {
    world
        .get_resource_or_insert_with(Cards::default)
        .queue
        .push_back(c);
}

// --- Hearing the moments -------------------------------------------------------------------

/// The player's breakthroughs: the world slows, the card, the people about (`Update`).
fn breakthroughs(world: &mut World, mut seen: Local<MessageCursor<RpgEvent>>) {
    let evs: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for ev in evs {
        // A chest Trespass opened under the hand (doors tell their own moment).
        if let RpgEvent::Unlocked {
            who, target, how, ..
        } = &ev
            && *who == h
            && how == "trespass"
            && world.get::<engine_rpg::ItemContainer>(*target).is_some()
        {
            let at = at_of(world, *target);
            burst(
                world,
                at + DVec3::Y * 0.4,
                "trespass",
                0.8,
                [0.55, 0.22, 1.0],
            );
            continue;
        }
        let RpgEvent::Breakthrough {
            who,
            skill,
            what,
            from,
            to,
        } = ev
        else {
            continue;
        };
        if who != h {
            continue;
        }
        let name = records(world)
            .skills
            .get(&skill)
            .map_or(skill.clone(), |d| d.name.clone());
        let ascended = world
            .get::<Skills>(h)
            .and_then(|s| s.skills.get(&skill).map(|st| st.ascended))
            .unwrap_or(0);
        let struck = if to == from && ascended > 0 {
            let was = if ascended == 1 {
                "Master".to_string()
            } else {
                Rank::Ascended(ascended - 1).name()
            };
            (was, Rank::Ascended(ascended).name())
        } else {
            (from.to_string(), to.to_string())
        };
        let mut lines = Vec::new();
        if !what.is_empty() {
            lines.push(capital(&what));
        }
        if from < 100 && to >= 100 {
            lines.push("The human limit of the skill: only Awakening goes further.".into());
        }
        if let Some(mut d) = world.get_resource_mut::<TimeDilation>() {
            d.pulse("breakthrough", SLOW, SLOW_S);
        }
        card(
            world,
            Card {
                kicker: "Breakthrough".into(),
                title: name.clone(),
                struck: Some(struck),
                lines,
                colour: [1.0, 0.86, 0.5],
            },
        );
        react(
            world,
            h,
            &BREAKTHROUGH_SAYS,
            &name,
            &format!("breakthrough:{skill}"),
        );
    }
}

/// The player's moments past the limit, shown (`Update`).
fn moments(world: &mut World, mut seen: Local<MessageCursor<BeyondMoment>>) {
    let evs: Vec<BeyondMoment> = match world.get_resource::<Messages<BeyondMoment>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in evs.into_iter().filter(|m| m.who == h) {
        show(world, h, &m);
    }
}

fn show(world: &mut World, h: Entity, m: &BeyondMoment) {
    let at = at_of(world, h);
    let chest = at + DVec3::Y * 1.2;
    let road = records(world).roads.get(&m.id).cloned();
    let domain = records(world).domains.get(&m.id).cloned();
    match m.what.as_str() {
        "awakened" => {
            let Some(r) = road else { return };
            glow(
                world,
                chest,
                Glow {
                    follow: Some(h),
                    lift: 1.1,
                    left: 9.0,
                    kind: GlowKind::Aura,
                },
                "awakening",
                SpellRole::Aura,
                1.8,
                r.colour,
            );
            burst(world, at, "awakening", 3.0, r.colour);
            card(
                world,
                Card {
                    kicker: "Awakened".into(),
                    title: r.gift.clone(),
                    struck: Some(("Human".into(), "Awakened".into())),
                    lines: vec![
                        format!("By {}: {}", lower_first(&r.name), lower_first(&r.catalyst)),
                        r.gift_text.clone(),
                        format!("The price: {}. {}", lower_first(&r.price), r.price_text),
                    ],
                    colour: r.colour,
                },
            );
            react(world, h, &BREAKTHROUGH_SAYS, &r.gift, "awakened");
        }
        "ascended" => {
            let Some(d) = domain else { return };
            glow(
                world,
                chest,
                Glow {
                    follow: Some(h),
                    lift: 1.1,
                    left: 9.0,
                    kind: GlowKind::Aura,
                },
                "ascension",
                SpellRole::Aura,
                2.4,
                d.colour,
            );
            burst(world, at, "ascension", 4.0, d.colour);
            card(
                world,
                Card {
                    kicker: "Ascendant".into(),
                    title: format!("Ascendant of {}", d.name),
                    struck: Some(("Awakened".into(), "Ascendant".into())),
                    lines: vec![
                        format!("Now: {}.", d.early),
                        format!(
                            "From level {}: {}.",
                            ascension::LATE_AT,
                            lower_first(&d.late)
                        ),
                        format!("At its height, a Sovereignty: {}", d.sovereignty),
                    ],
                    colour: d.colour,
                },
            );
        }
        "surge" => {
            let c = road.map_or([1.0, 0.8, 0.4], |r| r.colour);
            burst(world, at + DVec3::Y * 0.9, "surge", 2.5, c);
            toast::notify(
                world,
                ToastKind::Warn,
                "star",
                "A surge",
                "Power you don't control bursts out of you.",
                2.6,
            );
        }
        "cheated_death" => {
            let c = road.map_or([0.75, 0.7, 1.0], |r| r.colour);
            burst(world, chest, "return", 2.0, c);
            toast::notify(
                world,
                ToastKind::Good,
                "heart",
                "Step back from death",
                "Not today. Not again today, either.",
                3.2,
            );
        }
        "called" => beam(world, m.at, chest, "possession", 0.05),
        "severed" => {
            beam(world, chest, m.at, "severance", 0.03);
            burst(world, m.at, "severance", 0.6, [0.85, 0.9, 1.0]);
        }
        "trespass" => burst(world, m.at + DVec3::Y, "trespass", 0.8, [0.55, 0.22, 1.0]),
        "sovereignty" => {
            if let Some(d) = domain {
                card(
                    world,
                    Card {
                        kicker: "Sovereignty".into(),
                        title: format!("The Sovereignty of {}", d.name),
                        struck: None,
                        lines: vec![d.sovereignty.clone(), "Until dawn.".into()],
                        colour: d.colour,
                    },
                );
                burst(world, at, "sovereignty", 6.0, d.colour);
            }
        }
        "sovereignty_ended" => {
            toast::notify(
                world,
                ToastKind::Info,
                "sun",
                "Dawn",
                "Your Sovereignty is over: the world's law holds again.",
                3.0,
            );
        }
        "technique" => technique(world, h, &m.id),
        _ => {}
    }
}

fn technique(world: &mut World, h: Entity, kind: &str) {
    let Some(b) = world.get::<Beyond>(h).cloned() else {
        return;
    };
    let Some(t) = b
        .techniques
        .iter()
        .filter(|t| t.kind == kind)
        .max_by_key(|t| t.used)
        .cloned()
    else {
        return;
    };
    let c = records(world)
        .domains
        .get(&b.domain)
        .map_or([1.0, 0.85, 0.5], |d| d.colour);
    let at = at_of(world, h);
    match kind {
        "empty_vault" => vault(world, h, at),
        "unbroken" => glow(
            world,
            at + DVec3::Y * 1.1,
            Glow {
                follow: Some(h),
                lift: 1.1,
                left: 10.0,
                kind: GlowKind::Aura,
            },
            "unbroken",
            SpellRole::Aura,
            1.4,
            [1.0, 0.85, 0.45],
        ),
        _ => {}
    }
    let what = ascension::TECHNIQUES
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("", |(_, w)| *w);
    card(
        world,
        Card {
            kicker: "Signature technique".into(),
            title: t.name.clone(),
            struck: None,
            lines: vec![
                what.to_string(),
                match t.seen {
                    0 => "Nobody saw it.".to_string(),
                    1 => "One witness.".to_string(),
                    n => format!("{n} have seen it now."),
                },
            ],
            colour: c,
        },
    );
    let says: Vec<&str> = if t.used > 1 {
        vec![TECHNIQUE_SAYS[1]]
    } else {
        vec![TECHNIQUE_SAYS[0]]
    };
    react(world, h, &says, &t.name, &format!("technique:{}", t.name));
}

/// The Empty Vault: every container, lock and watcher near marked for thirty seconds.
fn vault(world: &mut World, h: Entity, at: DVec3) {
    let mut marks: Vec<(f64, Entity, f32)> = Vec::new();
    {
        let mut q = world.query::<(
            Entity,
            &Transform,
            Option<&engine_rpg::world::ItemContainer>,
            Option<&engine_rpg::thievery::Lock>,
            Option<&crate::people::Person>,
        )>();
        for (e, t, c, l, p) in q.iter(world) {
            if e == h || (c.is_none() && l.is_none() && p.is_none()) {
                continue;
            }
            let d = t.translation.distance(at);
            if d <= VAULT_M {
                let lift = if p.is_some() { 2.1 } else { 0.6 };
                marks.push((d, e, lift));
            }
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, e, lift) in marks.into_iter().take(VAULT_MARKS) {
        let p = at_of(world, e) + DVec3::Y * f64::from(lift);
        glow(
            world,
            p,
            Glow {
                follow: Some(e),
                lift,
                left: VAULT_S,
                kind: GlowKind::Vault,
            },
            "vault",
            SpellRole::Aura,
            0.35,
            [1.0, 0.82, 0.35],
        );
    }
}

/// The lights follow what they mark and go when their time is up; the quarry's mark and the
/// Sovereignty's field stand while the rules say so (`Update`, real time).
fn lights(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.real_delta_secs())
        .min(0.1);
    let h = hero(world);
    let b = h.and_then(|h| world.get::<Beyond>(h).cloned());
    let domain_colour = b
        .as_ref()
        .and_then(|b| records(world).domains.get(&b.domain).map(|d| d.colour))
        .unwrap_or([1.0, 0.35, 0.2]);
    let quarry = b.as_ref().and_then(|b| b.quarry);
    let field = b.as_ref().and_then(|b| b.sovereignty.clone());
    let all: Vec<(Entity, Glow)> = world
        .query::<(Entity, &Glow)>()
        .iter(world)
        .map(|(e, g)| (e, *g))
        .collect();
    let mut have_quarry = false;
    let mut have_field = false;
    for (e, mut g) in all {
        let keep = match g.kind {
            GlowKind::Quarry => {
                let ok = g.follow.is_some() && g.follow == quarry;
                have_quarry |= ok;
                ok
            }
            GlowKind::Field => {
                have_field |= field.is_some();
                field.is_some()
            }
            _ => {
                g.left -= dt;
                g.left > 0.0
            }
        };
        let follow_at = g
            .follow
            .and_then(|f| world.get::<Transform>(f).map(|t| t.translation));
        if !keep || (g.follow.is_some() && follow_at.is_none()) {
            world.despawn(e);
            continue;
        }
        if let Some(p) = follow_at
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            let want = p + DVec3::Y * f64::from(g.lift);
            if t.translation != want {
                t.translation = want;
            }
        }
        if let Some(mut gg) = world.get_mut::<Glow>(e)
            && gg.left != g.left
        {
            gg.left = g.left;
        }
    }
    if let Some(q) = quarry.filter(|_| !have_quarry)
        && world.get::<Transform>(q).is_some()
    {
        let p = at_of(world, q) + DVec3::Y * 2.3;
        glow(
            world,
            p,
            Glow {
                follow: Some(q),
                lift: 2.3,
                left: f32::INFINITY,
                kind: GlowKind::Quarry,
            },
            "hunt",
            SpellRole::Aura,
            0.45,
            [1.0, 0.3, 0.18],
        );
    }
    if let Some(s) = field.filter(|_| !have_field) {
        glow(
            world,
            DVec3::from_array(s.at),
            Glow {
                follow: None,
                lift: 0.0,
                left: f32::INFINITY,
                kind: GlowKind::Field,
            },
            "sovereignty",
            SpellRole::Field,
            (s.radius / 2.0).min(30.0),
            domain_colour,
        );
    }
}

// --- The card ------------------------------------------------------------------------------

/// Shows the next card and puts each away after [`CARD_S`] or Enter (`Update`, real time).
fn cards(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.real_delta_secs())
        .min(0.1);
    let enter = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::Enter));
    // One card at a time: wait while a title's revelation is up.
    let title_up = world
        .get_resource::<crate::titles::Reveals>()
        .is_some_and(|r| r.showing());
    // A card over a sheet (a bench, a table) would cross its rows: it waits until it closes.
    let sheet = screens::sheet_open(world);
    // Nor in a fight (the middle of the picture is the fight's).
    let fight = crate::rest::fight_on(world);
    let Some(mut c) = world.get_resource_mut::<Cards>() else {
        return;
    };
    // A sheet opened over a card: the card steps aside and comes back when it closes.
    if (sheet || fight)
        && let Some((card, _)) = c.showing.take()
    {
        c.queue.push_front(card);
        if let Some(s) = screens::find_screen(world, CARD) {
            screens::close_screen(world, s, false);
        }
        return;
    }
    let closing = match c.showing.as_mut() {
        Some((_, left)) => {
            *left -= dt;
            if *left > 0.0 && !enter {
                return;
            }
            c.showing = None;
            true
        }
        None => false,
    };
    let next = if title_up || sheet || fight {
        None
    } else {
        c.queue.pop_front()
    };
    let any = next.is_some();
    if let Some(n) = next {
        c.showing = Some((n, CARD_S));
    }
    if closing && let Some(s) = screens::find_screen(world, CARD) {
        screens::close_screen(world, s, false);
    }
    if any
        && world.contains_resource::<ScreenRegistry>()
        && let Err(err) = screens::show(world, CARD, &json!({}))
    {
        tracing::warn!("beyond: {err}");
    }
}

/// No cards (a tour's picture of something else).
pub fn quiet(world: &mut World) {
    world.insert_resource(Cards::default());
    if let Some(s) = screens::find_screen(world, CARD) {
        screens::close_screen(world, s, false);
    }
}

fn card_content(world: &World) -> El {
    let showing = world
        .get_resource::<Cards>()
        .and_then(|c| c.showing.as_ref().map(|(c, _)| c.clone()));
    let Some(c) = showing else {
        return El::new();
    };
    let colour = to_colour(c.colour);
    blocks::moment(&Moment {
        kicker: &c.kicker,
        name: &c.title,
        struck: c
            .struck
            .as_ref()
            .map(|(was, now)| (was.as_str(), now.as_str(), colour)),
        lines: &c.lines,
        ..Default::default()
    })
}

fn build_card(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let c = card_content(world);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: CARD.into(),
            modal: false,
            layer: 26,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(c),
    )?;
    sp.root.ok_or_else(|| "the card is empty".into())
}

// --- The Beyond screen ---------------------------------------------------------------------

fn plate(title: &str, width: f32) -> El {
    meridian::plate()
        .class("col")
        .with_style(move |s| s.width(width).padding([18.0, 26.0]).gap(6.0))
        .child(
            El::new()
                .class("row")
                .with_style(|s| {
                    s.gap(10.0)
                        .align_items(Align::Center)
                        .margin([0.0, 0.0, 4.0, 0.0])
                })
                .child(blocks::mark(2, 14.0))
                .child(
                    El::text(title.to_uppercase())
                        .text_style(|t| t.nowrap().caps(0.28).shadow())
                        .with_style(|s| {
                            s.font_size(15.0)
                                .font_family(BOOK_FONT)
                                .color(gilt::gold_light())
                        })
                        .pick_ignore(),
                ),
        )
}

/// What ails the body (`engine_rpg::afflictions`), when anything does: each sickness shown
/// with its symptoms and cures, the blood's stage, corruption's.
fn body_plate(world: &World, h: Entity) -> Option<El> {
    let a = world.get::<Afflicted>(h)?;
    let r = records(world);
    let shown: Vec<_> = a.held.iter().filter(|x| x.shown).collect();
    if shown.is_empty() && a.stage == 0 {
        return None;
    }
    let mut p = plate("What ails you", 1144.0);
    for x in shown {
        let Some(d) = r.afflictions.get(&x.id) else {
            continue;
        };
        let stage = d.stages.get(x.stage).map(|s| format!(" ({})", s.name));
        let cures: Vec<String> = d
            .cures
            .iter()
            .map(|c| r.items.get(c).map_or(c.clone(), |i| i.name.clone()))
            .collect();
        let cure = match (cures.is_empty(), d.healer_chits > 0 && !d.is_blood()) {
            (false, true) => format!("{}, or a healer", cures.join(" or ")),
            (false, false) => cures.join(" or "),
            (true, true) => "a healer".to_string(),
            (true, false) => "more than a healer".to_string(),
        };
        p = p.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Center))
                .child(line(
                    format!("{}{}", d.name, stage.unwrap_or_default()),
                    19.0,
                    to_colour(d.colour),
                ))
                .child(small(d.symptoms.clone(), 14.0, Colors::text()))
                .child(small(format!("Cure: {cure}"), 13.0, Colors::text_faint())),
        );
    }
    if let Some(s) = r.corruption.values().find(|s| s.stage == a.stage) {
        p = p.child(meridian::divider(1080.0)).child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Center))
                .child(line(format!("Corruption: {}", s.name), 19.0, Colors::bad()))
                .child(small(s.shows.clone(), 14.0, Colors::text()))
                .child(small(s.world.clone(), 13.0, Colors::text_faint())),
        );
    }
    Some(p)
}

fn screen_content(world: &mut World) -> El {
    let Some(h) = hero(world) else {
        return El::new();
    };
    let body = body_plate(world, h);
    let (level, being) = world
        .get::<Progress>(h)
        .map_or((1, Being::Human), |p| (p.level, p.being));
    let b = world.get::<Beyond>(h).cloned().unwrap_or_default();
    let r = records(world);
    let state = match being {
        Being::Human => format!("Human, level {level} of {}", ascension::AWAKEN_AT),
        Being::Awakened => format!("Awakened, level {level} of {}", ascension::ASCEND_AT),
        Being::Ascendant => format!("Ascendant, level {level} of 100"),
    };
    let mut road_plate = plate("Awakening", 560.0);
    match r.roads.get(&b.road) {
        Some(road) if being != Being::Human => {
            road_plate = road_plate
                .child(display(
                    road.gift.clone(),
                    30.0,
                    to_colour(road.colour).lerp(Color::WHITE, 0.35),
                ))
                .child(small(
                    format!("By {}", lower_first(&road.name)),
                    15.0,
                    Colors::text_dim(),
                ))
                .child(small(road.gift_text.clone(), 16.0, Colors::text()))
                .child(meridian::divider(500.0))
                .child(line(
                    format!("The price: {}", road.price),
                    17.0,
                    Colors::bad(),
                ))
                .child(small(road.price_text.clone(), 15.0, Colors::text_dim()));
        }
        _ => {
            road_plate = road_plate.child(small(
                format!(
                    "At level {} the human limit: a major quest and something rare can break \
                     it. The roads the world knows:",
                    ascension::AWAKEN_AT
                ),
                15.0,
                Colors::text_dim(),
            ));
            for road in r.roads.values() {
                road_plate = road_plate.child(small(
                    format!("{}: {}", road.name, lower_first(&road.catalyst)),
                    14.0,
                    Colors::text_faint(),
                ));
            }
        }
    }
    let mut domain_plate = plate("Ascension", 560.0);
    match r.domains.get(&b.domain) {
        Some(d) if being == Being::Ascendant => {
            let late = level >= ascension::LATE_AT;
            domain_plate = domain_plate
                .child(display(
                    d.name.clone(),
                    30.0,
                    to_colour(d.colour).lerp(Color::WHITE, 0.35),
                ))
                .child(small(
                    format!("Claimed as a {}", b.claim),
                    15.0,
                    Colors::text_dim(),
                ))
                .child(line(format!("Now: {}", d.early), 16.0, Colors::text()))
                .child(line(
                    format!(
                        "{}: {}",
                        if late {
                            "Now too".to_string()
                        } else {
                            format!("From level {}", ascension::LATE_AT)
                        },
                        d.late
                    ),
                    16.0,
                    if late {
                        Colors::text()
                    } else {
                        Colors::text_faint()
                    },
                ))
                .child(meridian::divider(500.0))
                .child(small(
                    match &b.sovereignty {
                        Some(_) => format!("Your Sovereignty holds until dawn: {}", d.sovereignty),
                        None => format!(
                            "Sovereignty (level {}): {}",
                            ascension::SOVEREIGN_AT,
                            d.sovereignty
                        ),
                    },
                    15.0,
                    if b.sovereignty.is_some() {
                        Colors::accent_light()
                    } else {
                        Colors::text_dim()
                    },
                ));
        }
        _ => {
            domain_plate = domain_plate.child(small(
                format!(
                    "At level {} the Awakened limit: claim something of your own, and the world \
                     must recognise it. What grows from how you play:",
                    ascension::ASCEND_AT
                ),
                15.0,
                Colors::text_dim(),
            ));
            for d in r.domains.values() {
                domain_plate = domain_plate.child(small(
                    format!("{} ({}): {}", d.name, d.path, lower_first(&d.early)),
                    14.0,
                    Colors::text_faint(),
                ));
            }
        }
    }
    let mut tech = plate("Signature techniques", 1144.0);
    if b.techniques.is_empty() {
        tech = tech.child(small(
            "Named moves of your own, built from your skills and your domain; the world \
             recognises them, and people who have seen them know you by them.",
            15.0,
            Colors::text_faint(),
        ));
    }
    for t in &b.techniques {
        let what = ascension::TECHNIQUES
            .iter()
            .find(|(k, _)| *k == t.kind)
            .map_or("", |(_, w)| *w);
        tech = tech.child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(16.0).align_items(Align::Center))
                .child(line(t.name.clone(), 19.0, Colors::accent_light()))
                .child(small(what.to_string(), 14.0, Colors::text()))
                .child(small(
                    format!("used {}, seen by {}", t.used, t.seen),
                    13.0,
                    Colors::text_faint(),
                )),
        );
    }
    let resist = (b.bonus("resist_all") * 100.0).round();
    let resist_line = if resist > 0.0 {
        format!("Fire, cold and magic: {resist}% less")
    } else {
        "Everything you can do still has a believable explanation.".into()
    };
    let header = El::new()
        .class("col")
        .with_style(|s| s.gap(2.0).align_items(Align::Center))
        .child(blocks::crest(
            "Past the human limit",
            "Beyond",
            54.0,
            &state,
        ))
        .child(
            El::text(resist_line)
                .text_style(|t| t.italic().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(16.0)
                        .font_family(BOOK_FONT)
                        .color(gilt::tan().with_alpha(0.8))
                })
                .pick_ignore(),
        );
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .justify(Justify::Center)
                .align_items(Align::Center)
                .gap(18.0)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.8)))
        .child(header)
        .child(
            El::new()
                .class("row")
                .with_style(|s| s.gap(24.0).align_items(Align::Start))
                .child(road_plate)
                .child(domain_plate),
        )
        .child(tech)
        .children(body)
        .child(widgets::key_hint("U", "", "Close"))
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
    sp.root.ok_or_else(|| "the Beyond screen is empty".into())
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn register(app: &mut App) {
    if let Some(mut r) = app.world.get_resource_mut::<ScreenRegistry>() {
        r.add(
            SCREEN,
            "Beyond the limit (U): the Awakening's road, gift and price; the Ascension's domain, \
             early and late; the Sovereignty; the signature techniques (engine_rpg::ascension).",
            "{}",
            build_screen,
        );
        r.add(
            CARD,
            "A moment past a limit: a breakthrough (the old number struck through), an \
             Awakening, an Ascension, a Sovereignty, a technique; a few seconds.",
            "{}",
            build_card,
        );
    }
    app.init_resource::<Cards>();
    app.add_systems(Update, (breakthroughs, moments, cards, lights).chain());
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
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    /// A breakthrough slows the world and shows the old number struck through; the people
    /// about say so.
    #[test]
    fn a_breakthrough_slows_the_world_strikes_the_old_limit_and_people_react() {
        let (mut app, h) = app();
        app.world.spawn((
            Name::new("Garr Holm"),
            crate::people::Person { id: "garr".into() },
            Transform::from_translation(DVec3::new(3.0, 0.0, 0.0)),
        ));
        let r = call_api(
            &mut app.world,
            "rpg.breakthrough",
            json!({"skill": "lockcraft", "what": "robbed a master locksmith", "points": 5}),
        )
        .unwrap();
        assert_eq!(r["ok"], true, "{r}");
        app.update();
        app.update();
        let shown = app
            .world
            .resource::<Cards>()
            .showing
            .as_ref()
            .map(|(c, _)| c.clone())
            .expect("a card");
        assert_eq!(shown.kicker, "Breakthrough");
        let (was, now) = shown.struck.clone().unwrap();
        assert_eq!(now.parse::<u32>().unwrap(), was.parse::<u32>().unwrap() + 5);
        assert!(shown.lines[0].starts_with("Robbed"));
        assert!(
            app.world
                .resource::<TimeDilation>()
                .requests()
                .iter()
                .any(|r| r.key == "breakthrough")
        );
        let said = {
            let m = app.world.resource::<Messages<SpokenLine>>();
            m.get_cursor().read(m).any(|l| l.to == Some(h))
        };
        assert!(said, "Garr says so");
        let _ = card_content(&app.world);
    }

    /// Awakened by the return, Ascended to Trespass: the cards, the light round the body, a
    /// Sovereignty's field until dawn, and the Beyond screen builds.
    #[test]
    fn awakening_ascension_and_a_sovereignty_are_shown() {
        let (mut app, h) = app();
        app.world.get_mut::<Progress>(h).unwrap().level = 96;
        let r = call_api(
            &mut app.world,
            "rpg.awaken",
            json!({"road": "the_return", "force": true}),
        )
        .unwrap();
        assert_eq!(r["ok"], true, "{r}");
        app.update();
        app.update();
        assert_eq!(
            app.world
                .resource::<Cards>()
                .showing
                .as_ref()
                .unwrap()
                .0
                .kicker,
            "Awakened"
        );
        let auras = app
            .world
            .query::<&Glow>()
            .iter(&app.world)
            .filter(|g| g.kind == GlowKind::Aura && g.follow == Some(h))
            .count();
        assert_eq!(auras, 1);
        call_api(
            &mut app.world,
            "rpg.ascend",
            json!({"domain": "trespass", "claim": "legend"}),
        )
        .unwrap();
        let r = call_api(&mut app.world, "rpg.sovereignty", json!({})).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        app.update();
        app.update();
        let fields = app
            .world
            .query::<(&Glow, &SpellLook)>()
            .iter(&app.world)
            .filter(|(g, l)| g.kind == GlowKind::Field && l.role == SpellRole::Field)
            .count();
        assert_eq!(fields, 1);
        let queued: Vec<String> = app
            .world
            .resource::<Cards>()
            .queue
            .iter()
            .map(|c| c.kicker.clone())
            .collect();
        assert!(queued.contains(&"Ascendant".to_string()), "{queued:?}");
        assert!(queued.contains(&"Sovereignty".to_string()), "{queued:?}");
        let _ = screen_content(&mut app.world);
    }
}
