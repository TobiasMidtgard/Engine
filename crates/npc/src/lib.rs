#![doc = include_str!("../README.md")]

pub mod agent;
pub mod aim;
pub mod alms;
pub mod animal_body;
mod api;
pub mod art;
pub mod bark;
pub mod bear;
pub mod besiege;
pub mod birds;
pub mod boats;
pub mod brain;
pub mod busker;
pub mod camp;
pub mod catch;
pub mod chat;
pub mod chores;
pub mod cold;
pub mod combat;
pub mod companion;
pub mod crafts;
pub mod crier;
pub mod crowd;
pub mod cutpurse;
pub mod danger;
pub mod daybench;
pub mod days;
pub mod dead;
pub mod deer;
pub mod demo;
pub mod den;
pub mod difficulty;
pub mod disguise;
pub mod drove;
pub mod errands;
pub mod evening;
pub mod faction;
pub mod farming;
pub mod features;
pub mod ferry;
pub mod fetch;
pub mod funeral;
pub mod grenade;
pub mod guard;
pub mod habitat;
pub mod hands;
pub mod haul;
pub mod hawker;
pub mod hunt;
pub mod hurt;
pub mod instinct;
pub mod intent_body;
pub mod lamp;
pub mod laundry;
pub mod law;
pub mod learning;
pub mod limewash;
pub mod lob;
pub mod locomotion;
pub mod market;
pub mod merry;
pub mod minds;
pub mod nav;
pub mod notice;
pub mod pack;
pub mod pair;
pub mod passing;
pub mod perception;
pub mod play;
pub mod populace;
pub mod raid;
pub mod raising;
pub mod regard;
pub mod rest;
pub mod roads;
pub mod seed;
pub mod service;
pub mod shelter;
mod shift;
pub mod shops;
pub mod showers;
pub mod skills;
pub mod smoke;
pub mod snow;
pub mod social;
pub mod sounder;
pub mod squad;
pub mod stalk;
pub mod stocks;
pub mod storm;
pub mod street;
pub mod tactics;
pub mod tavern;
pub mod town_dog;
pub mod trades;
pub mod training;
pub mod vigilance;
pub mod visuals;
pub mod warren;
pub mod watch;
pub mod waterside;
pub mod wedding;
pub mod wildlife;
pub mod word;
pub mod world_model;
pub mod wounds;
pub mod young;

pub use agent::{
    AlertLevel, AttackPhase, Defense, Npc, NpcAction, NpcBrain, NpcClock, NpcCombat, NpcMotor,
    NpcOrder, NpcRole, NpcSettings, NpcVitals, NpcWeapon, WeaponStyle,
};
pub use combat::Downed;
pub use faction::{Faction, Factions, Squad};
pub use features::ExplosiveProp;
pub use grenade::Grenades;
pub use intent_body::IntentBody;
pub use learning::{OpponentModel, OpponentModels};
pub use locomotion::{FootKind, Footfall, MoverState, SelfPropelled};
pub use minds::Spellbound;
pub use nav::{NavAgent, NavGrid, NavSettings, PathStatus};
pub use perception::{BodyHeight, Known, NpcMemory, Perceivables};
pub use seed::Seed;
pub use skills::{NpcSkills, Perception};
pub use squad::{AttackTokens, ReviveClaims, SquadSettings};
pub use training::SparringPost;
pub use visuals::{IntentMarker, Part, StandIn, StandInPart};
pub use wildlife::{
    Animal, AnimalMind, AnimalState, BirdFlight, Herd, PackRole, Species, WildlifeSettings,
};
pub use world_model::{CoverPoint, TacticalWorld, WorldModelSettings};

use engine_core::prelude::*;
use engine_world::SaveAppExt;
use engine_world::WorldShiftSet;

/// System sets of the NPC module, in `FixedUpdate` (all inside `SimSet::Input`, except the
/// fallback mover and hit resolution in `SimSet::Gameplay`).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NpcSet {
    /// World model, clocks, perceivables.
    Prepare,
    /// Senses and memory.
    Perceive,
    /// Squads, decisions, movement intents, attack starts, defenses.
    Decide,
    /// Fallback mover, hit resolution, damage.
    Act,
    /// Pose stand-in bodies and intent markers (`SimSet::PostPhysics`).
    Show,
}

/// NPC AI: perception, memory, tactics, squads, combat, wildlife. See the crate docs.
pub struct NpcPlugin;

