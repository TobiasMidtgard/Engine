//! What ails the hero, shown (the rules are `engine_rpg::afflictions`): a card when a sickness
//! shows, a fever turns to the blood, thirst grows, the beast comes or corruption deepens; the
//! face changing with it (pallor, red in the eyes, a wide dark pupil, sweat, a wolf's yellow
//! iris), the cough and what people say about it, the sun smoking on a vampire's skin, the
//! beast's red light and the barks of people running from it; the bite at night (Z, a vampire
//! by someone) and the change at will (X, a werebeast); and magic's corruption mirrored onto the
//! body so the rules can stage it.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::character::Appearance;
use engine::world::magic::{SpellCue, SpellLook, SpellRole};
use engine::world::{LineKind, SpokenLine};
use engine_rpg::RpgRecords;
use engine_rpg::afflictions::{self, Afflicted, AfflictionMoment};
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::beyond::{Card, card};
use crate::flow::hero;
use crate::people::Person;

/// The hero coughs about this often while a lung or a fever is on them, real s.
pub const COUGH_S: f32 = 22.0;
/// People this near remark on how the hero looks, m; once a game day each kind of remark.
pub const REMARK_M: f64 = 7.0;
/// People this near cry out at the beast, m.
pub const CRY_M: f64 = 18.0;

/// What people say (STAND-IN until the story's), by what they see.
const COUGH_SAYS: [&str; 2] = [
    "That cough's rot lung, or I'm a goat. Una Vell in the West End can shift it.",
    "You want to see the healer about that chest.",
];
const PALE_SAYS: [&str; 2] = [
    "You're white as milk, friend. Are you well?",
    "Cold hands. Colder eyes. Keep walking.",
];
const HOLLOW_SAYS: [&str; 2] = ["Keep away from me.", "Something's wrong with your shadow."];
const BEAST_SAYS: [&str; 3] = [
    "Werebeast! Run!",
    "Get inside! Bar the door!",
    "Gods, the moon!",
];

/// The face the hero was made with, under what ails them (saved, so a reload keeps both).
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseLook {
    pub skin_redness: f32,
    pub eye_redness: f32,
    pub pupil: f32,
    pub limbal: f32,
    pub lipochrome: f32,
    pub wet: f32,
}

impl BaseLook {
    fn of(a: &Appearance) -> Self {
        Self {
            skin_redness: a.skin.redness,
            eye_redness: a.eyes.redness,
            pupil: a.eyes.pupil,
            limbal: a.eyes.limbal_ring,
            lipochrome: a.eyes.lipochrome,
            wet: a.wear.wet,
        }
    }

    /// The face with `look` laid over it.
    fn with(&self, look: &std::collections::BTreeMap<String, f32>, a: &mut Appearance) {
        let get = |k: &str| look.get(k).copied().unwrap_or(0.0);
        a.skin.redness = (self.skin_redness + get("skin_redness")).clamp(0.0, 1.0);
        a.eyes.redness = (self.eye_redness + get("eye_redness")).clamp(0.0, 1.0);
        a.eyes.pupil = (self.pupil + get("pupil")).clamp(0.0, 1.0);
        a.eyes.limbal_ring = (self.limbal + get("limbal")).clamp(0.0, 1.0);
        a.eyes.lipochrome = (self.lipochrome + get("lipochrome")).clamp(0.0, 1.0);
        a.wear.wet = (self.wet + get("sweat") * 0.6).clamp(0.0, 1.0);
    }
}

/// The beast's light round the hero.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BeastLight;

