#![doc = include_str!("../README.md")]

pub mod afield;
pub mod aftermath;
pub mod alarm;
pub mod ambience;
pub mod angling;
pub mod animal;
pub mod animal_takes;
mod api;
pub mod arrows;
pub mod babble;
pub mod barge;
pub mod battening;
pub mod bells;
pub mod belongings;
pub mod beyond;
pub mod blaze;
pub mod bleeding;
pub mod blood;
pub mod booms;
pub mod brews;
pub mod brigade;
pub mod buskers;
pub mod camp;
pub mod canisters;
pub mod captives;
pub mod carried;
pub mod chores;
#[cfg(test)]
mod clips;
pub mod collapse;
pub mod collapsing;
pub mod combat;
pub mod companions;
pub mod counting;
pub mod cover;
pub mod cowering;
pub mod crafting;
pub mod crawl;
pub mod creeks;
pub mod crier;
pub mod crowd;
pub mod cutpurse;
pub mod daze;
pub mod delve;
pub mod demo;
pub mod dice;
pub mod dining;
pub mod disarmed;
pub mod disguise;
pub mod doings;
pub mod door_hands;
pub mod doors;
pub mod drenched;
pub mod dsp;
pub mod effects;
pub mod enchant;
pub mod farming;
pub mod farmyard;
pub mod feeding;
pub mod feints;
pub mod felled;
pub mod ferry;
pub mod fight_voices;
mod fires;
pub mod fireworks;
pub mod floes;
pub mod floored;
pub mod fog;
pub(crate) mod foley;
pub mod footstep;
pub mod fright;
pub mod frogs;
pub mod funeral;
pub mod gale;
pub mod gates;
pub mod gestures;
pub mod grazing;
pub mod greet;
pub mod hail;
pub mod happenings;
pub mod haul;
pub mod hawkers;
pub mod hearths;
pub mod hiding;
pub mod hobbled;
pub mod hollow;
pub mod homes;
pub mod hunt;
pub mod interface;
pub mod justice;
pub mod knifepoint;
pub mod knitting;
pub mod lamps;
pub mod landing;
pub mod laundry;
pub mod layers;
pub mod limewash;
pub mod limping;
pub mod market;
pub mod merry;
pub mod mighty;
mod mill;
pub mod minions;
pub mod mixer;
pub mod moorings;
pub mod mourning;
mod music;
pub mod nature;
pub mod needs;
pub mod outcast;
mod output;
pub mod play;
pub mod pondlife;
pub mod pour;
pub mod prayer;
pub mod punts;
pub mod quay;
pub mod raising;
pub mod rats;
pub mod recordings;
pub mod rescue;
pub mod riding;
pub mod road;
pub mod rocket;
pub mod roof;
pub mod roofs;
mod rooms;
pub mod rowing;
pub mod rushing;
pub mod samples;
pub mod sand;
pub mod searching;
pub mod service;
pub mod shops;
pub mod shots;
pub mod shouldered;
mod singing;
pub mod sleepers;
pub mod slowtime;
pub mod smithy;
pub mod smoky;
pub mod snared;
pub mod sneaking;
pub mod snowday;
pub mod soaked;
pub mod speech;
pub mod spell_tells;
pub mod spells;
pub mod stalled;
pub mod stealthy;
pub mod stream;
mod systems;
pub mod table;
pub mod takedown;
pub mod talk;
pub mod tending;
pub mod thunder;
pub mod tinker;
pub mod torches;
pub mod town;
pub mod town_dog;
pub mod trades;
pub mod traffic;
pub mod traps;
pub mod traversal;
pub mod trifles;
pub mod troubles;
pub mod underground;
pub mod vehicle;
pub mod wary;
pub mod watch;
mod water;
pub mod wav;
pub mod wedding;
pub mod well;
pub mod wild;
pub mod winded;
pub mod wings;
pub mod wolves;
pub mod woods;
pub mod work;
pub mod worship;
pub mod wounded;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crossbeam_channel::{Receiver, Sender, unbounded};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{FollowsWorldShift, WorldShift, WorldShiftAppExt};

pub use belongings::{Handled, Rise, Tumbler};
pub use crowd::Crowd;
pub use footstep::{FootstepSound, FootstepSurfaces, Step, SurfaceSound};
pub use happenings::{Happen, Happening};
pub use interface::{Tone, UiSound};
pub use mill::Waterwheel;
pub use mixer::{Bus, Clock, Meters, Sound, Spatial, VoiceId};
pub use music::{MusicLibrary, MusicOverride, MusicState, MusicZone};
pub use samples::{FootstepSamples, RecordedSteps};
pub use speech::VoiceLibrary;
pub use systems::MIN_STEP_GAP_S;
pub use town::Inspect;
pub use town::OverheadListener;
pub use traffic::Traffic;
pub use troubles::{Responder, Smouldering, Trouble, TroubleKind};

use mixer::{Command, Mixer, MixerEvent, MixerSettings, Play};
use output::Backend;

