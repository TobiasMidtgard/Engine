//! Hunting (G15, engine-design/rpg-gap-plan/hunting-rpg.md, after Red Dead 2's pelts and
//! Kingdom Come's hunts).
//!
//! * **Wounds** ([`Wounds`]): every blow a body takes is counted with its kind, so how it died
//!   is known when it is skinned.
//! * **Clean kills** ([`grade`]): a pelt or hide is Masterwork ("perfect") from one clean
//!   blow (an arrow, a bolt, a blade), Fine from a few, and Common when the body was hacked
//!   about, crushed or burned (and it gives less meat). A big animal killed with a club is never
//!   better than Common; a rabbit or a rat doesn't care.
//! * **Rot** ([`rot`]): a body lies a game day before it starts to go (Common from then, half
//!   the meat), and three before there is nothing worth taking.
//! * **Reading tracks** ([`track_limit_h`]): how old a track you can still read: twenty game
//!   minutes a point of Perception (one lower tired, two exhausted), twice with the Bows
//!   skill's Hunter perk, half in rain.

use engine_core::prelude::*;
use engine_world::{DamageEvent, DamageKind};
use serde::{Deserialize, Serialize};

use crate::craft::Quality;
use crate::skills::Skills;
use crate::stats::{Attributes, Progress};

/// A body lies this long before it starts to rot, and this long before it has rotted.
pub const ROT_START_H: f64 = 24.0;
pub const ROTTED_H: f64 = 72.0;

/// The blows a body took. Kept on any body hit but the player's.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wounds {
    /// Blows landed (bleeding is not a blow).
    pub blows: u32,
    /// What kinds of blow (bit per `DamageKind`).
    pub kinds: u16,
    /// The heaviest blow.
    pub worst: f32,
}

fn bit(k: DamageKind) -> u16 {
    1 << (k as u16)
}

impl Wounds {
    pub fn took(&self, k: DamageKind) -> bool {
        self.kinds & bit(k) != 0
    }
}

/// How big an animal is, for the weapon that keeps its pelt (Red Dead's classes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Size {
    /// Rabbits, rats, birds: anything keeps them.
    Small,
    /// Foxes, wolves, deer, boar.
    Large,
    /// Bears, elk, oxen.
    Massive,
}

/// A pelt's grade from how the body died: (quality, share of the meat kept, why).
pub fn grade(w: Option<&Wounds>, size: Size) -> (Quality, f32, &'static str) {
    let Some(w) = w else {
        // Dead of something that left no blow on it (the story's hand, a fall unseen).
        return (Quality::Fine, 1.0, "an unmarked body");
    };
    let ruinous = w.took(DamageKind::Fire) || w.took(DamageKind::Explosive);
    if ruinous {
        return (Quality::Common, 0.5, "burned and torn");
    }
    let clean = |k| k == DamageKind::Pierce || k == DamageKind::Slash;
    let only_clean = [
        DamageKind::Blunt,
        DamageKind::Ballistic,
        DamageKind::Cold,
        DamageKind::Magic,
        DamageKind::Fall,
    ]
    .into_iter()
    .all(|k| clean(k) || !w.took(k));
    let crushed = w.took(DamageKind::Blunt) || w.took(DamageKind::Fall);
    match size {
        Size::Small if w.blows <= 2 => (Quality::Masterwork, 1.0, "one clean blow"),
        Size::Small => (Quality::Fine, 1.0, "a few blows"),
        _ if crushed && size == Size::Massive => (Quality::Common, 0.75, "crushed"),
        _ if w.blows <= 1 && only_clean => (Quality::Masterwork, 1.0, "one clean blow"),
        _ if w.blows <= 3 && !crushed => (Quality::Fine, 1.0, "a few blows"),
        _ => (Quality::Common, 0.75, "hacked about"),
    }
}

/// What lying dead `hours` does: (a cap on the quality, share of the meat kept), or none when
/// nothing is left worth taking.
pub fn rot(hours: f64) -> Option<(Quality, f32)> {
    if hours >= ROTTED_H {
        None
    } else if hours >= ROT_START_H {
        Some((Quality::Common, 0.5))
    } else {
        Some((Quality::Masterwork, 1.0))
    }
}

/// "Perfect", "Good", "Poor" for a pelt of this quality.
pub fn pelt_word(q: Quality) -> &'static str {
    match q {
        Quality::Masterwork => "Perfect",
        Quality::Fine => "Good",
        Quality::Common => "Poor",
    }
}

