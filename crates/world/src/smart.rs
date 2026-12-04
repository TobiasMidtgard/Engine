//! Smart objects: the places in the world where people do things. A bed to sleep in, a chair
//! at the inn, a market stall, the smith's anvil, a field to hoe. The scene puts a [`UseSpot`]
//! on an entity whose transform is where the user stands, sits or lies (facing its forward,
//! −Z); the NPC module's daily schedules pick spots by kind, owner and hours, walk there,
//! [`SpotTaken`] them and play their action, as the Creation Kit's furniture and idle markers
//! and The Sims' advertising objects do. The player uses the same spots through
//! [`crate::Interactable`].

use engine_core::prelude::*;

use crate::clock::hour_in;

/// What a spot is for. Schedules ask for a kind ("sleep in a bed I own").
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotKind {
    #[default]
    Bed,
    Chair,
    /// Stand behind it and sell.
    Stall,
    /// Behind the bar or shop counter.
    Counter,
    Anvil,
    /// Cook or warm up.
    Hearth,
    Workbench,
    /// Hoe, sow, reap.
    Field,
    /// Pray.
    Altar,
    /// Stand guard, keep watch.
    Post,
    /// Lean, chat, wait: a wall, a well, a fence.
    Lean,
    /// Anything a game adds ("loom", "fishing_spot").
    Other(String),
}

/// A place where someone does something. The entity's transform is where the user is.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UseSpot {
    pub kind: SpotKind,
    /// Who may use it: an NPC's record id ("npc.ilse_moorcroft"), a household or a faction
    /// ("household.smith", "faction.city_watch"). Empty: anyone (a tavern chair).
    pub owner: String,
    /// When it is used, hours of the day `[from, to)`: a stall 8 to 18, a bed 22 to 6 (wraps
    /// past midnight); equal is all day.
    pub hours: [f32; 2],
    /// The animation the user plays here ("sleep", "sit", "hammer", "hoe"), by name.
    pub action: String,
    /// The room it is in, by [`crate::Room::name`] (empty outside), so a schedule can ask for
    /// "a chair in the taproom" without a spatial query.
    pub room: String,
}

impl Default for UseSpot {
    fn default() -> Self {
        Self {
            kind: SpotKind::Bed,
            owner: String::new(),
            hours: [0.0, 0.0],
            action: String::new(),
            room: String::new(),
        }
    }
}

impl UseSpot {
    pub fn new(kind: SpotKind) -> Self {
        Self {
            kind,
            ..Default::default()
        }
    }

    pub fn owned_by(mut self, owner: impl Into<String>) -> Self {
        self.owner = owner.into();
        self
    }

    pub fn during(mut self, from: f32, to: f32) -> Self {
        self.hours = [from, to];
        self
    }

    /// Is it in use hours at `hour` (0..24)?
    pub fn open_at(&self, hour: f64) -> bool {
        hour_in(hour, self.hours[0] as f64, self.hours[1] as f64)
    }

    /// May `who` use it (their own id, or a household or faction they belong to)?
    pub fn usable_by<'a>(&self, mut who: impl Iterator<Item = &'a str>) -> bool {
        self.owner.is_empty() || who.any(|w| w == self.owner)
    }
}

/// On a [`UseSpot`] someone has claimed (is walking to or using), so nobody else takes it. The
/// claimer removes it when done. Not saved: claims are made again after a load.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpotTaken {
    pub by: Entity,
}

pub(crate) fn register(app: &mut App) {
    app.register_component::<UseSpot>(
        "Where someone does something (the transform is where they stand, sit or lie): kind \
         (bed, chair, stall, counter, anvil, hearth, workbench, field, altar, post, lean, or \
         {\"other\": name}), owner (NPC, household or faction id; empty = anyone), hours [from, \
         to), action (animation), room.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_keep_hours_and_owners() {
        let bed = UseSpot::new(SpotKind::Bed)
            .owned_by("npc.mara")
            .during(22.0, 6.0);
        assert!(bed.open_at(23.5) && bed.open_at(2.0) && !bed.open_at(12.0));
        assert!(bed.usable_by(["npc.mara"].into_iter()));
        assert!(!bed.usable_by(["npc.tom", "household.smith"].into_iter()));
        let chair = UseSpot::new(SpotKind::Chair);
        assert!(chair.open_at(12.0) && chair.usable_by(std::iter::empty()));
        let json = serde_json::to_value(UseSpot::new(SpotKind::Other("loom".into()))).unwrap();
        assert_eq!(json["kind"], serde_json::json!({"other": "loom"}));
        let anvil: UseSpot = serde_json::from_value(serde_json::json!({"kind": "anvil"})).unwrap();
        assert_eq!(anvil.kind, SpotKind::Anvil);
    }
}