/// Adds spatial audio: footsteps and impacts from `engine_world` ground contacts and surface
/// materials, rain, wind and thunder from the weather, explosions, bullet whizzes and swings
/// from world events, room reverb, slow-motion pitch, and silence in space.
///
/// Sound goes to the sound card when there is a window, and is rendered offline in step with
/// the frame clock when headless (`--headless`), so recordings (`audio.record`, or the
/// `ENGINE_RECORD_AUDIO=path.wav` environment variable) work everywhere. Adds
/// `engine_world::WorldPlugin` if it is not there yet.
pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        if !app.has_plugin::<engine_world::WorldPlugin>() {
            app.add_plugins(engine_world::WorldPlugin);
        }
        app.init_resource::<AudioSettings>()
            .init_resource::<thunder::Strikes>()
            .init_resource::<AudioMix>()
            .init_resource::<FootstepSurfaces>()
            .init_resource::<FootstepSamples>()
            .init_resource::<VoiceLibrary>()
            .init_resource::<recordings::Recordings>()
            .init_resource::<woods::Canopy>()
            .init_resource::<play::Playground>()
            .init_resource::<blaze::Blazes>()
            .init_resource::<funeral::Funerals>()
            .init_resource::<daze::Daze>()
            .init_resource::<wedding::Weddings>()
            .init_resource::<companions::Companions>()
            .init_resource::<road::Roads>()
            .init_resource::<laundry::WashDay>()
            .init_resource::<hunt::Hunts>()
            .init_resource::<wolves::Wolves>()
            .init_resource::<crier::Criers>()
            .init_resource::<farming::Fields>()
            .init_resource::<disguise::Disguises>()
            .init_resource::<well::Wells>()
            .init_resource::<watch::NightWatch>()
            .init_resource::<sleepers::Sleepers>()
            .init_resource::<worship::Worship>()
            .init_resource::<table::Tables>()
            .init_resource::<haul::Hauling>()
            .init_resource::<barge::Barges>()
            .init_resource::<sneaking::Sneaking>()
            .init_resource::<carried::CarriedLanterns>()
            .init_resource::<needs::Bodies>()
            .init_resource::<buskers::Buskers>()
            .init_resource::<cutpurse::Cutpurses>()
            .init_resource::<fog::FogSignals>()
            .init_resource::<fog::FogAtEars>()
            .init_resource::<gale::Gale>()
            .init_resource::<farmyard::Farmyard>()
            .init_resource::<town_dog::TownDogSounds>()
            .init_resource::<underground::Underground>()
            .init_resource::<winded::Winded>()
            .init_resource::<roofs::RoofSounds>()
            .init_resource::<chores::ChoreSounds>()
            .init_resource::<doings::Doings>()
            .init_resource::<minions::Minions>()
            .init_resource::<talk::Talk>()
            .init_resource::<grazing::Grazing>()
            .init_resource::<angling::Angling>()
            .init_resource::<dice::DiceTables>()
            .init_resource::<wings::Wings>()
            .init_resource::<riding::Riders>()
            .init_resource::<wild::WildMoments>()
            .init_resource::<shops::ShopFronts>()
            .init_resource::<trades::TradesOut>()
            .init_resource::<limewash::Limewashers>()
            .init_resource::<slowtime::SlowTime>()
            .init_resource::<beyond::Beyonds>()
            .init_resource::<cover::Covers>()
            .init_resource::<blood::Bloods>()
            .init_resource::<fright::Frights>()
            .init_resource::<enchant::Enchants>()
            .init_resource::<justice::Justices>()
            .init_resource::<mourning::Mourners>()
            .init_resource::<afield::Afielders>()
            .init_resource::<outcast::Outcasts>()
            .init_resource::<tending::Tendings>()
            .init_resource::<trifles::Trifles>()
            .init_resource::<quay::Quaysides>()
            .init_resource::<soaked::Soakings>()
            .init_resource::<brews::Brewing>()
            .init_resource::<floored::Floorings>()
            .init_resource::<fight_voices::FightVoices>()
            .init_resource::<delve::Delving>()
            .init_resource::<landing::Landings>()
            .init_resource::<tinker::Tinkering>()
            .init_resource::<smithy::Smithing>()
            .init_resource::<snowday::SnowDay>()
            .init_resource::<brigade::Brigades>()
            .init_resource::<feeding::Feeding>()
            .init_resource::<takedown::Takedowns>()
            .init_resource::<feints::Feints>()
            .init_resource::<service::Services>()
            .init_resource::<raising::Raisings>()
            .init_resource::<snared::Snaring>()
            .init_resource::<booms::Booms>()
            .init_resource::<rushing::Rushes>()
            .init_resource::<drenched::Drenched>()
            .init_resource::<stealthy::Stealthy>()
            .init_resource::<crawl::Crawling>()
            .init_resource::<wary::Wariness>()
            .init_resource::<stalled::Stalled>()
            .init_resource::<pondlife::PondLife>()
            .init_resource::<rats::Rats>()
            .init_resource::<searching::Searches>()
            .init_resource::<mighty::Mighty>()
            .init_resource::<felled::Felled>()
            .init_resource::<arrows::Arrows>()
            .init_resource::<battening::Battening>()
            .init_resource::<shouldered::Shouldering>()
            .init_resource::<rescue::Rescuing>()
            .init_resource::<captives::Captives>()
            .init_resource::<hiding::Hiding>()
            .init_resource::<spell_tells::Tells>()
            .init_resource::<creeks::CreekVoices>()
            .init_resource::<fireworks::Shows>()
            .init_resource::<door_hands::DoorHands>()
            .init_resource::<canisters::Canisters>()
            .init_resource::<collapse::Collapses>()
            .init_resource::<wounded::Woundings>()
            .init_resource::<greet::Greetings>()
            .init_resource::<hobbled::Hobblings>()
            .init_resource::<disarmed::Drops>()
            .init_resource::<bleeding::Bleedings>()
            .init_resource::<limping::Limps>()
            .init_resource::<gestures::Gestures>()
            .init_resource::<knifepoint::Knifepoints>()
            .init_resource::<cowering::Fears>()
            .init_resource::<counting::Counts>()
            .init_resource::<smoky::Smokes>()
            .init_resource::<dining::Dinings>()
            .init_resource::<prayer::Prayers>()
            .init_resource::<camp::Camps>()
            .init_resource::<pour::Pours>()
            .init_resource::<shots::Shots>()
            .register_resource::<VoiceLibrary>(
                "Stand-in voices by speaker name (pitch_hz, formant, breath, rate, range, rough), \
                 read from audio/voices.json, and the folder of recorded lines.",
            )
            .insert_resource(Audio::new())
            .add_message::<AudioCue>()
            .add_message::<engine_world::animation::AnimationEvent>()
            .add_message::<engine_world::animation::AnimationTrigger>()
            .add_message::<engine_world::SpellCue>()
            .add_message::<engine_world::IgniteRequest>()
            .add_message::<engine_world::Douse>()
            .add_message::<engine_world::FreezeRequest>()
            .add_message::<engine_world::GrowthPulse>()
            .add_message::<engine_world::MindEffect>()
            .add_message::<engine_world::Died>()
            .add_message::<engine_world::StoryEvent>()
            .add_message::<engine_world::WaterPour>()
            .shift_messages::<AudioCue>()
            .add_message::<bells::RingBell>()
            .shift_messages::<bells::RingBell>()
            .add_message::<happenings::Happening>()
            .shift_messages::<happenings::Happening>()
            .add_message::<interface::UiSound>()
            .add_message::<town::Inspect>()
            .register_resource::<AudioSettings>(
                "Audio settings: output (Auto/Device/Offline/Off), master_db, speed_of_sound (m/s), \
                 doppler (0..1), air_absorption (/m), slow_motion_pitch (0..1, how much time \
                 dilation lowers pitch), min_pitch, slow_motion_darken (0..1), space_is_silent, \
                 footstep_distance_m, recorded_footsteps (play fetched recordings of real \
                 steps), max_voices, weather_ambience, occlusion (walls muffle sounds), fires, \
                 water, vehicles, nature (birds, owls, crickets, cicadas), animals (their calls), combat (blows, parries, swings, \
                 mail and scabbards), woods (wind in leaves, conifers and grass), bells (tower bells strike \
                 the hours; RingBell rings any).",
            )
            .register_resource::<AudioMix>(
                "Bus volumes in dB: world (footsteps, impacts, explosions), ambience (rain, wind, \
                 thunder), music, ui, voice; muted silences everything.",
            )
            .register_resource::<FootstepSurfaces>(
                "How each surface material sounds underfoot: layer weights (thump, click, scuff, \
                 grit, crunch, rustle, crackle, squelch, suction, splash, hollow, ring, hiss, \
                 squeak), brightness 0..1, pitch, gain_db. Keyed by SurfaceMaterial name.",
            )
            .register_component::<AudioListener>(
                "The ears. Highest priority wins; without one the active camera listens.",
            )
            .register_component::<Crowd>(
                "People gathered in a room or yard: people (count), half_extents (area, m), bed \
                 and panic_bed (fetched crowd recordings; empty synthesizes the walla), \
                 agitation 0..1, gain_db.",
            )
            .register_component::<ReverbZone>(
                "A room or cave: inside the box (half_extents, m, entity axes) sounds get reverb \
                 (room 0..1 size, damping 0..1, wet 0..1), fading in over fade_m meters.",
            )
            .register_component::<Waterwheel>(
                "A waterwheel's sound: radius_m, paddles, rpm (leave out to read the turn from \
                 the entity's rotation about axis), axis (entity frame), wet 0..1, gain_db.",
            )
            .register_component::<RecordedSteps>(
                "Per walker: enabled (default true) lets its feet, paws or hooves play recorded \
                 takes where they are fetched; false always synthesizes its steps.",
            )
            .add_systems(
                    Startup,
                    (
                        systems::ensure_output,
                        samples::start_loading,
                        speech::load_voices,
                    ),
                )
            .add_systems(
                PostUpdate,
                (
                    systems::ensure_output,
                    recordings::recordings_root,
                    systems::update_listener,
                    speech::speak_lines,
                    (
                        animal::animal_calls,
                        combat::melee_sounds,
                        combat::gear_foley,
                    ),
                    (crowd::room_crowds, crowd::crowd_sounds).chain(),
                    music::direct_music,
                    thunder::play_lightning,
                    systems::play_footsteps,
                    systems::play_world_events,
                    water::play_splashes,
                    (
                        fog::fog_at_ears,
                        systems::weather_ambience,
                        woods::woods_wind,
                        sand::sandstorm_sounds,
                    ),
                    (
                        fires::fire_ambience,
                        hearths::hearth_sounds,
                        bells::bell_sounds,
                        doors::door_sounds,
                        work::work_sounds,
                        traversal::traversal_sounds,
                        (spells::spell_sounds, spells::gust_sounds),
                        aftermath::aftermath_sounds,
                        town::town_sounds,
                        merry::merry_sounds,
                        (traffic::mark_unmarked, traffic::traffic_sounds).chain(),
                        battening::batten_sounds,
                        (shouldered::shouldered_sounds, rescue::rescue_sounds),
                        rushing::rushing_sounds,
                        drenched::drenched_sounds,
                        stealthy::stealthy_sounds,
                        mighty::mighty_sounds,
                        felled::felled_sounds,
                        arrows::arrow_sounds,
                        (
                            happenings::happening_sounds,
                            interface::interface_sounds,
                            ferry::ferry_sounds,
                            town::inspect_sounds,
                            troubles::trouble_sounds,
                            rowing::boat_sounds,
                            crafting::craft_sounds,
                            market::market_sounds,
                            play::play_sounds,
                            blaze::blaze_sounds,
                            funeral::funeral_sounds,
                            alarm::alarm_sounds,
                            daze::daze_sounds,
                            wedding::wedding_sounds,
                            companions::companion_sounds,
                            road::road_sounds,
                            laundry::laundry_sounds,
                            hunt::hunt_sounds,
                            wolves::wolf_sounds,
                            (
                                crier::crier_sounds,
                                farming::field_sounds,
                                disguise::disguise_sounds,
                                well::well_sounds,
                                homes::home_sounds,
                                watch::watch_sounds,
                                sleepers::sleeper_sounds,
                                worship::worship_sounds,
                                table::table_sounds,
                                haul::haul_sounds,
                                lamps::lamp_sounds,
                                barge::barge_sounds,
                                sneaking::sneak_sounds,
                                carried::carried_sounds,
                                shots::shot_sounds,
                                needs::needs_sounds,
                                buskers::busker_sounds,
                                cutpurse::cutpurse_sounds,
                                fog::fog_signals,
                                (
                                    gale::gale_sounds,
                                    farmyard::farmyard_sounds,
                                    town_dog::town_dog_sounds,
                                    underground::underground_sounds,
                                    hawkers::hawker_sounds,
                                    winded::winded_sounds,
                                    roofs::roof_sounds,
                                    traps::trap_sounds,
                                    chores::chore_sounds,
                                    doings::doing_sounds,
                                    minions::minion_sounds,
                                    gates::gate_sounds,
                                    talk::talk_sounds,
                                    grazing::grazing_sounds,
                                    angling::angling_sounds,
                                    service::service_sounds,
                                    raising::raising_sounds,
                                    snared::snared_sounds,
                                    knitting::knitting_sounds,
                                    (
                                        torches::torch_sounds,
                                        torches::torch_burns,
                                        punts::punt_sounds,
                                        floes::floe_sounds,
                                        gates::gate_bars,
                                        grazing::fed_from_hand,
                                        crawl::crawl_sounds,
                                        wary::wary_sounds,
                                        stalled::stalled_sounds,
                                        pondlife::pond_sounds,
                                        rats::rat_sounds,
                                        searching::search_sounds,
                            captives::captive_sounds,
                            hiding::hide_sounds,
                            spell_tells::tell_sounds,
                            creeks::creek_sounds,
                            fireworks::show_sounds,
                            door_hands::door_hand_sounds,
                            (
                                canisters::canister_sounds,
                                collapse::collapse_sounds,
                                wounded::wounded_sounds,
                                greet::greet_sounds,
                                hobbled::hobbled_sounds,
                                disarmed::dropped_sounds,
                                bleeding::bleeding_sounds,
                                limping::limp_sounds,
                                gestures::gesture_sounds,
                                knifepoint::knifepoint_sounds,
                                cowering::fear_sounds,
                                counting::counting_sounds,
                                smoky::smoky_sounds,
                                dining::dining_sounds,
                                prayer::prayer_sounds,
                                camp::camp_sounds,
                            ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                    (
                        water::water_ambience,
                        moorings::mooring_sounds,
                        pour::pour_sounds,
                        dice::dice_sounds,
                        riding::riding_sounds,
                        shops::shop_sounds,
                        trades::trade_sounds,
                        limewash::limewash_sounds,
                        slowtime::slowtime_sounds,
                        beyond::beyond_sounds,
                        cover::cover_sounds,
                        blood::blood_sounds,
                        fright::fright_sounds,
                        enchant::enchant_sounds,
                        justice::justice_sounds,
                        mourning::mourning_sounds,
                        afield::afield_sounds,
                        outcast::outcast_sounds,
                        tending::tend_sounds,
                        trifles::trifle_sounds,
                    ),
                    (
                        nature::nature_ambience,
                        frogs::frog_sounds,
                        wings::wing_sounds,
                        wild::wild_sounds,
                        quay::quay_sounds,
                        soaked::soaked_sounds,
                        brews::brew_sounds,
                        floored::floored_sounds,
                        fight_voices::fight_voices,
                        delve::delve_sounds,
                        landing::landing_sounds,
                        tinker::tinker_sounds,
                        smithy::smithy_sounds,
                        snowday::snowday_sounds,
                        brigade::brigade_sounds,
                        feeding::feeding_sounds,
                        takedown::takedown_sounds,
                        feints::feint_sounds,
                    ),
                    (vehicle::vehicle_sounds, booms::boom_sounds),
                    mill::waterwheel_sounds,
                    systems::reverb_zones,
                    systems::follow_emitters,
                    systems::occlusion,
                )
                    .chain()
                    .in_set(UpdateSet::AfterPropagate),
            )
            .add_systems(
                PostUpdate,
                systems::shift_world.in_set(engine_world::WorldShiftSet::Apply),
            )
            .add_systems(Last, systems::drive_output);
        api::register(app);
        music::register(app);
        demo::register(app);
    }
}

/// Where sound goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AudioOutput {
    /// The sound card when there is a window, offline when headless (or when no sound card
    /// is available).
    #[default]
    Auto,
    /// Always try the sound card (falls back to offline if there is none).
    Device,
    /// Render in step with the frame clock without playing (for recordings and tests).
    Offline,
    /// No audio at all.
    Off,
}

/// Global audio settings. Tunable at runtime (JSON) by the console, scripts and AI agents.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Read when the output starts.
    pub output: AudioOutput,
    pub master_db: f32,
    /// m/s in sea-level air. Distant sounds start late by distance / speed of sound; the
    /// actual speed follows the air around the listener (`Env::air`: warmer air and other
    /// planets' air carry sound at other speeds) in proportion to this.
    pub speed_of_sound: f32,
    /// 0 = no doppler shift, 1 = physical.
    pub doppler: f32,
    /// How fast air swallows high frequencies with distance, per meter.
    pub air_absorption: f32,
    /// How much world time dilation lowers the pitch of world sounds: 1 = like tape (half
    /// speed, an octave down), 0 = not at all.
    pub slow_motion_pitch: f32,
    /// Lowest playback rate slow motion may reach (0.35 ≈ 1.5 octaves down).
    pub min_pitch: f32,
    /// How much slow motion muffles the world and widens the reverb, 0..1.
    pub slow_motion_darken: f32,
    /// No air, no sound: world and ambience fade with the air's density (`Env::air`, per
    /// planet) and vanish in space.
    pub space_is_silent: bool,
    /// Footsteps farther than this from the listener are not played, meters.
    pub footstep_distance_m: f32,
    /// Footsteps, paws and hooves play recorded takes where they are fetched (`cargo run -p
    /// fetch-assets -- audio`, into `<asset root>/fetched/audio/{footsteps,paws,hooves}/`),
    /// with the synthesis adding only what the recording lacks; off (or without the files)
    /// every step is synthesized. Read at startup to load them; turning it off later goes
    /// back to the synthesis. [`RecordedSteps`] turns takes off for one walker.
    pub recorded_footsteps: bool,
    /// Most voices at once; new sounds beyond it are skipped.
    pub max_voices: u32,
    /// Play rain, wind and thunder from the weather.
    pub weather_ambience: bool,
    /// Muffle sounds that walls and terrain stand between (physics raycasts).
    pub occlusion: bool,
    /// Play the roar and crackle of fires near the listener (burning ground in `HeatField`,
    /// burning `Combustible`s).
    pub fires: bool,
    /// Play waves lapping at nearby shores and streams babbling (from the water module's
    /// `WaterQuery`) and the terrain's creeks running along their course (`creeks.rs`); marsh
    /// gas bursting and fish rising in still water (`pondlife.rs`).
    pub water: bool,
    /// Play engines and tyres of vehicles (`EngineState`, `WheelContacts` from the vehicles
    /// module).
    pub vehicles: bool,
    /// Play birds singing in the trees around the listener by day, owls and crickets at night
    /// and cicadas on hot afternoons, by time of day, weather and how wild the ground is.
    pub nature: bool,
    /// Voice animals' calls ([`engine_world::AnimalCall`]): howls, barks, bleats, grunts; and
    /// horses standing never quite still: shifting, stamping, swishing, blowing (`stalled.rs`);
    /// rats gnawing, squeaking, squabbling and bolting (`rats.rs`).
    pub animals: bool,
    /// Play recorded calls (`assets/audio/animals.json`) where a species has them, instead
    /// of the synthesized ones.
    pub animal_recordings: bool,
    /// Hear every room with three or more people awake in it as a crowd of that many, where
    /// the game put no `Crowd` of its own (`crowd::room_crowds`).
    pub room_crowds: bool,
    /// Hear the fires people keep lit (hearths, kitchen fires, braziers, campfires): each
    /// [`hearths::Hearth`], or an entity named as one (`hearths.rs`); and the people sitting
    /// down round a campfire, poking it and warming their hands (`camp.rs`).
    pub hearths: bool,
    /// Ring bells ([`bells::Bell`], or entities named as bells): the hours from towers,
    /// and [`bells::RingBell`].
    pub bells: bool,
    /// Hear water slapping and sloshing under decks over water (jetties, rafts, pontoons)
    /// and their lines creaking (`moorings.rs`); needs `water` too.
    pub moorings: bool,
    /// Frogs calling from still water at dusk and on warm nights in spring and summer
    /// (`frogs.rs`); needs `nature` too.
    pub frogs: bool,
    /// Timber with air or water under it sounds hollow under a step, creaky boards creak,
    /// and walkways hung over a drop groan on their ropes (`hollow.rs`).
    pub hollow_boards: bool,
    /// Doors heard opening and shutting: latch, hinges, the leaf meeting the frame
    /// (`doors.rs`), whoever moves them.
    pub doors: bool,
    /// Villagers heard at their work: an anvil, a hoe, a knife, a pot, tankards, coins
    /// (`work.rs`).
    pub work: bool,
    /// Moves heard: leaps, grabs, mantles, rolls, hard landings, the grapple, and the wind
    /// rushing past the body nearest the listener at speed (`traversal.rs`).
    pub traversal: bool,
    /// Spells heard: bolts, fields, walls, auras and charges while they last, and impacts,
    /// cones, beams and fizzles, by the look's family (`spells.rs`).
    pub spells: bool,
    /// What spells leave behind heard: bodies catching fire, freezing and shattering, shocked,
    /// rooted, veiled; fire set, water thrown, water freezing, plants growing or withering,
    /// minds turned, deaths by fire, cold and magic (`aftermath.rs`).
    pub aftermath: bool,
    /// A town heard from a strategy camera: each building at its trade, the bustle round the
    /// ground in view, the wind and sea from on high (`town.rs`).
    pub town: bool,
    /// Music where people make it and a merry room: the dance's piper (bagpipe, or pipe and
    /// tabor) or sung carole, claps, the inn's drinking songs, toasts, a brawl's ring and fists
    /// (`merry.rs`).
    pub merry: bool,
    /// Carts, ships and aircraft a game marks with [`Traffic`]: hooves and wheels, wakes,
    /// steam engines and paddles, propellers (`traffic.rs`).
    pub traffic: bool,
    /// A city builder's moments, sent as [`Happening`]: building, paving, demolishing, ships
    /// mooring, casting off and launched (`happenings.rs`); a town's firework show, an entity
    /// named `fireworks` (`fireworks.rs`).
    pub happenings: bool,
    /// The menus' clicks, page turns, chimes and coins, sent as [`UiSound`] (`interface.rs`).
    pub interface: bool,
    /// A rope ferry hauled across: the wet rope over the gunwale, water along the punt
    /// (`ferry.rs`, from the `haul` animation param); the kit's self-running ferry punts,
    /// moored, setting off, under way and coming in (`punts.rs`).
    pub ferries: bool,
    /// A town's troubles: buildings on fire, riots, sickness, and the crews that answer them
    /// (`troubles.rs`, from [`Trouble`], [`Smouldering`] and [`Responder`]).
    pub troubles: bool,
    /// Rowing boats and fishing from them: oars in their thole pins, blades in and out, the
    /// boat lying afloat, bites reeled in and fish landed (`rowing.rs`, from the `row` and
    /// `fish` animation params, the `reel` trigger and the `catch` story event).
    pub boats: bool,
    /// Making and gathering: the anvil, the smelter, the alchemist's mortar and vial, the pan,
    /// the tanner's rack, herbs picked, kills skinned, ore broken, a taste (`crafting.rs`, from
    /// the `craft`, `gather` and `taste` story events).
    pub crafting: bool,
    /// Market day and the stocks: pennies paid, the stocks clapped shut, eggs, cabbages and
    /// mud thrown, water given, freed (`market.rs`, from the `bought`, `stocks`, `pelt`,
    /// `water` and `freed` story events).
    pub market: bool,
    /// Children at play: tag's laughter and shrieks, hide and seek's held-in giggles, a squeal
    /// when found (`play.rs`, from the `play`, `tagged` and `found_you` story events); the
    /// seeker counting aloud to twenty through its hands (`counting.rs`).
    pub play: bool,
    /// A burning building's moments: a room catching, a flashover's whump and roar, a charred
    /// beam crashing down, windows bursting in the heat (`blaze.rs`, from the fire module's
    /// `room_on_fire`, `room_flashover` and `beam_falls` story events and its windows).
    pub blaze: bool,
    /// Funerals: the passing bell tolled, the priest's psalm as the cortege walks, the coffin
    /// lifted, creaking on the bearers' shoulders, set down and lowered, earth spaded in
    /// (`funeral.rs`, from the `knell`, `funeral` and `buried` story events and the bearers'
    /// triggers).
    pub funerals: bool,
    /// Alarms: a gang roused with a shout, a cow horn and answering shouts, an ambush sprung
    /// with a war cry, a weapon thrown down in surrender and snatched up again, the hue and cry
    /// taken up (`alarm.rs`, from the `raise`, `ambush`, `surrender`, `fight_on` and `hue`
    /// story events).
    pub alarms: bool,
    /// Going down: the player beaten hears the world drain to a far-off murmur under ringing
    /// ears and a slowing heart, and come back with a breath (`daze.rs`, from the RPG's
    /// `defeated` story event).
    pub daze: bool,
    /// Weddings: the church's bells rung in a peal as the vows are made, the ring given, the
    /// guests' cheer, grain pattering over the couple, the toast on the green (`wedding.rs`,
    /// from the `wedded` and `shower` story events and the guests' triggers).
    pub weddings: bool,
    /// Companions: what a follower makes of what you do, in their own voice (a hum, a tut, a
    /// sigh, a sharp breath at murder), their pack shouldered on joining and taken up on
    /// leaving, an "a-hem" when the wage is due (`companions.rs`, from the RPG's party story
    /// events).
    pub companions: bool,
    /// The road: a trip between signposts heard in the dark, the party's steps fading as the
    /// hours pass and coming back as you arrive, and robbers or wolves when waylaid (`road.rs`,
    /// from the RPG's `travel` and `waylaid` story events).
    pub road: bool,
    /// Wash day: linen scrubbed and sloshed at the river, the well or a tub, the battledore's
    /// smack carrying across the village, pieces shaken out and pegged, and the lines of
    /// washing flapping in the wind (`laundry.rs`, from NPC AI's wash day).
    pub laundry: bool,
    /// The hunt: searchers heard rummaging, beating the bushes and jabbing the hay, and the
    /// hidden player's heart and held breath (`hunt.rs`, from NPC AI's hunt).
    pub hunt: bool,
    /// Wolves: animals snarling while they bare their teeth, a wolf's paws drumming in as it
    /// rushes, and a pack ringing the player heard in their heart (`wolves.rs`, from NPC AI's
    /// stalking packs).
    pub wolves: bool,
    /// The town crier: the handbell, the paper unrolled and the crowd answering each piece
    /// of news (`crier.rs`, from NPC AI's crier).
    pub crier: bool,
    /// The farming year: a field sown, reaped and bound, stooks set up and the harvest home
    /// cheered (`farming.rs`, from NPC AI's farming).
    pub farming: bool,
    /// In disguise: the player's heart and held breath while one looks them over, the breath
    /// let out when talked past, the gasp and sting when seen through (`disguise.rs`).
    pub disguise: bool,
    /// Fetching water: the bucket let down the well and wound up, dipped at the water's edge,
    /// the pails sloshing home and set down (`well.rs`, from NPC AI's fetching).
    pub well: bool,
    /// A home of your own: bought, built stage by stage and furnished (`homes.rs`, from the
    /// RPG's homes).
    pub homes: bool,
    /// The night watch: lanterns swinging, the bellman's bell after the hour, the staff grounded
    /// at a challenge, a sleeper roused unbolting its door (`watch.rs`, from NPC AI's watch).
    pub night_watch: bool,
    /// Sleepers breathing and snoring abed, heard through the walls (`sleepers.rs`, from NPC
    /// AI's beds: param `sleep`).
    pub sleepers: bool,
    /// The church at prayer: the priest chanting at the altar, at mass the congregation
    /// coughing, creaking, answering and the sanctus bell (`worship.rs`); one kneeling to pray
    /// at a shrine or over the dead, the knees and the whispered prayer (`prayer.rs`).
    pub worship: bool,
    /// Households at table: benches, bowls, spoons, cups, bread, grace (`table.rs`, from NPC
    /// AI's meals: param `sit` in a home); one person's spoon and tankard and a toast across a
    /// table, in time with Animation's meal clips (`dining.rs`).
    pub tables: bool,
    /// Goods carried by hand: crates, sacks and kegs lifted, carried and set down (`haul.rs`,
    /// from NPC AI's hauling at the quay).
    pub hauling: bool,
    /// The lamplighter at its posts: lanterns lit at dusk and put out at dawn (`lamps.rs`,
    /// from NPC AI's `light_lamp` and `snuff_lamp`).
    pub lamps: bool,
    /// Barges at the quay: worked in on poles and made fast, lying alongside, casting off
    /// (`barge.rs`, from NPC AI's barge hulls).
    pub barges: bool,
    /// Sneaking past: the player's heart and held breath while a villager stares or comes to
    /// look, let out when it gives up, a gasp when made out (`sneaking.rs`, from NPC AI's
    /// noticing).
    pub sneaking: bool,
    /// The player's own lantern: brought out of the pack and lit after dark, its bail
    /// squeaking as it swings, blown out and put away at daybreak (`carried.rs`, from the RPG's
    /// `Carried lantern`).
    pub carried_lantern: bool,
    /// Bows and rifles: loosed and fired, going by, misses landing, draws and reloads
    /// (`shots.rs`, from `ProjectileTrace` and the shooter's `Loadout`).
    pub shots: bool,
    /// The player's body in the weather: shivers and chattering teeth in the cold, heavy
    /// breathing in the heat, yawns when weary, a growling stomach, relief when warmed or fed,
    /// a retch at bad food (`needs.rs`, from the RPG's survival needs).
    pub needs: bool,
    /// Street players at the market: the puppet show's swazzle, slapstick and slide whistle,
    /// the juggler's catches, the crowd's laughs, gasps and applause, coins in the hat
    /// (`buskers.rs`, from NPC AI's `busker.rs`).
    pub buskers: bool,
    /// A cutpurse in the street players' crowd: the lift's snips, the ring stirring as the
    /// thief runs, the struggle when it is caught, the robbed finding out (`cutpurse.rs`,
    /// from NPC AI's `cutpurse.rs`); at knifepoint, the one threatened dropping to their knees
    /// and their purse handed over (`knifepoint.rs`).
    pub cutpurse: bool,
    /// Fog by the sea: the far foghorn and the fairway's bell buoy rung by the swell
    /// (`fog.rs`, from the weather's fog and the water round the listener).
    pub fog_signals: bool,
    /// A gale among houses: windows rattling, shutters banging, doors knocking in their
    /// frames, the eaves moaning (`gale.rs`, from the wind and the outside portals).
    pub gale: bool,
    /// Hens about the farmyards by day and the cockerel crowing at dawn (`farmyard.rs`, at
    /// rooms named for a farm; with `nature`).
    pub farmyard: bool,
    /// The town dog on its rounds: whining at a stall, snapping up a scrap, snuffling,
    /// panting up to be patted, yipping at play (`town_dog.rs`, from its triggers).
    pub dogs: bool,
    /// Caves and barrows: their air, water dripping from the roof, grit settling
    /// (`underground.rs`, in rooms named for them).
    pub underground: bool,
    /// Street hawkers: the pie-man's bell, milk dipped and poured, a pie lifted from the tray,
    /// the pennies paid (`hawkers.rs`, from the NPC AI's `hawk` and `buy` story events).
    pub hawkers: bool,
    /// The player out of breath after a sprint, a climb or a swim (`winded.rs`).
    pub winded: bool,
    /// Roof tiles and thatch underfoot, loose tiles, pigeons flushed (`roofs.rs`).
    pub roofs: bool,
    /// The RPG's dungeon traps found, disarmed and sprung (`traps.rs`).
    pub traps: bool,
    /// Sweeping, shaking the cloth and splitting firewood out of doors (`chores.rs`).
    pub chores: bool,
    /// What the wild animals do: a rabbit's thump and bolt, a boar wallowing and rubbing on
    /// its tree (`doings.rs`).
    pub doings: bool,
    /// The magic system's summoned creatures: golems, the dead, demons, wisps (`minions.rs`).
    pub minions: bool,
    /// The RPG's cave works: gates, levers and keys, hidden ways, ore seams, bounties paid
    /// (`gates.rs`).
    pub gates: bool,
    /// Villagers heard talking by turns (street, table, doorstep) and their stools (`talk.rs`);
    /// handshakes and embraces (`greet.rs`); talking gestures, a nod's "mm-hm", a head
    /// scratched, arms folded (`gestures.rs`).
    pub talk: bool,
    /// Animals heard grazing, rooting and drinking, head down (`grazing.rs`).
    pub grazing: bool,
    /// The player's fishing: cast, bite, the fight on the line, landed or lost (`angling.rs`).
    pub angling: bool,
    /// Bones at the inns' tables: the cup shaken, the throw, the dice swept up, coins won or
    /// lost (`dice.rs`).
    pub dice: bool,
    /// Wild birds' wings: flocks going up, beats flying past, landings (`wings.rs`).
    pub wings: bool,
    /// Wild birds feeding: small birds pecking, crows jabbing, ducks dabbling, a heron's
    /// strike (`feeding.rs`).
    pub feeding: bool,
    /// Stealth takedowns from behind: a choke, a knockout, a dagger (`takedown.rs`).
    pub takedowns: bool,
    /// A fighter's feint (the stamp, the checked swish) and a rat washing (`feints.rs`).
    pub feints: bool,
    /// A body getting up off the ground after a knockout, a choke or a fall: groan, hands,
    /// knee, boot, the grunt of pushing up (`feints.rs`).
    pub get_ups: bool,
    /// Church on the day of rest: the bell tolling the town in, the whole church standing,
    /// kneeling and sitting, the hymns, the sung Amen, the rows filing out (`service.rs`).
    pub church_service: bool,
    /// A house frame raised by the neighbours: each heave's shout and groan, the bent dropping
    /// upright (`raising.rs`).
    pub raising: bool,
    /// Riding: mounting, dismounting, the tack each stride, the rider's whistle (`riding.rs`).
    pub riding: bool,
    /// Wild animals' moments: a fox's pounce, a deer rearing, a kill dragged (`wild.rs`).
    pub wild: bool,
    /// Shop fronts: the shutter let down and put up, wares laid out, served and taken in, the
    /// takings (`shops.rs`).
    pub shops: bool,
    /// Crafts out of doors: the cooper, tanner, net maker, potter, spinner, boatwright, joiner
    /// and ropemaker at work before their doors (`trades.rs`).
    pub trades: bool,
    /// A household limewashing the wall beside its door: the bucket carried out and set down,
    /// the brush worked up and down the render and dipped (`limewash.rs`).
    pub limewash: bool,
    /// Time slowing and catching up heard on the real clock: the rush and boom, the heart, a
    /// breakthrough's bells (`slowtime.rs`).
    pub slow_time: bool,
    /// The role-playing game's moments past the human limit and its titles: the herald's call,
    /// Awakening's gong and choir, Ascension, a surge, death cheated, a Sovereignty's horn, a
    /// technique (`beyond.rs`).
    pub beyond: bool,
    /// A village taking cover from a beast or a fight: bars across the doors, shutters yanked
    /// to, and opened again at the all clear (`cover.rs`).
    pub cover: bool,
    /// The role-playing game's sickness and the blood: falling ill, the blood turning, thirst,
    /// feeding, a werewolf's change, cures, corruption (`blood.rs`).
    pub blood: bool,
    /// Cries of fright: a villager gasping or crying out at a beast or a fight, people screaming
    /// at the werewolf (`fright.rs`); cowering with shaking breaths, and running scared,
    /// panting (`cowering.rs`); coughing fits and breaths through the sleeve getting out of a
    /// fire's smoke (`smoky.rs`).
    pub fright: bool,
    /// The role-playing game's enchanting: binding at the table, unmaking, recharging, curses
    /// lifted, scrolls and wands loosed and where their bolts land, enchanted blows' flares
    /// (`enchant.rs`).
    pub enchanting: bool,
    /// Bouts and the law: the referee's staff and the onlookers round a bout's ring, the
    /// lockup's door, the stocks, a flogging, a fine, the shrine's bell (`justice.rs`).
    pub justice: bool,
    /// The dead found and mourned: the finder's gasp, the ring of neighbours murmuring, the
    /// household weeping over the body (`mourning.rs`).
    pub mourning: bool,
    /// Out in the wilds: skinning a kill and taking up its hide, reading a track, warming the
    /// hands, shivering and yawning, from Animation's hunting layers (`afield.rs`).
    pub afield: bool,
    /// A known culprit among the townsfolk: turned away at the stall, spat at, known again,
    /// the sanctuary knocker and bell, a cutpurse catching its breath (`outcast.rs`).
    pub outcast: bool,
    /// Hurts tended and gear worn: wounds dressed and splinted, a healer's hands, gear
    /// battered, broken and mended at the anvil, the whetstone or with a kit (`tending.rs`).
    pub tending: bool,
    /// Small story moments: a letter's seal cracked and the sheet opened, a book read, a horse
    /// bought, food gone off, loaded dice noticed, an errand searched in vain (`trifles.rs`).
    pub trifles: bool,
    /// Work on the quay: a line coiled, thrown and made fast at a bollard, a boat fended off
    /// with a hook, from Animation's quay moves (`quay.rs`).
    pub quay: bool,
    /// Soaked bodies (the shared statuses' `wet`): squelching steps and drips off their
    /// clothes (`soaked.rs`).
    pub soaked: bool,
    /// Potions and poisons: drunk, coated on a blade, slipped into a cup, thrown flasks
    /// smashing and their clouds hissing, lock acid fizzing, sleep and waking (`brews.rs`).
    pub brews: bool,
    /// Bodies knocked down (their ragdoll going limp): the fall, the landing and getting up
    /// (`floored.rs`); and bodies that collapse, fainting or put to sleep where they stand
    /// (`collapse.rs`).
    pub floored: bool,
    /// Fighters' voices: grunts as they swing, cries when hurt, a last cry when killed
    /// (`fight_voices.rs`).
    pub fight_voices: bool,
    /// Work in caves and dungeons: a torch carried, a seam mined, a lock picked, a chest
    /// opened, a lever hauled (`delve.rs`).
    pub delve: bool,
    /// Landing the catch: fish laid out on the board and sold, the board taken in, guts
    /// thrown aside (`landing.rs`).
    pub landing: bool,
    /// Tinkering: traps set and sprung, a tripwire's bell, a noisemaker's rattle, a powder
    /// charge's fuse, a clockwork decoy walking, locks fitted and blown (`tinker.rs`).
    pub tinkering: bool,
    /// Traps laid and taken up, clockwork decoys wound, wrenching at a trap's jaws, a body
    /// caught by the leg or shaking a cage's bars, from Animation's trap clips (`snared.rs`).
    pub trapping: bool,
    /// Sonic booms: the double crack and rumble of a supersonic body's Mach cone sweeping
    /// over the listener (a returning booster, a jet; `booms.rs`).
    pub sonic_booms: bool,
    /// Air rushing past fast bodies: a ship belly-flopping down, a glider or a falling stage
    /// going over, the wind round a fast car (`rushing.rs`).
    pub rushing_air: bool,
    /// Caught in the rain: the crowd running for the doorways with a hand over the head, some
    /// gasping, groaning, laughing or calling to each other (`drenched.rs`).
    pub caught_in_rain: bool,
    /// The thief's small sounds: a pebble thrown landing on its floor, a candle, lantern or
    /// torch put out, a lamp lit again (`stealthy.rs`); lying flat, crawling on the belly and
    /// burrowing into hay (`crawl.rs`); a double take, someone placating with open hands or
    /// coming on with a knife held out (`wary.rs`); guards searching after a noise: listening,
    /// looking round, peeking, looking under a cot, prodding the hay, giving up (`searching.rs`).
    pub stealthy: bool,
    /// Power you can see: a Felt swing hushing the grass flat, an Awakened blow cracking the
    /// stone, an Ascendant's cratering the land (`mighty.rs`).
    pub power_blows: bool,
    /// A tree coming down: the hinge tearing and groaning, the crown rushing down, the crash
    /// of the crown and the trunk's thud (`felled.rs`).
    pub felled_trees: bool,
    /// Pushes of air that are not explosions heard as what they are: a spell landing (its own
    /// impact only) and a structure giving way (a crack, a groan and a rumble), not as bangs
    /// (`collapsing.rs`).
    pub blasts_by_kind: bool,
    /// The RPG's special arrows: a whistling arrow howling as it flies, a fire arrow's flame
    /// roaring in flight and crackling where it sticks, a water arrow's bulb bursting
    /// (`arrows.rs`).
    pub special_arrows: bool,
    /// A necromancer's fallen skeleton lying as a pile of bones, knitting back together and
    /// standing again (`knitting.rs`).
    pub bones_knit: bool,
    /// Burning torches near the ears: the flame's roar and crackle, roaring up when carried
    /// and swung, a whoomp as one catches (`torches.rs`).
    pub torches: bool,
    /// Magic's ice floes on the water: freezing over, singing, cracking and breaking up
    /// (`floes.rs`).
    pub ice: bool,
    /// Battening down as a storm blows in: sheets thrown over woodpiles and stalls, flapping
    /// in the wind and weighed with stones, and taken off after (`battening.rs`).
    pub battening: bool,
    /// A body carried over the shoulder: lifted with a heave, carried with laboured breath,
    /// put down or dumped in a heap (`shouldered.rs`).
    pub shouldered: bool,
    /// The hurt tended: a body dragged clear by the armpits, turned over, helped up and walked
    /// on, carried on a stretcher (`rescue.rs`); captives hauled up, marched off and cut free
    /// (`captives.rs`); the badly hurt sinking down, breathing hard, dying and getting up,
    /// and gasping as they walk hunched over a wound (`wounded.rs`); a bad leg's foot scuffing
    /// as it limps (`limping.rs`).
    pub rescue: bool,
    /// The smithy and the still room: hammer blows on the anvil, the bellows, a quench's hiss,
    /// the coals stirred, the pestle grinding, a potion poured (`smithy.rs`).
    pub smithy: bool,
    /// A snow day: snowballs thrown and bursting, a hit brushed off, a snowman's balls rolled,
    /// packed and lifted on (`snowday.rs`).
    pub snowday: bool,
    /// A bucket chain at a fire: buckets drawn, handed on, carried slopping and heaved at the
    /// flames (`brigade.rs`).
    pub brigade: bool,
    /// Drains, flumes and outfalls pouring, from the water module's `WaterPour` (`pour.rs`).
    pub pours: bool,
    /// Melee: blows on flesh, cloth, padding, mail, plate, shields and parrying blades, swings
    /// by weapon, and mail and scabbards with each step; a squad's smoke canisters landing and
    /// hissing (`canisters.rs`); a leg cut out from under a fighter and the knee
    /// dragged on (`hobbled.rs`); a weapon let fall from a ruined arm (`disarmed.rs`);
    /// open wounds dripping, a stump spurting (`bleeding.rs`).
    pub combat: bool,
    /// Wind in the vegetation around the listener: leaves, conifers, grass, creaking trunks.
    pub woods: bool,
    /// Say lines that have no recorded voice with a STAND-IN voice (a murmur in the speaker's
    /// register that follows the text), until real voices exist.
    pub stand_in_voices: bool,
    /// Duck music, ambience and the world under dialogue.
    pub ducking: bool,
    /// The game's music library under the asset root (`"audio/music.json"`); empty plays no
    /// music. See `engine_audio::MusicLibrary`.
    pub music_library: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            output: AudioOutput::Auto,
            master_db: 0.0,
            speed_of_sound: 343.0,
            doppler: 1.0,
            air_absorption: 0.006,
            slow_motion_pitch: 0.8,
            min_pitch: 0.35,
            slow_motion_darken: 0.7,
            space_is_silent: true,
            footstep_distance_m: 60.0,
            recorded_footsteps: true,
            max_voices: 96,
            weather_ambience: true,
            occlusion: true,
            fires: true,
            water: true,
            vehicles: true,
            nature: true,
            animals: true,
            animal_recordings: true,
            room_crowds: true,
            hearths: true,
            bells: true,
            moorings: true,
            frogs: true,
            hollow_boards: true,
            doors: true,
            work: true,
            traversal: true,
            spells: true,
            aftermath: true,
            town: true,
            merry: true,
            traffic: true,
            happenings: true,
            interface: true,
            ferries: true,
            troubles: true,
            boats: true,
            crafting: true,
            market: true,
            play: true,
            blaze: true,
            funerals: true,
            alarms: true,
            daze: true,
            weddings: true,
            companions: true,
            road: true,
            laundry: true,
            hunt: true,
            wolves: true,
            crier: true,
            farming: true,
            disguise: true,
            well: true,
            homes: true,
            night_watch: true,
            sleepers: true,
            worship: true,
            tables: true,
            hauling: true,
            lamps: true,
            barges: true,
            sneaking: true,
            carried_lantern: true,
            needs: true,
            buskers: true,
            cutpurse: true,
            fog_signals: true,
            gale: true,
            farmyard: true,
            dogs: true,
            underground: true,
            hawkers: true,
            winded: true,
            roofs: true,
            traps: true,
            chores: true,
            doings: true,
            minions: true,
            gates: true,
            talk: true,
            grazing: true,
            angling: true,
            dice: true,
            wings: true,
            feeding: true,
            takedowns: true,
            feints: true,
            get_ups: true,
            church_service: true,
            raising: true,
            riding: true,
            wild: true,
            shops: true,
            trades: true,
            limewash: true,
            slow_time: true,
            beyond: true,
            cover: true,
            blood: true,
            fright: true,
            enchanting: true,
            justice: true,
            mourning: true,
            afield: true,
            outcast: true,
            tending: true,
            trifles: true,
            quay: true,
            soaked: true,
            brews: true,
            floored: true,
            fight_voices: true,
            delve: true,
            landing: true,
            tinkering: true,
            trapping: true,
            sonic_booms: true,
            rushing_air: true,
            caught_in_rain: true,
            stealthy: true,
            power_blows: true,
            felled_trees: true,
            blasts_by_kind: true,
            special_arrows: true,
            bones_knit: true,
            torches: true,
            ice: true,
            battening: true,
            shouldered: true,
            rescue: true,
            smithy: true,
            snowday: true,
            brigade: true,
            pours: true,
            shots: true,
            combat: true,
            woods: true,
            stand_in_voices: true,
            ducking: true,
            music_library: String::new(),
        }
    }
}

