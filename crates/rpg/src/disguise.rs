//! Disguises (wiki play/stealth.md and items/armour.md, "Disguises"): clothes that pass the
//! player off as someone else. Put on a watch coat and the RPG says so with the story word
//! `disguise` {actor: the player, item: what it passes for, amount: how good, 0 to 1}; take it
//! off and it says `undisguise`. NPC AI's villagers then see the coat before the face
//! (`engine_npc::disguise`), and the story answers to it (`disguised()` in scripts).
//!
//! * **What it passes for** is the item's [`DisguiseDef`]: `watch`, `guard`, `seal`, `priest`,
//!   `servant`, or `hood` (nobody in particular, only not you). A whole uniform beats a hood;
//!   a hood worn over one shades the face a little more.
//! * **How good** ([`quality`]): the clothes' own worth, better made (Fine, Masterwork) and
//!   whole (a torn, bloodied coat gives itself away), then the wearer: the Disguise skill, its
//!   Costume ("pass a glance") and Second face ("holds up close") perks, and a disguise kit
//!   carried ("wigs, paint and padding").
//! * **Said once a wearing.** A skill rising mid-wearing makes it no better in the eyes of
//!   those already looking: the story hears a disguise when the clothes change, so taking it
//!   off and on is the only way to show a fresh face.
//! * **Learning.** A close look endured (NPC AI's `suspicious`) teaches Disguise, being seen
//!   through (`unmasked`) teaches it a little, and every minute worn teaches a trickle.
//!
//! As in Hitman, where the outfit is the disguise and the people who wear the same look closer,
//! and Kingdom Come: Deliverance, where better clothes and a cleaner face hold up longer.

use engine_core::prelude::*;
use engine_world::{Interactor, StoryEvent};

use crate::items::{Belongings, DisguiseDef};
use crate::{Quality, RpgEvent, RpgEvents, RpgRecords, SkillUse, Skills};

/// The skill that makes a disguise hold.
pub const SKILL: &str = "disguise";
/// What the Disguise skill adds at 100, over the clothes' own worth.
pub const SKILL_ADDS: f32 = 0.3;
/// Carrying a disguise kit adds this.
pub const KIT_ADDS: f32 = 0.1;
/// The kit's item id.
pub const KIT: &str = "disguise_kit";
/// Costume (Apprentice): passes a glance.
pub const COSTUME_ADDS: f32 = 0.05;
/// Second face (Master): holds up close.
pub const SECOND_FACE_ADDS: f32 = 0.15;
/// A hood over a uniform shades the face this much more.
pub const HOOD_OVER_ADDS: f32 = 0.05;
/// A coat in tatters (condition 0) is this much worse.
pub const WORN_OUT_COSTS: f32 = 0.2;
/// A trickle of Disguise for each this many seconds worn.
pub const TRICKLE_S: f64 = 60.0;
/// Word that someone goes about in a disguise taken off a body ([`Sought`]) lasts this long
/// (game hours) ...
pub const SOUGHT_H: f64 = 24.0;
/// ... and while it does a disguise of that kind counts for this much of itself.
pub const SOUGHT_KEEPS: f32 = 0.5;

/// Word going round that someone is about in a disguise of some kind (a watch coat taken off a
/// body found in its shirt): what it passes for, and until when (game hours, the clock's
/// total). Those who wear the real thing look closer at a face in it.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct Sought(pub Vec<(String, f64)>);

impl Sought {
    /// Word that `what` is sought, from `now_h` (game hours) for [`SOUGHT_H`].
    pub fn add(&mut self, what: &str, now_h: f64) {
        self.0.retain(|(w, until)| w != what && *until > now_h);
        self.0.push((what.to_string(), now_h + SOUGHT_H));
    }

    /// Whether `what` is sought at `now_h`.
    pub fn on(&self, what: &str, now_h: f64) -> bool {
        self.0.iter().any(|(w, until)| w == what && now_h < *until)
    }
}