/// How old a track this body can read, game hours: twenty minutes a point of Perception (less
/// weariness), twice with the Hunter perk, half in rain.
pub fn track_limit_h(
    attrs: Option<&Attributes>,
    skills: Option<&Skills>,
    needs: Option<&crate::survival::Needs>,
    raining: bool,
) -> f64 {
    let p = attrs.map_or(4, |a| a.perception) - needs.map_or(0, |n| n.perception_cut());
    let mut h = f64::from(p.max(1)) * 20.0 / 60.0;
    if skills.is_some_and(|s| s.has_perk("bows", "hunter")) {
        h *= 2.0;
    }
    if raining {
        h *= 0.5;
    }
    h
}

/// Every blow a body other than the player takes is counted (`Update`).
pub fn count_blows(
    mut commands: Commands,
    mut hits: MessageReader<DamageEvent>,
    mut bodies: Query<Option<&mut Wounds>, Without<Progress>>,
) {
    for h in hits.read() {
        if h.kind == DamageKind::Bleed || h.amount <= 0.0 {
            continue;
        }
        let Ok(w) = bodies.get_mut(h.target) else {
            continue;
        };
        match w {
            Some(mut w) => {
                w.blows += 1;
                w.kinds |= bit(h.kind);
                w.worst = w.worst.max(h.amount);
            }
            None => {
                if let Ok(mut ec) = commands.get_entity(h.target) {
                    ec.insert(Wounds {
                        blows: 1,
                        kinds: bit(h.kind),
                        worst: h.amount,
                    });
                }
            }
        }
    }
}

/// A game preserve (kind `preserve`): game killed in it is poached ([`poached`]). The game
/// places its ring.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PreserveDef {
    pub id: String,
    /// "the Reeve's Chase".
    pub name: String,
    /// Whose the game is (what skinned goods are marked stolen from).
    pub owner: String,
    pub region: String,
    /// The species that count, by name ("deer"; empty: any hunted game).
    pub game: Vec<String>,
    /// What the story says of it.
    pub line: String,
}

impl PreserveDef {
    /// Does killing a `species` here count?
    pub fn counts(&self, species: &str) -> bool {
        self.game.is_empty() || self.game.iter().any(|g| g.eq_ignore_ascii_case(species))
    }
}

/// A `species` killed by `who` in preserve `id`: the owner the body's skins go to (stolen), and
/// the event told; None if it isn't poaching (not a preserve, not game, not the player's kill).
pub fn poached(
    records: &crate::RpgRecords,
    id: &str,
    species: &str,
    who: Entity,
) -> Option<(String, crate::RpgEvent)> {
    let p = records.preserves.get(id)?;
    p.counts(species).then(|| {
        (
            p.owner.clone(),
            crate::RpgEvent::Poached {
                who,
                preserve: p.name.clone(),
                owner: p.owner.clone(),
                species: species.to_string(),
            },
        )
    })
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Wounds>(
        "The blows a body took (count, kinds as bits, the heaviest): how it died, for the pelt.",
    )
    .save_component::<Wounds>();
    app.add_systems(Update, count_blows.in_set(UpdateSet::Logic));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_arrow_keeps_a_perfect_pelt_and_a_club_or_fire_spoils_it() {
        let w = |blows, kinds: &[DamageKind]| Wounds {
            blows,
            kinds: kinds.iter().fold(0, |b, k| b | bit(*k)),
            worst: 10.0,
        };
        let arrow = w(1, &[DamageKind::Pierce]);
        assert_eq!(grade(Some(&arrow), Size::Large).0, Quality::Masterwork);
        let three = w(3, &[DamageKind::Slash]);
        assert_eq!(grade(Some(&three), Size::Large).0, Quality::Fine);
        let clubbed = w(2, &[DamageKind::Blunt]);
        assert_eq!(grade(Some(&clubbed), Size::Large).0, Quality::Common);
        assert_eq!(grade(Some(&clubbed), Size::Small).0, Quality::Masterwork);
        let burned = w(1, &[DamageKind::Fire]);
        assert_eq!(
            grade(Some(&burned), Size::Small),
            (Quality::Common, 0.5, "burned and torn")
        );
        assert_eq!(rot(10.0), Some((Quality::Masterwork, 1.0)));
        assert_eq!(rot(30.0), Some((Quality::Common, 0.5)));
        assert_eq!(rot(80.0), None);
    }
}