impl AudioSettings {
    /// Playback rate of world sounds at world time scale `scale`.
    pub fn world_rate(&self, scale: f32) -> f32 {
        if scale <= 0.0 {
            0.0
        } else if scale >= 1.0 {
            scale
        } else {
            scale
                .powf(self.slow_motion_pitch.clamp(0.0, 1.0))
                .max(self.min_pitch)
        }
    }

    fn mixer(&self) -> MixerSettings {
        MixerSettings {
            speed_of_sound: self.speed_of_sound,
            doppler: self.doppler,
            air_absorption: self.air_absorption,
            master_gain: dsp::db(self.master_db),
        }
    }
}

/// Bus volumes in dB.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioMix {
    pub world_db: f32,
    pub ambience_db: f32,
    pub music_db: f32,
    pub ui_db: f32,
    pub voice_db: f32,
    pub muted: bool,
}

impl Default for AudioMix {
    fn default() -> Self {
        Self {
            world_db: 0.0,
            ambience_db: -3.0,
            music_db: -6.0,
            ui_db: -6.0,
            voice_db: 0.0,
            muted: false,
        }
    }
}

impl AudioMix {
    pub fn gain(&self, bus: Bus) -> f32 {
        if self.muted {
            return 0.0;
        }
        dsp::db(match bus {
            Bus::World => self.world_db,
            Bus::Ambience => self.ambience_db,
            Bus::Music => self.music_db,
            Bus::Ui => self.ui_db,
            Bus::Voice => self.voice_db,
        })
    }
}

