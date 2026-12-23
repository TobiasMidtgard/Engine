//! Combinable magic (engine-design/spell-combination/magic-system.md, spell-combination.md):
//! a spell is data, woven from effects, shaped by a cast type and modifiers, chained by
//! stages, priced by complexity against a mastery budget, and run by a few shared kernels.
//!
//! | Module | What |
//! |---|---|
//! | [`dials`] | the seven domains and fourteen poles every effect is made of |
//! | [`schools`] | elements, statuses, classes and subclasses, mastery tiers, power |
//! | [`effects`] | the 34 effects |
//! | [`design`] | `SpellDesign`: effects + cast type + modifiers + stages, as JSON |
//! | [`combine`] | the combination table and the systemic fallback |
//! | [`compile`] | from a design and a caster to the numbers a spell flies with |
//! | [`growth`] | known spells growing with mastery |
//! | [`caster`] | casters, health for dummies, cast requests |
//! | [`runtime`] | casting, and the carriers: missiles, fields, beams, chains, rain |
//! | [`hits`] | what happens where a spell lands |
//! | [`status`] | element gauges, reactions, statuses |
//! | [`meet`] | spells that meet |
//! | [`stone`] | Shaping: stone walls, pillars, steps and grips that are physics bodies |
//! | [`summon`] | summoned golems, elementals and wisps that walk or float, fight and fall |
//! | [`tether`] | tethers: a link to one body that works each tick and snaps when stretched |
//! | [`tells`] | where a great spell will land, drawn on the ground while it is gathered |
//! | [`space`] | portals you see through and pass through, blink to the aim point, recall along your path |
//! | [`wards`] | wards you can see: shells, domes and ward walls that crack and shatter |
//! | [`undead`] | raise dead: thralls from fallen bodies, skeleton warriors and mages from the ground |
//! | [`minds`] | mirror images and decoys, command and wrath, fear that sends creatures running |
//! | [`blades`] | conjured blades (glintblade, phalanx, bladefall, spirit blade, bound blade) and imbued weapons |
//! | [`chains`] | pact chains: bindings out of the floor, hooks that drag, bonds that share pain |
//! | [`demons`] | a pact's demons: hellgates, demonic meteors, imps and hellhounds |
//! | [`wilds`] | living wood: roots that burst up and hold, seeds, thorn hedges, bark skin, treants |
//! | [`wilds_art`] | bark roots, thorns and leaves made in code |
//! | [`bones`] | bone out of the ground: prisons of ribs, bone spears, ribcage walls, bone armour |
//! | [`dragon`] | the bone dragon: its bones fly together, it flies, breathes grave frost, lands and bites |
//! | [`life`] | healing you can see: wounds shed and mended, revives, the dead burned, healing circles |
//! | [`life_art`] | the healing circle's blossom, painted in code |
//! | [`bone_art`] | bone, ribs and torn wing membrane made in code |
//! | [`looks`] | how spells look, through the particles module's API |
//! | [`player`] | the player's spell bar: keys 1-8, camera aim, charge, channel, place, HUD |
//! | [`crafter`] | the Spellcrafter: an altar where you build a spell in four steps, see its cost, watch it fly at a dummy and put it on a key |
//! | [`api`] | `magic.*` |
//! | [`demo`] | the Weaving hall |
//!
//! It talks to the rest of the engine only through `engine_world` contracts (damage,
//! impulses, ignition, smoke, noise, projectile traces, attack telegraphs, time scales) and
//! the particles module's public API.

pub mod api;
pub mod blades;
pub mod bone_art;
pub mod bones;
pub mod caster;
pub mod cataclysm;
pub mod chains;
pub mod combine;
pub mod compile;
pub mod crafter;
pub mod demo;
pub mod demons;
pub mod design;
pub mod dials;
pub mod dragon;
pub mod edge;
pub mod effects;
pub mod foe;
pub mod growth;
pub mod hits;
pub mod ice;
pub mod kinesis;
pub mod life;
pub mod life_art;
pub mod light;
pub mod light_art;
pub mod looks;
pub mod meet;
pub mod minds;
pub mod pact_art;
pub mod player;
pub mod runtime;
pub mod schools;
pub mod sky;
pub mod soft;
pub mod space;
pub mod spellbook;
pub mod status;
pub mod stone;
pub mod study;
pub mod summon;
pub mod tells;
pub mod tether;
pub mod undead;
pub mod walls;
pub mod wards;
pub mod wilds;
pub mod wilds_art;
pub mod wind;
pub mod wind_art;

use engine_core::prelude::*;
use engine_world::WorldShiftSet;

