//! The effect catalog: step 1 of crafting a spell ("what it does"). Each effect belongs to a
//! subclass and is a preset of the seven dials, so effects from different subclasses combine
//! (combine.rs) and anything with a dark ingredient is dark.

use serde::{Deserialize, Serialize};

use crate::dials::{Dials, Pole};
use crate::schools::{Element, Subclass};

/// Which way a force vector points, taken from the cast (magic-system.md section 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForceDir {
    /// Away from the caster (or the blast's center): push back, knock over.
    Away,
    /// Toward the caster: pull, fetch, grapple.
    Toward,
    /// Up against gravity: lift, throw into the air, hover.
    Up,
    /// Down: slam, pin to the ground, force to their knees.
    Down,
}

/// What an effect does when it lands.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum EffectKind {
    /// Elemental harm: damage plus the element's status.
    Harm { element: Element },
    /// A force vector; `strength` scales the push (1 = a hard shove).
    Force { dir: ForceDir, strength: f32 },
    /// Restore health.
    Heal,
    /// An absorbing shield on the target.
    Ward,
    /// The target's time runs faster (factor > 1) or slower (< 1).
    TimeScale { factor: f32 },
    /// Short teleport of the caster to where it aims (space.rs).
    Blink { dark: bool },
    /// A door through space: one end where it aims, the next cast its other end (space.rs).
    Portal,
    /// The caster slides back along the last seconds of its path (space.rs).
    Recall,
    /// Take hold of a thing or a creature with force, hold it before the hand and throw it
    /// where the caster aims (kinesis.rs).
    Grip,
    /// Unseen: perception skips the target.
    Veil,
    /// Light that reveals and blinds.
    Light,
    /// Terrify: flee, fight badly.
    Fear,
    /// Anger drains away.
    Calm,
    /// Life leaves the target and comes to the caster.
    Drain,
    /// Rough stone rises from the ground (Shaping): a wall, a pillar or a step, solid to
    /// everything (stone.rs).
    Stone,
    /// The dead rise and serve: a fallen body stands as a thrall, or bones climb out of the
    /// ground (undead.rs).
    Raise,
    /// Copies of the caster that fool its foes and break at a touch (minds.rs).
    Phantasm,
    /// A creature fights for the caster for a while (minds.rs).
    Command,
    /// A creature attacks whatever is near, friend or foe (minds.rs).
    Wrath,
    /// A sword of hard light (Shaping's conjured blade, blades.rs): the cast type makes it a
    /// flying glintblade, a phalanx over the head, a bladefall, a spirit blade that fights
    /// beside its caster or a blade in the hand.
    Blade,
    /// A pact's demons (Pactbinding, demons.rs): the cast type makes it a hellgate they pour
    /// out of, or a demonic meteor they leap out of.
    Demon,
    /// Living wood (Vitalism's Wilds, wilds.rs): the cast type makes it roots that burst up
    /// and hold, a seed that bursts into them, a thorn hedge, bark skin or a treant.
    Wilds,
    /// Bone out of the ground (Necromancy's Undeath, bones.rs): the cast type makes it a prison
    /// of ribs that closes over a foe, a spear that pierces a line, a ribcage across a way,
    /// bone armour or a bone dragon (dragon.rs).
    Bone,
    /// The air moved by will (Shaping's Wind, wind.rs): the cast type makes it a gust that
    /// blows clouds away, a leap, a rising column, a windride, a wall of air that turns thrown
    /// spells aside or a cyclone that takes up what is thrown into it.
    Wind,
}

/// One entry of the effect catalog.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EffectDef {
    /// Short key used in spell data and the API (`fire`, `push`, `heal`).
    pub key: &'static str,
    pub name: &'static str,
    pub subclass: Subclass,
    pub kind: EffectKind,
    pub description: &'static str,
}