/// The ears. Put it on the player's head or camera; the highest `priority` wins. Without one,
/// the active camera with the highest order listens.
#[derive(Component, Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioListener {
    pub priority: i32,
}

/// An enclosed space that echoes: a cave, a hall, a tunnel, a ship's hold. When the listener
/// is inside the box (entity axes), sounds get this reverb.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct ReverbZone {
    /// Half size of the box, meters.
    pub half_extents: Vec3,
    /// 0 small room .. 1 cathedral.
    pub room: f32,
    /// 0 hard stone .. 1 soft furnishings.
    pub damping: f32,
    /// Reverb level, 0..1.
    pub wet: f32,
    /// Blend in over this many meters inside the walls.
    pub fade_m: f32,
}

impl Default for ReverbZone {
    fn default() -> Self {
        Self {
            half_extents: Vec3::splat(5.0),
            room: 0.7,
            damping: 0.35,
            wet: 0.35,
            fade_m: 2.0,
        }
    }
}

impl ReverbZone {
    pub fn cave(half_extents: Vec3) -> Self {
        Self {
            half_extents,
            room: 0.92,
            damping: 0.25,
            wet: 0.5,
            fade_m: 3.0,
        }
    }
}

/// Sent whenever the audio module starts a sound in the world: debug views, the showcase's
/// sound rings and AI agents can see what is being heard.
#[derive(Message, Debug, Clone)]
pub struct AudioCue {
    pub voice: VoiceId,
    pub position: Option<DVec3>,
    /// What it is: `"footstep.mud"`, `"explosion"`, `"impact.metal"`, …
    pub name: String,
    /// Rough loudness at 1 m, 0..1.
    pub loudness: f32,
}

