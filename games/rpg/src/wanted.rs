//! Wanted (the wiki's Crime, "How a crime is noticed": "Witnesses describe what they saw: your
//! clothes, your weapon, your height, your voice. Change your clothes and wear a hood and a
//! description stops fitting."; Travel, "On the road": "a board of notices ... wanted posters
//! (sometimes yours)").
//!
//! * **Described.** A witness to a crime of the hero's (the NPC module's `witnessed`) says what
//!   they saw ([`Likeness`]): the coat by its colour and cut ("a dark blue coat", "a brown coat
//!   under a green tabard"), a hood or a helmet, what was carried in the hand, tall or short.
//!   It is noted against the region the story's law charged the crime to ([`Likenesses`], kept
//!   in saves); the latest stands.
//! * **The poster.** While the region's bounty stands (the story's `story.law`), a wanted poster
//!   hangs on every notice board ([`crate::notices`], sort `wanted`): "A tall stranger in a dark
//!   blue coat, hooded, with a hatchet. Wanted for theft in the Valley, by the word of Lark
//!   Marsh." with the bounty as its reward. Settled, faded or pardoned, it comes down, and the
//!   likeness with it.
//! * **Known by it.** One of the watch who doesn't know the hero yet (the NPC module's word has
//!   it from the law only for the guards of the place of the crime), awake, seeing them within
//!   [`FIT_M`] for [`FIT_S`] while they fit a poster ([`fits`]: the same coat, the same hood or
//!   none, the same weapon if one was seen), knows them by it: "A dark blue coat. You'll do.
//!   Hold there!" The game then says `wanted` for that guard's post (the NPC module's guard
//!   stops them as for a fresh crime) and story event `described` (actor the guard, target the
//!   hero, item the region). In another coat, or hooded where they were seen bareheaded (or the
//!   hood off), the poster's words pass them by.
//! * **Fitting, said.** Whether the hero fits a region's likeness is said to NPC AI and the
//!   story when it changes: `likeness` {actor the hero, item the region, amount 1 fits, 0 not},
//!   so those who know them only by word can let a changed coat pass.
//!
//! As the hue and cry's descriptions of old ("a tall man in a russet coat"), Kingdom Come:
//! Deliverance, where a crime is pinned on the clothes until the face is known, and Red Dead
//! Redemption 2's wanted posters, which a change of clothes and a mask get past.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::character::Appearance;
use engine::world::{SpokenLine, StoryEvent};
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_rpg::{Belongings, RpgRecords, Slot};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::flow::hero;
use crate::notices::{Notice, NoticeBoard, Notices};

/// One of the watch knows the hero from a poster this near (m) ...
pub const FIT_M: f64 = 12.0;
/// ... after looking at them this long (s).
pub const FIT_S: f32 = 1.5;
/// A witness's word not yet charged to a region by the law is put to the hero's region after
/// this long (s).
const PENDING_S: f64 = 10.0;
/// How often the posters are put up and taken down (s).
const BOARDS_EVERY_S: f32 = 2.0;
/// How often the watch looks (s).
const LOOK_EVERY_S: f64 = 0.25;
/// Taller or shorter than this (the appearance's 0..1) is said.
const TALL: f32 = 0.68;
const SHORT: f32 = 0.32;

/// What a witness saw of the hero.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Likeness {
    /// The coat (the armour worn over the clothes, else the clothes): its item, and in words.
    pub coat: Option<String>,
    pub coat_words: String,
    /// "hooded", "helmeted", "in a hat", or "" bareheaded.
    pub head: String,
    /// What was in the hand: its item, and in words ("a hatchet").
    pub weapon: Option<String>,
    pub weapon_words: String,
    /// "tall", "short" or "".
    pub height: String,
    /// The crime it was seen doing.
    pub crime: String,
    /// When (game hours).
    pub seen_h: f64,
}

