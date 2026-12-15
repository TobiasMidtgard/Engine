//! The sky answers, in the game (magic round 24). The engine's `engine_magic::sky` works the
//! weather and lets the weather work on spells; this is what the game adds:
//!
//! * a notice when the weather turns at the hero's call, and when their working lets go;
//! * each bolt the hero calls down from the cloud counts toward Stormcaller
//!   (`storm_lightning`, with the storm spells `deeds.rs` counts);
//! * a word when the hero is soaked through, since nothing else on the screen says so yet;
//! * the Spells page's line on what the sky is doing to magic now ([`line`]).
//!
//! Nothing here changes a rule: what rain, storm and snow do to a spell is the engine's, the
//! same for the hero and for whoever casts at them.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine_magic::sky::{Calling, HOLD_SECS, Sky, SkyBolt, SkyTurned, Soaked};
use engine_rpg::titles;
use engine_ui::toast::{self, ToastKind};

use crate::Phase;
use crate::flow::hero;

/// The picture and the words of the notice when the weather turns at the hero's call.
pub fn words(calling: Calling) -> (&'static str, &'static str) {
    match calling {
        Calling::Storm => ("spell_call_storm", "The storm comes at your call"),
        Calling::Blizzard => ("spell_snowfall", "A blizzard comes at your call"),
        Calling::Snow => ("spell_snowfall", "Snow comes at your call"),
        Calling::Clear => ("spell_clear_skies", "The sky opens at your call"),
        Calling::Fog => ("spell_call_mist", "Mist rises at your call"),
    }
}

/// What a working is called in a sentence.
fn named(calling: Calling) -> &'static str {
    match calling {
        Calling::Storm => "storm",
        Calling::Blizzard => "blizzard",
        Calling::Snow => "snow",
        Calling::Clear => "clear sky",
        Calling::Fog => "mist",
    }
}

/// Seconds as a player reads them: "2 minutes", "90 seconds", "1:05".
pub fn span(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    if s >= 120 && s.is_multiple_of(60) {
        format!("{} minutes", s / 60)
    } else if s >= 60 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{s} seconds")
    }
}

/// The Spells page's line on the sky: the working the hero holds and what the weather does
/// to spells now. `None` under a plain sky.
pub fn line(world: &World, hero: Option<Entity>) -> Option<String> {
    let sky = world.get_resource::<Sky>()?;
    let mut parts: Vec<String> = Vec::new();
    if let Some(w) = &sky.working
        && w.caster.is_some()
        && w.caster == hero
    {
        parts.push(format!(
            "The {} you called holds for {}.",
            named(w.calling),
            span(w.left_s)
        ));
    }
    if sky.stormy() {
        parts.push("Storm overhead: storm spells bite a quarter harder.".into());
    }
    if sky.raining() {
        parts.push("Rain: the soaked take storm hard and shrug fire off.".into());
    } else if sky.snow {
        parts.push("Snow: frost bites harder and fire is weaker.".into());
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Says what the sky did at the hero's call, and counts the bolts they drew down (`Update`).
pub fn notices(
    world: &mut World,
    mut turned: Local<MessageCursor<SkyTurned>>,
    mut bolts: Local<MessageCursor<SkyBolt>>,
) {
    let turns: Vec<SkyTurned> = match world.get_resource::<Messages<SkyTurned>>() {
        Some(m) => turned.read(m).copied().collect(),
        None => return,
    };
    let struck: Vec<SkyBolt> = world
        .get_resource::<Messages<SkyBolt>>()
        .map_or_else(Vec::new, |m| bolts.read(m).copied().collect());
    if turns.is_empty() && struck.is_empty() {
        return;
    }
    let Some(h) = hero(world) else { return };
    let mine = struck.iter().filter(|b| b.caster == Some(h)).count();
    if mine > 0 {
        titles::count(world, h, "storm_lightning", mine as f64);
    }
    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    for t in turns.iter().filter(|t| t.caster == Some(h)) {
        match t.calling {
            Some(calling) => {
                let (icon, title) = words(calling);
                let secs = world
                    .get_resource::<Sky>()
                    .and_then(|s| s.working.as_ref().map(|w| w.total_s))
                    .unwrap_or(HOLD_SECS);
                toast::notify(
                    world,
                    ToastKind::Good,
                    icon,
                    title,
                    &format!("It is yours for {}", span(secs)),
                    4.0,
                );
            }
            None => toast::notify(
                world,
                ToastKind::Info,
                "spell_clear_skies",
                "The sky is its own again",
                "The weather that was comes back",
                3.5,
            ),
        }
    }
}

/// Seconds before the hero is told again that they are soaked.
const SAY_AGAIN_SECS: f64 = 90.0;

/// Says so when the hero is soaked through: what was the case last frame, and when it was
/// last said (`Update`).
pub fn soaked_notice(world: &mut World, mut said: Local<(bool, Option<f64>)>) {
    let Some(h) = hero(world) else { return };
    let wet = world.get::<Soaked>(h).is_some_and(|s| s.soaked());
    let now = world.resource::<Time>().elapsed_secs_f64();
    let (was, at) = *said;
    said.0 = wet;
    if wet
        && !was
        && at.is_none_or(|t| now - t > SAY_AGAIN_SECS)
        && *world.resource::<Phase>() == Phase::Play
    {
        said.1 = Some(now);
        toast::notify(
            world,
            ToastKind::Info,
            "spell_call_storm",
            "Soaked through",
            "Lightning bites deeper, fire slides off, frost grips fast",
            4.0,
        );
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (notices, soaked_notice));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_reads_as_a_player_would_say_it() {
        assert_eq!(span(120.0), "2 minutes");
        assert_eq!(span(180.0), "3 minutes");
        assert_eq!(span(102.0), "1:42");
        assert_eq!(span(65.0), "1:05");
        assert_eq!(span(42.4), "42 seconds");
        assert_eq!(span(-3.0), "0 seconds");
    }

    #[test]
    fn every_calling_has_its_notice_and_a_picture_of_its_own_spell() {
        for c in Calling::ALL {
            let (icon, title) = words(c);
            assert!(icon.starts_with("spell_"), "{icon}");
            assert!(title.ends_with("at your call"), "{title}");
        }
    }
}