impl FollowsWorldShift for AudioCue {
    fn follow(&mut self, s: &WorldShift) {
        self.position = self.position.map(|p| s.point(p));
    }
}

/// How to play a sound. Start from [`PlayOptions::at`] (3D) or [`PlayOptions::ui`] (2D).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayOptions {
    /// World position; `None` plays it unpositioned (centered, or stereo as recorded).
    pub at: Option<DVec3>,
    pub velocity: Vec3,
    /// Keep the sound attached to this entity as it moves.
    pub follow: Option<Entity>,
    /// The entity making the sound (ignored when checking what blocks it).
    pub source: Option<Entity>,
    pub bus: Bus,
    pub gain_db: f32,
    /// Playback rate (2 = an octave up).
    pub pitch: f32,
    pub clock: Clock,
    /// Full volume within this distance, meters.
    pub ref_distance: f32,
    /// Silent beyond this distance, meters (also used to skip sounds nobody can hear).
    pub max_distance: f32,
    pub rolloff: f32,
    /// Start late by distance / speed of sound.
    pub propagation_delay: bool,
    /// Extra delay before starting, seconds.
    pub delay_secs: f32,
    /// Room reverb send, 0..1.
    pub reverb: f32,
    pub fade_in: f32,
    /// An outdoor sound (rain, wind, birds, waves): heard through the walls, muffled, when
    /// the listener is indoors.
    pub outdoor: bool,
}