impl Likeness {
    /// As a poster says it: "A tall stranger in a dark coat, hooded, with a hatchet."
    pub fn words(&self) -> String {
        let mut s = String::from("A ");
        if !self.height.is_empty() {
            s.push_str(&self.height);
            s.push(' ');
        }
        s.push_str("stranger");
        if !self.coat_words.is_empty() {
            s.push_str(" in ");
            s.push_str(&self.coat_words);
        }
        if !self.head.is_empty() {
            s.push_str(", ");
            s.push_str(&self.head);
        }
        if !self.weapon_words.is_empty() {
            s.push_str(", with ");
            s.push_str(&self.weapon_words);
        }
        s.push('.');
        s
    }

    /// As one of the watch says it, stopping them: "A dark coat and a hatchet."
    pub fn short(&self) -> String {
        let parts: Vec<&str> = [self.coat_words.as_str(), self.weapon_words.as_str()]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return "That's the one.".into();
        }
        format!("{}.", cap(&parts.join(" and ")))
    }
}

/// The likenesses the watch goes by, by region (kept in saves).
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Likenesses {
    pub by_region: BTreeMap<String, Likeness>,
    /// Witnesses' words the law hasn't charged to a region yet: (the place, what was seen,
    /// when, world seconds).
    #[serde(skip)]
    pending: Vec<(String, Likeness, f64)>,
}

/// A region's bounty, as the law has it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Owed {
    pub region: String,
    pub chits: u64,
    /// The latest crime charged, its place and who saw it.
    pub crime: String,
    pub place: String,
    pub witness: String,
}