impl EffectDef {
    /// The effect as dials, per unit of power.
    pub fn dials(&self) -> Dials {
        match self.kind {
            EffectKind::Harm { element } => element.dials(),
            EffectKind::Force { dir, strength } => match dir {
                ForceDir::Away | ForceDir::Up => Dials::pole(Pole::Push, strength),
                ForceDir::Toward | ForceDir::Down => Dials::pole(Pole::Pull, strength),
            },
            EffectKind::Heal => Dials::pole(Pole::Grow, 1.0),
            EffectKind::Ward => Dials::pole(Pole::Push, 0.5) + Dials::pole(Pole::Form, 0.5),
            EffectKind::TimeScale { factor } => {
                if factor >= 1.0 {
                    Dials::pole(Pole::Fast, 1.0)
                } else {
                    Dials::pole(Pole::Slow, 1.0)
                }
            }
            EffectKind::Blink { .. } => Dials::pole(Pole::Far, 1.0),
            EffectKind::Portal => Dials::pole(Pole::Far, 1.0) + Dials::pole(Pole::Form, 0.4),
            EffectKind::Recall => Dials::pole(Pole::Far, 0.6) + Dials::pole(Pole::Slow, 0.6),
            EffectKind::Grip => Dials::pole(Pole::Pull, 0.7) + Dials::pole(Pole::Form, 0.3),
            EffectKind::Veil => Dials::pole(Pole::Veil, 1.0),
            EffectKind::Light => Dials::pole(Pole::Heat, 0.3) + Dials::pole(Pole::Reveal, 0.8),
            EffectKind::Fear => Dials::pole(Pole::Reveal, 0.4) + Dials::pole(Pole::Cold, 0.2),
            EffectKind::Calm => Dials::pole(Pole::Veil, 0.4) + Dials::pole(Pole::Grow, 0.2),
            EffectKind::Drain => Dials::pole(Pole::Wither, 0.7) + Dials::pole(Pole::Near, 0.7),
            EffectKind::Stone => Dials::pole(Pole::Form, 1.0) + Dials::pole(Pole::Push, 0.2),
            EffectKind::Raise => Dials::pole(Pole::Wither, 0.8) + Dials::pole(Pole::Form, 0.4),
            EffectKind::Phantasm => Dials::pole(Pole::Veil, 0.7) + Dials::pole(Pole::Form, 0.5),
            EffectKind::Command => Dials::pole(Pole::Reveal, 0.8) + Dials::pole(Pole::Pull, 0.4),
            EffectKind::Wrath => Dials::pole(Pole::Veil, 0.6) + Dials::pole(Pole::Heat, 0.4),
            EffectKind::Blade => Dials::pole(Pole::Push, 0.8) + Dials::pole(Pole::Form, 0.5),
            EffectKind::Demon => Dials::pole(Pole::Heat, 0.6) + Dials::pole(Pole::Form, 0.6),
            EffectKind::Wilds => Dials::pole(Pole::Grow, 0.8) + Dials::pole(Pole::Form, 0.6),
            EffectKind::Bone => Dials::pole(Pole::Wither, 0.6) + Dials::pole(Pole::Form, 0.8),
            EffectKind::Wind => Dials::pole(Pole::Push, 0.7) + Dials::pole(Pole::Fast, 0.5),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.subclass.is_dark()
    }

    /// The element of a harm effect.
    pub fn element(&self) -> Option<Element> {
        match self.kind {
            EffectKind::Harm { element } => Some(element),
            EffectKind::Drain => Some(Element::Blood),
            _ => None,
        }
    }

    /// Hurts whoever it lands on (so safeguard and target filters matter).
    pub fn harmful(&self) -> bool {
        matches!(
            self.kind,
            EffectKind::Harm { .. }
                | EffectKind::Drain
                | EffectKind::Fear
                | EffectKind::Command
                | EffectKind::Wrath
                | EffectKind::Blade
                | EffectKind::Demon
                | EffectKind::Wilds
                | EffectKind::Bone
                | EffectKind::Force { .. }
                | EffectKind::TimeScale { factor: ..1.0 }
        )
    }
}

const fn def(
    key: &'static str,
    name: &'static str,
    subclass: Subclass,
    kind: EffectKind,
    description: &'static str,
) -> EffectDef {
    EffectDef {
        key,
        name,
        subclass,
        kind,
        description,
    }
}

/// Every effect a spell can be built from.
pub const EFFECTS: &[EffectDef] = &[
    // Evocation: the clean elements.
    def(
        "fire",
        "Fire",
        Subclass::Evocation,
        EffectKind::Harm {
            element: Element::Fire,
        },
        "Burns and spreads: sets targets and dry fuel alight.",
    ),
    def(
        "frost",
        "Frost",
        Subclass::Evocation,
        EffectKind::Harm {
            element: Element::Frost,
        },
        "Chills and slows; five stacks freeze the target solid.",
    ),
    def(
        "storm",
        "Storm",
        Subclass::Evocation,
        EffectKind::Harm {
            element: Element::Storm,
        },
        "Lightning that stuns for a moment and jumps to the shocked and the wet.",
    ),
    // Malefice: the dark elements.
    def(
        "blood",
        "Blood",
        Subclass::Malefice,
        EffectKind::Harm {
            element: Element::Blood,
        },
        "Opens wounds that bleed, worse when the victim moves.",
    ),
    def(
        "blight",
        "Blight",
        Subclass::Malefice,
        EffectKind::Harm {
            element: Element::Blight,
        },
        "Rot and poison; the victim can't be healed while it lasts.",
    ),
    def(
        "shadow",
        "Shadow",
        Subclass::Malefice,
        EffectKind::Harm {
            element: Element::Shadow,
        },
        "Eats light and terrifies: the victim flees or drops their guard.",
    ),
    // Shaping: force vectors and passage.
    def(
        "push",
        "Push",
        Subclass::Shaping,
        EffectKind::Force {
            dir: ForceDir::Away,
            strength: 1.0,
        },
        "A force vector away from you: knock back, knock over, throw.",
    ),
    def(
        "pull",
        "Pull",
        Subclass::Shaping,
        EffectKind::Force {
            dir: ForceDir::Toward,
            strength: 1.0,
        },
        "A force vector toward you: fetch, drag an enemy in.",
    ),
    def(
        "lift",
        "Lift",
        Subclass::Shaping,
        EffectKind::Force {
            dir: ForceDir::Up,
            strength: 1.0,
        },
        "A force vector up: lift a crate, float an enemy helpless, hover.",
    ),
    def(
        "wind",
        "Wind",
        Subclass::Shaping,
        EffectKind::Wind,
        "The air itself, moved: from the hand a gust that throws back and blows mist, smoke \
         and poison cloud away; on yourself a leap onto a roof; over an area a rising column \
         that carries you up and lifts your enemies; as an aura you ride it, falling no faster \
         than a walk; as a wall it turns thrown spells aside; thrown, a cyclone that takes up \
         bodies, and the fire, lightning or frost thrown into it.",
    ),
    def(
        "slam",
        "Slam",
        Subclass::Shaping,
        EffectKind::Force {
            dir: ForceDir::Down,
            strength: 1.2,
        },
        "A force vector down: pin to the ground, crush.",
    ),
    def(
        "stone",
        "Stone",
        Subclass::Shaping,
        EffectKind::Stone,
        "Rough stone rises from the ground: a wall, a pillar or a step that stops what hits it.",
    ),
    def(
        "blink",
        "Blink",
        Subclass::Shaping,
        EffectKind::Blink { dark: false },
        "Step through space to a point in sight, onto a ledge if you aim at one.",
    ),
    def(
        "portal",
        "Portal",
        Subclass::Shaping,
        EffectKind::Portal,
        "Open a door through space: one end where you aim, the next cast its other end.",
    ),
    def(
        "recall",
        "Recall",
        Subclass::Shaping,
        EffectKind::Recall,
        "Slide back along the path you took in the last three seconds, whole again.",
    ),
    def(
        "grip",
        "Telekinesis",
        Subclass::Shaping,
        EffectKind::Grip,
        "Take hold of a thing with force: it comes to your hand and floats there while you hold \
         the spell; let go and it flies where you aim. With nothing in reach it tears a stone \
         out of the ground.",
    ),
    def(
        "blade",
        "Conjured blade",
        Subclass::Shaping,
        EffectKind::Blade,
        "A sword of hard light: thrown it flies point first, as an orbit it waits over your \
         head and strikes what comes near, as a rain blades fall along your aim, summoned it \
         fights beside you, on yourself it is in your hand.",
    ),
    // Vitalism: healing and wards.
    def(
        "heal",
        "Heal",
        Subclass::Vitalism,
        EffectKind::Heal,
        "Closes wounds and restores health.",
    ),
    def(
        "ward",
        "Ward",
        Subclass::Vitalism,
        EffectKind::Ward,
        "A shield that absorbs harm until it breaks.",
    ),
    def(
        "haste",
        "Haste",
        Subclass::Vitalism,
        EffectKind::TimeScale { factor: 1.35 },
        "Everything the target does is quicker.",
    ),
    def(
        "wilds",
        "Living wood",
        Subclass::Vitalism,
        EffectKind::Wilds,
        "Roots, thorns and bark: out of the ground roots burst up and hold, a seed bursts into \
         them where it lands, as a wall a thorn hedge grows, on yourself bark covers you, \
         summoned a treant walks.",
    ),
    // Necromancy.
    def(
        "drain",
        "Drain",
        Subclass::Necromancy,
        EffectKind::Drain,
        "Pulls the victim's life into the caster.",
    ),
    def(
        "raise",
        "Raise dead",
        Subclass::Necromancy,
        EffectKind::Raise,
        "The dead rise and serve: a fallen body stands for you, or bones climb out of the ground.",
    ),
    def(
        "bone",
        "Bone",
        Subclass::Necromancy,
        EffectKind::Bone,
        "Bone out of the ground: on a foe great ribs close over it and cage it, thrown a spear \
         of bone pierces all in its line, as a wall a ribcage bars the way, on yourself bone \
         armour turns blades, summoned a dragon of bones rises and flies.",
    ),
    // Pactbinding: chains and dark passage.
    def(
        "chains",
        "Chains",
        Subclass::Pactbinding,
        EffectKind::Force {
            dir: ForceDir::Down,
            strength: 1.6,
        },
        "Iron chains: out of the floor they bind and pin, on a bolt they hook and drag, hopping \
         from foe to foe they bind their fates together.",
    ),
    def(
        "slow",
        "Slow",
        Subclass::Pactbinding,
        EffectKind::TimeScale { factor: 0.45 },
        "The victim's time drags: every move is slow.",
    ),
    def(
        "shadow_step",
        "Shadow step",
        Subclass::Pactbinding,
        EffectKind::Blink { dark: true },
        "Step from one shadow to another.",
    ),
    def(
        "demon",
        "Summon demon",
        Subclass::Pactbinding,
        EffectKind::Demon,
        "A pact's demons: a hellgate that hounds and imps pour out of, or a meteor that bursts \
         into imps.",
    ),
    // Illusion.
    def(
        "veil",
        "Veil",
        Subclass::Illusion,
        EffectKind::Veil,
        "Light bends around the target: guards look straight through.",
    ),
    def(
        "light",
        "Light",
        Subclass::Illusion,
        EffectKind::Light,
        "A light that reveals the hidden and dazzles the near.",
    ),
    def(
        "calm",
        "Calm",
        Subclass::Illusion,
        EffectKind::Calm,
        "Anger drains away; a fight may end.",
    ),
    def(
        "phantasm",
        "Phantasm",
        Subclass::Illusion,
        EffectKind::Phantasm,
        "Copies of you that fool your foes and break into glass at a touch.",
    ),
    // Domination.
    def(
        "fear",
        "Fear",
        Subclass::Domination,
        EffectKind::Fear,
        "Terror: the target flees or freezes.",
    ),
    def(
        "command",
        "Command",
        Subclass::Domination,
        EffectKind::Command,
        "The creature fights for you until the hold lets go.",
    ),
    def(
        "wrath",
        "Wrath",
        Subclass::Domination,
        EffectKind::Wrath,
        "Blind rage: it strikes at whatever is near, friend or foe.",
    ),
];

/// The effect with this key.
pub fn effect(key: &str) -> Option<&'static EffectDef> {
    EFFECTS.iter().find(|e| e.key == key)
}

/// The harm effect of an element.
pub fn element_effect(e: Element) -> &'static EffectDef {
    effect(e.key()).expect("every element has an effect")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_every_subclass_has_effects() {
        for (i, a) in EFFECTS.iter().enumerate() {
            for b in &EFFECTS[i + 1..] {
                assert_ne!(a.key, b.key);
            }
            assert!(a.dials().depth() >= 1, "{}", a.key);
        }
        for s in Subclass::ALL {
            assert!(EFFECTS.iter().any(|e| e.subclass == s), "{s:?}");
        }
        for e in Element::ALL {
            assert_eq!(element_effect(e).element(), Some(e));
            assert_eq!(element_effect(e).is_dark(), e.is_dark());
        }
    }
}