impl PlayOptions {
    /// A sound in the world at `position`.
    pub fn at(position: DVec3) -> Self {
        Self {
            at: Some(position),
            velocity: Vec3::ZERO,
            follow: None,
            source: None,
            bus: Bus::World,
            gain_db: 0.0,
            pitch: 1.0,
            clock: Clock::World(1.0),
            ref_distance: 1.0,
            max_distance: 120.0,
            rolloff: 1.0,
            propagation_delay: true,
            delay_secs: 0.0,
            reverb: 0.3,
            fade_in: 0.0,
            outdoor: false,
        }
    }

    /// An unpositioned sound on the UI bus that ignores slow motion.
    pub fn ui() -> Self {
        Self {
            at: None,
            bus: Bus::Ui,
            clock: Clock::Real(1.0),
            reverb: 0.0,
            ..Self::at(DVec3::ZERO)
        }
    }

    /// An unpositioned bed on the ambience bus (rain, wind).
    pub fn ambience() -> Self {
        Self {
            at: None,
            bus: Bus::Ambience,
            reverb: 0.0,
            ..Self::at(DVec3::ZERO)
        }
    }

    pub fn bus(mut self, bus: Bus) -> Self {
        self.bus = bus;
        self
    }

    pub fn gain_db(mut self, db: f32) -> Self {
        self.gain_db = db;
        self
    }

    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }

    pub fn clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    pub fn range(mut self, ref_distance: f32, max_distance: f32) -> Self {
        self.ref_distance = ref_distance;
        self.max_distance = max_distance;
        self
    }

    pub fn follow(mut self, entity: Entity) -> Self {
        self.follow = Some(entity);
        self.source = Some(entity);
        self
    }

    /// The entity making the sound, so its own collider doesn't muffle it.
    pub fn source(mut self, entity: Option<Entity>) -> Self {
        self.source = entity;
        self
    }

    pub fn reverb(mut self, send: f32) -> Self {
        self.reverb = send;
        self
    }

    pub fn fade_in(mut self, secs: f32) -> Self {
        self.fade_in = secs;
        self
    }

    pub fn delay(mut self, secs: f32) -> Self {
        self.delay_secs = secs;
        self
    }

    /// Mark it as an outdoor sound: muffled by the walls while the listener is indoors.
    pub fn outdoors(mut self) -> Self {
        self.outdoor = true;
        self
    }

    pub fn no_propagation_delay(mut self) -> Self {
        self.propagation_delay = false;
        self
    }
}