/// The watch's looking: who of them is looking at the hero and for how long (s), who knew them
/// by a poster, the bounties as last read, and whether the hero fitted each likeness.
#[derive(Resource, Debug, Default)]
struct Looking {
    by: Vec<(Entity, f32)>,
    told: Vec<Entity>,
    owed: Vec<Owed>,
    fitted: BTreeMap<String, bool>,
    next: f64,
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// "a hatchet", "an arming sword".
fn a(words: &str) -> String {
    let w = words.to_lowercase();
    let article = if w.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {w}")
}

/// A colour as a witness says it: "dark blue", "brown", "grey".
pub fn colour_word(c: [f32; 3]) -> String {
    let [r, g, b] = c;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
    let hue = if r >= g && g >= b {
        if r > g * 1.6 { "red" } else { "brown" }
    } else if g >= r && g >= b {
        "green"
    } else if b >= r && b >= g {
        "blue"
    } else {
        "red"
    };
    if lum < 0.06 {
        return if sat > 0.45 && hue != "brown" {
            format!("dark {hue}")
        } else {
            "dark".into()
        };
    }
    if sat < 0.2 {
        return if lum > 0.45 { "pale" } else { "grey" }.into();
    }
    if hue == "brown" && lum >= 0.35 {
        return "tan".into();
    }
    hue.into()
}

/// What the hero looks like now, as a witness would say it.
pub fn likeness_of(world: &World, h: Entity) -> Likeness {
    let mut out = Likeness::default();
    let Some(b) = world.get::<Belongings>(h) else {
        return out;
    };
    let records = world.get_resource::<RpgRecords>();
    let def = |id: &str| records.and_then(|r| r.items.get(id));
    let worn = |slot: Slot| b.stacks.iter().find(|s| s.worn == Some(slot));
    // The coat: the armour over the clothes, else the clothes.
    if let Some(s) = worn(Slot::Body).or_else(|| worn(Slot::Clothes)) {
        let d = def(&s.item);
        let name = d.map_or(s.item.replace('_', " "), |d| d.name.clone());
        let look = d.and_then(|d| d.look.as_ref());
        out.coat_words = match look.and_then(|l| l.top_color.map(|c| (l, c))) {
            Some((look, colour)) => {
                let cut = match look.top.as_deref() {
                    Some("shirt") => "shirt",
                    Some("mail") => "mail shirt",
                    _ => "coat",
                };
                let mut w = format!("{} {cut}", colour_word(colour));
                if let (Some(acc), Some(on)) = (look.accent, look.accent_on.as_deref())
                    && on != "collar"
                {
                    w.push_str(&format!(
                        " under {}",
                        a(&format!("{} {on}", colour_word(acc)))
                    ));
                }
                a(&w)
            }
            None => a(name.trim_start_matches("One ")),
        };
        out.coat = Some(s.item.clone());
    }
    if let Some(s) = worn(Slot::Head) {
        let d = def(&s.item);
        let gear = d
            .and_then(|d| d.look.as_ref())
            .and_then(|l| l.headgear.clone())
            .unwrap_or_else(|| d.map_or(s.item.clone(), |d| d.name.to_lowercase()));
        out.head = if gear.contains("hood") || gear.contains("cowl") {
            "hooded"
        } else if gear.contains("helm") || gear.contains("coif") {
            "helmeted"
        } else if gear.contains("hat") || gear.contains("cap") {
            "in a hat"
        } else {
            ""
        }
        .into();
    }
    if let Some(s) = worn(Slot::MainHand) {
        let name = def(&s.item).map_or(s.item.replace('_', " "), |d| d.name.clone());
        out.weapon = Some(s.item.clone());
        out.weapon_words = a(&name);
    }
    if let Some(ap) = world.get::<Appearance>(h) {
        out.height = if ap.height > TALL {
            "tall"
        } else if ap.height < SHORT {
            "short"
        } else {
            ""
        }
        .into();
    }
    out
}

/// Whether the hero, looking like `now`, fits what was seen (`seen`): the same coat, the same
/// hood or none, and the same weapon if one was seen.
pub fn fits(seen: &Likeness, now: &Likeness) -> bool {
    let coat =
        seen.coat == now.coat || (!seen.coat_words.is_empty() && seen.coat_words == now.coat_words);
    let weapon = seen.weapon.is_none() || seen.weapon == now.weapon;
    coat && seen.head == now.head && weapon
}

/// The law's bounties, and the region the hero is in.
fn bounties(world: &mut World) -> (Vec<Owed>, String) {
    let Ok(law) = call_api(world, "story.law", json!({})) else {
        return (Vec::new(), String::new());
    };
    let here = law["here"].as_str().unwrap_or_default().to_string();
    let mut out = Vec::new();
    if let Some(regions) = law["regions"].as_object() {
        for (name, r) in regions {
            let chits = r["bounty"].as_u64().unwrap_or(0);
            if chits == 0 {
                continue;
            }
            let last = r["charges"].as_array().and_then(|c| c.last());
            let text = |k: &str| {
                last.and_then(|c| c[k].as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            out.push(Owed {
                region: name.clone(),
                chits,
                crime: text("crime"),
                place: text("place"),
                witness: text("witness"),
            });
        }
    }
    (out, here)
}

/// Each witness's word of what they saw (`Update`).
fn describe(world: &mut World, mut seen: Local<MessageCursor<StoryEvent>>) {
    let evs: Vec<StoryEvent> = world
        .get_resource::<Messages<StoryEvent>>()
        .map(|m| seen.read(m).cloned().collect())
        .unwrap_or_default();
    let Some(h) = hero(world) else { return };
    let now = world.resource::<Time>().elapsed_secs_f64();
    for ev in evs {
        if ev.kind != "witnessed" || ev.actor != Some(h) {
            continue;
        }
        let mut l = likeness_of(world, h);
        l.crime = ev.item.clone();
        l.seen_h = hours(world);
        world
            .resource_mut::<Likenesses>()
            .pending
            .push((ev.place.clone(), l, now));
    }
}

/// A region's name as a poster says it ("the_valley" → "the Valley", "the Valley" as it is).
fn region_words(region: &str) -> String {
    if region.contains(' ') || region.chars().any(char::is_uppercase) {
        return region.to_string();
    }
    region
        .split(['_', '.'])
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| {
            if i == 0 && w == "the" {
                w.to_string()
            } else {
                cap(w)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A poster's heading by the crime.
fn heading(crime: &str) -> &'static str {
    match crime {
        "murder" => "Murderer",
        "assault" => "Assailant",
        "theft" | "pickpocket" | "horse_theft" => "Thief",
        "trespass" => "Trespasser",
        "fled" | "returned" => "Runaway",
        "impersonation" => "Impostor",
        _ => "Stranger",
    }
}

/// The poster for a region's bounty on `board`.
pub fn poster(owed: &Owed, board: &str, l: &Likeness) -> Notice {
    let crime = if owed.crime.is_empty() {
        l.crime.as_str()
    } else {
        owed.crime.as_str()
    };
    let by = if owed.witness.is_empty() {
        String::new()
    } else {
        format!(", by the word of {}", owed.witness)
    };
    Notice {
        id: format!("wanted.{}.{board}", owed.region),
        board: board.to_string(),
        sort: "wanted".into(),
        title: heading(crime).into(),
        text: format!(
            "{} Wanted for {} in {}{by}. Word of them to the watch.",
            l.words(),
            if crime.is_empty() { "crimes" } else { crime }.replace('_', " "),
            region_words(&owed.region)
        ),
        from: "The watch".into(),
        reward: owed.chits.min(u64::from(u32::MAX)) as u32,
        quest: None,
        dungeon: None,
        heads: Vec::new(),
    }
}

/// Puts up and takes down the wanted posters by the law's bounties (`Update`).
fn keep_posters(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    let likes = world.resource::<Likenesses>();
    if *next > 0.0 && likes.pending.is_empty() {
        return;
    }
    *next = BOARDS_EVERY_S;
    // Nothing seen and no poster up: nothing to ask the law.
    let idle = likes.pending.is_empty()
        && likes.by_region.is_empty()
        && world
            .get_resource::<Notices>()
            .is_none_or(|n| n.pinned.iter().all(|p| p.sort != "wanted"));
    if !idle {
        post_now(world);
    }
}

/// Charges the witnesses' words to their regions and puts up and takes down the wanted posters
/// now. Whether any poster changed.
pub fn post_now(world: &mut World) -> bool {
    let (owed, here) = bounties(world);
    let now = world.resource::<Time>().elapsed_secs_f64();
    // A witness's word goes to the region its place was charged to.
    let pending = std::mem::take(&mut world.resource_mut::<Likenesses>().pending);
    for (place, l, at) in pending {
        let region = owed
            .iter()
            .find(|o| !place.is_empty() && o.place == place)
            .map(|o| o.region.clone())
            .or_else(|| (now - at > PENDING_S).then(|| here.clone()));
        let mut likes = world.resource_mut::<Likenesses>();
        match region {
            Some(r) => {
                likes.by_region.insert(r, l);
            }
            None => likes.pending.push((place, l, at)),
        }
    }
    // Likenesses of regions owing nothing go.
    world
        .resource_mut::<Likenesses>()
        .by_region
        .retain(|r, _| owed.iter().any(|o| o.region == *r));
    let boards: Vec<String> = {
        let mut q = world.query::<&NoticeBoard>();
        let mut b: Vec<String> = q.iter(world).map(|b| b.0.clone()).collect();
        b.sort();
        b.dedup();
        b
    };
    let likes = world.resource::<Likenesses>().by_region.clone();
    let want: Vec<Notice> = owed
        .iter()
        .filter_map(|o| likes.get(&o.region).map(|l| (o, l)))
        .flat_map(|(o, l)| boards.iter().map(move |b| poster(o, b, l)))
        .collect();
    world.resource_mut::<Looking>().owed = owed;
    let mut state = world.get_resource_or_insert_with(Notices::default);
    let before: Vec<&Notice> = state.pinned.iter().filter(|n| n.sort == "wanted").collect();
    if before.len() == want.len() && before.iter().zip(&want).all(|(a, b)| *a == b) {
        return false;
    }
    state.pinned.retain(|n| n.sort != "wanted");
    state.pinned.extend(want);
    crate::notices::refresh(world);
    true
}

/// Whether NPC AI's word has `guard` knowing the hero already.
fn knows_already(world: &World, guard: Entity, h: Entity) -> bool {
    world
        .get_resource::<engine_npc::word::Word>()
        .is_some_and(|w| w.knows(guard, h).is_some())
}

/// Says whether the hero fits each likeness, when that changes, and the watch knows them by a
/// poster (`Update`).
fn by_the_poster(world: &mut World) {
    let now = world.resource::<Time>().elapsed_secs_f64();
    {
        let mut l = world.resource_mut::<Looking>();
        if now < l.next {
            return;
        }
        l.next = now + LOOK_EVERY_S;
    }
    let Some(h) = hero(world) else { return };
    let likes = world.resource::<Likenesses>().by_region.clone();
    if likes.is_empty() {
        let mut l = world.resource_mut::<Looking>();
        l.by.clear();
        l.fitted.clear();
        l.told.clear();
        return;
    }
    let looks = likeness_of(world, h);
    let owed = world.resource::<Looking>().owed.clone();
    let mut fitting: Vec<(Owed, Likeness)> = Vec::new();
    for (region, seen) in &likes {
        let fit = fits(seen, &looks);
        let was = world
            .resource_mut::<Looking>()
            .fitted
            .insert(region.clone(), fit);
        if was != Some(fit) {
            world.write_message(StoryEvent {
                kind: "likeness".into(),
                actor: Some(h),
                item: region.clone(),
                amount: if fit { 1.0 } else { 0.0 },
                ..Default::default()
            });
        }
        if let Some(o) = owed.iter().find(|o| o.region == *region).filter(|_| fit) {
            fitting.push((o.clone(), seen.clone()));
        }
    }
    if fitting.is_empty() || crate::hide::unseen(world, h) {
        world.resource_mut::<Looking>().by.clear();
        return;
    }
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let chest = me + DVec3::Y * 1.0;
    let vis = crate::sneak::visibility({
        let (d, s, l) = crate::sneak::lux_at(world, chest, h);
        d + s + l
    });
    let told = world.resource::<Looking>().told.clone();
    let watch: Vec<Entity> = world
        .query::<(Entity, &Transform, &ResidentState, &Resident)>()
        .iter(world)
        .filter(|(e, t, s, r)| {
            s.activity != Activity::Sleep
                && !r.home.is_empty()
                && !told.contains(e)
                && t.translation.distance(me) <= FIT_M
        })
        .map(|(e, ..)| e)
        .collect();
    let mut looking = std::mem::take(&mut world.resource_mut::<Looking>().by);
    let mut still = Vec::new();
    let mut stopper = None;
    for e in watch {
        if !crate::patrols::is_guard(world, e)
            || knows_already(world, e, h)
            || !crate::hearing::can_look(world, e)
            || !crate::bodies::sees(world, e, h, chest, vis, FIT_M / crate::bodies::FIND_M)
        {
            continue;
        }
        let t = looking
            .iter()
            .find(|(x, _)| *x == e)
            .map_or(0.0, |(_, t)| *t)
            + LOOK_EVERY_S as f32;
        if t >= FIT_S {
            stopper = Some(e);
            break;
        }
        still.push((e, t));
    }
    looking.clear();
    world.resource_mut::<Looking>().by = still;
    if let Some(g) = stopper {
        // The region the hero is in first, else the first that fits.
        let (o, seen) = fitting.swap_remove(0);
        knew_by_it(world, g, h, &o, &seen);
    }
}

/// `guard` knows the hero by the poster: stops them for the region's crime.
fn knew_by_it(world: &mut World, guard: Entity, h: Entity, owed: &Owed, seen: &Likeness) {
    world.resource_mut::<Looking>().told.push(guard);
    if let (Some(me), Some(at)) = (
        world.get::<Transform>(h).map(|t| t.translation),
        world.get::<Transform>(guard).map(|t| t.translation),
    ) && let Some(q) = crate::alarm::facing_turn((me - at).as_vec3())
        && let Some(mut t) = world.get_mut::<Transform>(guard)
    {
        t.rotation = q;
    }
    // A glance off, and the head snaps back to the face (the animation's `double_take`).
    world.write_message(engine::world::animation::AnimationTrigger {
        entity: guard,
        name: engine_anim::build::humanoid::DOUBLE_TAKE.into(),
    });
    let speaker = name_of(world, guard);
    let post = world
        .get::<Resident>(guard)
        .map(|r| r.home.clone())
        .unwrap_or_default();
    let crime = if owed.crime.is_empty() {
        seen.crime.clone()
    } else {
        owed.crime.clone()
    };
    world.write_message(SpokenLine {
        mood: "shout".into(),
        to: Some(h),
        ..SpokenLine::new(
            guard,
            speaker.clone(),
            format!("{} You'll do. Hold there!", seen.short()),
        )
    });
    // The guards of their post know them now, and the first stops them (NPC AI's word).
    world.write_message(StoryEvent {
        kind: "wanted".into(),
        actor: Some(h),
        item: crime,
        place: post,
        amount: owed.chits as f64,
        ..Default::default()
    });
    world.write_message(StoryEvent {
        kind: "described".into(),
        actor: Some(guard),
        target: Some(h),
        item: owed.region.clone(),
        ..Default::default()
    });
    crate::watch::watchful(world, guard, "poster");
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(
            world,
            ToastKind::Bad,
            "ui_search",
            &format!("{speaker} knows you by the poster"),
            "You fit what the witness said. Another coat, or a hood, and you wouldn't.",
            5.0,
        );
    }
}

/// The likeness the watch goes by in `region`, if any.
#[cfg(test)]
fn likeness(world: &World, region: &str) -> Option<Likeness> {
    world
        .get_resource::<Likenesses>()?
        .by_region
        .get(region)
        .cloned()
}

/// `game.wanted`: the likenesses, and whether the hero fits each.
fn api(world: &mut World, _args: Value) -> Result<Value, String> {
    let likes = world.resource::<Likenesses>().by_region.clone();
    let looks = hero(world)
        .map(|h| likeness_of(world, h))
        .unwrap_or_default();
    Ok(json!({
        "you": looks.words(),
        "likenesses": likes.iter().map(|(r, x)| json!({
            "region": r, "words": x.words(), "crime": x.crime, "seen_h": x.seen_h,
            "fits": fits(x, &looks),
        })).collect::<Vec<_>>(),
    }))
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Likenesses>()
        .init_resource::<Looking>()
        .save_resource::<Likenesses>()
        .register_api(
            "game.wanted",
            "What the witnesses said of the player, by region, as the watch goes by it, and \
             whether the player fits it now.",
            "{}",
            api,
        )
        .add_systems(Update, (describe, keep_posters, by_the_poster).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::{Interactor, MoveIntent};
    use engine_npc::days::Schedule;
    use serde_json::json;

    #[derive(Resource, Default)]
    struct Heard(Vec<StoryEvent>, Vec<SpokenLine>);

    fn hear(
        mut s: MessageReader<StoryEvent>,
        mut l: MessageReader<SpokenLine>,
        mut heard: ResMut<Heard>,
    ) {
        heard.0.extend(s.read().cloned());
        heard.1.extend(l.read().cloned());
    }

    /// The law, as a stand-in: (region, chits, crime, place, witness) owed.
    #[derive(Resource, Default, Clone)]
    struct Law(Vec<(&'static str, u64, &'static str, &'static str, &'static str)>);

    const VALLEY: &str = "the Valley";

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.insert_resource(crate::stage::Site::default());
        app.insert_resource(crate::Phase::Play);
        app.init_resource::<crate::view::View>();
        app.init_resource::<Heard>();
        app.init_resource::<Law>();
        app.init_resource::<Notices>();
        app.register_api("story.law", "stand-in", "{}", |world, _| {
            let law = world.resource::<Law>().clone();
            let mut regions = serde_json::Map::new();
            for (r, chits, crime, place, witness) in law.0 {
                regions.insert(
                    r.to_string(),
                    json!({"bounty": chits,
                           "charges": [{"crime": crime, "place": place, "witness": witness}]}),
                );
            }
            Ok(json!({"here": VALLEY, "regions": regions}))
        });
        register(&mut app);
        app.add_systems(PostUpdate, hear);
        app.world.spawn((
            PointLight {
                color: [1.0, 0.9, 0.8],
                intensity_lm: 40_000.0,
                range: 40.0,
                radius: 0.1,
            },
            Transform::from_xyz(0.0, 4.0, 0.0),
            GlobalTransform::from(Transform::from_xyz(0.0, 4.0, 0.0)),
        ));
        app.world
            .spawn(NoticeBoard(crate::halfbell::HALFBELL_NAME.into()));
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
                engine::world::physics::CharacterController::default(),
                engine_movement::player::PlayerControlled::default(),
                engine::world::animation::AnimationParams::default(),
                MoveIntent::default(),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "lamplighter",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    fn tick(app: &mut App, s: f32) {
        for _ in 0..(s * 20.0).ceil() as usize {
            app.update();
        }
    }

    /// Dresses the hero in only these.
    fn dress(app: &mut App, h: Entity, worn: &[(&str, Slot)]) {
        let mut b = app.world.get_mut::<Belongings>(h).unwrap();
        b.stacks.retain(|s| s.worn.is_none());
        for (item, slot) in worn {
            b.stacks.push(engine_rpg::Stack {
                item: (*item).into(),
                count: 1,
                worn: Some(*slot),
                ..Default::default()
            });
        }
    }

    fn witnessed(app: &mut App, h: Entity) {
        app.world.resource_mut::<Law>().0 =
            vec![(VALLEY, 60, "theft", "westend.marsh", "Lark Marsh")];
        app.world.write_message(StoryEvent {
            kind: "witnessed".into(),
            actor: Some(h),
            item: "theft".into(),
            place: "westend.marsh".into(),
            ..Default::default()
        });
    }

    fn guard(app: &mut App, name: &str, at: DVec3, face: Vec3) -> Entity {
        let r = Resident::new("npc.corran", Schedule::default())
            .of(crate::village::WATCH)
            .home("halfbell.lockup");
        let mut st = ResidentState::default();
        st.activity = Activity::Work;
        app.world
            .spawn((
                Name::new(name.to_string()),
                crate::people::Person {
                    id: "corran".into(),
                },
                r,
                st,
                Transform::from_translation(at)
                    .with_rotation(crate::alarm::facing_turn(face).unwrap()),
            ))
            .id()
    }

    fn heard(app: &App, kind: &str) -> Vec<StoryEvent> {
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .filter(|e| e.kind == kind)
            .cloned()
            .collect()
    }

    #[test]
    fn a_witness_says_the_coat_the_hood_and_the_weapon() {
        let (mut app, h) = app();
        dress(
            &mut app,
            h,
            &[
                ("good_coat", Slot::Clothes),
                ("plain_hood", Slot::Head),
                ("hatchet", Slot::MainHand),
            ],
        );
        let seen = likeness_of(&app.world, h);
        assert_eq!(seen.coat_words, "a dark blue coat");
        assert_eq!(seen.head, "hooded");
        assert_eq!(seen.weapon_words, "a hatchet");
        assert!(
            seen.words()
                .ends_with("stranger in a dark blue coat, hooded, with a hatchet."),
            "{}",
            seen.words()
        );
        assert_eq!(seen.short(), "A dark blue coat and a hatchet.");
        // Another coat: it doesn't fit.
        dress(
            &mut app,
            h,
            &[
                ("watch_coat", Slot::Clothes),
                ("plain_hood", Slot::Head),
                ("hatchet", Slot::MainHand),
            ],
        );
        let now = likeness_of(&app.world, h);
        assert_eq!(now.coat_words, "a brown coat under a green tabard");
        assert!(!fits(&seen, &now));
        // The same again fits; the hood off doesn't.
        dress(
            &mut app,
            h,
            &[
                ("good_coat", Slot::Clothes),
                ("plain_hood", Slot::Head),
                ("hatchet", Slot::MainHand),
            ],
        );
        assert!(fits(&seen, &likeness_of(&app.world, h)));
        dress(
            &mut app,
            h,
            &[("good_coat", Slot::Clothes), ("hatchet", Slot::MainHand)],
        );
        assert!(!fits(&seen, &likeness_of(&app.world, h)));
        assert_eq!(colour_word([0.3, 0.26, 0.18]), "brown");
        assert_eq!(colour_word([0.5, 0.47, 0.4]), "pale");
        assert_eq!(colour_word([0.2, 0.2, 0.19]), "grey");
        assert_eq!(colour_word([0.2, 0.05, 0.04]), "red");
    }

    #[test]
    fn a_witnessed_crime_puts_up_a_poster_that_comes_down_when_settled() {
        let (mut app, h) = app();
        dress(
            &mut app,
            h,
            &[("good_coat", Slot::Clothes), ("hatchet", Slot::MainHand)],
        );
        witnessed(&mut app, h);
        tick(&mut app, 0.5);
        assert!(
            likeness(&app.world, VALLEY).is_some(),
            "charged to the Valley"
        );
        let posters: Vec<Notice> = app
            .world
            .resource::<Notices>()
            .pinned
            .iter()
            .filter(|n| n.sort == "wanted")
            .cloned()
            .collect();
        assert_eq!(posters.len(), 1, "{posters:?}");
        let p = &posters[0];
        assert_eq!(p.board, crate::halfbell::HALFBELL_NAME);
        assert_eq!((p.title.as_str(), p.reward), ("Thief", 60));
        assert!(
            p.text.ends_with(
                "stranger in a dark blue coat, with a hatchet. Wanted for theft in the Valley, \
                 by the word of Lark Marsh. Word of them to the watch."
            ),
            "{}",
            p.text
        );
        assert!(!p.can_take());
        // Settled: down it comes, and the likeness with it.
        app.world.resource_mut::<Law>().0.clear();
        tick(&mut app, 2.5);
        assert!(
            !app.world
                .resource::<Notices>()
                .pinned
                .iter()
                .any(|n| n.sort == "wanted")
        );
        assert!(likeness(&app.world, VALLEY).is_none());
    }

    #[test]
    fn the_watch_knows_a_hero_by_the_poster_and_not_one_who_changed() {
        let (mut app, h) = app();
        dress(&mut app, h, &[("good_coat", Slot::Clothes)]);
        witnessed(&mut app, h);
        tick(&mut app, 0.5);
        // In a hood now: Corran, looking straight at them, lets them by.
        dress(
            &mut app,
            h,
            &[("good_coat", Slot::Clothes), ("plain_hood", Slot::Head)],
        );
        let corran = guard(&mut app, "Corran", DVec3::new(0.0, 0.0, -6.0), Vec3::Z);
        tick(&mut app, 3.0);
        assert!(heard(&app, "wanted").is_empty(), "the hood changed them");
        // Hood down: he knows them by the poster.
        dress(&mut app, h, &[("good_coat", Slot::Clothes)]);
        tick(&mut app, 2.0);
        let wanted = heard(&app, "wanted");
        assert_eq!(wanted.len(), 1, "{wanted:?}");
        assert_eq!(
            (
                wanted[0].actor,
                wanted[0].item.as_str(),
                wanted[0].place.as_str()
            ),
            (Some(h), "theft", "halfbell.lockup")
        );
        let d = heard(&app, "described");
        assert_eq!((d[0].actor, d[0].target), (Some(corran), Some(h)));
        assert!(
            app.world
                .resource::<Heard>()
                .1
                .iter()
                .any(|l| l.text == "A dark blue coat. You'll do. Hold there!"),
            "{:?}",
            app.world.resource::<Heard>().1
        );
        // Fitting, not, fitting again: said each time it changed.
        let said: Vec<f64> = heard(&app, "likeness").iter().map(|e| e.amount).collect();
        assert_eq!(said, vec![1.0, 0.0, 1.0]);
        // Not again: he knows them now.
        tick(&mut app, 3.0);
        assert_eq!(heard(&app, "wanted").len(), 1);
    }
}