/// Remarks already made today: (kind, game day).
#[derive(Resource, Debug, Default)]
pub struct Remarks {
    pub said: Vec<(&'static str, u64)>,
    pub cough_s: f32,
}

fn records(world: &World) -> &RpgRecords {
    world.resource::<RpgRecords>()
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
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

fn call(world: &mut World, name: &str, args: serde_json::Value) -> serde_json::Value {
    engine::core::registry::call_api(world, name, args).unwrap_or_else(|e| json!({"why": e}))
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::screens::ScreenRegistry>() {
        toast::notify(world, kind, "heart", title, text, 4.5);
    }
}

/// The nearest people to `who` within `reach`, nearest first, with their names.
fn people_near(world: &mut World, who: Entity, reach: f64) -> Vec<(Entity, String, f64)> {
    let at = at_of(world, who);
    let mut q = world.query::<(Entity, &Person, &Transform, Option<&Name>)>();
    let mut near: Vec<(Entity, String, f64)> = q
        .iter(world)
        .filter_map(|(p, _, t, n)| {
            let d = t.translation.distance(at);
            (d <= reach && p != who).then(|| {
                (
                    p,
                    n.map_or("Someone".to_string(), |n| n.as_str().to_string()),
                    d,
                )
            })
        })
        .collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    near
}

fn bark(world: &mut World, speaker: Entity, name: &str, to: Entity, text: &str, key: &str) {
    world.write_message(SpokenLine {
        line_id: format!("ails:{key}"),
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(speaker, name.to_string(), text.to_string())
    });
}

// --- The moments --------------------------------------------------------------------------

/// The hero's moments, shown (`Update`).
fn moments(world: &mut World, mut seen: Local<MessageCursor<AfflictionMoment>>) {
    let evs: Vec<AfflictionMoment> = match world.get_resource::<Messages<AfflictionMoment>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for m in evs.into_iter().filter(|m| m.who == h) {
        show(world, h, &m);
    }
}

fn cures_line(world: &World, d: &afflictions::AfflictionDef) -> String {
    let names: Vec<String> = d
        .cures
        .iter()
        .map(|c| {
            records(world)
                .items
                .get(c)
                .map_or(c.clone(), |i| i.name.clone())
        })
        .collect();
    match (names.is_empty(), d.healer_chits > 0 && !d.is_blood()) {
        (false, true) => format!(
            "Cured by {}, or a healer ({} chits).",
            names.join(" or "),
            d.healer_chits
        ),
        (false, false) => format!("Cured by {}.", names.join(" or ")),
        (true, true) => format!("A healer can cure it ({} chits).", d.healer_chits),
        (true, false) => "No healer's hands will cure this.".into(),
    }
}

fn show(world: &mut World, h: Entity, m: &AfflictionMoment) {
    let d = records(world).afflictions.get(&m.id).cloned();
    let head = at_of(world, h) + DVec3::Y * 1.65;
    match m.what.as_str() {
        "shows" => {
            let Some(d) = d else { return };
            let kicker = match d.class.as_str() {
                "poison" => "Venom",
                "affliction" => "The blood",
                _ => "Sickness",
            };
            let mut lines = vec![d.symptoms.clone()];
            if !d.becomes.is_empty() {
                let into = records(world)
                    .afflictions
                    .get(&d.becomes)
                    .map_or(d.becomes.clone(), |b| b.name.clone());
                lines.push(format!(
                    "In {} days it becomes {into}, unless it is cured.",
                    d.lasts_days
                ));
            }
            lines.push(cures_line(world, &d));
            card(
                world,
                Card {
                    kicker: kicker.into(),
                    title: d.name.clone(),
                    struck: None,
                    lines,
                    colour: d.colour,
                },
            );
            burst(world, head, "rot", 0.35, d.colour);
        }
        "turned" => {
            let Some(d) = d else { return };
            card(
                world,
                Card {
                    kicker: "The blood".into(),
                    title: d.name.clone(),
                    struck: None,
                    lines: vec![d.does.clone(), d.needs.clone()],
                    colour: d.colour,
                },
            );
            burst(world, head, "blood", 0.8, d.colour);
        }
        "cured" | "recovered" => {
            let name = d.map_or(m.id.clone(), |d| d.name);
            let text = if m.what == "cured" {
                "Cured."
            } else {
                "It has passed."
            };
            note(world, ToastKind::Good, &name, text);
            burst(world, head, "light", 0.4, [0.75, 1.0, 0.8]);
        }
        "venom_ends" => note(
            world,
            ToastKind::Good,
            "Venom",
            "The venom has run its course.",
        ),
        "thirst" => {
            let Some(d) = d else { return };
            let stage = world
                .get::<Afflicted>(h)
                .and_then(|a| a.showing("vampirism").map(|x| x.stage))
                .unwrap_or(0);
            let Some(s) = d.stages.get(stage) else { return };
            let was = d
                .stages
                .get(stage.saturating_sub(1))
                .map(|s| s.name.clone());
            card(
                world,
                Card {
                    kicker: "Thirst".into(),
                    title: s.name.clone(),
                    struck: was.map(|w| (w, s.name.clone())),
                    lines: vec![s.text.clone()],
                    colour: d.colour,
                },
            );
        }
        "sunburn" => {
            burst(world, head, "fire", 0.3, [1.0, 0.55, 0.2]);
            burst(
                world,
                head - DVec3::Y * 0.5,
                "smoke",
                0.4,
                [0.5, 0.48, 0.45],
            );
        }
        "fed" => {
            burst(
                world,
                head - DVec3::Y * 0.1,
                "blood",
                0.5,
                [0.7, 0.04, 0.08],
            );
            note(
                world,
                ToastKind::Warn,
                "Fed",
                "The thirst is gone, for a night.",
            );
        }
        "change" => {
            let forced = world.get::<Afflicted>(h).is_some_and(|a| a.forced);
            let colour = d.as_ref().map_or([0.95, 0.4, 0.1], |d| d.colour);
            card(
                world,
                Card {
                    kicker: "The change".into(),
                    title: "The beast".into(),
                    struck: None,
                    lines: vec![
                        if forced {
                            "The full moon forces it, until dawn.".into()
                        } else {
                            "Taken at will. X lets it go.".into()
                        },
                        "No spells, no tools; far stronger, and mending as you fight.".into(),
                    ],
                    colour,
                },
            );
            burst(world, head - DVec3::Y * 0.6, "fire", 1.6, colour);
            if let Some(mut d) = world.get_resource_mut::<TimeDilation>() {
                d.pulse("the_change", 0.3, 1.2);
            }
            cry_out(world, h);
        }
        "change_end" => note(
            world,
            ToastKind::Info,
            "The change",
            "You are yourself again.",
        ),
        "corruption" => {
            let stage = records(world)
                .corruption
                .values()
                .find(|s| s.id == m.id)
                .cloned();
            match stage {
                Some(s) => card(
                    world,
                    Card {
                        kicker: "Corruption".into(),
                        title: s.name.clone(),
                        struck: None,
                        lines: vec![s.shows.clone(), s.world.clone()],
                        colour: [0.55, 0.2, 0.75],
                    },
                ),
                None => note(
                    world,
                    ToastKind::Good,
                    "Corruption",
                    "It has washed out of you.",
                ),
            }
        }
        _ => {}
    }
}

/// People near the beast cry out (and the rules frighten them).
fn cry_out(world: &mut World, h: Entity) {
    for (k, (p, name, _)) in people_near(world, h, CRY_M).into_iter().take(3).enumerate() {
        bark(
            world,
            p,
            &name,
            h,
            BEAST_SAYS[k % BEAST_SAYS.len()],
            &format!("beast:{k}"),
        );
    }
}

// --- The face, the cough, the remarks -----------------------------------------------------

/// The hero's face under what ails them (`Update`, after the rules' keep).
fn faces(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let look = world
        .get::<Afflicted>(h)
        .map(|a| a.look.clone())
        .unwrap_or_default();
    let base = world.get::<BaseLook>(h).copied();
    let Some(app) = world.get::<Appearance>(h).cloned() else {
        return;
    };
    if look.is_empty() {
        if let Some(b) = base {
            let mut a = app.clone();
            b.with(&look, &mut a);
            if a != app {
                world.entity_mut(h).insert(a);
            }
            world.entity_mut(h).remove::<BaseLook>();
        }
        return;
    }
    let b = base.unwrap_or_else(|| BaseLook::of(&app));
    if base.is_none() {
        world.entity_mut(h).insert(b);
    }
    let mut a = app.clone();
    b.with(&look, &mut a);
    if a != app {
        world.entity_mut(h).insert(a);
    }
}

/// The cough, what people say about how the hero looks, the beast's light (`Update`).
fn signs(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.real_delta_secs())
        .min(0.1);
    let Some(h) = hero(world) else { return };
    let Some(a) = world.get::<Afflicted>(h).cloned() else {
        clear_light(world);
        return;
    };
    let now = engine_rpg::reputation::game_hours(world);
    let day = world
        .get_resource::<engine::world::GameClock>()
        .map_or(0, |c| c.day());
    let coughs = ["rot_lung", "grey_fever"]
        .iter()
        .any(|id| a.showing(id).is_some());
    let pale = a.showing("vampirism").is_some_and(|v| v.stage >= 2);
    let hollow = a.has("people_flee");
    let mut remarks = world.remove_resource::<Remarks>().unwrap_or_default();
    remarks.said.retain(|(_, d)| *d == day);
    if coughs {
        remarks.cough_s -= dt;
        if remarks.cough_s <= 0.0 {
            remarks.cough_s = COUGH_S;
            let name = world
                .get::<Name>(h)
                .map_or("You".to_string(), |n| n.as_str().to_string());
            world.write_message(SpokenLine {
                line_id: "ails:cough".into(),
                kind: LineKind::Bark,
                ..SpokenLine::new(h, name, "*coughs*".to_string())
            });
        }
    }
    let remark = if hollow {
        Some(("hollow", &HOLLOW_SAYS[..]))
    } else if pale {
        Some(("pale", &PALE_SAYS[..]))
    } else if coughs {
        Some(("cough", &COUGH_SAYS[..]))
    } else {
        None
    };
    if let Some((kind, says)) = remark
        && !remarks.said.iter().any(|(k, _)| *k == kind)
        && let Some((p, name, _)) = people_near(world, h, REMARK_M).into_iter().next()
    {
        let text = says[(day as usize) % says.len()];
        bark(world, p, &name, h, text, kind);
        remarks.said.push((kind, day));
    }
    world.insert_resource(remarks);
    // The beast's light, while changed.
    let changed = a.changed(now);
    let have = {
        let mut q = world.query_filtered::<Entity, With<BeastLight>>();
        q.iter(world).next()
    };
    match (changed, have) {
        (true, None) => {
            let colour = records(world)
                .afflictions
                .get("lycanthropy")
                .map_or([0.95, 0.4, 0.1], |d| d.colour);
            world.spawn((
                Name::new("Light: the beast"),
                Transform::from_translation(at_of(world, h) + DVec3::Y),
                SpellLook {
                    look: "fire".into(),
                    role: SpellRole::Aura,
                    scale: 0.9,
                    color: colour,
                    power_j: 3000.0,
                },
                BeastLight,
            ));
        }
        (true, Some(l)) => {
            let want = at_of(world, h) + DVec3::Y;
            if let Some(mut t) = world.get_mut::<Transform>(l)
                && t.translation != want
            {
                t.translation = want;
            }
        }
        (false, Some(_)) => clear_light(world),
        (false, None) => {}
    }
}

fn clear_light(world: &mut World) {
    let lights: Vec<Entity> = world
        .query_filtered::<Entity, With<BeastLight>>()
        .iter(world)
        .collect();
    for l in lights {
        world.despawn(l);
    }
}

/// Magic's corruption onto the body, for the rules to stage (`Update`, when it changes).
fn mirror_corruption(world: &mut World, mut last: Local<Option<f32>>) {
    let Some(h) = hero(world) else { return };
    let Some(c) = world
        .get::<engine_magic::MagicCaster>(h)
        .map(|m| m.corruption)
    else {
        return;
    };
    if *last == Some(c) {
        return;
    }
    *last = Some(c);
    match world.get_mut::<Afflicted>(h) {
        Some(mut a) => {
            if a.corruption != c {
                a.corruption = c;
            }
        }
        None if c > 0.0 => {
            world.entity_mut(h).insert(Afflicted {
                corruption: c,
                ..Default::default()
            });
        }
        None => {}
    }
}

/// Z: a vampire bites whoever is nearest, at night; X: a werebeast takes the change, or lets
/// it go (`Update`).
fn keys(world: &mut World) {
    if world.get_resource::<crate::Phase>() != Some(&crate::Phase::Play) {
        return;
    }
    let (bite, change) = world
        .get_resource::<ButtonInput<KeyCode>>()
        .map_or((false, false), |k| {
            (k.just_pressed(KeyCode::Z), k.just_pressed(KeyCode::X))
        });
    if !bite && !change {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(a) = world.get::<Afflicted>(h).cloned() else {
        return;
    };
    if bite
        && a.showing("vampirism").is_some()
        && let Some((p, _, _)) = people_near(world, h, afflictions::FEED_M)
            .into_iter()
            .next()
    {
        let r = call(world, "rpg.feed", json!({"target": p.to_bits()}));
        if r["ok"] != true
            && let Some(why) = r["why"].as_str()
        {
            note(world, ToastKind::Info, "Thirst", why);
        }
    }
    if change && a.showing("lycanthropy").is_some() {
        let now = engine_rpg::reputation::game_hours(world);
        let args = if a.changed(now) {
            json!({"end": true})
        } else {
            json!({})
        };
        let r = call(world, "rpg.change", args);
        if r["ok"] != true
            && let Some(why) = r["why"].as_str()
        {
            note(world, ToastKind::Info, "The beast", why);
        }
    }
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.register_component::<BaseLook>(
        "The face the hero was made with, under what ails them (pallor, eyes, sweat).",
    )
    .save_component::<BaseLook>();
    app.init_resource::<Remarks>();
    app.add_systems(
        Update,
        (mirror_corruption, keys, moments, faces, signs)
            .chain()
            .after(afflictions::keep),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beyond::Cards;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;

    /// Every line spoken, kept past the message double buffer.
    #[derive(Resource, Default)]
    struct Heard(Vec<SpokenLine>);

    fn hear(mut lines: MessageReader<SpokenLine>, mut heard: ResMut<Heard>) {
        heard.0.extend(lines.read().cloned());
    }

    fn app(hour: f64) -> (App, Entity) {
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
            .insert_resource(engine::world::GameClock::at(1, hour));
        crate::beyond::register(&mut app);
        register(&mut app);
        app.world.init_resource::<Heard>();
        app.add_systems(Last, hear);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Appearance::default(),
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

    fn shown(app: &App) -> Card {
        app.world
            .resource::<Cards>()
            .showing
            .as_ref()
            .map(|(c, _)| c.clone())
            .expect("a card")
    }

    /// Rot lung shows: its card with the cure, the face paler and sweating, and the face given
    /// back when it is cured.
    #[test]
    fn a_sickness_shows_on_a_card_and_on_the_face_and_leaves_with_the_cure() {
        let (mut app, h) = app(12.0);
        let before = app.world.get::<Appearance>(h).unwrap().clone();
        call_api(
            &mut app.world,
            "rpg.afflict",
            json!({"id": "rot_lung", "at_once": true}),
        )
        .unwrap();
        app.update_n(3);
        let c = shown(&app);
        assert_eq!(
            (c.kicker.as_str(), c.title.as_str()),
            ("Sickness", "Rot lung")
        );
        assert!(
            c.lines.iter().any(|l| l.contains("Clean-blood tonic")),
            "{c:?}"
        );
        let sick = app.world.get::<Appearance>(h).unwrap().clone();
        assert!(sick.skin.redness < before.skin.redness - 0.05, "paler");
        assert!(sick.eyes.redness > before.eyes.redness + 0.1, "red-eyed");
        assert!(sick.wear.wet > before.wear.wet, "sweating");
        assert!(app.world.get::<BaseLook>(h).is_some());
        call_api(
            &mut app.world,
            "rpg.cure",
            json!({"id": "rot_lung", "force": true}),
        )
        .unwrap();
        app.update_n(3);
        assert_eq!(app.world.get::<Appearance>(h).unwrap(), &before);
        assert!(app.world.get::<BaseLook>(h).is_none());
    }

    /// The full moon at night: the change's card, the beast's light, people crying out; cured,
    /// the light goes.
    #[test]
    fn the_full_moon_brings_the_beast_its_light_and_cries() {
        let (mut app, h) = app(22.0);
        app.world.spawn((
            Name::new("Garr Holm"),
            Person { id: "garr".into() },
            engine_rpg::Vitals::default(),
            Transform::from_translation(DVec3::new(6.0, 0.0, 0.0)),
        ));
        app.world
            .entity_mut(h)
            .insert(engine_rpg::survival::Surroundings {
                moon: 0.5,
                ..Default::default()
            });
        call_api(
            &mut app.world,
            "rpg.afflict",
            json!({"id": "lycanthropy", "at_once": true}),
        )
        .unwrap();
        app.update_n(3);
        // Lycanthropy's own card first, then the change's.
        let cards = app.world.resource::<Cards>();
        let kickers: Vec<&str> = cards
            .showing
            .iter()
            .map(|(c, _)| c.kicker.as_str())
            .chain(cards.queue.iter().map(|c| c.kicker.as_str()))
            .collect();
        assert_eq!(kickers, vec!["The blood", "The change"]);
        let lights = app
            .world
            .query_filtered::<Entity, With<BeastLight>>()
            .iter(&app.world)
            .count();
        assert_eq!(lights, 1);
        let cried = app
            .world
            .resource::<Heard>()
            .0
            .iter()
            .any(|l| l.to == Some(h) && BEAST_SAYS.contains(&l.text.as_str()));
        assert!(cried, "Garr cries out");
        call_api(
            &mut app.world,
            "rpg.cure",
            json!({"id": "lycanthropy", "force": true}),
        )
        .unwrap();
        app.update_n(3);
        let lights = app
            .world
            .query_filtered::<Entity, With<BeastLight>>()
            .iter(&app.world)
            .count();
        assert_eq!(lights, 0);
    }
}