struct Live {
    follow: Option<Entity>,
    source: Option<Entity>,
    /// Where it is now (positioned sounds).
    last: Option<DVec3>,
    bus: Bus,
    /// Occlusion last sent, and when to check again (real seconds).
    occlusion: f32,
    check_at: f64,
}

struct Recording {
    path: PathBuf,
    samples: Vec<f32>,
    max_frames: usize,
}

/// The running audio output. Systems play sounds through it:
///
/// ```ignore
/// fn bell(mut audio: ResMut<Audio>, q: Query<&GlobalTransform, With<Bell>>) {
///     for t in &q {
///         let fs = audio.sample_rate();
///         audio.play(ToneSound::new(fs, 660.0, 1.0, 0.3), PlayOptions::at(t.translation()));
///     }
/// }
/// ```
#[derive(Resource)]
pub struct Audio {
    tx: Sender<Command>,
    events: Receiver<MixerEvent>,
    pending: Option<(Receiver<Command>, Sender<MixerEvent>)>,
    backend: Option<Backend>,
    status: String,
    sample_rate: f32,
    next_id: u32,
    seed: u64,
    live: HashMap<VoiceId, Live>,
    max_voices: usize,
    listener: DVec3,
    listener_velocity: Vec3,
    /// Speed of sound around the listener, m/s.
    speed_of_sound: f32,
    /// The entity the ears are on (its own colliders don't block sound).
    listener_entity: Option<Entity>,
    /// Mixer sample to start new sounds at (offline output only).
    start_sample: Option<u64>,
    meters: Meters,
    recording: Option<Recording>,
    capture: Option<Receiver<Vec<f32>>>,
    scratch: Vec<f32>,
    /// Offline output under a real clock: a worker renders the mix as time passes, as a sound
    /// card's thread would (on the frame it took 12-25 ms a frame on the session VM's route
    /// runs, which the game on a sound card never pays). Off while recording.
    offline_worker: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Audio {
    fn new() -> Self {
        let (tx, rx) = unbounded();
        let (etx, erx) = unbounded();
        Self {
            tx,
            events: erx,
            pending: Some((rx, etx)),
            backend: None,
            status: "not started".into(),
            sample_rate: 48_000.0,
            next_id: 1,
            seed: 0x5EED,
            live: HashMap::new(),
            max_voices: 96,
            listener: DVec3::ZERO,
            listener_velocity: Vec3::ZERO,
            speed_of_sound: 343.0,
            listener_entity: None,
            start_sample: None,
            meters: Meters::default(),
            recording: None,
            capture: None,
            scratch: Vec::new(),
            offline_worker: None,
        }
    }

    /// Start the output (once). `headless` and `settings.output` pick device or offline.
    fn start(&mut self, headless: bool, settings: &AudioSettings) {
        let Some((rx, etx)) = self.pending.take() else {
            return;
        };
        let want_device = match settings.output {
            AudioOutput::Off => {
                self.status = "off".into();
                return;
            }
            AudioOutput::Auto => !headless,
            AudioOutput::Device => true,
            AudioOutput::Offline => false,
        };
        if want_device {
            match output::open_device(rx, etx) {
                Ok((device, fs)) => {
                    self.sample_rate = fs;
                    self.backend = Some(Backend::Device(device));
                    self.status = self.backend.as_ref().map(|b| b.name()).unwrap_or_default();
                    engine_core::log::info!("audio: {} at {fs} Hz", self.status);
                    return;
                }
                Err(e) => {
                    engine_core::log::warn!("audio: {e}; rendering offline instead");
                    // The failed device took the channel ends with it: make new ones.
                    let (tx, rx) = unbounded();
                    let (etx, erx) = unbounded();
                    self.tx = tx;
                    self.events = erx;
                    self.start_offline(rx, etx);
                    self.status = format!("offline ({e})");
                    return;
                }
            }
        }
        self.start_offline(rx, etx);
        self.status = "offline".into();
    }

    fn start_offline(&mut self, rx: Receiver<Command>, etx: Sender<MixerEvent>) {
        self.sample_rate = 48_000.0;
        let mixer = Mixer::new(self.sample_rate, rx, etx);
        self.backend = Some(Backend::Offline(std::sync::Arc::new(Mutex::new(mixer))));
    }

    /// Mixer sample rate, Hz. Pass it to sound constructors.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// `"device: <name>"`, `"offline"`, `"off"` or why not.
    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn is_running(&self) -> bool {
        self.backend.is_some()
    }

    pub fn is_offline(&self) -> bool {
        matches!(self.backend, Some(Backend::Offline(_)))
    }

    /// Offline output rendered by a worker as wall-clock time passes (a real clock, not
    /// recording) rather than a frame at a time.
    pub fn offline_on_a_worker(&self) -> bool {
        self.offline_worker
            .as_ref()
            .is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Voices playing (or waiting to start) right now.
    pub fn voice_count(&self) -> usize {
        self.live.len()
    }

    pub fn is_playing(&self, id: VoiceId) -> bool {
        self.live.contains_key(&id)
    }

    pub fn listener_position(&self) -> DVec3 {
        self.listener
    }

    /// How fast sound travels around the listener now, m/s (the air there, scaled by
    /// [`AudioSettings::speed_of_sound`]).
    pub fn speed_of_sound(&self) -> f32 {
        self.speed_of_sound
    }

    /// Latest level meters (updated every 50 ms of audio).
    pub fn meters(&self) -> Meters {
        self.meters
    }

    /// A fresh seed for a sound's randomness.
    pub fn next_seed(&mut self) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.seed
    }

    /// Play a sound. Returns [`VoiceId::NONE`] if it was skipped: audio off, too far away to
    /// hear, or too many voices.
    pub fn play(&mut self, sound: impl Sound + 'static, opts: PlayOptions) -> VoiceId {
        self.play_boxed(Box::new(sound), opts)
    }

    /// [`Audio::play`] for an already boxed sound.
    pub fn play_boxed(&mut self, sound: Box<dyn Sound>, opts: PlayOptions) -> VoiceId {
        if self.backend.is_none() && self.pending.is_none() {
            return VoiceId::NONE;
        }
        if let Some(p) = opts.at
            && p.distance(self.listener) > opts.max_distance as f64
        {
            return VoiceId::NONE;
        }
        if self.live.len() >= self.max_voices && opts.bus != Bus::Ambience {
            return VoiceId::NONE;
        }
        let id = VoiceId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let spatial = opts.at.map(|position| Spatial {
            position,
            velocity: opts.velocity,
            ref_distance: opts.ref_distance,
            max_distance: opts.max_distance,
            rolloff: opts.rolloff,
            delay: opts.propagation_delay,
        });
        let play = Play {
            id,
            sound,
            bus: opts.bus,
            gain: dsp::db(opts.gain_db),
            pitch: opts.pitch,
            clock: opts.clock,
            spatial,
            reverb_send: opts.reverb,
            start_at: self.start_sample,
            delay_secs: opts.delay_secs,
            fade_in: opts.fade_in,
            outdoor: opts.outdoor,
        };
        if self.tx.send(Command::Play(Box::new(play))).is_ok() {
            self.live.insert(
                id,
                Live {
                    follow: opts.follow,
                    source: opts.source.or(opts.follow),
                    last: opts.at,
                    bus: opts.bus,
                    occlusion: 0.0,
                    check_at: 0.0,
                },
            );
            id
        } else {
            VoiceId::NONE
        }
    }

    /// Fade a voice out over `fade` seconds and end it.
    pub fn stop(&self, id: VoiceId, fade: f32) {
        let _ = self.tx.send(Command::Stop { id, fade });
    }

    /// Fade every voice out.
    pub fn stop_all(&self, fade: f32) {
        let _ = self.tx.send(Command::StopAll { fade });
    }

    /// How dazed the listener is, 0..1: the world (not music, voices or the interface)
    /// muffled to a murmur and 18 dB down at 1. `daze.rs` sets it while the player is down.
    pub fn set_daze(&self, amount: f32) {
        let _ = self.tx.send(Command::SetDaze { amount });
    }

    /// Change a live parameter of a playing sound (`"intensity"`, `"speed"`, …).
    pub fn set_param(&self, id: VoiceId, name: &'static str, value: f32) {
        let _ = self.tx.send(Command::SetParam { id, name, value });
    }

    pub fn set_gain_db(&self, id: VoiceId, db: f32) {
        let _ = self.tx.send(Command::SetGain {
            id,
            gain: dsp::db(db),
        });
    }

    pub fn set_pitch(&self, id: VoiceId, pitch: f32) {
        let _ = self.tx.send(Command::SetPitch { id, pitch });
    }

    /// Move a positioned voice.
    pub fn set_position(&self, id: VoiceId, position: DVec3, velocity: Vec3) {
        let _ = self.tx.send(Command::SetEmitter {
            id,
            position,
            velocity,
        });
    }

    fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    /// Record everything heard to a 16-bit stereo WAV at `path`, for up to `max_secs`
    /// seconds (or until [`Audio::stop_recording`], or the app exits).
    pub fn start_recording(
        &mut self,
        path: impl Into<PathBuf>,
        max_secs: f32,
    ) -> Result<(), String> {
        if self.backend.is_none() {
            return Err("audio output is off; set AudioSettings.output to Auto or Offline".into());
        }
        if self.recording.is_some() {
            return Err("already recording; stop the current recording first".into());
        }
        if matches!(self.backend, Some(Backend::Device(_))) {
            let (tx, rx) = unbounded();
            self.send(Command::Capture(Some(tx)));
            self.capture = Some(rx);
        }
        self.recording = Some(Recording {
            path: path.into(),
            samples: Vec::new(),
            max_frames: (max_secs.max(0.1) * self.sample_rate) as usize,
        });
        Ok(())
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Finish the recording and write the WAV. Returns its path and length in seconds.
    pub fn stop_recording(&mut self) -> Result<(PathBuf, f32), String> {
        let rec = self.recording.take().ok_or("not recording")?;
        if self.capture.take().is_some() {
            self.send(Command::Capture(None));
        }
        let secs = rec.samples.len() as f32 / 2.0 / self.sample_rate;
        wav::write_wav(&rec.path, &rec.samples, 2, self.sample_rate as u32)
            .map_err(|e| format!("could not write {}: {e}", rec.path.display()))?;
        engine_core::log::info!("audio: wrote {} ({secs:.1} s)", rec.path.display());
        Ok((rec.path, secs))
    }

    fn record(&mut self, samples: &[f32]) {
        let mut full = false;
        if let Some(rec) = &mut self.recording {
            let room = rec.max_frames * 2 - rec.samples.len().min(rec.max_frames * 2);
            let n = samples.len().min(room);
            rec.samples.extend_from_slice(&samples[..n]);
            full = rec.samples.len() >= rec.max_frames * 2;
        }
        if full && let Err(e) = self.stop_recording() {
            engine_core::log::warn!("audio: {e}");
        }
    }

    /// Advance: read mixer events, render offline output up to `until_secs` of real time
    /// (`realtime`: the clock is the wall clock, so a worker may render it instead).
    fn drive(&mut self, until_secs: f64, realtime: bool) {
        while let Ok(e) = self.events.try_recv() {
            match e {
                MixerEvent::Finished(id) => {
                    self.live.remove(&id);
                }
                MixerEvent::Meters(m) => self.meters = m,
            }
        }
        if let Some(rx) = &self.capture {
            let chunks: Vec<Vec<f32>> = rx.try_iter().collect();
            for c in chunks {
                self.record(&c);
            }
        }
        if let Some(Backend::Offline(mixer)) = &self.backend {
            if realtime {
                let on = self.recording.is_none();
                match &self.offline_worker {
                    Some(flag) => flag.store(on, std::sync::atomic::Ordering::Relaxed),
                    None if on => {
                        self.offline_worker = start_offline_worker(mixer, until_secs);
                    }
                    None => {}
                }
                if on && self.offline_worker.is_some() {
                    return;
                }
            }
            let mut mixer = mixer.lock().unwrap_or_else(|e| e.into_inner());
            let target = (until_secs * mixer.sample_rate() as f64).round() as u64;
            let frames = target
                .saturating_sub(mixer.clock())
                .min(mixer.sample_rate() as u64 * 2);
            let mut buf = std::mem::take(&mut self.scratch);
            buf.resize(frames as usize * 2, 0.0);
            mixer.process(&mut buf, 2);
            // Skipped ahead after a long stall: keep the mixer clock in step with real time.
            drop(mixer);
            if self.recording.is_some() {
                self.record(&buf);
            }
            self.scratch = buf;
            // Events produced by this render (finished voices) are read next frame.
        }
    }

    /// Sample a voice's attached entity moved to (internal).
    fn followers(&self) -> impl Iterator<Item = (VoiceId, Entity, Option<DVec3>)> + '_ {
        self.live
            .iter()
            .filter_map(|(id, l)| l.follow.map(|e| (*id, e, l.last)))
    }

    fn set_last(&mut self, id: VoiceId, p: DVec3) {
        if let Some(l) = self.live.get_mut(&id) {
            l.last = Some(p);
        }
    }

    /// Move the ears and every playing sound into the world's new frame.
    fn shift_world(&mut self, shift: &engine_world::WorldShift) {
        self.listener = shift.point(self.listener);
        self.listener_velocity = shift.direction(self.listener_velocity);
        for l in self.live.values_mut() {
            l.last = l.last.map(|p| shift.point(p));
        }
        self.send(Command::ShiftWorld {
            rotation: shift.rotation,
            translation: shift.translation,
        });
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        if self.recording.is_some()
            && let Err(e) = self.stop_recording()
        {
            engine_core::log::warn!("audio: {e}");
        }
    }
}

/// Render `mixer` on a thread as wall-clock time passes from `now_secs` (the real clock's
/// elapsed seconds now), while the returned flag is set; it ends with the mixer.
fn start_offline_worker(
    mixer: &std::sync::Arc<Mutex<mixer::Mixer>>,
    now_secs: f64,
) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let flag = std::sync::Arc::new(AtomicBool::new(true));
    let (weak, on) = (std::sync::Arc::downgrade(mixer), flag.clone());
    let start = std::time::Instant::now();
    std::thread::Builder::new()
        .name("audio offline".into())
        .spawn(move || {
            let mut buf = Vec::new();
            while let Some(mixer) = weak.upgrade() {
                if on.load(Ordering::Relaxed) {
                    let mut mixer = mixer.lock().unwrap_or_else(|e| e.into_inner());
                    let until = now_secs + start.elapsed().as_secs_f64();
                    let target = (until * mixer.sample_rate() as f64).round() as u64;
                    let frames = target
                        .saturating_sub(mixer.clock())
                        .min(mixer.sample_rate() as u64 * 2);
                    if frames > 0 {
                        buf.resize(frames as usize * 2, 0.0);
                        mixer.process(&mut buf, 2);
                    }
                }
                drop(mixer);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        })
        .ok()?;
    Some(flag)
}

/// Write `samples` (interleaved stereo at `fs`) to `path` (helper for tools).
pub fn save_wav(path: &Path, samples: &[f32], fs: f32) -> std::io::Result<()> {
    wav::write_wav(path, samples, 2, fs as u32)
}