pub use caster::{
    Aim, BreakCast, CastOutcome, CastRequest, Casting, KnownSpell, Living, MagicCaster,
    MasteryGained, SpellCast, SpellChoice, Vitality,
};
pub use combine::{Recipe, Weave, weave};
pub use compile::{CastContext, Spell, compile};
pub use design::{CastType, Modifier, SpellDesign, Stage, TargetFilter, Trigger};
pub use growth::{Growth, grow};
pub use hits::{Mended, SpellHit};
pub use light::{Deathly, Lightshy, SpellLight};
pub use meet::SpellsMet;
pub use schools::{Element, Mastery, Power, Status, Subclass};
pub use sky::{Calling, Sky, SkyBolt, SkyTurned, Soaked};
pub use status::Afflictions;

/// System sets, in order inside the fixed step.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum MagicSet {
    /// Gather and release casts (in `SimSet::Gameplay`).
    Cast,
    /// Move carriers and find what they reach (in `SimSet::PostPhysics`).
    Carriers,
    /// Apply hits, run statuses.
    Hits,
    /// Spawn, despawn, show.
    Flush,
}

/// Magic: casting, carriers, hits, statuses, looks, the `magic.*` API and the Weaving hall.
#[derive(Default)]
pub struct MagicPlugin;

impl Plugin for MagicPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CastRequest>()
            .add_message::<BreakCast>()
            .add_message::<SpellCast>()
            .add_message::<MasteryGained>()
            .add_message::<SpellHit>()
            .add_message::<Mended>()
            .add_message::<SpellsMet>()
            .add_message::<space::GatePassage>()
            .init_resource::<runtime::HitQueue>()
            .init_resource::<runtime::MagicQueue>()
            .init_resource::<runtime::CastStarts>()
            .init_resource::<looks::LookLibrary>()
            .init_resource::<player::PlayerMagic>()
            .init_resource::<crafter::Crafter>()
            .init_resource::<wards::WardMeshes>()
            .init_resource::<space::GateMeshes>()
            .init_resource::<ice::Ice>()
            .add_message::<wards::WardStruck>()
            .add_message::<engine_world::interact::Interact>()
            .register_component::<MagicCaster>(
                "Someone who can cast: mana, level (power), skill per subclass, corruption, \
                 grimoire (spells with growth paths), selected spell, side, hand position. \
                 magic.caster reads and sets it.",
            )
            .register_component::<player::SpellBar>(
                "The player's spell bar: the grimoire spell on each of eight slots (keys 1-8), \
                 each slot's cooldown and its total.",
            )
            .register_component::<Vitality>(
                "Health for things only magic keeps health for (practice dummies, blood-price \
                 casters): health, max, regen, revive_secs.",
            )
            .configure_sets(
                FixedUpdate,
                (MagicSet::Carriers, MagicSet::Hits, MagicSet::Flush)
                    .chain()
                    .in_set(SimSet::PostPhysics),
            )
            .configure_sets(FixedUpdate, MagicSet::Cast.in_set(SimSet::Gameplay))
            .add_systems(
                FixedUpdate,
                (
                    soft::snapshot,
                    runtime::regen_mana,
                    player::drive_spell_bars,
                    runtime::begin_casts,
                    runtime::advance_casts,
                    runtime::grow_charges,
                    runtime::glow_charges,
                    player::flash_refused,
                    space::travel,
                    space::pass_gates,
                    kinesis::grip,
                    kinesis::fly_hurled,
                    wind::settle_aloft,
                    wind::carry_bodies,
                )
                    .chain()
                    .in_set(MagicSet::Cast),
            )
            .add_systems(Startup, (player::bind_actions, paint_pictures))
            .add_systems(
                Update,
                (
                    player::equip_player,
                    player::read_spell_keys,
                    player::show_place_rings,
                    crafter::open_at_altars,
                    crafter::run_crafter,
                    crafter::tend_altars,
                    player::write_hud,
                    tether::draw_tethers,
                    ice::dull_plates,
                    kinesis::draw_grips,
                    minds::draw_threads,
                    demons::dress_demons,
                    wilds::dress_wilds,
                    dragon::dress_dragons,
                )
                    .chain(),
            )
            .add_systems(Last, crafter::free_cursor)
            .add_systems(
                FixedUpdate,
                (
                    (sky::read_sky, sky::soak).chain(),
                    (
                        wards::hold_shields,
                        ice::meet_water,
                        runtime::fly_missiles,
                        runtime::tick_fields,
                        ice::fields_on_water,
                        runtime::tick_beams,
                        runtime::tick_chains,
                        runtime::tick_rain,
                        cataclysm::spawn_cataclysm,
                        cataclysm::fall_meteors,
                        cataclysm::run_faults,
                        cataclysm::apply_blasts,
                        minds::spawn_phantasms,
                        minds::run_phantasms,
                    )
                        .chain(),
                    (
                        blades::spawn_blades,
                        blades::run_blades,
                        blades::ride_blades,
                        blades::strike_imbued,
                        edge::strike_edges,
                    )
                        .chain(),
                    kinesis::guard_rings,
                    meet::meet_spells,
                    undead::raise_dead,
                    (
                        demons::spawn_hellgates,
                        demons::run_hellgates,
                        demons::ride_meteors,
                    )
                        .chain(),
                    (summon::run_minions, undead::run_thralls, undead::knit_piles).chain(),
                    (
                        chains::spawn_pacts,
                        chains::run_pacts,
                        chains::share_bonds,
                        chains::pay_bonds,
                    )
                        .chain(),
                    (wilds::spawn_wilds, wilds::burn_hedges, wilds::run_wilds).chain(),
                    (
                        bones::spawn_bones,
                        bones::run_bones,
                        bones::ride_spears,
                        bones::run_spears,
                    )
                        .chain(),
                    (
                        life::land_heals,
                        life::wound_minions,
                        life::run_glows,
                        life::run_circles,
                    )
                        .chain(),
                    (light::spawn_lights, light::run_lights).chain(),
                    sky::sky_works,
                    (wind::spawn_winds, wind::blow_winds, wind::keep_windborne).chain(),
                )
                    .chain()
                    .in_set(MagicSet::Carriers),
            )
            .add_systems(
                FixedUpdate,
                (
                    (
                        hits::apply_hits,
                        ice::melt_and_conduct,
                        ice::freeze_water,
                        ice::tend_floes,
                    )
                        .chain(),
                    minds::take_minds,
                    minds::tend_minds,
                    hits::take_damage,
                    runtime::break_casts,
                    hits::recover,
                    status::tick_afflictions,
                    sky::tell_wet,
                    wards::tend_wards,
                    space::tend_gates,
                    runtime::follow_looks,
                    runtime::tend_pieces,
                    walls::rise_walls,
                    stone::raise_stone,
                    summon::settle_rubble,
                    cataclysm::tend_cataclysm,
                    tells::tend_tells,
                    blades::tend_imbued,
                    edge::tend_edges,
                )
                    .chain()
                    .in_set(MagicSet::Hits),
            )
            .add_systems(FixedUpdate, runtime::flush.in_set(MagicSet::Flush))
            .add_systems(FixedUpdate, sky::ask_weather.after(MagicSet::Flush))
            .add_systems(
                PostUpdate,
                (
                    runtime::sync_transforms,
                    blades::hold_blades,
                    wilds::hold_bark,
                    bones::hold_armour,
                )
                    .before(UpdateSet::Propagate),
            )
            .add_systems(
                PostUpdate,
                (
                    runtime::follow_world_shift,
                    summon::follow_world_shift,
                    cataclysm::follow_world_shift,
                    blades::follow_world_shift,
                    chains::follow_world_shift,
                    demons::follow_world_shift,
                    life::follow_world_shift,
                    wind::follow_world_shift,
                )
                    .in_set(WorldShiftSet::Apply)
                    .before(runtime::sync_transforms),
            )
            .add_systems(
                PostUpdate,
                edge::ride_edges.in_set(UpdateSet::AfterPropagate),
            );
        api::register(app);
        spellbook::register(app);
        study::register(app);
        crafter::register(app);
        wards::register(app);
        space::register(app);
        kinesis::register(app);
        cataclysm::register(app);
        minds::register(app);
        blades::register(app);
        edge::register(app);
        undead::register(app);
        ice::register(app);
        chains::register(app);
        demons::register(app);
        wilds::register(app);
        bones::register(app);
        life::register(app);
        light::register(app);
        sky::register(app);
        wind::register(app);
        dragon::register(app);
        demo::build(app);
    }
}

/// The pictures and meshes magic makes in code (a hellgate's vortex and hellstone cracks, an
/// imp's wing, the Wilds' leaf cluster, the bone dragon's torn wings), made once at startup rather than in the frame the first
/// gate or leaf appears: the leaf picture alone took 60 ms on the build server, a stutter.
fn paint_pictures(
    mut wilds: ResMut<wilds::WildsMeshes>,
    mut demons: ResMut<demons::DemonMeshes>,
    mut dragons: ResMut<dragon::DragonMeshes>,
    mut life: ResMut<life::LifeMeshes>,
    images: Option<ResMut<engine_assets::Assets<engine_render::Image>>>,
    meshes: Option<ResMut<engine_assets::Assets<engine_render::Mesh>>>,
) {
    if let Some(mut images) = images {
        wilds.leaf(&mut images);
        demons.vortex(pact_art::VortexLayer::ALL[0], &mut images);
        demons.cracks(&mut images);
        life.blossom(&mut images);
    }
    if let Some(mut meshes) = meshes {
        wilds.card(&mut meshes);
        demons.wing(&mut meshes);
        demons.disc(&mut meshes);
        dragons.ready(&mut meshes);
    }
}