/// The player wears something that passes them off as someone (set by [`track`]).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Disguised {
    /// The item worn.
    pub item: String,
    /// What it passes for (NPC AI's word).
    pub what: String,
    /// How good, 0 to 1, as it was when it went on (what the story was told).
    pub quality: f32,
    /// Seconds worn.
    pub worn_s: f64,
    /// Seen through by someone this wearing.
    pub seen_through: bool,
    /// Counted down for word that its kind is sought ([`Sought`]).
    pub sought: bool,
}

/// Who the player passes for, in words for a toast ("One of the watch at a glance").
pub fn passes_for(what: &str) -> &'static str {
    match what {
        "watch" => "One of the watch",
        "guard" => "A guard",
        "seal" => "A Warden of the Seal",
        "priest" => "A priest",
        "servant" => "A servant",
        "hood" => "A face in shadow",
        _ => "Someone else",
    }
}

/// How good a disguise is, in words.
pub fn how_good(quality: f32) -> &'static str {
    match quality {
        q if q < 0.35 => "at a distance",
        q if q < 0.6 => "at a glance",
        q if q < 0.8 => "to most eyes",
        _ => "even up close",
    }
}

/// The disguise worn in `bag`: the worn piece that passes for someone (the best uniform before
/// a hood), whether a hood is worn over it, and its stack's quality and condition.
pub fn worn<'a>(
    bag: &Belongings,
    records: &'a RpgRecords,
) -> Option<(String, &'a DisguiseDef, Quality, f32, bool)> {
    let mut best: Option<(String, &DisguiseDef, Quality, f32)> = None;
    let mut hood = false;
    for s in bag.stacks.iter().filter(|s| s.worn.is_some()) {
        let Some(d) = records.items.get(&s.item).and_then(|d| d.disguise.as_ref()) else {
            continue;
        };
        if d.what == "hood" {
            hood = true;
        }
        // A uniform before a hood, then the better on its own.
        let rank = |x: &DisguiseDef| (x.what != "hood", x.base);
        if best.as_ref().is_none_or(|(_, b, ..)| rank(d) > rank(b)) {
            best = Some((s.item.clone(), d, s.quality, s.condition));
        }
    }
    best.map(|(item, d, q, c)| {
        let over = hood && d.what != "hood";
        (item, d, q, c, over)
    })
}

/// How good a disguise is (0 to 1): the clothes' own worth, how well made and how whole, the
/// wearer's Disguise skill and perks, a kit carried, a hood over a uniform.
pub fn quality(
    def: &DisguiseDef,
    made: Quality,
    condition: f32,
    skills: Option<&Skills>,
    kit: bool,
    hood_over: bool,
) -> f32 {
    let made = match made {
        Quality::Common => 0.0,
        Quality::Fine => 0.05,
        Quality::Masterwork => 0.1,
    };
    let mut q = def.base + made - (1.0 - condition.clamp(0.0, 1.0)) * WORN_OUT_COSTS;
    if let Some(s) = skills {
        q += s.level(SKILL).min(100) as f32 / 100.0 * SKILL_ADDS;
        if s.has_perk(SKILL, "costume") {
            q += COSTUME_ADDS;
        }
        if s.has_perk(SKILL, "second_face") {
            q += SECOND_FACE_ADDS;
        }
    }
    if kit {
        q += KIT_ADDS;
    }
    if hood_over {
        q += HOOD_OVER_ADDS;
    }
    q.clamp(0.0, 1.0)
}