impl Plugin for NpcPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(faction::default_factions())
            .init_resource::<NpcSettings>()
            .init_resource::<SquadSettings>()
            .init_resource::<WorldModelSettings>()
            .init_resource::<TacticalWorld>()
            .init_resource::<NavGrid>()
            .init_resource::<nav::NavLinks>()
            .init_resource::<roads::NavRoads>()
            // A villager marked `Saved` keeps her day and her walk across saves and unloads.
            .save_component::<days::Resident>()
            .save_component::<days::ResidentState>()
            .save_component::<errands::Errand>()
            .save_component::<camp::Bandit>()
            .save_component::<wounds::Bearing>()
            .save_component::<companion::Companion>()
            .init_resource::<camp::Gangs>()
            .init_resource::<Perceivables>()
            .init_resource::<AttackTokens>()
            .init_resource::<ReviveClaims>()
            .init_resource::<smoke::SmokeClouds>()
            .init_resource::<grenade::Grenades>()
            .init_resource::<lob::Lobs>()
            .init_resource::<bark::Barks>()
            .init_resource::<law::Crimes>()
            .init_resource::<chat::Chats>()
            .init_resource::<word::Word>()
            .init_resource::<danger::Dangers>()
            .init_resource::<watch::Night>()
            .init_resource::<dead::Deaths>()
            .init_resource::<regard::Regards>()
            .init_resource::<notice::Notices>()
            .init_resource::<disguise::Disguises>()
            .init_resource::<play::Plays>()
            .init_resource::<merry::Dances>()
            .init_resource::<tavern::Taverns>()
            .init_resource::<passing::Passing>()
            .init_resource::<ferry::Ferries>()
            .init_resource::<boats::Boats>()
            .init_resource::<market::Markets>()
            .init_resource::<stocks::Stocks>()
            .init_resource::<hurt::Hurt>()
            .init_resource::<funeral::Funerals>()
            .init_resource::<wedding::Weddings>()
            .init_resource::<laundry::Laundry>()
            .init_resource::<crier::Criers>()
            .init_resource::<farming::Farming>()
            .init_resource::<fetch::Wells>()
            .init_resource::<haul::Haul>()
            .init_resource::<lamp::Lamps>()
            .init_resource::<busker::Busking>()
            .init_resource::<hawker::Hawkers>()
            .init_resource::<chores::Chores>()
            .init_resource::<evening::Evenings>()
            .init_resource::<showers::Showers>()
            .init_resource::<shops::Shops>()
            .init_resource::<crafts::Crafts>()
            .init_resource::<limewash::Limewash>()
            .init_resource::<street::Street>()
            .init_resource::<street::Cookouts>()
            .init_resource::<daybench::Daybench>()
            .init_resource::<alms::Alms>()
            .init_resource::<hands::Hands>()
            .init_resource::<cold::Cold>()
            .init_resource::<catch::Catch>()
            .init_resource::<snow::Snow>()
            .init_resource::<service::Service>()
            .init_resource::<raising::Raising>()
            .init_resource::<storm::Storm>()
            .init_resource::<cutpurse::Cutpurses>()
            .init_resource::<town_dog::TownCues>()
            .init_resource::<waterside::Waterside>()
            .init_resource::<minds::Beaten>()
            .init_resource::<minds::Sleepers>()
            .init_resource::<besiege::Volleys>()
            .init_resource::<pair::Beats>()
            .init_resource::<squad::ShotTokens>()
            .init_resource::<OpponentModels>()
            .init_resource::<WildlifeSettings>()
            .init_resource::<seed::SeedsGiven>()
            .init_resource::<habitat::AmbientCells>()
            .register_component::<Npc>(
                "An AI fighter: home and patrol radius, active flag, preferred range override. \
                 Adds skills, perception, weapon, vitals, faction and runtime state.",
            )
            .register_component::<NpcSkills>(
                "NPC skills: reaction_time (s), accuracy, logic (tactics), aggression, courage, \
                 defense (block/parry/dodge), awareness, teamwork, learning, agility. 0..1.",
            )
            .register_component::<Perception>(
                "Senses: sight range (m), field of view (deg), hearing multiplier, eye height, \
                 seconds to detect, memory seconds.",
            )
            .register_component::<NpcWeapon>(
                "Weapon: melee or ranged, damage, reach/range (m), windup/recovery/cooldown (s), \
                 spread (deg), projectile speed, shield.",
            )
            .register_component::<NpcVitals>("Health, poise (stagger balance 0..1), downed flag.")
            .register_component::<NpcMotor>(
                "Body and speeds: walk/run/sprint (m/s), acceleration, turn rate, dash, radius, height.",
            )
            .register_component::<Faction>("Team id. Put it on the player too (0 = player).")
            .register_component::<Squad>(
                "Squad id: squad mates share sightings, take turns attacking, suppress and flank.",
            )
            .register_component::<Spellbound>(
                "What spells do to this mind (engine_world::MindEffect): fear, calm, veil, command, frenzy, each until a world time.",
            )
            .register_component::<ExplosiveProp>(
                "Explodes when damaged: radius (m), damage, health. NPCs shoot it near enemies.",
            )
            .register_component::<Animal>(
                "An animal: species (deer, rabbit, wolf, bird), home, roaming range (m), \
                 skittishness (flight distance multiplier), male. Body, footsteps, faction and \
                 health come from the species.",
            )
            .register_component::<StandIn>(
                "Stand-in body posed from the AI state: color (sRGB hex, default from faction or \
                 species), plain (no alert orb or skill band).",
            )
            .register_component::<SparringPost>(
                "Training post that swings at `target` on an uneven beat; counts blocks, parries, dodges and hits.",
            )
            .register_component::<Herd>(
                "Herd id: animals with the same id graze, move and flee together (herd, pack, flock).",
            )
            .register_component::<wounds::Bearing>(
                "How someone carries an old hurt: lame [left, right] (0..1, a limp), sling \
                 [left, right] (0..1, the arm in a sling), slumped (sitting slumped). Played on \
                 any person's animation body.",
            )
            .register_component::<companion::Companion>(
                "Travels with a leader (npc.companion): command follow / wait / attack / gone, \
                 approval −100..100, former faction.",
            )
            .register_component::<days::Resident>(
                "Someone who lives by a schedule on the game clock: id (owner name of its use \
                 spots), groups (household, faction), home room, schedule {blocks: [{from, to, \
                 activity (sleep, eat, work, inn, worship, wander, shelter, guard), spots, room, \
                 days, shelter_in_rain}], week}.",
            )
            .register_component::<days::ResidentState>(
                "What a resident is doing: block, activity, sheltering, target spot position, \
                 phase (new, going, using, idle), action. Saved, so a walk under way goes on.",
            )
            .register_resource::<roads::NavRoads>(
                "Roads walkers follow on long trips: points (X/Z) and edges between them; add \
                 one with add_road(points). Residents go by road when a trip is over 80 m.",
            )
            .register_resource::<nav::NavLinks>(
                "Navigation links walking can't make (ladders, jumps): a, b, both_ways, kind \
                 (ladder, jump), cost (m). Paths take them; residents climb ladders.",
            )
            .register_component::<Footfall>(
                "Footsteps sent by the NPC fallback mover: foot kind, mass (kg), print size, stride.",
            )
            .register_resource::<NpcSettings>(
                "NPC module settings: built-in locomotion, hit resolution, think rate, LOD distance, \
                 intent overlay, showcase revive timer (s), squad mates reviving the downed \
                 (ally_revive_secs, 0 = off; ally_revive_health 0..1; ally_revive_range m).",
            )
            .register_resource::<WildlifeSettings>(
                "Wildlife: enabled, respawn_secs (killed animals return), thirst_secs, hunger_secs \
                 (wolf packs hunt again), skittishness (all flight distances), howl.",
            )
            .register_resource::<Factions>("Which factions are allied and which never attack.")
            .register_resource::<SquadSettings>(
                "Squad tactics: max simultaneous melee attackers, attack-turn length, callout range.",
            )
            .configure_sets(
                FixedUpdate,
                (NpcSet::Prepare, NpcSet::Perceive, NpcSet::Decide)
                    .chain()
                    .in_set(SimSet::Input),
            )
            .configure_sets(FixedUpdate, NpcSet::Act.in_set(SimSet::Gameplay))
            .configure_sets(FixedUpdate, NpcSet::Show.in_set(SimSet::PostPhysics))
            .add_systems(
                FixedUpdate,
                (
                    (
                        seed::seed_bodies,
                        visuals::character::request_appearances,
                        world_model::rebuild_world_model,
                        nav::door_links,
                        wildlife::init_animals,
                        rest::rest_far_agents,
                        nav::warm_nav,
                        perception::tick_clocks,
                        minds::take_minds,
                        perception::collect_perceivables,
                    )
                        .chain()
                        .in_set(NpcSet::Prepare),
                    // Residents' days: after the far ones are put to rest, sharing that step's
                    // command sync (its spot claims), before the grid is warmed.
                    (
                        errands::hear_the_fire,
                        law::hear_crimes,
                        law::take_sides,
                        danger::stand_to,
                        days::live_days,
                        crowd::move_crowds,
                    )
                        .chain_ignore_deferred()
                        .after_ignore_deferred(rest::rest_far_agents)
                        .before(nav::warm_nav)
                        .in_set(NpcSet::Prepare),
                    // Both touch `NpcVitals` (fighters' and animals'), so they are chained:
                    // nothing in this schedule runs in an order the scheduler picks
                    // (`tests/schedule_order.rs`).
                    (perception::perceive, wildlife::animal_senses)
                        .chain()
                        .in_set(NpcSet::Perceive),
                    (
                        squad::plan_squads,
                        camp::run_gangs,
                        companion::lead_companions,
                        errands::wake_on_blows,
                        learning::learn_aims,
                        combat::notice_attacks,
                        combat::defend,
                        brain::think_and_act,
                        companion::companion_stance,
                        drove::steer_droves,
                        wildlife::animal_think,
                        wildlife::animal_bites,
                        intent_body::drive_bodies,
                        wounds::show_bearing,
                    )
                        .chain()
                        .in_set(NpcSet::Decide),
                    (
                        locomotion::fallback_move,
                        combat::resolve_attacks,
                        lob::fly_lobs,
                        combat::apply_damage,
                        features::explosives,
                        grenade::fly_grenades,
                        combat::revive,
                        smoke::smoke_clouds,
                        training::swing_posts,
                    )
                        .chain()
                        .in_set(NpcSet::Act),
                    (
                        visuals::build_stand_ins,
                        visuals::pose_stand_ins,
                        visuals::character::write_bodies,
                        visuals::character::wear,
                        visuals::intent_markers,
                        training::build_posts,
                        training::pose_posts,
                        art::arena::flicker_fires,
                        smoke::show_clouds,
                        grenade::show_grenades,
                    )
                        .chain()
                        .in_set(NpcSet::Show),
                    // Off the chain, so its Commands add no sync point: a coat lands at the
                    // step's end, once per stand-in part. It only reads meshes and renderers
                    // the Show systems write, so running before or after them moves a coat by
                    // a step at most, and coats are drawn, never simulated.
                    visuals::fur::export_wild_coats
                        .ambiguous_with(NpcSet::Show)
                        .in_set(NpcSet::Show),
                ),
            )
            // Crowds fill their districts off the fixed step (spawning there would add a sync
            // point to the simulation).
            .add_systems(Update, crowd::fill_districts)
            // Barks said aloud (off the fixed step: lines are for ears, not the simulation).
            .add_message::<engine_world::SpokenLine>()
            .add_systems(Update, bark::voice_barks)
            .add_systems(Update, habitat::keep_ambient_life)
            // Farm dogs pen their flocks at dusk and let them out in the morning.
            .add_systems(Update, drove::pen_flocks)
            // Re-anchoring: what NPCs and animals keep in world space follows the world.
            .add_systems(
                PostUpdate,
                (
                    shift::shift_agents,
                    shift::shift_wildlife,
                    shift::shift_world_model,
                    shift::shift_rpg,
                )
                    .in_set(WorldShiftSet::Apply),
            );
        // Sync points of their own between the NPC sets: what Prepare spawns and inserts
        // (seeds, new animals, appearances) is there for Perceive, and what Perceive inserts
        // for Decide, when the fixed step keeps only its set boundaries' sync points
        // (`ENGINE_FIXED_SYNC=sets`, fixed-step-chain.md). By default Bevy puts them where the
        // commands need them, and two more would be barriers for nothing.
        if engine_core::app::set_sync_points() {
            app.add_systems(
                FixedUpdate,
                (
                    ApplyDeferred
                        .after(NpcSet::Prepare)
                        .before(NpcSet::Perceive),
                    ApplyDeferred.after(NpcSet::Perceive).before(NpcSet::Decide),
                )
                    .in_set(SimSet::Input),
            );
        }
        api::register(app);
    }
}