/// Follows what the player wears: a disguise going on or off (or changing) says so, and wearing
/// one teaches Disguise. Runs after `hooks::equipment`.
#[allow(clippy::type_complexity)]
pub fn track(
    mut commands: Commands,
    (records, time): (Res<RpgRecords>, Res<Time>),
    mut story: MessageReader<StoryEvent>,
    mut bodies: Query<
        (
            Entity,
            &Belongings,
            Option<&Skills>,
            Option<&mut Disguised>,
            Option<&crate::titles::Titles>,
        ),
        With<Interactor>,
    >,
    mut events: ResMut<RpgEvents>,
    mut uses: MessageWriter<SkillUse>,
    (sought, clock, settings): (
        Option<Res<Sought>>,
        Option<Res<engine_world::GameClock>>,
        Option<Res<crate::RpgSettings>>,
    ),
) {
    let dt = f64::from(time.delta_secs());
    let now_h = clock.as_deref().map_or_else(
        || {
            time.elapsed_secs_f64() * settings.as_deref().map_or(30.0, |s| f64::from(s.timescale))
                / 3600.0
        },
        |c| c.total_hours(),
    );
    let sought_now = |what: &str| sought.as_deref().is_some_and(|s| s.on(what, now_h));
    let heard: Vec<StoryEvent> = story
        .read()
        .filter(|e| {
            matches!(
                e.kind.as_str(),
                "suspicious" | "unmasked" | "disguise_blown"
            )
        })
        .cloned()
        .collect();
    for (e, bag, skills, on, titles) in &mut bodies {
        let now = worn(bag, &records);
        let same = match (&now, &on) {
            (Some((item, ..)), Some(d)) => *item == d.item,
            (None, None) => true,
            _ => false,
        };
        if !same {
            if let Some(d) = on.as_deref() {
                events.0.push(RpgEvent::Undisguised {
                    who: e,
                    item: d.item.clone(),
                    what: d.what.clone(),
                });
            }
            match now {
                Some((item, def, made, condition, hood_over)) => {
                    let q = quality(def, made, condition, skills, bag.count(KIT) > 0, hood_over);
                    // Ten Faces (a title): a disguise holds up better.
                    let q = (q + titles.map_or(0.0, |t| t.bonus("disguise_hold"))).min(1.0);
                    let looked_for = sought_now(&def.what);
                    let q = if looked_for { q * SOUGHT_KEEPS } else { q };
                    events.0.push(RpgEvent::Disguised {
                        who: e,
                        item: item.clone(),
                        what: def.what.clone(),
                        quality: q,
                    });
                    commands.entity(e).insert(Disguised {
                        item,
                        what: def.what.clone(),
                        quality: q,
                        worn_s: 0.0,
                        seen_through: false,
                        sought: looked_for,
                    });
                }
                None => {
                    commands.entity(e).remove::<Disguised>();
                }
            }
            continue;
        }
        let Some(mut d) = on else { continue };
        // Word goes round that one of its kind is sought: told again, for less.
        if !d.sought && sought_now(&d.what) {
            d.sought = true;
            d.quality *= SOUGHT_KEEPS;
            events.0.push(RpgEvent::Disguised {
                who: e,
                item: d.item.clone(),
                what: d.what.clone(),
                quality: d.quality,
            });
        }
        let before = d.worn_s;
        d.worn_s += dt;
        if (before / TRICKLE_S).floor() < (d.worn_s / TRICKLE_S).floor() {
            uses.write(SkillUse::new(e, SKILL, 1.0).on(format!("worn:{}", d.what)));
        }
        for h in heard.iter().filter(|h| h.actor == Some(e)) {
            let target = h.target.map_or(String::new(), |t| format!("{t:?}"));
            match h.kind.as_str() {
                // A closer look, endured.
                "suspicious" => {
                    uses.write(SkillUse::new(e, SKILL, 3.0).on(format!("look:{target}")));
                }
                "unmasked" => {
                    d.seen_through = true;
                    let mut u = SkillUse::new(e, SKILL, 1.5).on(format!("look:{target}"));
                    u.success = false;
                    uses.write(u);
                }
                _ => d.seen_through = true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(what: &str, base: f32) -> DisguiseDef {
        DisguiseDef {
            what: what.into(),
            base,
        }
    }

    #[test]
    fn a_skilled_wearer_with_a_kit_passes_closer_than_a_novice_in_a_torn_coat() {
        let coat = def("watch", 0.5);
        let novice = quality(&coat, Quality::Common, 0.4, None, false, false);
        let mut s = Skills::default();
        s.skills.entry(SKILL.into()).or_default().level = 60;
        let skilled = quality(&coat, Quality::Fine, 1.0, Some(&s), true, true);
        assert!(novice < 0.45, "{novice}");
        assert!(skilled > 0.85, "{skilled}");
        assert_eq!(how_good(novice), "at a glance");
        assert_eq!(how_good(skilled), "even up close");
    }
}
